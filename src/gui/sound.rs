//! Quiet interaction sounds for the Settings window.
//!
//! Short sine taps, generated locally and played on one background worker
//! through `PlaySoundW`. Nothing is loaded from disk. A busy or missing audio
//! device only drops the sound; it never blocks or fails an edit.

use eframe::egui;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Sample rate of every generated cue.
pub const RATE: u32 = 48_000;
/// Slider ticks are at least this far apart, across all sliders.
pub const SLIDER_GAP: Duration = Duration::from_millis(72);

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Cue {
    Click,
    On,
    Off,
    Shape,
    /// A slider value change, with the thumb's position 0–1.
    Slider(f32),
}

impl Cue {
    /// Higher wins when one action would make several sounds.
    fn priority(self) -> u8 {
        match self {
            Cue::Shape => 3,
            Cue::On | Cue::Off => 2,
            Cue::Click => 1,
            Cue::Slider(_) => 0,
        }
    }
}

/// The single cue an action should make: shape over switch over click.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FrameCue(Option<Cue>);

impl FrameCue {
    pub fn offer(&mut self, cue: Cue) {
        if self.0.is_none_or(|c| cue.priority() > c.priority()) {
            self.0 = Some(cue);
        }
    }

    pub fn take(&mut self) -> Option<Cue> {
        self.0.take()
    }
}

fn frame_cue_id() -> egui::Id {
    egui::Id::new("sound_frame_cue")
}

/// Offer this frame's cue from inside a control. The highest-priority cue
/// offered in a frame is the one the shell plays.
pub fn offer(ctx: &egui::Context, cue: Cue) {
    ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<FrameCue>(frame_cue_id())
            .offer(cue)
    });
}

/// Take this frame's cue, leaving none for the next frame.
pub fn take(ctx: &egui::Context) -> Option<Cue> {
    ctx.data_mut(|d| d.get_temp_mut_or_default::<FrameCue>(frame_cue_id()).take())
}
/// One tone: start Hz, end Hz, peak gain, length and onset in seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tap {
    pub hz: f32,
    pub end_hz: f32,
    pub peak: f32,
    pub len: f32,
    pub delay: f32,
}

const fn tap(hz: f32, end_hz: f32, peak: f32, len: f32, delay: f32) -> Tap {
    Tap {
        hz,
        end_hz,
        peak,
        len,
        delay,
    }
}

/// The tones that make up a cue.
pub fn taps(cue: Cue) -> Vec<Tap> {
    match cue {
        Cue::Click => vec![
            tap(440.0, 260.0, 0.040, 0.060, 0.0),
            tap(790.0, 470.0, 0.012, 0.035, 0.0),
        ],
        Cue::On => vec![tap(510.0, 355.0, 0.045, 0.080, 0.0)],
        Cue::Off => vec![tap(365.0, 225.0, 0.045, 0.080, 0.0)],
        Cue::Shape => vec![
            tap(390.0, 255.0, 0.038, 0.075, 0.0),
            tap(535.0, 365.0, 0.033, 0.090, 0.036),
        ],
        Cue::Slider(p) => {
            let p = p.clamp(0.0, 1.0);
            vec![tap(360.0 + 180.0 * p, 295.0 + 125.0 * p, 0.018, 0.046, 0.0)]
        }
    }
}

const ATTACK: f32 = 0.004;
const TAIL: f32 = 0.004;
const FLOOR: f32 = 0.0001;

/// Gain of `t` at `s` seconds after its onset.
pub fn gain(t: &Tap, s: f32) -> f32 {
    if s < 0.0 {
        0.0
    } else if s < ATTACK {
        t.peak * s / ATTACK
    } else if s < t.len {
        let x = (s - ATTACK) / (t.len - ATTACK);
        t.peak * (FLOOR / t.peak).powf(x)
    } else if s < t.len + TAIL {
        FLOOR * (1.0 - (s - t.len) / TAIL)
    } else {
        0.0
    }
}

/// Frequency of `t` at `s` seconds: exponential ramp over 70% of its length,
/// then held.
pub fn frequency(t: &Tap, s: f32) -> f32 {
    let ramp = t.len * 0.7;
    let x = (s / ramp).clamp(0.0, 1.0);
    t.hz * (t.end_hz / t.hz).powf(x)
}

/// Mono samples of `cue`, -1..1, starting and ending at silence.
pub fn render(cue: Cue) -> Vec<f32> {
    let taps = taps(cue);
    let end = taps
        .iter()
        .map(|t| t.delay + t.len + TAIL)
        .fold(0.0f32, f32::max);
    let n = (end * RATE as f32).ceil() as usize + 1;
    let mut out = vec![0.0f32; n];
    let dt = 1.0 / RATE as f32;
    for t in &taps {
        let mut phase = 0.0f32;
        let first = (t.delay * RATE as f32).round() as usize;
        for (i, sample) in out.iter_mut().enumerate().skip(first) {
            let s = (i - first) as f32 * dt;
            if s > t.len + TAIL {
                break;
            }
            *sample += gain(t, s) * phase.sin();
            phase += std::f32::consts::TAU * frequency(t, s) * dt;
            if phase > std::f32::consts::TAU {
                phase -= std::f32::consts::TAU;
            }
        }
    }
    if let Some(last) = out.last_mut() {
        *last = 0.0;
    }
    out
}

