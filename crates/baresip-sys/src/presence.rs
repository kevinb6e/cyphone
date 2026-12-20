//! Presence subscriptions on the owner thread (SUBSCRIBE/NOTIFY).

use super::*;

/// Every presence subscription this engine holds (presence-mwi spec).
///
/// Owned by `owner_main` like [`Pending`]: sipevent delivers its callbacks on
/// the same thread inside `re_main`, so the raw pointers here never cross a
/// thread boundary.
pub(crate) struct Presence {
    events: *const mpsc::Sender<Event>,
    subs: Vec<PresenceSub>,
    /// Contexts whose dialog is gone but whose allocation must outlive the
    /// callbacks re may still dispatch into them: `mem_deref` returns while
    /// an in-flight SUBSCRIBE transaction still holds a ref on the sipsub,
    /// and `notifyh`/`closeh` are only replaced by the sipsub destructor,
    /// which has not run. Freed once `re_main` has returned and no callback
    /// can fire. Boxed on purpose: the address is the `arg` sipevent holds,
    /// so moving the value would invalidate a callback that is still queued.
    #[allow(clippy::vec_box)]
    graveyard: Vec<Box<PresenceCtx>>,
}

/// One live SUBSCRIBE dialog.
pub(crate) struct PresenceSub {
    /// `arg` for both sipevent callbacks, and the only copy of the URI the
    /// app asked for. Owned here; moved to the graveyard by whichever of the
    /// close handler or `close_all` lets the dialog go.
    ctx: Box<PresenceCtx>,
    /// sipevent dialog; NULL once the close handler has run (re frees the
    /// dialog itself after the handler returns).
    sub: *mut ffi::sipsub,
}

/// Callback context; the target travels back to the app in every update so
/// it can map the URI to its contact.
pub(crate) struct PresenceCtx {
    /// Back-pointer to the pool, so the close handler can drop its entry.
    owner: *mut Presence,
    target: String,
    events: *const mpsc::Sender<Event>,
}

impl Presence {
    pub(crate) fn new(events: &mpsc::Sender<Event>) -> Self {
        Self {
            events: events as *const mpsc::Sender<Event>,
            subs: Vec::new(),
            graveyard: Vec::new(),
        }
    }

    pub(crate) fn has(&self, target: &str) -> bool {
        self.subs.iter().any(|s| s.ctx.target == target)
    }

    /// Deref every dialog. re sends the Expires:0 refresh from the
    /// destructor, so the server stops the subscription instead of waiting
    /// out its 10-minute expiry. The contexts stay parked: a late response
    /// for a just-deref'd dialog still reaches the handlers.
    pub(crate) fn close_all(&mut self) {
        for sub in self.subs.drain(..) {
            if !sub.sub.is_null() {
                unsafe { ffi::mem_deref(sub.sub as *mut c_void) };
            }
            self.graveyard.push(sub.ctx);
        }
    }

    /// Release every parked context. Only valid after `re_main` has returned
    /// and the stack is torn down: from then on nothing can call into them.
    pub(crate) fn shutdown(&mut self) {
        self.graveyard.clear();
    }
}

/// Start watching `target`'s presence. Deduped: a URI already subscribed is
/// left alone, so the app can re-ask on every registration.
pub(crate) fn exec_subscribe_presence(
    pres: &mut Presence,
    accounts: &HashMap<UAId, *mut ffi::ua>,
    target: &str,
) -> Result<(), Error> {
    // Subscriptions are made under one engine account; with several the
    // oldest registered one wins. Per-account scoping is the open product
    // decision (multi-account-port task 4.3), not a later code phase.
    let ua = *accounts
        .iter()
        .min_by_key(|(&id, _)| id)
        .map(|(_, ua)| ua)
        .ok_or(Error::NoAccount)?;
    if pres.has(target) {
        return Ok(());
    }
    // The URI becomes the request line of the SUBSCRIBE: a line break would
    // inject headers, so screen it like every other user-written address.
    if !uri_is_clean(target) {
        return Err(Error::InvalidInput);
    }
    let uri = CString::new(target).map_err(|_| Error::InvalidInput)?;
    let mut ctx = Box::new(PresenceCtx {
        owner: pres as *mut Presence,
        target: target.to_string(),
        events: pres.events,
    });
    let ctx_ptr = &mut *ctx as *mut PresenceCtx;
    let mut sub: *mut ffi::sipsub = std::ptr::null_mut();
    let err = unsafe {
        let acc = ffi::ua_account(ua);
        ffi::sipevent_subscribe(
            &mut sub,
            ffi::uag_sipevent_sock(),
            uri.as_ptr(),
            std::ptr::null(),
            ffi::account_aor(acc),
            c"presence".as_ptr(),
            std::ptr::null(),
            600,
            ffi::ua_cuser(ua),
            std::ptr::null_mut(),
            0,
            Some(presence_auth),
            acc as *mut c_void,
            true,
            None,
            Some(presence_notify),
            Some(presence_close),
            ctx_ptr as *mut c_void,
            std::ptr::null(),
        )
    };
    if err != 0 {
        return Err(Error::Presence(err));
    }
    pres.subs.push(PresenceSub { ctx, sub });
    Ok(())
}

/// Screen a SIP URI before it goes into a request line.
pub(crate) fn uri_is_clean(uri: &str) -> bool {
    !uri.is_empty()
        && !uri
            .bytes()
            .any(|b| matches!(b, b'\r' | b'\n' | b' ' | b'\t' | b'<' | b'>'))
}

/// `sip_auth_h` for the SUBSCRIBE: re hands the credentials request to this
/// shim so baresip's own `account_auth` reads the account behind `arg`.
pub(crate) unsafe extern "C" fn presence_auth(
    username: *mut *mut c_char,
    password: *mut *mut c_char,
    realm: *const c_char,
    arg: *mut c_void,
) -> c_int {
    ffi::account_auth(arg as *const ffi::account, username, password, realm)
}

/// sipevent notify handler: answer 200 OK, read the PIDF body, report the
/// status. Runs on the owner thread.
pub(crate) unsafe extern "C" fn presence_notify(
    sip: *mut ffi::sip,
    msg: *const ffi::sip_msg,
    arg: *mut c_void,
) {
    // sipevent leaves the reply to us; an unanswered NOTIFY is retransmitted
    // until the server gives up on the dialog.
    ffi::sip_treply(std::ptr::null_mut(), sip, msg, 200, c"OK".as_ptr());
    let ctx = &*(arg as *const PresenceCtx);
    let status = parse_pidf(&msg_body(msg).unwrap_or_default());
    let _ = (*ctx.events).send(Event::Presence {
        target: ctx.target.clone(),
        status,
    });
}

/// sipevent close handler: the subscription died (server rejected it, or the
/// dialog went away). Forget it and stay silent — retrying from here is how
/// a server without presence support turns into an error loop; the next
/// registration asks for the subscription again.
pub(crate) unsafe extern "C" fn presence_close(
    _err: c_int,
    _msg: *const ffi::sip_msg,
    _state: *const ffi::sipevent_substate,
    arg: *mut c_void,
) {
    // The context belongs to the owner for the engine's whole life: a close
    // can arrive after `close_all` already deref'd the dialog, and freeing
    // here would turn that late callback into a use-after-free.
    let ctx = &*(arg as *const PresenceCtx);
    let owner = &mut *ctx.owner;
    if let Some(at) = owner
        .subs
        .iter()
        .position(|s| std::ptr::eq(&*s.ctx, arg as *const PresenceCtx))
    {
        owner.graveyard.push(owner.subs.remove(at).ctx);
    }
}
