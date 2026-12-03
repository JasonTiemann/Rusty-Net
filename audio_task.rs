// Headless training task for the audio net.
//
// Stimulus: a small fixed vocabulary of synthetic "words" (strings of vowel-like syllables built
// from a harmonic series shaped by two formants) separated by silence, run through the real
// cochlea encoder. The same handful of stimuli is shared by every individual so fitness
// differences come from the brains, not the dice.
//
// Fitness (what we want from the net, in order):
//   1. respond (output activity) while a word is heard and shortly after it ends,
//   2. stay quiet in the silence between words,
//   3. never be always-noisy or always-silent.
// A teacher also gives in-lifetime dopamine: reward for responding to speech, punishment for
// chattering in silence, so brains that *learn* from that feedback are favoured.
use crate::audio_encoder::Encoder;
use crate::brain::rng::Rng;
use crate::brain::Simulation;
use crate::constants::{
    BRAIN_TICK_HZ, DOPAMINE_TAU_MS, INPUT_NEURONS, OUTPUT_NEURONS, SIM_DT_MS,
};
use std::sync::OnceLock;

pub const SAMPLE_RATE: u32 = 16_000;
const STIMULI: usize = 6;
const EPISODE_SECS: f32 = 20.0;
const VOCAB: usize = 12;
/// Ticks after a word ends during which a response still counts as "after hearing".
const RESPONSE_TAIL_TICKS: usize = 30;
/// Mean output level above which the net counts as "making noise".
const ACTIVE_LEVEL: f32 = 0.03;
const TEACH_STEP: f32 = 0.5;

struct Syllable {
    f0: f32,
    f1: f32,
    f2: f32,
    secs: f32,
}

struct Stimulus {
    frames: Vec<[f32; INPUT_NEURONS]>,
    /// True while a word sounds or within the response tail afterwards.
    heard: Vec<bool>,
}

fn vocabulary() -> Vec<Vec<Syllable>> {
    let mut rng = Rng::new(0xE16_115);
    (0..VOCAB)
        .map(|_| {
            (0..1 + rng.below(4))
                .map(|_| Syllable {
                    f0: 100.0 + rng.f32() * 120.0,
                    f1: 300.0 + rng.f32() * 500.0,
                    f2: 900.0 + rng.f32() * 1500.0,
                    secs: 0.10 + rng.f32() * 0.12,
                })
                .collect()
        })
        .collect()
}

fn formant(f: f32, center: f32, bw: f32) -> f32 {
    1.0 / (1.0 + ((f - center) / bw).powi(2))
}

fn synth_syllable(out: &mut Vec<f32>, syl: &Syllable, pitch_scale: f32, phase: &mut f32) {
    let sr = SAMPLE_RATE as f32;
    let f0 = syl.f0 * pitch_scale;
    let harmonics: Vec<(f32, f32)> = (1..)
        .map(|h| h as f32 * f0)
        .take_while(|&f| f < 4000.0)
        .map(|f| (f, formant(f, syl.f1, 120.0) + 0.7 * formant(f, syl.f2, 250.0)))
        .collect();
    let n = (syl.secs * sr) as usize;
    for i in 0..n {
        let env = (std::f32::consts::PI * i as f32 / n as f32).sin();
        let mut s = 0.0;
        for (k, (_, amp)) in harmonics.iter().enumerate() {
            s += amp * ((*phase * (k + 1) as f32) * std::f32::consts::TAU).sin();
        }
        *phase = (*phase + f0 / sr).fract();
        out.push(0.12 * env * s);
    }
}

fn build_stimulus(seed: u64) -> Stimulus {
    let mut rng = Rng::new(seed);
    let vocab = vocabulary();
    let sr = SAMPLE_RATE as usize;
    let hop = sr / BRAIN_TICK_HZ as usize;
    let total = (EPISODE_SECS * sr as f32) as usize / hop * hop;

    let mut samples: Vec<f32> = Vec::with_capacity(total);
    let mut word_spans: Vec<(usize, usize)> = Vec::new();
    // Start with a bit of silence.
    samples.resize(sr / 2, 0.0);
    while samples.len() < total.saturating_sub(sr) {
        let word = &vocab[rng.below(VOCAB)];
        let pitch = 0.9 + rng.f32() * 0.2;
        let start = samples.len();
        let mut phase = 0.0;
        for syl in word {
            synth_syllable(&mut samples, syl, pitch, &mut phase);
            samples.resize(samples.len() + sr / 40, 0.0); // short consonant gap
        }
        word_spans.push((start, samples.len()));
        let gap = (0.6 + rng.f32() * 1.0) * sr as f32;
        samples.resize(samples.len() + gap as usize, 0.0);
    }
    samples.resize(total, 0.0);
    for s in &mut samples {
        *s += 1e-5 * rng.signed(); // faint background noise
    }

    let ticks = total / hop;
    let mut heard = vec![false; ticks];
    for (a, b) in word_spans {
        let (ta, tb) = (a / hop, (b / hop + RESPONSE_TAIL_TICKS).min(ticks));
        heard[ta..tb].iter_mut().for_each(|h| *h = true);
    }

    let mut enc = Encoder::new(SAMPLE_RATE);
    let frames = (0..ticks)
        .map(|t| {
            enc.push_samples(&samples[t * hop..(t + 1) * hop]);
            enc.encode()
        })
        .collect();
    Stimulus { frames, heard }
}

