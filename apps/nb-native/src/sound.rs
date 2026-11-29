//! Graph sounds: the 'fitted' design of Sound Lab's sound-engine.js, played with cpal.
//! The lowest note (150 Hz) is the bottom of the graph's window and the highest (1200 Hz) its
//! top, three octaves apart: the same rise is the same musical step anywhere on the graph.
//! Below zero the note is rounder; at zero a quiet octave rings with it ("home").
//! Silent when MATH_NOTEBOOK_TEST=1: the notes are only written down, for the tests.

use std::f32::consts::PI;
use std::sync::{Arc, Mutex};

pub const FIT_LOW: f64 = 150.0;
pub const FIT_OCTAVES: f64 = 3.0;
pub fn fit_middle() -> f64 {
    FIT_LOW * 2f64.powf(FIT_OCTAVES / 2.0)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wave {
    Sine,
    Triangle,
    Square,
}

fn wave(w: Wave, phase: f32) -> f32 {
    match w {
        Wave::Sine => (phase * 2.0 * PI).sin(),
        Wave::Triangle => 4.0 * (phase - (phase + 0.5).floor()).abs() - 1.0,
        Wave::Square => {
            if phase.fract() < 0.5 {
                0.6
            } else {
                -0.6
            }
        }
    }
}

/// One note being played.
#[derive(Clone, Debug)]
pub struct Note {
    pub start: u64,
    /// Pitch along the way: the first value at the start, the last after `bend_time`.
    pub curve: Vec<f32>,
    pub bend_time: f32,
    pub wave: Wave,
    pub color: Option<(Wave, f32, f32, f32)>, // wave, pitch ratio, level, fade time
    pub attack: f32,
    pub hold: f32,
    pub total: f32,
    pub peak: f32,
    pub cutoff: f32,
    pub pan: f32,
    phase: f32,
    phase2: f32,
    lp: f32,
    /// Ducked: a newer step started, this one fades out fast.
    duck_at: Option<u64>,
    /// The line check's ding (Version A's sound exactly): a straight rise over `attack`, then an
    /// exponential fall from `peak` to 0.0001 at 0.45 s; its colour keeps its level.
    bell: bool,
    /// A step's own note (its note, bass, home octave, slope note): the next step quiets it. The
    /// bumps for points of interest and the ding are not (the next step quieted them before, so
    /// a peak stepped over was hardly heard).
    step: bool,
    /// Scheduled by a play (Space): taken back if the play is stopped.
    play: bool,
}

impl Note {
    fn freq_at(&self, t: f32) -> f32 {
        if self.curve.len() == 1 || t >= self.bend_time {
            return *self.curve.last().unwrap();
        }
        let pos = t / self.bend_time * (self.curve.len() - 1) as f32;
        let i = pos.floor() as usize;
        let k = pos - i as f32;
        self.curve[i] * (1.0 - k) + self.curve[(i + 1).min(self.curve.len() - 1)] * k
    }

    /// A note with the usual starting state: not ducked.
    #[allow(clippy::too_many_arguments)]
    fn new(start: u64, curve: Vec<f32>, bend_time: f32, wave: Wave, color: Option<(Wave, f32, f32, f32)>, attack: f32, hold: f32, total: f32, peak: f32, cutoff: f32, pan: f32, step: bool) -> Note {
        Note { start, curve, bend_time, wave, color, attack, hold, total, peak, cutoff, pan, phase: 0.0, phase2: 0.0, lp: 0.0, duck_at: None, bell: false, step, play: false }
    }
    fn envelope(&self, t: f32) -> f32 {
        if self.bell {
            if t < self.attack {
                return self.peak * t / self.attack;
            }
            let k = ((t - self.attack) / (0.45 - self.attack)).min(1.0);
            return self.peak * (0.0001 / self.peak).powf(k) * if t <= 0.45 { 1.0 } else { 0.0001f32.powf((t - 0.45) / 0.05) };
        }
        if t < self.attack {
            return self.peak * t / self.attack;
        }
        if t < self.hold {
            let k = (t - self.attack) / (self.hold - self.attack).max(1e-3);
            return self.peak * 0.42f32.powf(k);
        }
        let k = ((t - self.hold) / (self.total - self.hold).max(1e-3)).min(1.0);
        self.peak * 0.42 * (0.0005f32 / (self.peak * 0.42).max(1e-4)).powf(k)
    }
}

#[derive(Default)]
struct Mixer {
    notes: Vec<Note>,
    now: u64,
    rate: f32,
}

/// What a test can check: each note's first and last pitch and its pan.
#[derive(Clone, Debug, PartialEq)]
pub struct Heard {
    pub from: f64,
    pub to: f64,
    pub pan: f64,
    pub home: bool,
    pub below: bool,
    pub voice: usize,
    pub bass: bool,
    /// Seconds after it was asked for that it starts (playing schedules its steps ahead).
    pub at: f64,
}

pub struct Engine {
    mixer: Arc<Mutex<Mixer>>,
    _stream: Option<cpal::Stream>,
    pub y_range: Option<[f64; 2]>,
    pub x_range: Option<[f64; 2]>,
    pub step_seconds: f64,
    pub volume: f64,
    pub glide: bool,
    pub log: Vec<Heard>,
    muted: bool,
    /// Which sound: 0 the chosen one ('gentle'), then one of its own for each further function.
    pub voice: usize,
    /// Playing (Space): the bass line, the same note an octave lower, under each step.
    pub bass: bool,
    /// How many times the line check's ding was played (for tests, which hear nothing).
    pub dings: usize,
    /// Seconds from now at which the notes asked for next start (0: at once). Playing (Space)
    /// puts each step at its exact time, so the rhythm does not wait for the window's frames.
    pub delay: f64,
    /// A step sounds its height at once: no slide from the last height, a quick start (the
    /// setting "instant_steps", for steps made with keys).
    pub instant: bool,
    /// When the last step made with a key was, and the time between the last two, so the slope
    /// note "after" fits between steps that come quickly (it was cut off before it started).
    last_key_step: Option<std::time::Instant>,
    key_gap: Option<f64>,
    scheduling: bool,
    /// While a play is being scheduled: the moment all its delays count from (so the sound
    /// card moving on in between does not shift the later steps), and that its notes are a
    /// play's, which `cancel_play` takes back.
    anchor: Option<u64>,
}

/// The sounds for a second, third... function, so the ear knows which one it is on:
/// (name, main wave, colour wave, colour pitch, colour level, colour fade, attack, hold factor, cutoff factor)
pub const VOICES: [(&str, Wave, Wave, f32, f32, f32, f32, f32, f32); 5] = [
    ("gentle", Wave::Sine, Wave::Triangle, 0.5, 0.25, 1.0, 0.06, 1.0, 1.5),
    ("marimba", Wave::Sine, Wave::Sine, 4.0, 0.35, 0.05, 0.004, 0.45, 6.0),
    ("cello", Wave::Square, Wave::Sine, 0.5, 0.3, 1.0, 0.09, 1.1, 2.2),
    ("harp", Wave::Triangle, Wave::Sine, 2.0, 0.25, 0.12, 0.003, 0.7, 5.0),
    ("flute", Wave::Sine, Wave::Sine, 2.0, 0.12, 1.0, 0.08, 1.0, 3.0),
];

impl Engine {
    pub fn new() -> Self {
        let muted = std::env::var("MATH_NOTEBOOK_TEST").as_deref() == Ok("1");
        let mixer = Arc::new(Mutex::new(Mixer { rate: 48_000.0, ..Default::default() }));
        let stream = if muted { None } else { Self::open(mixer.clone()) };
        Engine { mixer, _stream: stream, y_range: None, x_range: None, step_seconds: 0.4, volume: 0.25, glide: true, log: vec![], muted, voice: 0, bass: false, dings: 0, delay: 0.0, instant: false, last_key_step: None, key_gap: None, anchor: None, scheduling: false }
    }

    fn open(mixer: Arc<Mutex<Mixer>>) -> Option<cpal::Stream> {
        use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
        let host = cpal::default_host();
        let device = host.default_output_device()?;
        let supported = device.default_output_config().ok()?;
        let config = supported.config();
        let channels = config.channels as usize;
        mixer.lock().unwrap().rate = config.sample_rate as f32;
        let m = mixer.clone();
        let stream = match supported.sample_format() {
            cpal::SampleFormat::F32 => device
                .build_output_stream::<f32, _, _>(config, move |out: &mut [f32], _| fill(&m, out, channels), |_| {}, None)
                .ok()?,
            cpal::SampleFormat::I16 => device
                .build_output_stream::<i16, _, _>(
                    config,
                    move |out: &mut [i16], _| {
                        let mut buf = vec![0f32; out.len()];
                        fill(&m, &mut buf, channels);
                        for (o, v) in out.iter_mut().zip(buf) {
                            *o = (v.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
                        }
                    },
                    |_| {},
                    None,
                )
                .ok()?,
            _ => return None,
        };
        stream.play().ok()?;
        Some(stream)
    }

    pub fn set_window(&mut self, x: [f64; 2], y: [f64; 2]) {
        self.x_range = (x[1] > x[0]).then_some(x);
        self.y_range = (y[1] > y[0]).then_some(y);
    }

    /// The pitch for a height. Past the window's edge it still moves a little (at most four
    /// semitones), then levels.
    pub fn fitted_frequency(&self, y: f64) -> f64 {
        let [y0, y1] = self.y_range.unwrap_or([-5.0, 5.0]);
        let t = (y - y0) / (y1 - y0);
        let over = if t > 1.0 { t - 1.0 } else if t < 0.0 { t } else { 0.0 };
        FIT_LOW * 2f64.powf(t.clamp(0.0, 1.0) * FIT_OCTAVES + (over * 2.0).tanh() / 3.0)
    }

    /// The pitch for a slope: flat is the middle of the scale; as steep as the window's
    /// diagonal is half an octave above or below.
    pub fn slope_frequency(&self, slope: f64) -> f64 {
        let aspect = match (self.x_range, self.y_range) {
            (Some(x), Some(y)) => (x[1] - x[0]) / (y[1] - y[0]),
            _ => 1.0,
        };
        fit_middle() * 2f64.powf((slope * aspect).atan() / (std::f64::consts::PI / 2.0))
    }

    pub fn pan(&self, x: f64, boundary: f64) -> f64 {
        if !x.is_finite() || x.abs() <= 1e-7 {
            return 0.0;
        }
        (x / boundary.max(1.0)).clamp(-0.92, 0.92)
    }

    /// A new step at `at` quiets the steps before it (from `at`, so a step scheduled ahead quiets
    /// the one before it when it really starts). Points of interest and the ding play on.
    fn duck(m: &mut Mixer, at: u64) {
        for n in &mut m.notes {
            if n.step && n.start <= at && n.duck_at.is_none() {
                n.duck_at = Some(at);
            }
        }
    }

    /// Where the next notes start: now, or `delay` seconds later.
    fn start_of(&self, m: &Mixer) -> u64 {
        self.anchor.unwrap_or(m.now) + (self.delay.max(0.0) * m.rate as f64) as u64
    }

    /// The notes asked for from now until `end_schedule` are a play's, timed from this moment.
    pub fn begin_schedule(&mut self) {
        self.anchor = Some(self.mixer.lock().map(|m| m.now).unwrap_or(0));
        self.scheduling = true;
    }
    pub fn end_schedule(&mut self) {
        self.anchor = None;
        self.scheduling = false;
    }

    /// A play was stopped: its steps not yet started are taken back, and the one sounding
    /// fades out quickly. Other sounds (the key that stopped it) are left as they are.
    pub fn cancel_play(&mut self) {
        if let Ok(mut m) = self.mixer.lock() {
            let now = m.now;
            m.notes.retain(|n| !(n.play && n.start > now));
            for n in m.notes.iter_mut().filter(|n| n.play && n.duck_at.is_none()) {
                n.duck_at = Some(now);
            }
        }
    }

    /// One step's note for height y at x ('gentle' sound, fitted design). path: the curve's
    /// heights from the last step to this one, for the slide into the note.
    pub fn step(&mut self, x: f64, y: f64, boundary: f64, path: Option<&[f64]>) {
        if !y.is_finite() {
            return;
        }
        let freq = self.fitted_frequency(y);
        let [y0, y1] = self.y_range.unwrap_or([-5.0, 5.0]);
        let home = y.abs() <= (y1 - y0) * 0.002;
        let below = !home && y < 0.0;
        let mut curve: Vec<f32> = match path {
            Some(p) if self.glide && !self.instant && p.len() > 1 && p.iter().all(|v| v.is_finite()) => p.iter().map(|&v| self.fitted_frequency(v) as f32).collect(),
            _ => vec![freq as f32],
        };
        *curve.last_mut().unwrap() = freq as f32;
        let (lo, hi) = curve.iter().fold((f32::MAX, 0f32), |(a, b), &f| (a.min(f), b.max(f)));
        if hi / lo < 1.004 {
            curve = vec![freq as f32];
        }
        let hold = (self.step_seconds * 0.8).clamp(0.18, 0.6) as f32;
        let pan = self.pan(x, boundary);
        let (_, wave_main, wave_color, ratio, level, fade, attack, hold_k, cut_k) = VOICES[self.voice % VOICES.len()];
        // instant: a quick start, so the height is there at once (8 ms, as quick as a click-free start allows)
        let attack = if self.instant { attack.min(0.008) } else { attack };
        self.log.push(Heard { from: curve[0] as f64, to: freq, pan, home, below, voice: self.voice % VOICES.len(), bass: self.bass, at: self.delay });
        if self.muted {
            return;
        }
        let vol = self.volume as f32;
        let peak = vol * 0.85 * (330.0 / freq as f32).powf(0.3) * if self.voice == 0 { 0.8 } else { 0.9 };
        let cutoff = (1100f32).max(freq as f32 * cut_k).min(if below { freq as f32 * 1.8 } else { f32::MAX });
        let hold = (hold * hold_k).max(0.08);
        let mut m = self.mixer.lock().unwrap();
        let first = m.notes.len();
        let start = self.start_of(&m);
        Self::duck(&mut m, start);
        let bend_time = (self.step_seconds * 0.4).clamp(0.07, 0.2) as f32;
        let note = Note::new(
            start,
            curve,
            bend_time,
            wave_main,
            Some((wave_color, ratio, if below && self.voice == 0 { 0.5 } else { level } * vol, fade.min(hold))),
            attack,
            hold,
            hold + 0.16,
            peak,
            cutoff,
            pan as f32,
            true,
        );
        m.notes.push(note);
        if self.bass {
            // the bass line: the step's own note an octave lower, held to the next step, rounded
            let f2 = freq as f32 / 2.0;
            m.notes.push(Note::new(
                start,
                vec![f2],
                0.0,
                Wave::Triangle,
                None,
                0.03,
                self.step_seconds as f32 * 1.05,
                self.step_seconds as f32 * 1.05 + 0.08,
                vol * 0.5 * (110.0 / f2).sqrt().min(1.2),
                f2 * 0.9 * if below { 1.3 } else { 1.9 },
                pan as f32 * 0.6,
                true,
            ));
        }
        if home {
            m.notes.push(Note::new(start, vec![freq as f32 * 2.0], 0.0, Wave::Sine, None, 0.02, 0.02, hold + 0.15, vol * 0.16, 20_000.0, pan as f32, true));
        }
        self.mark_play(&mut m, first);
    }

    /// The notes from `first` on belong to the play being scheduled, if one is.
    fn mark_play(&self, m: &mut Mixer, first: usize) {
        if self.scheduling {
            for n in &mut m.notes[first..] {
                n.play = true;
            }
        }
    }

    /// The slope sound: a soft second note just after the step's, on its own scale.
    pub fn slope_note(&mut self, x: f64, slope: f64, boundary: f64) {
        if slope.is_nan() {
            return;
        }
        let freq = self.slope_frequency(if slope.abs() < 1e-6 { 0.0 } else { slope });
        let pan = self.pan(x, boundary);
        // 0.15 s after the step's note; when steps come quicker than that (keys pressed quickly
        // or held), half-way to the next one, so it is heard before the next step quiets it
        // (it was cut off before it started, and so not heard at all).
        let after = match (self.delay > 0.0, self.key_gap) {
            (false, Some(gap)) if gap < 0.3 => (gap / 2.0).max(0.03),
            _ => 0.15,
        };
        let len = (self.step_seconds * 0.5).min(0.25).min(after.max(0.08) * 1.5) as f32;
        self.log.push(Heard { from: freq, to: freq, pan, home: false, below: false, voice: 0, bass: false, at: self.delay + after });
        if self.muted {
            return;
        }
        let vol = self.volume as f32 * 0.55;
        let mut m = self.mixer.lock().unwrap();
        let start = self.start_of(&m) + (m.rate as f64 * after) as u64;
        let first = m.notes.len();
        m.notes.push(Note::new(start, vec![freq as f32], 0.0, Wave::Square, None, 0.01, len, len + 0.05, vol * 0.5, 2500.0, pan as f32, true));
        self.mark_play(&mut m, first);
    }

    /// A short pattern of notes (scale, point of interest), heights in the window's terms.
    pub fn notes(&mut self, heights: &[f64], gap_seconds: f64, x: f64, boundary: f64) {
        if self.muted {
            for (k, &y) in heights.iter().enumerate() {
                let f = self.fitted_frequency(y);
                self.log.push(Heard { from: f, to: f, pan: self.pan(x, boundary), home: false, below: y < 0.0, voice: 0, bass: false, at: self.delay + k as f64 * gap_seconds });
            }
            return;
        }
        let vol = self.volume as f32;
        let pan = self.pan(x, boundary) as f32;
        let freqs: Vec<f32> = heights.iter().map(|&y| self.fitted_frequency(y) as f32).collect();
        let mut m = self.mixer.lock().unwrap();
        let rate = m.rate;
        let now = self.start_of(&m);
        let first = m.notes.len();
        for (k, f) in freqs.into_iter().enumerate() {
            m.notes.push(Note::new(now + (k as f64 * gap_seconds * rate as f64) as u64, vec![f], 0.0, Wave::Sine, Some((Wave::Triangle, 0.5, 0.2 * vol, 0.2)), 0.02, 0.2, 0.35, vol * 0.6, 3000.0, pan, false));
        }
        self.mark_play(&mut m, first);
    }

    /// A bump for a point of interest: up for a peak, down for a valley, a tick for an axis.
    pub fn landmark(&mut self, kind: crate::graph::Kind, x: f64, boundary: f64) {
        use crate::graph::Kind::*;
        let [y0, y1] = self.y_range.unwrap_or([-5.0, 5.0]);
        let mid = (y0 + y1) / 2.0;
        let q = (y1 - y0) / 8.0;
        let heights: Vec<f64> = match kind {
            Peak => vec![mid, mid + q],
            Valley => vec![mid, mid - q],
            Crosses | Touches => vec![0.0, 0.0],
            YAxis => vec![mid + q],
            Inflection | Corner => vec![mid - q, mid + q],
            Asymptote | Hole | End | Jump | Dot => vec![y1, y0],
        };
        self.notes(&heights, 0.09, x, boundary);
    }

    /// The line check's ding (a line that does not follow from the one above): two soft bell
    /// notes falling a fourth, 988 Hz then 740 Hz 0.12 s later, each a sine with a fainter fifth
    /// above, a 15 ms rise and an exponential fall over 0.45 s, in the centre. A falling pair
    /// says "something to look at" more than a single note does (the author asked for a more
    /// warning-like ding, 2026-11-27); still quiet, and nothing is spoken. Our own sound.
    pub fn ding(&mut self) {
        self.dings += 1;
        if self.muted {
            return;
        }
        let mut m = self.mixer.lock().unwrap();
        let now = m.now;
        let later = (0.12 * m.rate) as u64;
        for (start, freq) in [(now, 988.0), (now + later, 740.0)] {
            let mut n = Note::new(start, vec![freq], 0.0, Wave::Sine, Some((Wave::Sine, 1.5, 0.25, 0.45)), 0.015, 0.015, 0.5, 0.07, 20000.0, 0.0, false);
            n.bell = true;
            m.notes.push(n);
        }
    }

    /// A step made with a key is about to sound: the time since the last one is kept, so the
    /// slope note can fit between quick steps.
    pub fn key_step(&mut self) {
        let now = std::time::Instant::now();
        self.key_gap = self.last_key_step.map(|t| now.duration_since(t).as_secs_f64()).filter(|g| *g < 2.0);
        self.last_key_step = Some(now);
    }

    /// Stops what was scheduled ahead (a play that was stopped), and everything sounding.
    pub fn stop(&mut self) {
        if let Ok(mut m) = self.mixer.lock() {
            m.notes.clear();
        }
    }
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

fn fill(m: &Arc<Mutex<Mixer>>, out: &mut [f32], channels: usize) {
    let Ok(mut mx) = m.lock() else { return };
    let rate = mx.rate;
    let frames = out.len() / channels.max(1);
    for f in 0..frames {
        let now = mx.now + f as u64;
        let (mut l, mut r) = (0f32, 0f32);
        for n in mx.notes.iter_mut() {
            if now < n.start {
                continue;
            }
            let t = (now - n.start) as f32 / rate;
            if t > n.total {
                continue;
            }
            let freq = n.freq_at(t);
            n.phase = (n.phase + freq / rate).fract();
            let mut s = wave(n.wave, n.phase);
            if let Some((w, ratio, level, fade)) = n.color {
                n.phase2 = (n.phase2 + freq * ratio / rate).fract();
                let k = (t / fade.max(1e-3)).min(1.0);
                s += wave(w, n.phase2) * if n.bell { level } else { level * (0.0005f32 / level.max(1e-4)).powf(k) };
            }
            // one-pole low-pass at the cutoff
            // (the ding is left unfiltered, as Version A plays it)
            let a = if n.bell { 1.0 } else { 1.0 - (-2.0 * PI * n.cutoff / rate).exp() };
            n.lp += a * (s - n.lp);
            let mut g = n.envelope(t);
            if let Some(d) = n.duck_at {
                let dt = (now.saturating_sub(d)) as f32 / rate;
                g *= (-dt / 0.025).exp();
            }
            let v = n.lp * g;
            let p = (n.pan + 1.0) * 0.25 * PI; // equal-power pan
            l += v * p.cos();
            r += v * p.sin();
        }
        let (l, r) = (l.tanh(), r.tanh()); // gentle limiter, as the compressor
        for c in 0..channels {
            out[f * channels + c] = if c % 2 == 0 { l } else { r };
        }
    }
    mx.now += frames as u64;
    let now = mx.now;
    mx.notes.retain(|n| {
        let end = n.start + ((n.total + 0.05) * rate) as u64;
        let ducked = n.duck_at.is_some_and(|d| now > d + (0.2 * rate) as u64);
        now < end && !ducked
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ding_falls_a_fourth() {
        let mut e = Engine::new();
        e.muted = false; // (only to build the notes; nothing is played in a test)
        e.mixer = Arc::new(Mutex::new(Mixer { rate: 48_000.0, ..Default::default() }));
        e.ding();
        let notes = e.mixer.lock().unwrap().notes.clone();
        assert_eq!(notes.len(), 2);
        let (a, b) = (&notes[0], &notes[1]);
        assert!(a.curve == vec![988.0] && b.curve == vec![740.0], "falling: {:?} {:?}", a.curve, b.curve);
        assert_eq!(b.start - a.start, 5760, "the second 0.12 s later");
        for n in [a, b] {
            assert!(n.bell && n.color.unwrap().1 == 1.5 && n.color.unwrap().2 == 0.25 && n.pan == 0.0);
            assert_eq!(n.envelope(0.0), 0.0);
            assert!((n.envelope(0.015) - 0.07).abs() < 1e-6, "gain 0.07 after 15 ms");
            assert!((n.envelope(0.45) - 0.0001).abs() < 1e-6, "near zero by 0.45 s");
            assert_eq!(n.total, 0.5);
        }
        assert_eq!(e.dings, 1, "one ding, two notes");
    }

    /// An engine whose notes are built (into a mixer of its own) but never played.
    fn building() -> Engine {
        unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
        let mut e = Engine::new();
        e.muted = false;
        e.mixer = Arc::new(Mutex::new(Mixer { rate: 48_000.0, ..Default::default() }));
        e.set_window([-5.0, 5.0], [-10.0, 10.0]);
        e
    }

    #[test]
    fn a_step_quiets_the_last_step_but_not_a_point_of_interest() {
        // Stepping over a peak: its bump, then the step. The step quieted the bump before.
        let mut e = building();
        e.step(0.0, 1.0, 5.0, None);
        e.landmark(crate::graph::Kind::Peak, 0.25, 5.0);
        e.step(0.5, 2.0, 5.0, None);
        let m = e.mixer.lock().unwrap();
        let (steps, bumps): (Vec<&Note>, Vec<&Note>) = m.notes.iter().partition(|n| n.step);
        assert_eq!(bumps.len(), 2, "the peak's two notes");
        assert!(bumps.iter().all(|n| n.duck_at.is_none()), "the bump plays on");
        assert!(steps[0].duck_at.is_some() && steps.last().unwrap().duck_at.is_none(), "the last step is quieted, the new one is not");
    }

    #[test]
    fn a_play_is_timed_by_the_sound_engine_and_can_be_taken_back() {
        let mut e = building();
        e.bass = true;
        e.begin_schedule();
        for k in 0..3 {
            e.delay = k as f64 * 0.4;
            e.step(k as f64, k as f64 + 1.0, 5.0, None); // (not at 0, where the home octave rings too)
        }
        e.delay = 0.0;
        e.bass = false;
        e.end_schedule();
        {
            let m = e.mixer.lock().unwrap();
            let mains: Vec<u64> = m.notes.iter().filter(|n| n.step && n.wave == Wave::Sine && n.curve[0] > 200.0).map(|n| n.start).collect();
            // exactly 0.4 s apart at 48 kHz: 19200 samples
            assert_eq!(mains, vec![0, 19_200, 38_400], "{mains:?}");
            assert!(m.notes.iter().all(|n| n.play), "every note of the play is marked");
            // a step scheduled ahead quiets the one before it when it starts, not before
            let first = &m.notes[0];
            assert_eq!(first.duck_at, Some(19_200));
        }
        // a key after it: not a play's note, and it stays when the play is taken back
        e.step(1.0, -3.0, 5.0, None);
        e.mixer.lock().unwrap().now = 100; // (the sound card moved on a little)
        e.cancel_play();
        let m = e.mixer.lock().unwrap();
        assert!(m.notes.iter().all(|n| !n.play || n.start <= 100), "the play's later steps are gone");
        assert!(m.notes.iter().any(|n| !n.play), "the key's own note stays");
    }

    #[test]
    fn an_instant_step_has_no_slide_and_a_quick_start() {
        let mut e = building();
        e.instant = true;
        e.step(0.5, 5.0, 5.0, Some(&[0.0, 2.5, 5.0]));
        let m = e.mixer.lock().unwrap();
        assert_eq!(m.notes[0].curve.len(), 1, "no slide from the last height");
        assert!(m.notes[0].attack <= 0.008);
        drop(m);
        let mut e = building();
        e.step(0.5, 5.0, 5.0, Some(&[0.0, 2.5, 5.0]));
        assert!(e.mixer.lock().unwrap().notes[0].curve.len() > 1, "without it, the slide as before");
    }

    #[test]
    fn the_slope_note_fits_between_quick_steps() {
        let mut e = building();
        e.slope_note(0.0, 1.0, 5.0);
        assert!((e.log[0].at - 0.15).abs() < 1e-9, "a slow pace: 0.15 s after, as before");
        e.key_gap = Some(0.1);
        e.slope_note(0.0, 1.0, 5.0);
        assert!((e.log[1].at - 0.05).abs() < 1e-9, "steps 0.1 s apart: half-way, 0.05 s after");
        e.key_gap = Some(0.02);
        e.slope_note(0.0, 1.0, 5.0);
        assert!((e.log[2].at - 0.03).abs() < 1e-9, "never sooner than 0.03 s");
    }

    #[test]
    fn fitted_pitches_worked_by_hand() {
        // SAFETY of the test: muted, so no sound card is opened.
        unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
        let mut e = Engine::new();
        e.set_window([-5.0, 5.0], [-10.0, 10.0]);
        // bottom of the window 150 Hz, top 1200 Hz (three octaves), middle 150 * 2^1.5 = 424.26
        assert!((e.fitted_frequency(-10.0) - 150.0).abs() < 1e-9);
        assert!((e.fitted_frequency(10.0) - 1200.0).abs() < 1e-9);
        assert!((e.fitted_frequency(0.0) - 424.264).abs() < 1e-3);
        // past the top it moves at most four semitones: 1200 * 2^(1/3) = 1511.9
        assert!(e.fitted_frequency(1e9) < 1512.0 && e.fitted_frequency(1e9) > 1500.0);
        // flat slope: the middle; the window's diagonal (slope 2 here, aspect 10/20) half an octave up
        assert!((e.slope_frequency(0.0) - 424.264).abs() < 1e-3);
        assert!((e.slope_frequency(2.0) - 424.264 * 2f64.sqrt()).abs() < 1e-3);
        e.step(0.0, 0.0, 5.0, None);
        e.step(2.5, -5.0, 5.0, Some(&[-4.0, -5.0]));
        assert!(e.log[0].home && e.log[0].pan == 0.0);
        assert!(e.log[1].below && (e.log[1].pan - 0.5).abs() < 1e-9);
        assert!(e.log[1].from > e.log[1].to, "slides down into the note");
    }
}
