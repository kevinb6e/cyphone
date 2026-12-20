//! The baresip owner thread: handle, event loop and every exec_* command.

use super::*;

/// How long `shutdown` waits for the owner thread to release its resources.
/// Generous — seconds, not milliseconds: teardown normally finishes in one
/// poll, and the bound only matters when it is already broken.
pub(crate) const SHUTDOWN_BOUND: Duration = Duration::from_secs(5);

/// Wait for `thread` to finish, polling `JoinHandle::is_finished` against
/// `deadline`. Returns `true` when it finished in time. On `false` the
/// caller drops the handle, which detaches the thread — a teardown that is
/// mid-write is not killed under itself.
pub(crate) fn wait_bounded(thread: &JoinHandle<()>, deadline: Instant) -> bool {
    while !thread.is_finished() {
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(10));
    }
    true
}

/// Pointer to the owner thread's mqueue wake queue. `mqueue_push` is
/// documented thread-safe ("the sender thread can be any thread").
/// Shared as `Arc<Mutex<Option<QueuePtr>>>`: the owner clears it to `None`
/// before freeing the queue, and pushers only push while it is `Some` —
/// so a push can never race teardown and hit freed memory.
#[derive(Debug, Clone, Copy)]
pub(crate) struct QueuePtr(*mut ffi::mqueue);
unsafe impl Send for QueuePtr {}

/// Shared wake-queue slot; see [`QueuePtr`].
pub(crate) type SharedQueue = Arc<Mutex<Option<QueuePtr>>>;

/// Handle to a running baresip owner thread. Call [`Baresip::shutdown`] to
/// stop the loop and join the thread; `Drop` does the same best-effort.
pub struct Baresip {
    cmd_tx: mpsc::Sender<Command>,
    evt_rx: mpsc::Receiver<Event>,
    queue: SharedQueue,
    thread: Option<JoinHandle<()>>,
    // macOS + native audio: default-device watcher (see `start_with_options`).
    // Unregisters on drop; firing after teardown is harmless.
    #[cfg(target_os = "macos")]
    _defwatch: Option<audio_devices::DefaultDeviceWatcher>,
}

impl Baresip {
    /// Start baresip on a new owner thread; blocks until it reports ready.
    /// Address family is `Auto` (stack chooses), native audio device.
    pub fn start() -> Result<Self, Error> {
        Self::start_with_options(StartOptions::default())
    }

    /// Like [`Baresip::start`] with full [`StartOptions`].
    pub fn start_with_options(opts: StartOptions) -> Result<Self, Error> {
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (evt_tx, evt_rx) = mpsc::channel();
        // Owner fills this before sending Ready and clears it before freeing
        // the queue in teardown.
        let queue: SharedQueue = Arc::new(Mutex::new(None));
        let owner_queue = Arc::clone(&queue);
        #[cfg(target_os = "macos")]
        let native_audio = opts.audio == AudioMode::Native;
        let thread = thread::Builder::new()
            .name("baresip".into())
            .spawn(move || owner_main(cmd_rx, evt_tx, owner_queue, opts));
        let thread = match thread {
            Ok(t) => t,
            Err(_) => return Err(Error::Spawn),
        };

        let mut this = Self {
            cmd_tx,
            evt_rx,
            queue,
            thread: Some(thread),
            #[cfg(target_os = "macos")]
            _defwatch: None,
        };
        match this.evt_rx.recv() {
            Ok(Event::Ready) => {
                // macOS + real audio: follow external default-device switches
                // (System Settings, unplug/replug). The callback only queues
                // a command (a CoreAudio thread must not block); the owner
                // thread rebinds live call audio on wake.
                #[cfg(target_os = "macos")]
                if native_audio {
                    let tx = this.cmd_tx.clone();
                    let qw = Arc::clone(&this.queue);
                    this._defwatch = Some(audio_devices::DefaultDeviceWatcher::watch(move || {
                        let _ = tx.send(Command::AudioDefaultsChanged);
                        let queue = qw.lock().unwrap_or_else(|e| e.into_inner());
                        if let Some(q) = *queue {
                            unsafe { ffi::mqueue_push(q.0, WAKE_ID, std::ptr::null_mut()) };
                        }
                    }));
                }
                Ok(this)
            }
            Ok(Event::StartFailed(e)) => {
                this.join();
                Err(e)
            }
            _ => {
                this.join();
                Err(Error::ThreadDied)
            }
        }
    }

    /// Signal shutdown and wait for the owner thread, bounded by
    /// [`SHUTDOWN_BOUND`]. Returns the events observed after shutdown,
    /// ending with Stopped. When the bound expires the thread is detached
    /// rather than killed — a teardown that is mid-write is not aborted
    /// under itself, and the process is free to exit (desktop-lifecycle
    /// spec: quitting is bounded).
    pub fn shutdown(mut self) -> Vec<Event> {
        self.wake();
        if let Some(t) = self.thread.take() {
            if wait_bounded(&t, Instant::now() + SHUTDOWN_BOUND) {
                let _ = t.join();
            }
            // Past the bound: dropping the handle detaches the thread.
        }
        self.evt_rx.try_iter().collect()
    }

    /// Drain events observed so far without stopping. Handy for live status;
    /// the shutdown tail stays authoritative.
    pub fn poll_events(&self) -> Vec<Event> {
        self.evt_rx.try_iter().collect()
    }

    /// Add an account and register it, returning the dense [`UAId`] that
    /// addresses it in every later command and event. Each `add_account` is
    /// a fresh engine handle — an edit is remove-then-add, never a replace:
    /// with several accounts live, an implicit replace would tear down an
    /// unrelated line.
    pub fn add_account(&self, config: AccountConfig) -> Result<UAId, Error> {
        let (tx, rx) = mpsc::channel();
        self.send(Command::AddAccount { config, reply: tx })?;
        rx.recv().unwrap_or(Err(Error::ThreadDied))
    }

    /// Unregister and drop the account with the given id. Errors if none
    /// has that id.
    pub fn remove_account(&self, id: UAId) -> Result<(), Error> {
        let (tx, rx) = mpsc::channel();
        self.send(Command::RemoveAccount { id, reply: tx })?;
        rx.recv().unwrap_or(Err(Error::ThreadDied))
    }

    /// The audio codecs this build registered, in the engine's own preference
    /// order. Read on the owner thread, because baresip's module list is not
    /// safe to touch from anywhere else. An empty result means the modules
    /// never registered, not that there are no codecs.
    pub fn audio_codecs(&self) -> Vec<AudioCodec> {
        let (tx, rx) = mpsc::channel();
        if self.send(Command::AudioCodecs { reply: tx }).is_err() {
            return Vec::new();
        }
        rx.recv().unwrap_or_default()
    }

    /// Live quality for the call `call` names, or `None` when it is not
    /// live (or its media is not up yet).
    ///
    /// These are the engine's own stream counters, read on the owner thread.
    /// [`CallMetrics`] is deliberately not part of the snapshot the shell polls
    /// with: it is only meaningful while a call is up, and a call is exactly
    /// when a second's staleness would be noticeable. The id is part of the
    /// question because with several calls up the counters belong to one
    /// stream, not to "the current call" (there is no such thing).
    pub fn call_metrics(&self, call: CallId) -> Option<CallMetrics> {
        let (tx, rx) = mpsc::channel();
        if self.send(Command::CallMetrics { call, reply: tx }).is_err() {
            return None;
        }
        // The owner thread is the only thing that can be polled, and a call
        // that ended between the ask and the answer is not a failure.
        rx.recv().unwrap_or(None)
    }