fn stimuli() -> &'static Vec<Stimulus> {
    static CACHE: OnceLock<Vec<Stimulus>> = OnceLock::new();
    CACHE.get_or_init(|| (0..STIMULI as u64).map(|i| build_stimulus(1000 + i)).collect())
}

/// Per-episode measurements, kept separate from the score so tests can inspect them.
#[derive(Debug, Default)]
pub struct Report {
    pub respond_rate: f32,
    pub false_rate: f32,
    pub contrast: f32,
    pub active_fraction: f32,
}

impl Report {
    pub fn score(&self) -> f32 {
        let mut score = self.respond_rate - 1.5 * self.false_rate + 4.0 * self.contrast.clamp(-0.25, 0.25);
        if self.active_fraction > 0.7 {
            score -= (self.active_fraction - 0.7) / 0.3; // always noisy
        }
        if self.active_fraction < 0.02 {
            score -= 0.5 * (0.02 - self.active_fraction) / 0.02; // (nearly) always silent
        }
        score
    }
}

pub fn run_episode(sim: &mut Simulation, stimulus_index: usize) -> Report {
    let st = &stimuli()[stimulus_index % STIMULI];
    let decay = (-SIM_DT_MS / DOPAMINE_TAU_MS).exp();
    let mut da = 0.0f32;
    let (mut heard_n, mut heard_act, mut heard_sum) = (0usize, 0usize, 0.0f32);
    let (mut quiet_n, mut quiet_act, mut quiet_sum) = (0usize, 0usize, 0.0f32);

    for (frame, &heard) in st.frames.iter().zip(&st.heard) {
        sim.step(frame, da);
        da *= decay;
        let level = sim.outputs().iter().sum::<f32>() / OUTPUT_NEURONS as f32;
        let active = level > ACTIVE_LEVEL;
        if heard {
            heard_n += 1;
            heard_act += active as usize;
            heard_sum += level;
        } else {
            quiet_n += 1;
            quiet_act += active as usize;
            quiet_sum += level;
        }
        if active {
            let step = if heard { TEACH_STEP } else { -TEACH_STEP };
            da = (da + step).clamp(-10.0, 10.0);
        }
    }

    let frac = |a: usize, n: usize| a as f32 / n.max(1) as f32;
    Report {
        respond_rate: frac(heard_act, heard_n),
        false_rate: frac(quiet_act, quiet_n),
        contrast: heard_sum / heard_n.max(1) as f32 - quiet_sum / quiet_n.max(1) as f32,
        active_fraction: frac(heard_act + quiet_act, heard_n + quiet_n),
    }
}

pub fn episode(sim: &mut Simulation, seed: u64) -> f32 {
    run_episode(sim, (seed % STIMULI as u64) as usize).score()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stimulus_has_speech_and_silence() {
        let st = &stimuli()[0];
        let heard = st.heard.iter().filter(|h| **h).count();
        assert!(heard > 100 && heard < st.heard.len() - 100, "heard {heard}/{}", st.heard.len());
        let loud: f32 = st.frames.iter().map(|f| f.iter().sum::<f32>()).sum();
        assert!(loud > 0.0);
    }

    #[test]
    fn episode_runs_and_scores_are_finite() {
        let mut sim = Simulation::new(1, true);
        let r = run_episode(&mut sim, 0);
        println!("{r:?} score {}", r.score());
        assert!(r.score().is_finite());
    }

    #[test]
    fn degenerate_behaviour_scores_badly() {
        let always = Report { respond_rate: 1.0, false_rate: 1.0, contrast: 0.0, active_fraction: 1.0 };
        let silent = Report::default();
        let good = Report { respond_rate: 0.8, false_rate: 0.1, contrast: 0.1, active_fraction: 0.4 };
        assert!(good.score() > always.score() && good.score() > silent.score());
    }
}
