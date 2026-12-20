//! Local audio: the keypad tones and the ringtone, both rendered through one
//! stream on the default output.
//!
//! The keypad sends the pitch pair the far end will actually receive, mixed
//! locally so no desktop sound theme has to be present. The ring is the WAV
//! bundled with the app (`res/ring.wav`), not a synthesis: a phone ring is a
//! sound a person already recognises. The ringback (outgoing call ringing at
//! the far end, 180 Ringing) is synthesized — the US default 440+480 Hz,
//! 2 s on / 4 s off — because no ringback file ships with the app. Ring,
//! ringback and the one-shot failure tones each drive their own queue,
//! replayed by the callback; the keypad shares the ring's queue. No
//! dependency beyond the stream already open.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Length of one key press. Long enough to hear, short enough that fast
/// dialling does not smear keys together.
const PRESS_MS: u32 = 120;

/// Fade applied at both ends, in milliseconds. Without it every press starts
/// and stops on a discontinuity, which is audible as a click.
const FADE_MS: u32 = 6;

/// Peak amplitude of one sine. Two of them sum, so this stays well below 1.0
/// and the keypad cannot clip the output.
const SINE_GAIN: f32 = 0.22;

/// The low and high frequency a key sends, per the DTMF table. `None` for
/// anything that is not a keypad key.
pub fn dtmf_pair(key: &str) -> Option<(f32, f32)> {
    let low = match key {
        "1" | "2" | "3" => 697.0,
        "4" | "5" | "6" => 770.0,
        "7" | "8" | "9" => 852.0,
        "*" | "0" | "#" => 941.0,
        _ => return None,
    };
    let high = match key {
        "1" | "4" | "7" | "*" => 1209.0,
        "2" | "5" | "8" | "0" => 1336.0,
        "3" | "6" | "9" | "#" => 1477.0,
        _ => unreachable!(),
    };
    Some((low, high))
}

/// One press worth of samples: the pair mixed together, faded in and out.
pub fn dtmf_samples(pair: (f32, f32), rate: u32, ms: u32) -> Vec<f32> {
    let total = (rate as u64 * ms as u64 / 1_000) as u32;
    let fade = (rate as u64 * FADE_MS as u64 / 1_000) as u32;
    let (low, high) = pair;
    let rate = rate as f32;
    (0..total)
        .map(|i| {
            let t = i as f32 / rate;
            let mut v = SINE_GAIN * (std::f32::consts::TAU * low * t).sin()
                + SINE_GAIN * (std::f32::consts::TAU * high * t).sin();
            if fade > 0 && i < fade {
                v *= i as f32 / fade as f32;
            } else if fade > 0 && i >= total.saturating_sub(fade) {
                v *= (total - i) as f32 / fade as f32;
            }
            v
        })
        .collect()
}

/// How often the ringtone file is replayed. The file carries a full cycle of
/// itself (ring-ring, then silence), so replaying from the top reproduces the
/// cadence; four seconds is Telephone.app's interval.
const RING_REPEAT: Duration = Duration::from_millis(4000);

/// The US default ringback cadence: 440 Hz + 480 Hz, 2 s on, 4 s off — one
/// 6 s cycle, synthesized locally (no sound theme, no network audio).
const RINGBACK_PAIR: (f32, f32) = (440.0, 480.0);
const RINGBACK_ON_MS: u32 = 2_000;
const RINGBACK_OFF_MS: u32 = 4_000;
/// How often the ringback cycle is replayed.
const RINGBACK_REPEAT: Duration = Duration::from_millis(6_000);

/// One full ringback cycle at `rate`: 2 s of the 440+480 pair (the keypad
/// sines' gain and fade rules, so overlapping tones never clip) followed by
/// 4 s of silence. Rendered once, replayed by the repeater thread.
pub fn ringback_samples(rate: u32) -> Vec<f32> {
    let mut cycle = dtmf_samples(RINGBACK_PAIR, rate, RINGBACK_ON_MS);
    let total = (rate as u64 * (RINGBACK_ON_MS + RINGBACK_OFF_MS) as u64 / 1_000) as usize;
    cycle.resize(total, 0.0);
    cycle
}

/// A failed outgoing call: three short 880 Hz beeps, unlike the 440+480 Hz
/// ringback and unlike any DTMF pair, so a refusal never sounds like ringing.
pub fn failure_samples(rate: u32) -> Vec<f32> {
    let mut out = Vec::new();
    for _ in 0..3 {
        out.extend(dtmf_samples((880.0, 880.0), rate, 120));
        out.extend(vec![0.0; (rate as u64 * 100 / 1_000) as usize]);
    }
    out
}