    /// Place an outgoing audio call to a SIP URI from the account with the
    /// given id. Returns the CallId this call is tracked under; the same id
    /// arrives in [`Event::CallPlaced`] and in every later event about the
    /// call.
    pub fn place_call(&self, id: UAId, dest: String) -> Result<CallId, Error> {
        let (tx, rx) = mpsc::channel();
        self.send(Command::PlaceCall {
            id,
            dest,
            reply: tx,
        })?;
        rx.recv().unwrap_or(Err(Error::ThreadDied))
    }

    /// Answer the given incoming call. Errors if the call is not live.
    pub fn answer(&self, call: CallId) -> Result<(), Error> {
        let (tx, rx) = mpsc::channel();
        self.send(Command::Answer { call, reply: tx })?;
        rx.recv().unwrap_or(Err(Error::ThreadDied))
    }

    /// Divert one ringing call to `target` with `302 Moved Temporarily`.
    /// `id` is the one that arrived with the call's `Event::IncomingCall`.
    /// Errors if that call is gone, or the target is not a clean address.
    pub fn divert(&self, id: u64, target: String) -> Result<(), Error> {
        let (tx, rx) = mpsc::channel();
        self.send(Command::Divert {
            id,
            target,
            reply: tx,
        })?;
        rx.recv().unwrap_or(Err(Error::ThreadDied))
    }

    /// Reject one ringing call with `486 Busy Here`, leaving every other
    /// call alone. Errors if that call is gone.
    pub fn reject_busy(&self, id: u64) -> Result<(), Error> {
        let (tx, rx) = mpsc::channel();
        self.send(Command::RejectBusy { id, reply: tx })?;
        rx.recv().unwrap_or(Err(Error::ThreadDied))
    }

    /// Blind-transfer the named call: send a REFER on that call's dialog
    /// naming `target`; the peer completes the transfer. A refusal arrives
    /// as [`Event::TransferFailed`], success as [`Event::CallClosed`].
    /// Errors if the call is gone, or the target is not a clean address.
    pub fn transfer(&self, id: u64, target: String) -> Result<(), Error> {
        let (tx, rx) = mpsc::channel();
        self.send(Command::Transfer {
            id,
            target,
            reply: tx,
        })?;
        rx.recv().unwrap_or(Err(Error::ThreadDied))
    }

    /// Complete an attended transfer: `id` is the call being transferred
    /// (its peer receives the REFER), `source` the consultation call whose
    /// dialog the REFER's `Replaces` header names — so `id`'s peer calls
    /// `source`'s peer and both calls leave the app. Errors if either call
    /// is gone.
    pub fn transfer_complete(&self, id: u64, source: u64) -> Result<(), Error> {
        let (tx, rx) = mpsc::channel();
        self.send(Command::TransferComplete {
            id,
            source,
            reply: tx,
        })?;
        rx.recv().unwrap_or(Err(Error::ThreadDied))
    }

    /// Hang up one specific live call by id (the attended-transfer
    /// consultation): its close reports normally as [`Event::CallClosed`]
    /// for that call only, leaving every other live call untouched. Errors
    /// if that call is gone.
    pub fn transfer_cancel(&self, id: u64) -> Result<(), Error> {
        let (tx, rx) = mpsc::channel();
        self.send(Command::TransferCancel { id, reply: tx })?;
        rx.recv().unwrap_or(Err(Error::ThreadDied))
    }

    /// Watch one contact's presence (presence-mwi spec). Safe to call on
    /// every registration: a URI already subscribed is left alone, and one
    /// whose dialog died is subscribed again. Offline statuses arrive as
    /// [`Event::Presence`]; a server that rejects or ignores the SUBSCRIBE
    /// produces no events at all.
    pub fn subscribe_presence(&self, target: String) -> Result<(), Error> {
        let (tx, rx) = mpsc::channel();
        self.send(Command::SubscribePresence { target, reply: tx })?;
        rx.recv().unwrap_or(Err(Error::ThreadDied))
    }

    /// Hang up the named call (ringing or established).
    pub fn hangup(&self, call: CallId) -> Result<(), Error> {
        let (tx, rx) = mpsc::channel();
        self.send(Command::Hangup { call, reply: tx })?;
        rx.recv().unwrap_or(Err(Error::ThreadDied))
    }

    /// Mute (`true`) or unmute (`false`) the microphone of the named call.
    /// Errors if that call is not live.
    pub fn set_mute(&self, call: CallId, muted: bool) -> Result<(), Error> {
        let (tx, rx) = mpsc::channel();
        self.send(Command::SetMute {
            call,
            muted,
            reply: tx,
        })?;
        rx.recv().unwrap_or(Err(Error::ThreadDied))
    }

    /// Put the named call on hold (`true`) or resume it (`false`).
    /// Errors if that call is not live.
    pub fn set_hold(&self, call: CallId, hold: bool) -> Result<(), Error> {
        let (tx, rx) = mpsc::channel();
        self.send(Command::SetHold {
            call,
            hold,
            reply: tx,
        })?;
        rx.recv().unwrap_or(Err(Error::ThreadDied))
    }

    /// Send one DTMF digit (`0`-`9`, `*`, `#`) on the named call as an
    /// RFC 4733 telephone-event. Errors if that call is not live.
    pub fn send_dtmf(&self, call: CallId, digit: char) -> Result<(), Error> {
        let (tx, rx) = mpsc::channel();
        self.send(Command::SendDtmf {
            call,
            digit,
            reply: tx,
        })?;
        rx.recv().unwrap_or(Err(Error::ThreadDied))
    }

    /// Route the live call's audio to `input`/`output` (`None` = OS
    /// default). Restarts only the directions that changed since the last
    /// call, so switching the speaker never glitches the microphone.
    /// No-op without an active call; the desired state is remembered for
    /// the next comparison.
    pub fn reaudio(&self, input: Option<String>, output: Option<String>) -> Result<(), Error> {
        let (tx, rx) = mpsc::channel();
        self.send(Command::Reaudio {
            input,
            output,
            reply: tx,
        })?;
        rx.recv().unwrap_or(Err(Error::ThreadDied))
    }

    /// Queue a command and ping the loop so the owner thread picks it up.
    pub(crate) fn send(&self, cmd: Command) -> Result<(), Error> {
        self.cmd_tx.send(cmd).map_err(|_| Error::ThreadDied)?;
        self.ping();
        Ok(())
    }

    /// Ping the loop via the shared slot. The push only runs while the slot
    /// is `Some`, which the owner holds until just before it frees the queue
    /// — so this can never push into freed memory.
    pub(crate) fn ping(&self) {
        let queue = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(q) = *queue {
            unsafe { ffi::mqueue_push(q.0, WAKE_ID, std::ptr::null_mut()) };
        }
    }

    /// Send Shutdown, then wake the loop so it notices.
    pub(crate) fn wake(&self) {
        if self.cmd_tx.send(Command::Shutdown).is_err() {
            return;
        }
        self.ping();
    }