/// A complete 16-bit mono PCM WAV file of `samples`.
pub fn wav(samples: &[f32]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut v = Vec::with_capacity(44 + data_len as usize);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + data_len).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes()); // PCM
    v.extend_from_slice(&1u16.to_le_bytes()); // mono
    v.extend_from_slice(&RATE.to_le_bytes());
    v.extend_from_slice(&(RATE * 2).to_le_bytes());
    v.extend_from_slice(&2u16.to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        let q = (s.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16;
        v.extend_from_slice(&q.to_le_bytes());
    }
    v
}

/// Where finished WAV buffers go. Returns false when the device refused.
pub trait Sink: Send + 'static {
    fn play(&mut self, wav: &[u8]) -> bool;
}

/// The Windows output: blocks until the cue ends, so the buffer outlives
/// playback.
struct WinmmSink;

impl Sink for WinmmSink {
    fn play(&mut self, wav: &[u8]) -> bool {
        use windows::core::PCWSTR;
        use windows::Win32::Foundation::HMODULE;
        use windows::Win32::Media::Audio::{PlaySoundW, SND_MEMORY, SND_NODEFAULT, SND_SYNC};
        unsafe {
            PlaySoundW(
                PCWSTR(wav.as_ptr() as *const u16),
                HMODULE::default(),
                SND_MEMORY | SND_SYNC | SND_NODEFAULT,
            )
            .as_bool()
        }
    }
}

#[derive(Default)]
struct Slot {
    pending: Option<(u64, Cue)>,
    generation: u64,
    stop: bool,
}

struct Shared {
    slot: Mutex<Slot>,
    wake: Condvar,
}

/// Owns playback: one lazily started worker and a one-cue pending slot.
pub struct Sound {
    enabled: bool,
    last_tick: Option<Instant>,
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
    sink: Option<Box<dyn Sink>>,
}

impl Default for Sound {
    fn default() -> Self {
        Self::new()
    }
}

impl Sound {
    pub fn new() -> Self {
        Self::with_sink(Box::new(WinmmSink))
    }