/// US busy: 480 Hz + 620 Hz, 0.5 s on / 0.5 s off. Two bursts, one-shot —
/// the sweep runs once per ended row, so the cadence is heard, not looped.
pub fn busy_samples(rate: u32) -> Vec<f32> {
    let mut out = dtmf_samples((480.0, 620.0), rate, 500);
    out.extend(vec![0.0; (rate / 2) as usize]);
    out.extend(dtmf_samples((480.0, 620.0), rate, 500));
    out
}

/// Unavailable (notFound/unreachable/other share this): 620 Hz alone, two
/// 400 ms beeps — distinct from the 480+620 busy pair, the 880 Hz declined
/// triple-beep, and the 440+480 Hz ringback.
pub fn unavailable_samples(rate: u32) -> Vec<f32> {
    let mut out = dtmf_samples((620.0, 620.0), rate, 400);
    out.extend(vec![0.0; (rate as u64 * 200 / 1_000) as usize]);
    out.extend(dtmf_samples((620.0, 620.0), rate, 400));
    out
}

/// Select the failure pattern by the [`EndDto::Failed`] class string:
/// busy gets busy, notFound/unreachable/other share the unavailable pattern,
/// declined (and anything unknown) keeps the 880 Hz triple-beep.
pub fn failure_samples_for_class(class: &str, rate: u32) -> Vec<f32> {
    match class {
        "busy" => busy_samples(rate),
        "notFound" | "unreachable" | "other" => unavailable_samples(rate),
        _ => failure_samples(rate),
    }
}

/// The state the audio callback and the shell share: the queues the callback
/// drains (keypad and ring samples, ringback samples while its flag holds,
/// one-shot failure samples), the two flags, and the format all are rendered
/// in. The ring, the ringback and the failure tones have separate queues on
/// purpose: `set_ringing(false)` clears the ring's queue on its true → false
/// edge, and sharing one queue would let stopping the ring wipe a one-shot
/// failure tone the ended-call sweep just queued (or let the ring's samples
/// queue ahead of it).
struct Output {
    queue: Mutex<VecDeque<f32>>,
    ringback_queue: Mutex<VecDeque<f32>>,
    /// One-shot failure tones. No flag and no repeater: the ended-call sweep
    /// queues each pattern exactly once, and the queue drains through the
    /// callback like the others.
    failure_queue: Mutex<VecDeque<f32>>,
    /// Whether the ring is playing. Read by the callback feeder, so stopping
    /// is immediate rather than after the queued samples run out.
    ringing: AtomicBool,
    /// Whether the ringback is playing; same role for its queue.
    ringback: AtomicBool,
    rate: u32,
    channels: usize,
}

/// Plays keypad tones and the bundled ringtone on the default output.
///
/// The stream is opened once and kept. Every failure is soft — a machine with
/// no usable output keeps a silent keypad and a silent ring rather than a
/// broken phone, which matters because the keypad still has to dial.
pub struct LocalAudio {
    out: Arc<Output>,
    /// Dropped when the shell exits; also keeps the stream alive.
    _stream: Option<cpal::Stream>,
    /// The ringtone, decoded once at open. `None` on a machine with no
    /// ringtone bundled — silent ring, working keypad.
    ring: Option<Arc<Vec<f32>>>,
}

impl LocalAudio {
    /// Open the default output; silent on any failure.
    pub fn new() -> Self {
        match Self::open() {
            Ok(audio) => audio,
            Err(e) => {
                eprintln!("[tone] local audio unavailable ({e}); keypad and ring stay silent");
                Self::silent()
            }
        }
    }

    fn silent() -> Self {
        Self {
            out: Arc::new(Output {
                queue: Mutex::new(VecDeque::new()),
                ringback_queue: Mutex::new(VecDeque::new()),
                failure_queue: Mutex::new(VecDeque::new()),
                ringing: AtomicBool::new(false),
                ringback: AtomicBool::new(false),
                rate: 48_000,
                channels: 2,
            }),
            _stream: None,
            ring: None,
        }
    }

    fn open() -> Result<Self, String> {
        use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| "no default output device".to_string())?;
        let supported = device
            .default_output_config()
            .map_err(|e| format!("no default output config: {e}"))?;
        let format = supported.sample_format();
        let config: cpal::StreamConfig = supported.into();