    pub(crate) fn join(&mut self) {
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Runs on the owner thread: init, event loop, teardown. Terminal states are
/// reported as events; the thread exits afterwards in all cases.
pub(crate) fn owner_main(
    cmd_rx: mpsc::Receiver<Command>,
    evt_tx: mpsc::Sender<Event>,
    shared_queue: SharedQueue,
    opts: StartOptions,
) {
    let queue = match init(&opts) {
        Ok(q) => q,
        Err(e) => {
            let _ = evt_tx.send(Event::StartFailed(e));
            return;
        }
    };
    *shared_queue.lock().unwrap_or_else(|e| e.into_inner()) = Some(QueuePtr(queue));
    let _ = evt_tx.send(Event::Ready);

    // Every added account, keyed by the dense [`UAId`] minted at add time.
    // `ua_by_ptr` is the attribute direction: an `BEVENT_*` event names its
    // account by raw pointer, and the app needs that as a [`UAId`].
    let mut accounts: HashMap<UAId, *mut ffi::ua> = HashMap::new();
    let mut ua_by_ptr: HashMap<*mut ffi::ua, UAId> = HashMap::new();
    let mut next_ua: UAId = 0;
    let mut pending = Pending::new();
    // Presence subscriptions (presence-mwi spec). Callbacks arrive on this
    // thread; see `Presence`.
    let mut presence = Presence::new(&evt_tx);
    // Last audio routing handed to `exec_reaudio`, per direction
    // (`None` = OS default). Only changed directions restart, so a
    // speaker switch never glitches the microphone.
    let mut last_audio: (Option<String>, Option<String>) = (None, None);
    // Last *resolved* OS defaults. Tells our own promotions (echoed back by
    // the watcher, no rebind needed) apart from external switches (rebind).
    let mut last_resolved = current_default_names();
    // Source/player module names for the live-audio restart (native per-OS
    // backend, or the headless sine/wav pair in tests/CI).
    let (src_mod, play_mod) = match opts.audio {
        AudioMode::Native => {
            let m = if cfg!(target_os = "macos") {
                "audiounit"
            } else if cfg!(target_os = "windows") {
                "wasapi"
            } else {
                "alsa"
            };
            (m.to_string(), m.to_string())
        }
        AudioMode::Headless => ("ausine".to_string(), "aufile".to_string()),
    };
    // True while a locally-initiated hangup/reject is running.
    // INVARIANT: baresip dispatches CALL_CLOSED synchronously inside
    // `ua_hangup` (same thread, today). If that ever becomes queued, the
    // flag survives `exec_hangup`, gets cleared below, and the echo would
    // no longer be suppressed — the stale-echo redial bug returns. The
    // reset after `exec_hangup` covers the no-call case (no event), not
    // async dispatch.
    let mut suppress_close = false;
    // Pointers stay on this stack while the loop runs, and the handler
    // is unregistered in `teardown` before return — so they never dangle.
    let ctx = LoopCtx {
        events: &evt_tx as *const mpsc::Sender<Event>,
        ua_by_ptr: &mut ua_by_ptr as *mut HashMap<*mut ffi::ua, UAId>,
        pending: &mut pending as *mut Pending,
        suppress_close: &mut suppress_close as *mut bool,
    };
    let err = unsafe {
        ffi::bevent_register(Some(bevent_handler), &ctx as *const LoopCtx as *mut c_void)
    };
    if err != 0 {
        teardown(&shared_queue, queue);
        let _ = evt_tx.send(Event::StartFailed(Error::EventHandler(err)));
        return;
    }

    // NOTE: the default-device watcher lives on the `Baresip` handle (see
    // `start_with_options`), not here: it only queues commands, and the
    // loop below does the rebinding work on wake.

    loop {
        // Blocked here until traffic, a timer, or our mqueue wake arrives.
        // A wake returns 0; anything else is a real poll failure, not a retry.
        let err = unsafe { ffi::re_main(None) };
        // The wake ping means ≥1 command is waiting; drain all of them.
        let mut shutdown = false;
        while let Ok(cmd) = cmd_rx.try_recv() {
            match cmd {
                Command::Shutdown => shutdown = true,
                Command::AddAccount { config, reply } => {
                    // A plain add touches no other account, so no
                    // subscription is torn down here: add is not a replace
                    // any more (an edit is remove-then-add, and removal is
                    // what closes the account's subscriptions).
                    let _ = reply.send(exec_add(
                        &mut accounts,
                        &mut ua_by_ptr,
                        &mut next_ua,
                        &config,
                    ));
                }
                Command::RemoveAccount { id, reply } => {
                    // Subscriptions never outlive the account they were made
                    // under (presence-mwi spec): the server must stop
                    // notifying a phone that no longer registers.
                    presence.close_all();
                    let _ = reply.send(exec_remove(
                        &mut accounts,
                        &mut ua_by_ptr,
                        &mut pending,
                        &evt_tx,
                        id,
                    ));
                }
                Command::AudioCodecs { reply } => {
                    let _ = reply.send(collect_audio_codecs());
                }
                Command::CallMetrics { call, reply } => {
                    let _ = reply.send(exec_call_metrics(&pending, call));
                }
                Command::PlaceCall { id, dest, reply } => {
                    let placed = exec_call(&accounts, &mut pending, id, &dest);
                    // The id goes out as an event before the command replies:
                    // the blocked caller cannot observe the call's own progress
                    // events ahead of the one that names it.
                    if let Ok(cid) = placed {
                        let _ = evt_tx.send(Event::CallPlaced { ua: id, id: cid });
                    }
                    let _ = reply.send(placed);
                }
                Command::Answer { call, reply } => {
                    let _ = reply.send(exec_answer(&accounts, &mut pending, call));
                }
                Command::Divert { id, target, reply } => {
                    let _ = reply.send(exec_divert(&accounts, &mut pending, id, &target));
                }
                Command::RejectBusy { id, reply } => {
                    let _ = reply.send(exec_reject_busy(&accounts, &mut pending, id));
                }
                Command::Transfer { id, target, reply } => {
                    let _ = reply.send(exec_transfer(&pending, id, &target));
                }
                Command::TransferComplete { id, source, reply } => {
                    let _ = reply.send(exec_transfer_complete(&pending, id, source));
                }
                Command::TransferCancel { id, reply } => {
                    let _ = reply.send(exec_transfer_cancel(&accounts, &pending, id));
                }
                Command::SubscribePresence { target, reply } => {
                    let _ = reply.send(exec_subscribe_presence(&mut presence, &accounts, &target));
                }
                Command::Hangup { call, reply } => {
                    #[allow(unused_assignments)]
                    {
                        suppress_close = true;
                        let result = exec_hangup(&accounts, &mut pending, call);
                        if unsafe { *ctx.suppress_close } {
                            suppress_close = false;
                        }
                        let _ = reply.send(result);
                    }
                }
                Command::SetMute { call, muted, reply } => {
                    let _ = reply.send(exec_mute(&pending, call, muted));
                }
                Command::SetHold { call, hold, reply } => {
                    let _ = reply.send(exec_hold(&pending, call, hold));
                }
                Command::SendDtmf { call, digit, reply } => {
                    let _ = reply.send(exec_dtmf(&pending, call, digit));
                }
                Command::Reaudio {
                    input,
                    output,
                    reply,
                } => {
                    let _ = reply.send(exec_reaudio(
                        AudioRoute {
                            uas: &accounts,
                            last_audio: &mut last_audio,
                            last_resolved: &mut last_resolved,
                            src_mod: &src_mod,
                            play_mod: &play_mod,
                        },
                        input,
                        output,
                        (false, false),
                    ));
                }
                #[cfg(target_os = "macos")]
                Command::AudioDefaultsChanged => {
                    // Our own promotions echo here too; only a *resolved*
                    // change means an external switch, which needs a forced
                    // rebind of live audio. Force only the directions whose
                    // resolved default actually moved, so an output-only
                    // switch never restarts (glitches) the mic. If the echo
                    // is ours and its `Reaudio` is still queued behind us,
                    // the moved direction may restart twice — the route
                    // still lands correctly. Best-effort: failures surface
                    // as an event for a UI banner.
                    let resolved = current_default_names();
                    if resolved != last_resolved {
                        let force = (resolved.0 != last_resolved.0, resolved.1 != last_resolved.1);
                        let (i, o) = last_audio.clone();
                        if exec_reaudio(
                            AudioRoute {
                                uas: &accounts,
                                last_audio: &mut last_audio,
                                last_resolved: &mut last_resolved,
                                src_mod: &src_mod,
                                play_mod: &play_mod,
                            },
                            i,
                            o,
                            force,
                        )
                        .is_err()
                        {
                            let _ = evt_tx.send(Event::AudioFailed(
                                "Could not move call audio to the new sound device.".into(),
                            ));
                        }
                    }
                }
            }
        }
        if shutdown {
            break;
        }
        if err != 0 {
            let _ = evt_tx.send(Event::LoopFailed(err));
            break;
        }
    }

    // Quit tears subscriptions down while the stack is still up, so re sends
    // the Expires:0 refresh instead of leaving the server to wait out the
    // 600s expiry (presence-mwi spec).
    presence.close_all();

    teardown(&shared_queue, queue);
    // re_main has returned, so no callback can reach a parked context.
    presence.shutdown();
    let _ = evt_tx.send(Event::Stopped);
}

/// Context for [`bevent_handler`]; all pointers borrow `owner_main` locals.
pub(crate) struct LoopCtx {
    events: *const mpsc::Sender<Event>,
    /// Attribute an event's raw `ua` pointer back to the [`UAId`] the app
    /// knows. An account removed from here cannot be named any more, so
    /// events for it become unattributable (dropped, with a log line).
    ua_by_ptr: *mut HashMap<*mut ffi::ua, UAId>,
    pending: *mut Pending,
    suppress_close: *mut bool,
}

/// One live call as the owner thread tracks it.
pub(crate) struct Tracked {
    /// Engine-assigned identity, handed to the app in events and accepted
    /// back in `Divert`/`RejectBusy`.
    id: u64,
    /// baresip's call handle. Never dereferenced after `BEVENT_CALL_CLOSED`,
    /// which is what drops it from the list.
    call: *mut ffi::call,
    /// The account this call was placed from or arrived on: `ua_answer`/
    /// `ua_hangup` are per-account and the app only says the CallId.
    pub(crate) ua: UAId,
    /// Incoming and not answered yet.
    ringing: bool,
}

/// Every live call, keyed by a monotonic id — and, via [`Pending::id_for`],
/// the reverse `call pointer -> id` map the event handler attributes with.
///
/// The app needs a per-call identity for two reasons: a second INVITE has
/// to be diverted or rejected *by name* (the call already up must not be
/// touched), and `CallClosed` has to say *which* call ended. Ids start at 1
/// so `0` can keep meaning "no call". Owned by `owner_main`; the event
/// handler reaches it through [`LoopCtx`], on the same thread.
///
/// `ponytail:` a `Vec` scanned linearly — `call_max_calls 4` caps this list
/// at four live calls, so a map would only add a type.
pub(crate) struct Pending {
    next_id: u64,
    calls: Vec<Tracked>,
}

impl Pending {
    pub(crate) fn new() -> Self {
        Self {
            next_id: 1,
            calls: Vec::new(),
        }
    }

    /// Track a live call under its owning account and return the id handed
    /// out for it.
    pub(crate) fn insert(&mut self, call: *mut ffi::call, ringing: bool, ua: UAId) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.calls.push(Tracked {
            id,
            call,
            ua,
            ringing,
        });
        id
    }

    /// The id a call handle is tracked under, if any.
    pub(crate) fn id_for(&self, call: *mut ffi::call) -> Option<u64> {
        self.calls.iter().find(|t| t.call == call).map(|t| t.id)
    }

    /// The tracked record a call handle has, if any.
    pub(crate) fn rec_for(&self, call: *mut ffi::call) -> Option<&Tracked> {
        self.calls.iter().find(|t| t.call == call)
    }

    /// The call handle an id names, if it is still live.
    pub(crate) fn call_for(&self, id: u64) -> Option<*mut ffi::call> {
        self.calls.iter().find(|t| t.id == id).map(|t| t.call)
    }

    /// Stop treating one call as ringing (answered).
    pub(crate) fn clear_ringing(&mut self, id: u64) {
        if let Some(t) = self.calls.iter_mut().find(|t| t.id == id) {
            t.ringing = false;
        }
    }

    /// Forget a call, returning its id when it had been tracked.
    pub(crate) fn remove(&mut self, call: *mut ffi::call) -> Option<u64> {
        let at = self.calls.iter().position(|t| t.call == call)?;
        Some(self.calls.remove(at).id)
    }

    /// Remove every call of one account and return their ids, oldest first.
    /// Account removal reports these as closed: `ua_destroy` flushes the
    /// call objects without emitting their `BEVENT_CALL_CLOSED`, so without
    /// this the app would keep a live call on a line that no longer exists.
    pub(crate) fn take_ua(&mut self, ua: UAId) -> Vec<u64> {
        let mut ids = Vec::new();
        self.calls.retain(|t| {
            let mine = t.ua == ua;
            if mine {
                ids.push(t.id);
            }
            !mine
        });
        ids.sort_unstable();
        ids
    }
}

/// baresip event callback: runs on the owner thread inside `re_main`.
/// Attributes every registration event to its account via `bevent_get_ua`
/// and the reverse `ua pointer -> UAId` map, and every call event via the
/// per-call registry — assigning each live call its CallId on the way in
/// and forgetting it on the way out. A call's own events (ringing, early
/// media, established, closed, redirect, transfer failure) keep the
/// behaviour main added; only their attribution is new.
pub(crate) unsafe extern "C" fn bevent_handler(
    ev: ffi::bevent_ev,
    event: *mut ffi::bevent,
    arg: *mut c_void,
) {
    let ctx = &*(arg as *const LoopCtx);
    // SAFETY: `owner_main` keeps these locals alive for the whole loop and
    // unregisters the handler in `teardown` before returning.
    let ua_by_ptr = &mut *ctx.ua_by_ptr;
    let pending = &mut *ctx.pending;
    // An event the reverse map cannot name belongs to an account that was
    // just removed — real (in-flight registration) but unattributable. It
    // is logged and dropped: there is no UAId the app could match it to,
    // and emitting an unattributed one would lie about who it is for.
    let account_of = |event: *mut ffi::bevent| -> Option<UAId> {
        let ua = ffi::bevent_get_ua(event);
        if ua.is_null() {
            return None;
        }
        let id = ua_by_ptr.get(&ua).copied()?;
        Some(id)
    };
    let drop_unattributed = |what: &str| {
        eprintln!("baresip-sys: {what} event for an unattributed account (dropped)");
    };
    let emit = |e: Event| {
        let _ = (*ctx.events).send(e);
    };
    match ev {
        ffi::bevent_ev_BEVENT_REGISTERING => match account_of(event) {
            Some(ua) => emit(Event::Registering(ua)),
            None => drop_unattributed("registering"),
        },
        ffi::bevent_ev_BEVENT_REGISTER_OK => match account_of(event) {
            Some(ua) => emit(Event::Registered(ua)),
            None => drop_unattributed("register ok"),
        },
        ffi::bevent_ev_BEVENT_REGISTER_FAIL => match account_of(event) {
            Some(ua) => emit(Event::RegisterFailed(
                ua,
                text_or_empty(ffi::bevent_get_text(event)),
            )),
            None => drop_unattributed("register fail"),
        },
        ffi::bevent_ev_BEVENT_CALL_INCOMING => {
            let Some(ua) = account_of(event) else {
                drop_unattributed("incoming call");
                return;
            };
            let call = ffi::bevent_get_call(event);
            if !call.is_null() {
                // Stored without mem_ref: safe because BEVENT_CALL_CLOSED
                // drops it here on this same thread, before any later
                // answer()/divert() could touch a freed call.
                let id = pending.insert(call, true, ua);
                emit(Event::IncomingCall {
                    ua,
                    id,
                    peer: text_or_empty(ffi::call_peeruri(call)),
                });
            }
        }
        ffi::bevent_ev_BEVENT_CALL_ESTABLISHED => {
            let id = pending.id_for(ffi::bevent_get_call(event));
            if let Some(id) = id {
                emit(Event::CallEstablished { id });
            }
        }
        // A UAC 18x without SDP (180 Ringing, and 183 without SDP — the
        // bevent carries no status code, call.c sipsess_progr_handler picks
        // RINGING vs PROGRESS by SDP presence, not by scode): the outgoing
        // call is ringing at the far end with no early media.
        ffi::bevent_ev_BEVENT_CALL_RINGING => {
            let id = pending.id_for(ffi::bevent_get_call(event));
            if let Some(id) = id {
                emit(Event::CallRinging { id });
            }
        }
        // An 18x carrying SDP: early media is flowing, the network's audio
        // is the signal.
        ffi::bevent_ev_BEVENT_CALL_PROGRESS => {
            let id = pending.id_for(ffi::bevent_get_call(event));
            if let Some(id) = id {
                emit(Event::CallProgress { id });
            }
        }
        // An incoming session was rejected before it became a call (no
        // matching account, busy 486 from `call_max_calls`, ...). Reported
        // separately from CallClosed: this never refers to the active call.
        ffi::bevent_ev_BEVENT_SIPSESS_FAILED => {
            emit(Event::SessionFailed(text_or_empty(ffi::bevent_get_text(
                event,
            ))));
        }
        ffi::bevent_ev_BEVENT_CALL_CLOSED => {
            // A close for a call this thread never tracked (or already
            // forgot) is not the current call: nothing to report, nothing to
            // suppress.
            if let Some(id) = pending.remove(ffi::bevent_get_call(event)) {
                if *ctx.suppress_close {
                    *ctx.suppress_close = false;
                } else {
                    emit(Event::CallClosed {
                        id,
                        reason: text_or_empty(ffi::bevent_get_text(event)),
                    });
                }
            }
        }
        ffi::bevent_ev_BEVENT_CALL_REDIRECT => {
            // A 3xx the peer's side sent for our OUTGOING call — what a
            // forward made by `Divert` looks like to the caller. baresip
            // hands the status and the Contact URI ("302,sip:…") and then
            // closes the session; re-inviting the target is the app's call,
            // so the target travels up as an event. The tracked entry stays:
            // the CLOSE that follows owns removing it, and the id must match
            // the caller's machine on both events.
            let text = text_or_empty(ffi::bevent_get_text(event));
            if let (Some(id), Some((_, target))) = (
                pending.id_for(ffi::bevent_get_call(event)),
                text.split_once(','),
            ) {
                emit(Event::CallRedirected {
                    id,
                    target: target.to_string(),
                });
            }
        }
        // The REFER we sent was refused or the transfer failed: the named
        // call stays up, so the app can tell the user and resume what it
        // held. A *successful* transfer has no bevent of its own — baresip
        // closes the call with "Call transfered" (final sipfrag in
        // sipsub_notify_handler, call.c), which arrives as CALL_CLOSED.
        ffi::bevent_ev_BEVENT_CALL_TRANSFER_FAILED => {
            let id = pending.id_for(ffi::bevent_get_call(event));
            if let Some(id) = id {
                emit(Event::TransferFailed {
                    id,
                    reason: text_or_empty(ffi::bevent_get_text(event)),
                });
            }
        }
        // The `mwi` module subscribes to `message-summary` itself on every
        // registration and hands the raw NOTIFY body up here. Only a body
        // that states a count becomes an event: a server that never sends
        // one must leave the app silent, not repeat "no change".
        ffi::bevent_ev_BEVENT_MWI_NOTIFY => {
            if let Some(unheard) = parse_mwi_unheard(&text_or_empty(ffi::bevent_get_text(event))) {
                emit(Event::MwiUpdate { unheard });
            }
        }
        _ => {}
    }
}

/// `EALREADY` from the module loader: this module was already loaded, which
/// a re-register makes routine. The loader returns bare POSIX codes, not
/// libre's error namespace.
#[cfg(target_os = "linux")]
pub const EALREADY: c_int = 114;
#[cfg(target_os = "macos")]
pub const EALREADY: c_int = 37;
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub const EALREADY: c_int = 215;

/// Load the NAT-traversal modules (`ice`, `stun`, `turn`) that
/// `medianat=ice` needs at account-alloc time. Static modules register
/// through `mod_table`, so the lookup path is ignored — an empty path is
/// fine. Already-loaded is not an error (re-register / edit flow).
pub(crate) fn load_medianat_modules() {
    for name in [c"ice", c"stun", c"turn"] {
        let err = unsafe { ffi::module_load(std::ptr::null(), name.as_ptr()) };
        // 0 = loaded now, EALREADY = was already loaded; anything else is
        // logged (a missing module must not break account add).
        if err != 0 && err != EALREADY {
            eprintln!("baresip-sys: could not load {name:?} module ({err})");
        }
    }
}

/// Allocate the account and start registration, replacing any existing one
/// (the spec's edit-account flow re-registers with new settings).
/// Walk the engine's registered audio codecs, on the owner thread.
///
/// `baresip_aucodecl()` is the module registry, populated when the audio
/// codec modules load — which is exactly why this is a command rather than a
/// free function: the list is only valid on the thread that owns baresip.
pub(crate) fn collect_audio_codecs() -> Vec<AudioCodec> {
    let list = unsafe { ffi::baresip_aucodecl() };
    if list.is_null() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut le = unsafe { (*list).head };
    while !le.is_null() {
        let ac = unsafe { (*le).data as *const ffi::aucodec };
        if !ac.is_null() {
            let name = unsafe { (*ac).name };
            if !name.is_null() {
                out.push(AudioCodec {
                    name: unsafe { CStr::from_ptr(name) }
                        .to_string_lossy()
                        .into_owned(),
                    srate: unsafe { (*ac).srate },
                    ch: unsafe { (*ac).ch },
                });
            }
        }
        le = unsafe { (*le).next };
    }
    out
}

pub(crate) fn exec_add(
    accounts: &mut HashMap<UAId, *mut ffi::ua>,
    ua_by_ptr: &mut HashMap<*mut ffi::ua, UAId>,
    next_ua: &mut UAId,
    config: &AccountConfig,
) -> Result<UAId, Error> {
    // `medianat=ice` is resolved when the account is allocated, so the
    // modules must be registered first (M2 task 3.5). Without this the
    // account warns "medianat not found" and ICE never engages.
    if config.stun_server.is_some() {
        load_medianat_modules();
    }
    let line = account_line(config)?;
    let mut ua: *mut ffi::ua = std::ptr::null_mut();
    let err = unsafe { ffi::ua_alloc(&mut ua, line.as_ptr()) };
    if err != 0 {
        return Err(Error::Account(err));
    }
    // Dense ids, never reused: a removed account's id stays retired so a
    // stale id on the app's side can never name a new account.
    *next_ua += 1;
    let id = *next_ua;
    accounts.insert(id, ua);
    ua_by_ptr.insert(ua, id);
    // Register only once the maps name the account: ua_register emits the
    // first REGISTERING event synchronously, and the handler attributes it
    // through ua_by_ptr. Registering first dropped that event as
    // unattributed (observed with two accounts against Asterisk).
    let err = unsafe { ffi::ua_register(ua) };
    if err != 0 {
        accounts.remove(&id);
        ua_by_ptr.remove(&ua);
        unsafe {
            ffi::ua_destroy(ua);
        }
        return Err(Error::Register(err));
    }
    Ok(id)
}

/// Unregister and drop the account named by `id`, forgetting its live calls
/// first: their call handles dangle the moment the `ua` dies, and a delayed
/// `BEVENT_CALL_CLOSED` for an already-forgotten call is a logged no-op
/// instead of a use-after-free. Errors if the id is unknown.
pub(crate) fn exec_remove(
    accounts: &mut HashMap<UAId, *mut ffi::ua>,
    ua_by_ptr: &mut HashMap<*mut ffi::ua, UAId>,
    pending: &mut Pending,
    events: &mpsc::Sender<Event>,
    id: UAId,
) -> Result<(), Error> {
    let ua = accounts.remove(&id).ok_or(Error::NoAccount)?;
    ua_by_ptr.remove(&ua);
    // `ua_destroy` flushes the call objects without a close event, so report
    // each tracked call here; the app then logs it and drops the record.
    for call in pending.take_ua(id) {
        let _ = events.send(Event::CallClosed {
            id: call,
            reason: "Account removed".into(),
        });
    }
    // A registered account must send its deregistration; an account whose
    // first REGISTER is still in flight (or already failed) has no
    // registration to end, and `ua_unregister` on it leaves the transaction
    // callback writing into the UA after `ua_destroy` freed it — allocator
    // corruption observed as `tcache_thread_shutdown(): unaligned tcache
    // chunk detected`. `ua_stop_register` drops the client synchronously.
    unsafe {
        if ffi::ua_isregistered(ua) {
            ffi::ua_unregister(ua);
        } else {
            ffi::ua_stop_register(ua);
        }
        // The close events above are ours because `ua_destroy` flushes the
        // call objects without emitting `BEVENT_CALL_CLOSED` (the destructor
        // loop sees an already-empty list).
        ffi::ua_destroy(ua);
    }
    Ok(())
}

/// Place an outgoing audio call from the account `id` names, returning the
/// CallId that tracks it. Video stays off in v1.
pub(crate) fn exec_call(
    accounts: &HashMap<UAId, *mut ffi::ua>,
    pending: &mut Pending,
    id: UAId,
    dest: &str,
) -> Result<CallId, Error> {
    let ua = *accounts.get(&id).ok_or(Error::NoAccount)?;
    let uri = CString::new(dest).map_err(|_| Error::InvalidInput)?;
    // `ua_connect`'s out-param is the new call handle, so an outgoing call
    // gets an id like every incoming one: its events are then tellable apart
    // from a call that arrives while we are still dialling.
    let mut call: *mut ffi::call = std::ptr::null_mut();
    let err = unsafe {
        ffi::ua_connect(
            ua,
            &mut call,
            std::ptr::null(),
            uri.as_ptr(),
            ffi::vidmode_VIDMODE_OFF,
        )
    };
    if err != 0 {
        return Err(Error::Call(err));
    }
    // Not ringing (we called them). `BEVENT_CALL_CLOSED` forgets it.
    Ok(pending.insert(call, false, id))
}

/// Answer the call the app names by its CallId.
pub(crate) fn exec_answer(
    accounts: &HashMap<UAId, *mut ffi::ua>,
    pending: &mut Pending,
    call: CallId,
) -> Result<(), Error> {
    // The tracked record carries the owning account: `ua_answer` is
    // per-account and the app only knows the CallId. Unknown id: logged and
    // refused, nothing signalled.
    let (ptr, ua_id) = pending
        .call_for(call)
        .and_then(|ptr| pending.rec_for(ptr).map(|rec| (ptr, rec.ua)))
        .ok_or(Error::NoCall)?;
    if ptr.is_null() {
        return Err(Error::NoCall);
    }
    let ua = *accounts.get(&ua_id).ok_or(Error::NoAccount)?;
    // The id/pointer were copied out above: no borrow of `pending` may be
    // held across the FFI call, whose events write that same list.
    let err = unsafe { ffi::ua_answer(ua, ptr, ffi::vidmode_VIDMODE_OFF) };
    if err != 0 {
        return Err(Error::Call(err));
    }
    // No longer ringing: a repeat answer() must not re-target this call.
    pending.clear_ringing(call);
    Ok(())
}

/// Hang up the call the app names by its CallId. Unknown id: logged no-op.
pub(crate) fn exec_hangup(
    accounts: &HashMap<UAId, *mut ffi::ua>,
    pending: &mut Pending,
    call: CallId,
) -> Result<(), Error> {
    let (ptr, ua_id) = tracked_call(pending, call)?;
    let ua = *accounts.get(&ua_id).ok_or(Error::NoAccount)?;
    unsafe { ffi::ua_hangup(ua, ptr, 0, std::ptr::null()) };
    Ok(())
}

/// A tracked call's handle and owning account, or `NoCall` for an id the
/// engine never issued (or already forgot) — that is a logged no-op for the
/// caller, nothing is signalled.
pub(crate) fn tracked_call(pending: &Pending, id: CallId) -> Result<(*mut ffi::call, UAId), Error> {
    pending
        .call_for(id)
        .filter(|call| !call.is_null())
        .and_then(|call| pending.rec_for(call).map(|rec| (call, rec.ua)))
        .ok_or(Error::NoCall)
}

/// A tracked call's handle alone, for verbs that need only the call
/// (transfer), not the owning account.
pub(crate) fn live_call(pending: &Pending, id: CallId) -> Result<*mut ffi::call, Error> {
    pending
        .call_for(id)
        .filter(|call| !call.is_null())
        .ok_or(Error::NoCall)
}

/// Divert one ringing call: reject its INVITE with `302 Moved Temporarily`
/// naming the new destination in the `Contact` header (call-forwarding
/// spec; RFC 3261 §21.3 makes `Contact` mandatory on 3xx).
///
/// baresip emits `BEVENT_CALL_CLOSED` for the call inside `ua_hangupf` and
/// then drops its own reference (ua.c), so [`bevent_handler`] forgets the
/// pointer on the way through and nothing here touches it again.
pub(crate) fn exec_divert(
    accounts: &HashMap<UAId, *mut ffi::ua>,
    pending: &mut Pending,
    id: CallId,
    target: &str,
) -> Result<(), Error> {
    // The target is written into a SIP header, so it is screened by the same
    // rule as every other user-written address — which also refuses an empty
    // one, because "no rule" is not a divert destination.
    if !field_is_clean(target) {
        return Err(Error::InvalidInput);
    }
    let target = CString::new(target).map_err(|_| Error::InvalidInput)?;
    let (call, ua_id) = tracked_call(pending, id)?;
    let ua = *accounts.get(&ua_id).ok_or(Error::NoAccount)?;
    // The format string has to terminate the header block itself (`\r\n\r\n`):
    // with a format given, libre adds nothing after it, not even a blank line.
    unsafe {
        ffi::ua_hangupf(
            ua,
            call,
            302,
            c"Moved Temporarily".as_ptr(),
            c"Contact: <%s>\r\n\r\n".as_ptr(),
            target.as_ptr(),
        );
    }
    Ok(())
}

/// Reject one ringing call with `486 Busy Here`, leaving every other live
/// call (in particular the one already up) untouched.
pub(crate) fn exec_reject_busy(
    accounts: &HashMap<UAId, *mut ffi::ua>,
    pending: &mut Pending,
    id: CallId,
) -> Result<(), Error> {
    let (call, ua_id) = tracked_call(pending, id)?;
    let ua = *accounts.get(&ua_id).ok_or(Error::NoAccount)?;
    unsafe { ffi::ua_hangup(ua, call, 486, c"Busy Here".as_ptr()) };
    Ok(())
}

/// Blind-transfer a live call: send a REFER on its dialog naming `target`
/// (call-transfer spec). The result is asynchronous: a refusal arrives as
/// `BEVENT_CALL_TRANSFER_FAILED`, a success by the call closing with
/// `"Call transfered"` (final sipfrag in `sipsub_notify_handler`, call.c).
pub(crate) fn exec_transfer(pending: &Pending, id: CallId, target: &str) -> Result<(), Error> {
    // The target lands in the Refer-To header, so it gets the same
    // screening as every other user-written address — and an empty one is
    // not a transfer destination either.
    if !field_is_clean(target) {
        return Err(Error::InvalidInput);
    }
    let target = CString::new(target).map_err(|_| Error::InvalidInput)?;
    let call = live_call(pending, id)?;
    let err = unsafe { ffi::call_transfer(call, target.as_ptr()) };
    if err != 0 {
        return Err(Error::Call(err));
    }
    Ok(())
}

/// Complete an attended transfer: send a REFER with a `Replaces` header on
/// `id`'s dialog naming `source`'s dialog (call.c:3084 builds the header
/// from `source`'s Call-ID and dialog tags), so `id`'s peer calls
/// `source`'s peer and the two far ends are connected to each other.
pub(crate) fn exec_transfer_complete(
    pending: &Pending,
    id: CallId,
    source: CallId,
) -> Result<(), Error> {
    let call = live_call(pending, id)?;
    let source_call = live_call(pending, source)?;
    let err = unsafe { ffi::call_replace_transfer(call, source_call) };
    if err != 0 {
        return Err(Error::Call(err));
    }
    Ok(())
}

/// Hang up one specific live call by id (the attended-transfer
/// consultation): `ua_hangup` with an explicit call pointer, so the other
/// live call — the one being transferred — is untouched. The close reports
/// through `BEVENT_CALL_CLOSED` on this same thread, like every by-id
/// hangup (`exec_reject_busy`, `exec_divert`).
pub(crate) fn exec_transfer_cancel(
    accounts: &HashMap<UAId, *mut ffi::ua>,
    pending: &Pending,
    id: CallId,
) -> Result<(), Error> {
    let (call, ua_id) = tracked_call(pending, id)?;
    let ua = *accounts.get(&ua_id).ok_or(Error::NoAccount)?;
    unsafe { ffi::ua_hangup(ua, call, 0, std::ptr::null()) };
    Ok(())
}

/// Read the live quality of the call `call` names, straight from its media
/// stream. `None` when that id is not tracked, or before its media is
/// running.
///
/// The id is what makes the reading trustworthy with several calls up: the
/// counters belong to one stream, and "the newest call" is a different call
/// from the one the panel is drawn for.
pub(crate) fn exec_call_metrics(pending: &Pending, call: CallId) -> Option<CallMetrics> {
    let call = live_call(pending, call).ok()?;
    let audio = unsafe { ffi::call_audio(call) };
    if audio.is_null() {
        return None;
    }
    let strm = unsafe { ffi::audio_strm(audio) };
    if strm.is_null() {
        return None;
    }

    let codec = |tx: bool| {
        let ac = unsafe { ffi::audio_codec(audio, tx) };
        if ac.is_null() {
            return None;
        }
        let name = unsafe { (*ac).name };
        if name.is_null() {
            return None;
        }
        Some(
            unsafe { CStr::from_ptr(name) }
                .to_string_lossy()
                .into_owned(),
        )
    };

    let mut jbuf: ffi::jbuf_stat = unsafe { std::mem::zeroed() };
    let have_jbuf = unsafe { ffi::stream_jbuf_stats(strm, &mut jbuf) } == 0;

    Some(CallMetrics {
        tx_codec: codec(true),
        rx_codec: codec(false),
        secure: unsafe { ffi::stream_is_secure(strm) },
        rx_packets: unsafe { ffi::stream_metric_get_rx_n_packets(strm) },
        tx_packets: unsafe { ffi::stream_metric_get_tx_n_packets(strm) },
        rx_errors: unsafe { ffi::stream_metric_get_rx_n_err(strm) },
        tx_errors: unsafe { ffi::stream_metric_get_tx_n_err(strm) },
        rx_bitrate: unsafe { ffi::stream_metric_get_rx_bitrate(strm) },
        tx_bitrate: unsafe { ffi::stream_metric_get_tx_bitrate(strm) },
        jbuf_lost: if have_jbuf { jbuf.n_lost } else { 0 },
        jbuf_late: if have_jbuf { jbuf.n_late } else { 0 },
        jbuf_oos: if have_jbuf { jbuf.n_oos } else { 0 },
        jbuf_duplicates: if have_jbuf { jbuf.n_dups } else { 0 },
    })
}

pub(crate) fn exec_mute(pending: &Pending, call: CallId, muted: bool) -> Result<(), Error> {
    let call = live_call(pending, call)?;
    let audio = unsafe { ffi::call_audio(call) };
    if audio.is_null() {
        return Err(Error::NoActiveCall);
    }
    unsafe { ffi::audio_mute(audio, muted) };
    Ok(())
}

/// Hold/resume the named call (re-INVITE to the remote party).
pub(crate) fn exec_hold(pending: &Pending, call: CallId, hold: bool) -> Result<(), Error> {
    let call = live_call(pending, call)?;
    let err = unsafe { ffi::call_hold(call, hold) };
    if err != 0 {
        return Err(Error::Call(err));
    }
    Ok(())
}

/// baresip's key-release code (`KEYCODE_REL`, include/baresip.h).
pub(crate) const KEYCODE_REL: c_char = 0x04;

/// The `call_send_digit` calls one keypress needs: the digit, then the
/// release. `audio_send_digit` (src/audio.c) emits the RFC 4733 end packet
/// (E=1) only for KEYCODE_REL, and receivers register the digit on that end
/// event — baresip's own menu sends both (modules/menu/dynamic_menu.c), so a
/// press without the release is never seen as a complete digit.
pub(crate) fn dtmf_key_sequence(digit: char) -> Option<[c_char; 2]> {
    if matches!(digit, '0'..='9' | '*' | '#') {
        Some([digit as c_char, KEYCODE_REL])
    } else {
        None
    }
}

/// Send one DTMF digit as an RFC 4733 telephone-event: key press, then key
/// release (see [`dtmf_key_sequence`]).
pub(crate) fn exec_dtmf(pending: &Pending, call: CallId, digit: char) -> Result<(), Error> {
    let sequence = dtmf_key_sequence(digit).ok_or(Error::InvalidInput)?;
    let call = live_call(pending, call)?;
    for key in sequence {
        let err = unsafe { ffi::call_send_digit(call, key) };
        if err != 0 {
            return Err(Error::Call(err));
        }
    }
    Ok(())
}

/// Current OS default input/output names. `(None, None)` where the
/// platform has no default-device concept (non-macOS stub).
pub(crate) fn current_default_names() -> (Option<String>, Option<String>) {
    let input = audio_devices::audio_default_name(true).ok().flatten();
    let output = audio_devices::audio_default_name(false).ok().flatten();
    (input, output)
}

/// Mutable audio-routing state owned by `owner_main` and threaded through
/// [`exec_reaudio`] (bundled so the function stays under the argument limit).
pub(crate) struct AudioRoute<'a> {
    uas: &'a HashMap<UAId, *mut ffi::ua>,
    last_audio: &'a mut (Option<String>, Option<String>),
    last_resolved: &'a mut (Option<String>, Option<String>),
    src_mod: &'a str,
    play_mod: &'a str,
}

