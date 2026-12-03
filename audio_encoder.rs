// "Cochlea": turns the most recent window of mic samples into log-spaced band energies (0..1),
// one per input neuron. A running peak acts as automatic gain control so quiet and loud rooms
// both produce a usable spread of values around the input neurons' 0.5 firing threshold.
use crate::constants::{
    AUDIO_BANDS, ENCODER_PEAK_DECAY, ENCODER_RANGE_DB, FFT_SIZE, INPUT_NEURONS, MAX_FREQ_HZ,
    MIN_FREQ_HZ,
};
use realfft::num_complex::Complex;
use realfft::{RealFftPlanner, RealToComplex};
use std::sync::Arc;

/// Magnitudes below this (relative to full scale) never count as signal.
const PEAK_FLOOR: f32 = 0.01;

/// Frequency range `(low, high)` in Hz of each band, log spaced.
pub fn band_range(band: usize) -> (f32, f32) {
    let ratio = MAX_FREQ_HZ / MIN_FREQ_HZ;
    let edge = |k: usize| MIN_FREQ_HZ * ratio.powf(k as f32 / AUDIO_BANDS as f32);
    (edge(band), edge(band + 1))
}

/// Geometric center frequency of each band; the synth uses the same values for its oscillators.
pub fn band_center(band: usize) -> f32 {
    let (lo, hi) = band_range(band);
    (lo * hi).sqrt()
}

pub struct Encoder {
    fft: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
    /// Most recent `FFT_SIZE` samples, oldest first.
    history: Vec<f32>,
    time_buf: Vec<f32>,
    spectrum: Vec<Complex<f32>>,
    /// Inclusive-exclusive FFT bin range for each band.
    bins: [(usize, usize); AUDIO_BANDS],
    peak: f32,
}

impl Encoder {
    pub fn new(sample_rate: u32) -> Self {
        let fft = RealFftPlanner::<f32>::new().plan_fft_forward(FFT_SIZE);
        let window = (0..FFT_SIZE)
            .map(|i| {
                0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / (FFT_SIZE as f32 - 1.0)).cos()
            })
            .collect();

        let max_bin = FFT_SIZE / 2;
        let bin_hz = sample_rate as f32 / FFT_SIZE as f32;
        let bins = std::array::from_fn(|b| {
            let (lo, hi) = band_range(b);
            let start = ((lo / bin_hz).round() as usize).min(max_bin - 1);
            let end = ((hi / bin_hz).round() as usize).clamp(start + 1, max_bin);
            (start, end)
        });

        Self {
            spectrum: fft.make_output_vec(),
            fft,
            window,
            history: vec![0.0; FFT_SIZE],
            time_buf: vec![0.0; FFT_SIZE],
            bins,
            peak: PEAK_FLOOR,
        }
    }

    /// Append freshly captured mono samples to the sliding analysis window.
    pub fn push_samples(&mut self, samples: &[f32]) {
        if samples.len() >= FFT_SIZE {
            self.history.copy_from_slice(&samples[samples.len() - FFT_SIZE..]);
        } else if !samples.is_empty() {
            self.history.rotate_left(samples.len());
            let start = FFT_SIZE - samples.len();
            self.history[start..].copy_from_slice(samples);
        }
    }

    /// Analyze the current window and return one 0..1 value per input neuron.
    pub fn encode(&mut self) -> [f32; INPUT_NEURONS] {
        for ((out, s), w) in self.time_buf.iter_mut().zip(&self.history).zip(&self.window) {
            *out = s * w;
        }
        // Cannot fail: buffer lengths come from the planner itself.
        let _ = self.fft.process(&mut self.time_buf, &mut self.spectrum);

        // Scale so a full-scale sine has magnitude ~1 (Hann coherent gain is 0.5).
        let scale = 4.0 / FFT_SIZE as f32;
        let mut mags = [0.0_f32; AUDIO_BANDS];
        for (mag, &(start, end)) in mags.iter_mut().zip(&self.bins) {
            let sum: f32 = self.spectrum[start..end].iter().map(|c| c.norm()).sum();
            *mag = sum / (end - start) as f32 * scale;
        }

        let frame_max = mags.iter().cloned().fold(0.0_f32, f32::max);
        self.peak = (self.peak * ENCODER_PEAK_DECAY).max(frame_max).max(PEAK_FLOOR);

        mags.map(|m| {
            let db = 20.0 * (m.max(1e-9) / self.peak).log10();
            // Squared knee: faint bands stay (nearly) silent now that inputs are rate-coded.
            let v = (1.0 + db / ENCODER_RANGE_DB).clamp(0.0, 1.0);
            v * v
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(freq: f32, sample_rate: f32, len: usize) -> Vec<f32> {
        (0..len)
            .map(|i| 0.5 * (2.0 * std::f32::consts::PI * freq * i as f32 / sample_rate).sin())
            .collect()
    }

    #[test]
    fn sine_lights_up_its_band() {
        let sr = 48_000;
        let target = 10;
        let mut enc = Encoder::new(sr);
        enc.push_samples(&sine(band_center(target), sr as f32, FFT_SIZE));
        let out = enc.encode();

        let best = out
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
            .unwrap()
            .0;
        assert!(best.abs_diff(target) <= 1, "peak band {best}, expected ~{target}");
        assert!(out[best] > 0.9);
        assert!(out[(target + 12) % AUDIO_BANDS] < 0.5, "far bands should stay quiet");
    }

    #[test]
    fn silence_is_quiet_and_finite() {
        let mut enc = Encoder::new(44_100);
        enc.push_samples(&vec![0.0; 300]);
        let out = enc.encode();
        assert!(out.iter().all(|v| v.is_finite() && *v == 0.0));
    }
}