        let out = Arc::new(Output {
            queue: Mutex::new(VecDeque::new()),
            ringback_queue: Mutex::new(VecDeque::new()),
            failure_queue: Mutex::new(VecDeque::new()),
            ringing: AtomicBool::new(false),
            ringback: AtomicBool::new(false),
            rate: config.sample_rate,
            channels: config.channels as usize,
        });
        let err_fn = |e| eprintln!("[tone] audio stream error: {e}");
        let stream = match format {
            cpal::SampleFormat::F32 => build::<f32>(&device, config, out.clone(), err_fn),
            cpal::SampleFormat::I16 => build::<i16>(&device, config, out.clone(), err_fn),
            cpal::SampleFormat::U16 => build::<u16>(&device, config, out.clone(), err_fn),
            other => return Err(format!("unsupported sample format {other}")),
        }?;
        stream
            .play()
            .map_err(|e| format!("cannot start stream: {e}"))?;

        // A ringtone that failed to load is not a broken phone: log it and go
        // on with a silent ring.
        let ring = match load_wav(&ring_file(), out.rate) {
            Ok(samples) if !samples.is_empty() => Some(Arc::new(samples)),
            Ok(..) => {
                eprintln!("[tone] ringtone is empty; ring stays silent");
                None
            }
            Err(e) => {
                eprintln!("[tone] ringtone: {e}; ring stays silent");
                None
            }
        };

        Ok(Self {
            out,
            _stream: Some(stream),
            ring,
        })
    }

    /// Sound one key press; unknown keys and a busy queue are ignored.
    pub fn play(&self, key: &str) {
        let Some(pair) = dtmf_pair(key) else { return };
        let samples = dtmf_samples(pair, self.out.rate, PRESS_MS);
        self.push(&samples);
        // A stuck finger must not build a backlog: keep at most a second.
        let cap = self.out.rate as usize * self.out.channels;
        let mut queue = self.out.queue.lock().unwrap();
        while queue.len() > cap {
            queue.pop_front();
        }
    }

    /// Sound a failed outgoing call once. One-shot, never repeated: the
    /// caller (the ended-call sweep) runs once per ended row. Own queue, so
    /// a ring or ringback starting or stopping at the same moment neither
    /// cuts the pattern off nor queues ahead of it.
    pub fn play_failure(&self, class: &str) {
        self.push_failure(&failure_samples_for_class(class, self.out.rate));
        // A machine with no usable output never drains the queue: cap it so
        // a run of ended calls cannot grow it without bound. Four seconds
        // holds two overlapping patterns (the longest, busy, is 1.5 s);
        // beyond that the oldest tone is the backlog and goes first, the
        // same policy as the keypad's.
        let cap = self.out.rate as usize * self.out.channels * 4;
        let mut queue = self.out.failure_queue.lock().unwrap();
        while queue.len() > cap {
            queue.pop_front();
        }
    }

    /// Push samples into the queue, interleaved for the channel count.
    fn push(&self, samples: &[f32]) {
        let mut queue = self.out.queue.lock().unwrap();
        for s in samples {
            for _ in 0..self.out.channels {
                queue.push_back(*s);
            }
        }
    }

    /// Push samples into the ringback's own queue, interleaved likewise.
    fn push_ringback(&self, samples: &[f32]) {
        let mut queue = self.out.ringback_queue.lock().unwrap();
        for s in samples {
            for _ in 0..self.out.channels {
                queue.push_back(*s);
            }
        }
    }

    /// Push samples into the one-shot failure queue, interleaved likewise.
    fn push_failure(&self, samples: &[f32]) {
        let mut queue = self.out.failure_queue.lock().unwrap();
        for s in samples {
            for _ in 0..self.out.channels {
                queue.push_back(*s);
            }
        }
    }

    /// Start or stop the ringtone.
    ///
    /// Starting queues the file's samples and spawns the repeat thread that
    /// re-queues them every [`RING_REPEAT`] for as long as the flag holds;
    /// stopping clears the flag and drops whatever is queued in the ring's
    /// own queue — the one-shot failure queue is untouched, so a refusal
    /// playing as the ring stops is heard to the end.
    ///
    /// Idempotent on purpose: the shell writes the call state here on every
    /// snapshot, and a poll tick landing in the middle of a ring must not
    /// restart it.
    pub fn set_ringing(&self, ringing: bool) {
        if ringing {
            // Already ringing: a poll tick in the middle is not a restart.
            if self.out.ringing.swap(true, Ordering::Relaxed) {
                return;
            }
            let Some(ring) = self.ring.clone() else {
                // No bundled ring on this platform: the flag is honest, the
                // callback just has nothing to feed.
                return;
            };
            self.push(&ring);
            // The repeat thread re-queues the whole file every RING_REPEAT
            // while the flag holds. The queue cap is lifted here: the ring
            // legitimately holds ~4.5 s of samples.
            // ponytail: one thread per ring session — fine for a phone.
            let out = self.out.clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(RING_REPEAT);
                if !out.ringing.load(Ordering::Relaxed) {
                    break;
                }
                let mut queue = out.queue.lock().unwrap();
                for s in ring.iter() {
                    for _ in 0..out.channels {
                        queue.push_back(*s);
                    }
                }
            });
        } else if self.out.ringing.swap(false, Ordering::Relaxed) {
            // Clear only on the true → false edge. Every snapshot repeats the
            // current state; clearing an unchanged false here erased one-shot
            // keypad samples before the audio callback could drain them.
            self.out.queue.lock().unwrap().clear();
        }
    }

    /// Start or stop the ringback tone (an outgoing call ringing at the far
    /// end, 180 Ringing received).
    ///
    /// Own queue and own repeater thread, not the ring's shared queue — see
    /// [`Output`]. One 6 s cycle (2 s of 440+480 Hz, 4 s silence) is rendered
    /// once and re-queued every [`RINGBACK_REPEAT`] while the flag holds;
    /// stopping clears the flag and drops only the ringback queue. Idempotent
    /// like [`Self::set_ringing`]: the shell writes the call state here on
    /// every snapshot.
    pub fn set_ringback(&self, ringback: bool) {
        if ringback {
            // Already ringing back: a poll tick in the middle is not a restart.
            if self.out.ringback.swap(true, Ordering::Relaxed) {
                return;
            }
            let cycle = ringback_samples(self.out.rate);
            self.push_ringback(&cycle);
            // ponytail: one thread per ringback session — fine for a phone.
            let out = self.out.clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(RINGBACK_REPEAT);
                if !out.ringback.load(Ordering::Relaxed) {
                    break;
                }
                let mut queue = out.ringback_queue.lock().unwrap();
                for s in cycle.iter() {
                    for _ in 0..out.channels {
                        queue.push_back(*s);
                    }
                }
            });
        } else {
            self.out.ringback.store(false, Ordering::Relaxed);
            self.out.ringback_queue.lock().unwrap().clear();
        }
    }
}