/// Route the live call's audio to `input`/`output` (`None` = OS default).
///
/// Background: the native backends bind the OS default device once, when
/// the source/player stream is created (audiounit even ignores the device
/// string), so promoting the OS default alone never moves an open call —
/// the source/player must be restarted to pick the new default up. That
/// restart is exactly what this does, per changed direction only.
///
/// Without an account there is nothing to route yet (the OS default the
/// caller promoted still applies to the next call); without an active call
/// the desired state is just recorded. `last_audio` deduplicates so a
/// speaker switch never restarts (glitches) the microphone; `last_resolved`
/// always tracks the OS defaults after the call, so the defaults-changed
/// handler can tell our own promotions apart from external switches.
///
/// `force` restarts the flagged directions regardless of `last_audio`
/// (external-switch path); per direction so a speaker switch never
/// restarts the microphone.
pub(crate) fn exec_reaudio(
    route: AudioRoute<'_>,
    input: Option<String>,
    output: Option<String>,
    force: (bool, bool),
) -> Result<(), Error> {
    let AudioRoute {
        uas,
        last_audio,
        last_resolved,
        src_mod,
        play_mod,
    } = route;
    let in_c = CString::new(input.clone().unwrap_or_default()).map_err(|_| Error::InvalidInput)?;
    let out_c =
        CString::new(output.clone().unwrap_or_default()).map_err(|_| Error::InvalidInput)?;
    let Some(ua) = uas.iter().min_by_key(|(&id, _)| id).map(|(_, &ua)| ua) else {
        // Nothing to route yet; still record the desired state and the
        // resolved defaults so later comparisons stay accurate.
        *last_audio = (input, output);
        *last_resolved = current_default_names();
        return Ok(());
    };
    // Future calls allocate their source/player from these strings, and
    // backends other than audiounit address devices by name directly.
    // (The device lives on the account, not the ua handle.)
    let acc = unsafe { ffi::ua_account(ua) };
    let err = if acc.is_null() {
        0
    } else {
        unsafe {
            let mut err = ffi::account_set_ausrc_dev(acc, in_c.as_ptr());
            if err == 0 {
                err = ffi::account_set_auplay_dev(acc, out_c.as_ptr());
            }
            err
        }
    };
    if err != 0 {
        return Err(Error::Call(err));
    }
    let changed_in = force.0 || last_audio.0 != input;
    let changed_out = force.1 || last_audio.1 != output;
    if !changed_in && !changed_out {
        *last_resolved = current_default_names();
        return Ok(());
    }
    // No live stream to rebind: the account devs set above apply to the
    // next call. Record the desired state and the resolved defaults so
    // later comparisons stay accurate.
    let call = unsafe { ffi::ua_call(ua) };
    let audio = if call.is_null() {
        std::ptr::null_mut()
    } else {
        unsafe { ffi::call_audio(call) }
    };
    if audio.is_null() {
        *last_audio = (input, output);
        *last_resolved = current_default_names();
        return Ok(());
    }
    let src_c = CString::new(src_mod).map_err(|_| Error::InvalidInput)?;
    let play_c = CString::new(play_mod).map_err(|_| Error::InvalidInput)?;
    // Each call stops the current stream and starts a fresh one, which
    // binds the (just promoted) OS default device. `""` = default; the
    // native backends resolve it at alloc time. `last_audio` is recorded
    // only after both restarts succeed, so a failed switch is retried
    // (not deduplicated away) by the next request.
    if changed_in {
        let err = unsafe { ffi::audio_set_source(audio, src_c.as_ptr(), in_c.as_ptr()) };
        if err != 0 {
            return Err(Error::Call(err));
        }
    }
    if changed_out {
        let err = unsafe { ffi::audio_set_player(audio, play_c.as_ptr(), out_c.as_ptr()) };
        if err != 0 {
            return Err(Error::Call(err));
        }
    }
    *last_audio = (input, output);
    *last_resolved = current_default_names();
    Ok(())
}