    /// Plays through `sink` instead of the Windows device.
    pub fn with_sink(sink: Box<dyn Sink>) -> Self {
        Self {
            enabled: true,
            last_tick: None,
            shared: Arc::new(Shared {
                slot: Mutex::new(Slot::default()),
                wake: Condvar::new(),
            }),
            worker: None,
            sink: Some(sink),
        }
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// Muting drops the pending cue and invalidates older work. A cue that
    /// already started is left to fade out; nothing is replayed later.
    pub fn set_enabled(&mut self, enabled: bool) {
        if self.enabled == enabled {
            return;
        }
        self.enabled = enabled;
        if !enabled {
            self.cancel();
        }
    }

    /// Drop anything not yet playing (window hidden, muted).
    pub fn cancel(&mut self) {
        let mut slot = self.shared.slot.lock().unwrap_or_else(|e| e.into_inner());
        slot.generation += 1;
        slot.pending = None;
    }

    /// Queue `cue`, replacing a stale pending one. Slider ticks closer than
    /// [`SLIDER_GAP`] are skipped. Returns whether the cue was accepted.
    pub fn play(&mut self, cue: Cue, now: Instant) -> bool {
        if !self.enabled {
            return false;
        }
        if let Cue::Slider(_) = cue {
            if self
                .last_tick
                .is_some_and(|t| now.saturating_duration_since(t) < SLIDER_GAP)
            {
                return false;
            }
            self.last_tick = Some(now);
        }
        self.ensure_worker();
        let mut slot = self.shared.slot.lock().unwrap_or_else(|e| e.into_inner());
        if slot.stop {
            return false;
        }
        slot.generation += 1;
        slot.pending = Some((slot.generation, cue));
        drop(slot);
        self.shared.wake.notify_one();
        true
    }

    fn ensure_worker(&mut self) {
        if self.worker.is_some() {
            return;
        }
        let Some(mut sink) = self.sink.take() else {
            return;
        };
        let shared = Arc::clone(&self.shared);
        let spawned = std::thread::Builder::new()
            .name("venu-settings-sound".into())
            .spawn(move || loop {
                let cue = {
                    let mut slot = shared.slot.lock().unwrap_or_else(|e| e.into_inner());
                    loop {
                        if slot.stop {
                            return;
                        }
                        if let Some(job) = slot.pending.take() {
                            break job;
                        }
                        slot = shared.wake.wait(slot).unwrap_or_else(|e| e.into_inner());
                    }
                };
                let (generation, cue) = cue;
                let buffer = wav(&render(cue));
                // Re-check after rendering: a mute or newer cue wins.
                let current = {
                    let slot = shared.slot.lock().unwrap_or_else(|e| e.into_inner());
                    !slot.stop && slot.generation == generation
                };
                if current {
                    // A refused device just means no sound this time.
                    let _ = sink.play(&buffer);
                }
            });
        self.worker = spawned.ok();
    }

    /// Stop and join the worker. Safe to call more than once.
    pub fn shutdown(&mut self) {
        {
            let mut slot = self.shared.slot.lock().unwrap_or_else(|e| e.into_inner());
            slot.stop = true;
            slot.pending = None;
            slot.generation += 1;
        }
        self.shared.wake.notify_all();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    /// Records every buffer it is handed; can be made to refuse.
    struct Fake {
        tx: mpsc::Sender<usize>,
        fail: bool,
    }

    impl Sink for Fake {
        fn play(&mut self, wav: &[u8]) -> bool {
            let _ = self.tx.send(wav.len());
            !self.fail
        }
    }

    fn fake(fail: bool) -> (Sound, mpsc::Receiver<usize>) {
        let (tx, rx) = mpsc::channel();
        (Sound::with_sink(Box::new(Fake { tx, fail })), rx)
    }

    #[test]
    fn soft_feedback_taps_match_the_table() {
        let click = taps(Cue::Click);
        assert_eq!(click.len(), 2);
        assert_eq!(
            (click[0].hz, click[0].end_hz, click[0].peak),
            (440.0, 260.0, 0.040)
        );
        assert_eq!(
            (click[1].hz, click[1].end_hz, click[1].len),
            (790.0, 470.0, 0.035)
        );
        let shape = taps(Cue::Shape);
        assert_eq!(shape[1].delay, 0.036);
        assert_eq!(taps(Cue::On)[0].end_hz, 355.0);
        assert_eq!(taps(Cue::Off)[0].hz, 365.0);
        let s = taps(Cue::Slider(2.0))[0];
        assert_eq!((s.hz, s.end_hz), (540.0, 420.0), "position clamps to 1");
        let s = taps(Cue::Slider(0.0))[0];
        assert_eq!((s.hz, s.end_hz, s.len), (360.0, 295.0, 0.046));
    }

    #[test]
    fn soft_feedback_samples_begin_and_end_silent_with_the_envelope() {
        let t = taps(Cue::On)[0];
        assert_eq!(gain(&t, 0.0), 0.0);
        assert!((gain(&t, ATTACK) - t.peak).abs() < 1e-6);
        assert!((gain(&t, t.len - 1e-6) - FLOOR).abs() < 1e-5);
        assert_eq!(gain(&t, t.len + TAIL), 0.0);
        assert!((frequency(&t, t.len * 0.7) - t.end_hz).abs() < 0.01);
        assert!(
            (frequency(&t, t.len) - t.end_hz).abs() < 0.01,
            "held after the ramp"
        );
        for cue in [Cue::Click, Cue::On, Cue::Off, Cue::Shape, Cue::Slider(0.5)] {
            let s = render(cue);
            assert_eq!(s[0], 0.0);
            assert_eq!(*s.last().unwrap(), 0.0);
            assert!(s.iter().all(|v| v.abs() < 0.1), "quiet");
            let file = wav(&s);
            assert_eq!(&file[..4], b"RIFF");
            assert_eq!(file.len(), 44 + s.len() * 2);
        }
    }

    #[test]
    fn soft_feedback_slider_ticks_only_at_0_and_72ms() {
        let (mut sound, _rx) = fake(false);
        let t0 = Instant::now();
        assert!(sound.play(Cue::Slider(0.1), t0));
        assert!(!sound.play(Cue::Slider(0.2), t0 + Duration::from_millis(30)));
        assert!(sound.play(Cue::Slider(0.3), t0 + Duration::from_millis(72)));
        sound.shutdown();
    }

    #[test]
    fn soft_feedback_mute_drops_pending_and_never_replays() {
        let (mut sound, rx) = fake(false);
        sound.set_enabled(false);
        assert!(!sound.play(Cue::Click, Instant::now()));
        sound.set_enabled(true);
        assert!(
            rx.recv_timeout(Duration::from_millis(100)).is_err(),
            "no replay"
        );
        assert!(sound.play(Cue::On, Instant::now()));
        assert!(rx.recv_timeout(Duration::from_secs(2)).is_ok());
        sound.shutdown();
    }

    #[test]
    fn soft_feedback_device_failure_does_not_block_and_shutdown_is_repeatable() {
        let (mut sound, rx) = fake(true);
        assert!(sound.play(Cue::Click, Instant::now()));
        assert!(rx.recv_timeout(Duration::from_secs(2)).is_ok());
        assert!(
            sound.play(Cue::Click, Instant::now()),
            "still accepts after a failure"
        );
        sound.shutdown();
        sound.shutdown();
        assert!(
            !sound.play(Cue::Click, Instant::now()),
            "stopped after exit"
        );
    }

    #[test]
    fn soft_feedback_shape_beats_switch_beats_click() {
        let mut frame = FrameCue::default();
        frame.offer(Cue::Click);
        frame.offer(Cue::On);
        frame.offer(Cue::Click);
        assert_eq!(frame.take(), Some(Cue::On));
        frame.offer(Cue::Off);
        frame.offer(Cue::Shape);
        assert_eq!(frame.take(), Some(Cue::Shape));
        assert_eq!(frame.take(), None);
    }
}
