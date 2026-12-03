// Output side: output-neuron spikes are smoothed into amplitudes (`SpikeEnvelope`, once per brain
// tick), and an oscillator bank (`Synth`, once per audio sample) renders one sine per output neuron
// at the matching band's center frequency. Amplitudes glide per sample to avoid clicks, and the
// mix goes through a master gain and a tanh soft limiter.
use crate::audio_encoder::band_center;
use crate::constants::{
    MASTER_GAIN, OUTPUT_NEURONS, SYNTH_ENV_ATTACK, SYNTH_ENV_RELEASE, SYNTH_OSC_AMPLITUDE,
};

/// Leaky integrator turning binary spikes into 0..1 amplitudes.
pub struct SpikeEnvelope {
    level: [f32; OUTPUT_NEURONS],
}

impl SpikeEnvelope {
    pub fn new() -> Self {
        Self {
            level: [0.0; OUTPUT_NEURONS],
        }
    }

    pub fn update(&mut self, spikes: &[f32; OUTPUT_NEURONS]) -> [f32; OUTPUT_NEURONS] {
        for (level, &spike) in self.level.iter_mut().zip(spikes) {
            // `spike` is a firing-rate trace in 0..1 from the brain.
            let rate = if spike > *level {
                SYNTH_ENV_ATTACK
            } else {
                SYNTH_ENV_RELEASE
            };
            *level += (spike - *level) * rate;
        }
        self.level
    }
}

pub struct Synth {
    phase: [f32; OUTPUT_NEURONS],
    phase_step: [f32; OUTPUT_NEURONS],
    amp: [f32; OUTPUT_NEURONS],
    /// One-pole coefficient for the per-sample amplitude glide (~5 ms).
    glide: f32,
}

impl Synth {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            phase: [0.0; OUTPUT_NEURONS],
            phase_step: std::array::from_fn(|i| band_center(i) / sample_rate),
            amp: [0.0; OUTPUT_NEURONS],
            glide: 1.0 - (-1.0 / (0.005 * sample_rate)).exp(),
        }
    }

    /// Render one mono sample given the current per-oscillator target amplitudes (0..1).
    pub fn next_sample(&mut self, targets: &[f32; OUTPUT_NEURONS]) -> f32 {
        let mut mix = 0.0;
        for i in 0..OUTPUT_NEURONS {
            self.amp[i] += (targets[i].clamp(0.0, 1.0) - self.amp[i]) * self.glide;
            mix += (self.phase[i] * std::f32::consts::TAU).sin() * self.amp[i];
            self.phase[i] += self.phase_step[i];
            if self.phase[i] >= 1.0 {
                self.phase[i] -= 1.0;
            }
        }
        (mix * SYNTH_OSC_AMPLITUDE * MASTER_GAIN).tanh()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelope_rises_on_spikes_and_decays_after() {
        let mut env = SpikeEnvelope::new();
        let mut on = [0.0; OUTPUT_NEURONS];
        on[3] = 1.0;
        let mut last = 0.0;
        for _ in 0..10 {
            let level = env.update(&on)[3];
            assert!(level > last && level <= 1.0);
            last = level;
        }
        assert_eq!(env.update(&on)[4], 0.0);
        let off = [0.0; OUTPUT_NEURONS];
        let decayed = env.update(&off)[3];
        assert!(decayed < last && decayed > 0.0);
    }

    #[test]
    fn synth_is_silent_with_zero_targets() {
        let mut synth = Synth::new(48_000.0);
        let zero = [0.0; OUTPUT_NEURONS];
        assert!((0..1000).all(|_| synth.next_sample(&zero) == 0.0));
    }

    #[test]
    fn synth_output_is_finite_bounded_and_audible() {
        let mut synth = Synth::new(48_000.0);
        let full = [1.0; OUTPUT_NEURONS];
        let samples: Vec<f32> = (0..48_000).map(|_| synth.next_sample(&full)).collect();
        assert!(samples.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        assert!(samples.iter().any(|s| s.abs() > 0.01));
    }
}