/// libre + baresip init with the audio/codec modules from `default_config`.
/// Returns the cross-thread wake queue on success.
pub(crate) fn init(opts: &StartOptions) -> Result<*mut ffi::mqueue, Error> {
    let err = unsafe { ffi::libre_init() };
    if err != 0 {
        return Err(Error::LibreInit(err));
    }
    let config = default_config(opts);
    let err = unsafe { ffi::conf_configure_buf(config.as_ptr(), config.len()) };
    if err != 0 {
        unsafe { ffi::libre_close() };
        return Err(Error::Configure(err));
    }
    let err = unsafe { ffi::baresip_init(ffi::conf_config()) };
    if err != 0 {
        unsafe { ffi::libre_close() };
        return Err(Error::BaresipInit(err));
    }
    // baresip_init does not load config modules (the stock main() calls this
    // separately) — without it no codec or audio device registers.
    let err = unsafe { ffi::conf_modules() };
    if err != 0 {
        unsafe {
            ffi::baresip_close();
            ffi::libre_close();
        }
        return Err(Error::Modules(err));
    }
    // SIP stack + transports (UDP/TCP/TLS listeners). Required before any
    // account or call function; binds local ports like any softphone does.
    let err = unsafe { ffi::ua_init(c"softphone".as_ptr(), true, true, true) };
    if err != 0 {
        unsafe {
            ffi::baresip_close();
            ffi::libre_close();
        }
        return Err(Error::UaInit(err));
    }
    let mut queue: *mut ffi::mqueue = std::ptr::null_mut();
    let err = unsafe { ffi::mqueue_alloc(&mut queue, Some(wake_handler), std::ptr::null_mut()) };
    if err != 0 {
        unsafe {
            ffi::ua_close();
            ffi::baresip_close();
            ffi::libre_close();
        }
        return Err(Error::AllocQueue(err));
    }
    Ok(queue)
}

/// Undo `init`, in reverse order. The event handler goes first so no more
/// callbacks can fire, then the shared slot is cleared before freeing the
/// queue so concurrent pushers stop pushing first.
pub(crate) fn teardown(shared_queue: &SharedQueue, queue: *mut ffi::mqueue) {
    let handler: ffi::bevent_h = Some(bevent_handler);
    unsafe {
        ffi::bevent_unregister(handler);
    }
    *shared_queue.lock().unwrap_or_else(|e| e.into_inner()) = None;
    unsafe {
        ffi::mem_deref(queue as *mut c_void);
        ffi::ua_close();
        ffi::baresip_close();
        ffi::libre_close();
    }
}

/// mqueue wake handler: runs on the owner thread inside the event loop and
/// breaks out of `re_main` so the loop above can drain the Rust channel.
pub(crate) unsafe extern "C" fn wake_handler(_id: c_int, _data: *mut c_void, _arg: *mut c_void) {
    unsafe { ffi::re_cancel() };
}