impl Default for LocalAudio {
    fn default() -> Self {
        Self::new()
    }
}

/// Locate the bundled ringtone. In a packaged app Tauri puts it in the
/// resource dir, resolved for us; in `cargo test`/`tauri dev` the source tree
/// path is right.
fn ring_file() -> PathBuf {
    if let Ok(dir) = std::env::var("APP_RESOURCE_DIR") {
        let p = PathBuf::from(dir).join("ring.wav");
        if p.is_file() {
            return p;
        }
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("res/ring.wav")
}

/// Read a 16-bit PCM WAV into f32 at the stream's rate.
///
/// Mono is duplicated to the channel count by the pusher, so only mono or
/// stereo source files are accepted; and no resampling is done — the file is
/// rendered at 48 kHz, which is what every consumer sound card accepts.
fn load_wav(path: &std::path::Path, _device_rate: u32) -> Result<Vec<f32>, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if bytes.len() < 44 || !bytes.starts_with(b"RIFF") || !bytes[8..12].eq(b"WAVE") {
        return Err("not a WAV".into());
    }
    // Walk the chunks to find fmt and data; RIFF chunks are padded to even.
    let mut i = 12usize;
    let (mut rate, mut bits, mut channels, mut pcm) = (0u32, 0u16, 0u16, None::<&[u8]>);
    while i + 8 <= bytes.len() {
        let tag = &bytes[i..i + 4];
        let len = u32::from_le_bytes(bytes[i + 4..i + 8].try_into().unwrap()) as usize;
        let body = i + 8..(i + 8 + len).min(bytes.len());
        match tag {
            b"fmt " => {
                let b = &bytes[body];
                channels = u16::from_le_bytes(b[2..4].try_into().unwrap());
                rate = u32::from_le_bytes(b[4..8].try_into().unwrap());
                bits = u16::from_le_bytes(b[14..16].try_into().unwrap());
            }
            b"data" => pcm = Some(&bytes[body]),
            _ => {}
        }
        i += 8 + len + (len % 2);
    }
    if pcm.is_none() || (channels != 1 && channels != 2) {
        return Err("unsupported WAV shape".into());
    }
    if bits != 16 {
        return Err(format!("{bits}-bit WAV not supported; ship 16-bit"));
    }
    if rate != _device_rate {
        return Err(format!(
            "WAV is {rate} Hz, stream is {_device_rate} Hz; resample the file instead"
        ));
    }
    let pcm = pcm.unwrap();
    let frames = pcm.len() / (channels as usize * 2);
    let mut out = Vec::with_capacity(frames);
    for f in 0..frames {
        // First channel only: the file is mono, and stereo would only be
        // duplicated by the pusher anyway.
        let s = i16::from_le_bytes(pcm[f * channels as usize * 2..][..2].try_into().unwrap());
        out.push(s as f32 / i16::MAX as f32);
    }
    Ok(out)
}

/// Build a stream whose callback drains the shared queues, then silence.
fn build<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    out: Arc<Output>,
    err_fn: impl FnMut(cpal::Error) + Send + 'static,
) -> Result<cpal::Stream, String>
where
    T: cpal::SizedSample + cpal::FromSample<f32>,
{
    use cpal::traits::DeviceTrait;

    device
        .build_output_stream(
            config,
            move |data: &mut [T], _| {
                let mut queue = out.queue.lock().unwrap();
                let mut ringback = out.ringback_queue.lock().unwrap();
                let mut failure = out.failure_queue.lock().unwrap();
                for slot in data.iter_mut() {
                    // The tones mix by summing, and the measured peaks make
                    // the clamp load-bearing rather than decorative: the ring
                    // WAV peaks at 0.68 and every synthesized tone at 0.44
                    // (two 0.22 sines), so a failure tone over the ring
                    // reaches ~1.12 — over full scale. The keypad shares the
                    // ring's queue, so it never sums with it, and the host
                    // wiring suppresses the ringback while any call is
                    // incoming, so the three-way overlap the queues could
                    // sum (~1.56) is unreachable. The clamp bounds what
                    // remains.
                    let value = (queue.pop_front().unwrap_or(0.0)
                        + ringback.pop_front().unwrap_or(0.0)
                        + failure.pop_front().unwrap_or(0.0))
                    .clamp(-1.0, 1.0);
                    *slot = T::from_sample(value);
                }
            },
            err_fn,
            None,
        )
        .map_err(|e| format!("cannot build output stream: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Energy at one frequency, via Goertzel. Cheaper than a full FFT and
    /// enough to assert *which* tones a press contains, not just that it has
    /// some.
    fn energy_at(samples: &[f32], freq: f32, rate: f32) -> f32 {
        let n = samples.len() as f32;
        let k = (0.5 + n * freq / rate).floor();
        let w = std::f32::consts::TAU * k / n;
        let c = 2.0 * w.cos();
        let (mut s1, mut s2) = (0.0f32, 0.0f32);
        for &x in samples {
            let s0 = x + c * s1 - s2;
            s2 = s1;
            s1 = s0;
        }
        (s1 * s1 + s2 * s2 - c * s1 * s2).sqrt()
    }

    #[test]
    fn every_key_maps_to_its_dtmf_pair() {
        let table = [
            ("1", 697.0, 1209.0),
            ("2", 697.0, 1336.0),
            ("3", 697.0, 1477.0),
            ("4", 770.0, 1209.0),
            ("5", 770.0, 1336.0),
            ("6", 770.0, 1477.0),
            ("7", 852.0, 1209.0),
            ("8", 852.0, 1336.0),
            ("9", 852.0, 1477.0),
            ("*", 941.0, 1209.0),
            ("0", 941.0, 1336.0),
            ("#", 941.0, 1477.0),
        ];
        for (key, low, high) in table {
            assert_eq!(dtmf_pair(key), Some((low, high)), "key {key}");
        }
        assert_eq!(dtmf_pair("a"), None);
        assert_eq!(dtmf_pair(""), None);
        assert_eq!(dtmf_pair("⌫"), None);
    }

    #[test]
    fn a_press_contains_both_of_its_frequencies() {
        let rate = 48_000u32;
        let samples = dtmf_samples(dtmf_pair("5").unwrap(), rate, PRESS_MS);
        let rate_f = rate as f32;
        let low = energy_at(&samples, 770.0, rate_f);
        let high = energy_at(&samples, 1336.0, rate_f);
        // Frequencies this key does not send, including its neighbours.
        let other = energy_at(&samples, 941.0, rate_f);
        assert!(low > other * 8.0, "770 Hz missing: {low} vs {other}");
        assert!(high > other * 8.0, "1336 Hz missing: {high} vs {other}");
    }

    #[test]
    fn a_press_is_short_faded_and_never_clips() {
        let rate = 48_000u32;
        let samples = dtmf_samples(dtmf_pair("0").unwrap(), rate, PRESS_MS);
        assert_eq!(samples.len(), (rate * PRESS_MS / 1000) as usize);
        // Faded ends: a press must not start or stop on a discontinuity.
        assert!(samples[0].abs() < 1e-6);
        assert!(samples[samples.len() - 1].abs() < SINE_GAIN * 0.05);
        let peak = samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(peak <= 1.0, "clipped at {peak}");
        // But it must actually be audible, not a rounding-error whisper.
        assert!(peak > 0.1, "too quiet: {peak}");
    }

    #[test]
    fn a_silent_sound_card_ignores_unknown_keys() {
        let audio = LocalAudio::silent();
        audio.play("5");
        assert!(!audio.out.queue.lock().unwrap().is_empty());
        let queued = audio.out.queue.lock().unwrap().len();
        audio.play("a");
        audio.play("⌫");
        assert_eq!(audio.out.queue.lock().unwrap().len(), queued);
    }

    #[test]
    fn a_stuck_key_cannot_build_a_backlog() {
        let audio = LocalAudio::silent();
        for _ in 0..500 {
            audio.play("#");
        }
        let cap = audio.out.rate as usize * audio.out.channels;
        assert!(audio.out.queue.lock().unwrap().len() <= cap);
    }

    /// The bundled ring decodes at the stream's rate, spans its full cycle,
    /// and rings as a flag rather than a queue: setting it twice queues it
    /// once, and clearing it empties what the callback would still play.
    #[test]
    fn the_bundled_ring_loads_and_behaves() {
        let mut audio = LocalAudio::silent();
        audio.ring = Some(Arc::new(load_wav(&ring_file(), 48_000).expect("decode")));

        audio.set_ringing(true);
        assert!(audio.out.ringing.load(Ordering::Relaxed));
        let first = audio.out.queue.lock().unwrap().len();
        assert!(first > 44_000, "a cycle is longer than a second: {first}");

        // Poll-tick idempotence: a second `true` queues nothing more.
        audio.set_ringing(true);
        assert_eq!(audio.out.queue.lock().unwrap().len(), first);

        // And leaving `incoming` empties it, instantly.
        audio.set_ringing(false);
        assert!(!audio.out.ringing.load(Ordering::Relaxed));
        assert!(audio.out.queue.lock().unwrap().is_empty());
    }

    /// The ringback cycle is the US default: 440 Hz + 480 Hz for 2 s, then
    /// 4 s of silence — one 6 s cycle at the stream rate, with the keypad
    /// sines' gain and fade rules so it never clips against them.
    #[test]
    fn the_ringback_cycle_is_440_plus_480_for_2s_then_4s_of_silence() {
        let rate = 48_000u32;
        let cycle = ringback_samples(rate);
        assert_eq!(cycle.len(), (rate * 6) as usize, "one 6 s cycle");
        let rate_f = rate as f32;
        let on = &cycle[..(rate * 2) as usize];
        let off = &cycle[(rate * 2) as usize..];
        let e440 = energy_at(on, 440.0, rate_f);
        let e480 = energy_at(on, 480.0, rate_f);
        // A DTMF low frequency must be absent — this is not a keypad tone.
        let other = energy_at(on, 697.0, rate_f);
        assert!(e440 > other * 8.0, "440 Hz missing: {e440} vs {other}");
        assert!(e480 > other * 8.0, "480 Hz missing: {e480} vs {other}");
        assert!(
            off.iter().all(|s| s.abs() < 1e-6),
            "the last 4 s must be silence"
        );
        // Same fade rules as the keypad sines: no click at either edge.
        assert!(on[0].abs() < 1e-6, "must fade in");
        assert!(
            on[on.len() - 1].abs() < SINE_GAIN * 0.05,
            "must fade out before the silence"
        );
        let peak = cycle.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(peak <= 1.0, "clipped at {peak}");
        assert!(peak > 0.1, "too quiet: {peak}");
    }

    /// The ring and the ringback have separate queues: stopping one must not
    /// wipe the other's in-flight samples (set_ringing(false) clears the
    /// ring's shared queue, which is why ringback cannot share it).
    #[test]
    fn stopping_one_tone_leaves_the_other_queued() {
        let mut audio = LocalAudio::silent();
        audio.ring = Some(Arc::new(vec![0.5; 48_000])); // any non-empty "file"
        audio.set_ringing(true);
        audio.set_ringback(true);
        // Poll-tick idempotence: a second `true` queues nothing more.
        let rb_first = audio.out.ringback_queue.lock().unwrap().len();
        audio.set_ringback(true);
        assert_eq!(audio.out.ringback_queue.lock().unwrap().len(), rb_first);
        assert!(rb_first > 0, "ringback queued a cycle");
        assert!(!audio.out.queue.lock().unwrap().is_empty(), "ring queued");

        audio.set_ringing(false);
        assert!(
            audio.out.queue.lock().unwrap().is_empty(),
            "ring stop clears the ring queue"
        );
        assert_eq!(
            audio.out.ringback_queue.lock().unwrap().len(),
            rb_first,
            "stopping the ring must leave the ringback queued"
        );
        audio.set_ringback(false);
        assert!(
            audio.out.ringback_queue.lock().unwrap().is_empty(),
            "ringback stop clears only its own queue"
        );
    }

    /// The ended row disappears on the next snapshot. That follow-up snapshot
    /// writes `ringing = false` again and must not erase the one-shot failure
    /// samples before the audio callback has drained them.
    #[test]
    fn a_followup_snapshot_does_not_wipe_a_failure_tone() {
        let audio = LocalAudio::silent();
        audio.play_failure("declined");
        let queued = audio.out.failure_queue.lock().unwrap().len();
        assert!(queued > 0);

        audio.set_ringing(false);

        assert_eq!(
            audio.out.failure_queue.lock().unwrap().len(),
            queued,
            "an unchanged false must not clear the one-shot queue"
        );
    }

    /// The ring stopping must not cut a one-shot failure tone off: the
    /// ended row replaces the ringing one on the next snapshot, and that
    /// snapshot writes `ringing = false` — the true → false edge must leave
    /// the failure samples the sweep just queued waiting for the callback.
    /// (Red-green: before the failure queue existed this test failed with
    /// "the ring stop wiped the one-shot failure tone" — the stop edge
    /// cleared the shared queue the tone was queued in.)
    #[test]
    fn a_ring_stop_does_not_cut_a_one_shot_failure_tone() {
        let mut audio = LocalAudio::silent();
        audio.ring = Some(Arc::new(vec![0.5; 48_000])); // any non-empty "file"
        audio.set_ringing(true);
        audio.play_failure("declined");
        let failure_queued = audio.out.failure_queue.lock().unwrap().len();
        assert!(failure_queued > 0, "the sweep queued the pattern");

        audio.set_ringing(false);

        assert!(
            audio.out.queue.lock().unwrap().is_empty(),
            "the ring stop clears the ring's own queue"
        );
        assert_eq!(
            audio.out.failure_queue.lock().unwrap().len(),
            failure_queued,
            "the ring stop must leave the one-shot failure tone queued"
        );
    }

    /// Independence runs both ways: a ring or ringback starting must not
    /// queue ahead of a playing failure tone, and the failure tone must not
    /// disturb their queues.
    #[test]
    fn a_new_ring_does_not_disturb_a_one_shot_failure_tone() {
        let mut audio = LocalAudio::silent();
        audio.ring = Some(Arc::new(vec![0.5; 48_000]));
        audio.play_failure("busy");
        let failure_queued = audio.out.failure_queue.lock().unwrap().len();

        audio.set_ringing(true);
        audio.set_ringback(true);

        assert_eq!(
            audio.out.failure_queue.lock().unwrap().len(),
            failure_queued,
            "starting the ring or ringback must not touch the failure queue"
        );
        assert!(
            !audio.out.queue.lock().unwrap().is_empty(),
            "the ring queued its own samples"
        );
        assert!(
            !audio.out.ringback_queue.lock().unwrap().is_empty(),
            "the ringback queued its own cycle"
        );

        // And the failure tone leaves their queues alone when it plays.
        audio.play_failure("declined");
        assert!(
            !audio.out.queue.lock().unwrap().is_empty(),
            "the failure tone must not clear the ring's queue"
        );
    }

    /// A machine with no usable output never drains the queue: a run of
    /// ended calls must not grow it without bound.
    #[test]
    fn a_run_of_failures_cannot_build_a_backlog() {
        let audio = LocalAudio::silent();
        for _ in 0..50 {
            audio.play_failure("busy");
        }
        let cap = audio.out.rate as usize * audio.out.channels * 4;
        assert!(audio.out.failure_queue.lock().unwrap().len() <= cap);
    }

    /// The loader rejects a shaped-wrong file rather than beeping nonsense.
    #[test]
    fn a_bad_wav_is_an_error_not_noise() {
        assert!(load_wav(std::path::Path::new("/dev/null"), 48_000).is_err());
    }

    /// Where the ring is: the dev path resolves from the crate tree, which is
    /// all a test can see; the packaged app resolves at Tauri's `resources`.
    #[test]
    fn the_bundled_ring_is_there() {
        assert!(ring_file().is_file());
    }

    /// The failure tone is three 880 Hz beeps — nothing like the 440+480 Hz
    /// ringback, so a refusal never sounds like the far end still ringing.
    #[test]
    fn the_failure_tone_is_880hz_not_ringback() {
        let rate = 48_000u32;
        let samples = failure_samples(rate);
        assert!(!samples.is_empty(), "must sound something");
        let rate_f = rate as f32;
        let e880 = energy_at(&samples, 880.0, rate_f);
        let other = energy_at(&samples, 440.0, rate_f);
        assert!(e880 > other * 4.0, "880 Hz missing: {e880} vs {other}");
    }

    /// US busy: 480 Hz + 620 Hz, 0.5 s on / 0.5 s off — nothing like the
    /// 880 Hz declined triple-beep, so a busy line never sounds refused.
    #[test]
    fn the_busy_tone_is_480_plus_620_at_half_second_cadence() {
        let rate = 48_000u32;
        let samples = busy_samples(rate);
        assert!(!samples.is_empty(), "must sound something");
        let rate_f = rate as f32;
        let on = &samples[..(rate / 2) as usize];
        let e480 = energy_at(on, 480.0, rate_f);
        let e620 = energy_at(on, 620.0, rate_f);
        let other = energy_at(on, 880.0, rate_f);
        assert!(e480 > other * 4.0, "480 Hz missing: {e480} vs {other}");
        assert!(e620 > other * 4.0, "620 Hz missing: {e620} vs {other}");
        let off = &samples[(rate / 2) as usize..rate as usize];
        assert!(
            off.iter().all(|s| s.abs() < 1e-6),
            "the second half-second must be silence"
        );
    }

    /// Unavailable (notFound/unreachable/other) shares one pattern: 620 Hz
    /// alone — distinct from the 480+620 busy pair, the 880 Hz declined
    /// beeps, and the 440+480 Hz ringback.
    #[test]
    fn the_unavailable_tone_is_620hz_alone() {
        let rate = 48_000u32;
        let samples = unavailable_samples(rate);
        assert!(!samples.is_empty(), "must sound something");
        let rate_f = rate as f32;
        let e620 = energy_at(&samples, 620.0, rate_f);
        for freq in [440.0, 480.0, 880.0] {
            let other = energy_at(&samples, freq, rate_f);
            assert!(
                e620 > other * 4.0,
                "620 Hz must beat {freq} Hz: {e620} vs {other}"
            );
        }
    }

    /// The class string selects the pattern: busy gets busy, the three
    /// unavailable classes share one, declined (and anything unknown) keeps
    /// the 880 Hz triple-beep.
    #[test]
    fn the_failure_class_selects_its_pattern() {
        let rate = 48_000u32;
        assert_eq!(failure_samples_for_class("busy", rate), busy_samples(rate));
        for class in ["notFound", "unreachable", "other"] {
            assert_eq!(
                failure_samples_for_class(class, rate),
                unavailable_samples(rate),
                "class {class} must share the unavailable pattern"
            );
        }
        assert_eq!(
            failure_samples_for_class("declined", rate),
            failure_samples(rate)
        );
    }
}
