// Constants for the audio trial binary. `audio_main.rs` mounts this file as `crate::constants`,
// so the shared `brain` module picks up these values instead of the game's.
#![allow(dead_code)]

#[path = "shared_constants.rs"]
mod shared_constants;
pub use shared_constants::*;


// ---- Audio ----
/// Number of frequency bands (input neurons) and oscillators (output neurons).
pub const AUDIO_BANDS: usize = 32;
/// FFT window length in samples.
pub const FFT_SIZE: usize = 1024;
/// Brain ticks per second; the encoder produces one frame per tick.
pub const BRAIN_TICK_HZ: f32 = 100.0;
/// Lowest / highest band edge in Hz (log spaced between them).
pub const MIN_FREQ_HZ: f32 = 80.0;
pub const MAX_FREQ_HZ: f32 = 8000.0;
/// Dynamic range (dB below the running peak) mapped onto 0..1 by the encoder.
pub const ENCODER_RANGE_DB: f32 = 40.0;
/// Per-frame decay of the encoder's running peak (automatic gain control).
pub const ENCODER_PEAK_DECAY: f32 = 0.995;

/// Leaky-integrator smoothing of output spikes into amplitudes (per brain tick).
pub const SYNTH_ENV_ATTACK: f32 = 0.35;
pub const SYNTH_ENV_RELEASE: f32 = 0.08;
/// Amplitude of a single oscillator at full envelope.
pub const SYNTH_OSC_AMPLITUDE: f32 = 0.08;
/// Master output gain (kept low by default; use headphones to avoid feedback).
pub const MASTER_GAIN: f32 = 0.5;

// ---- Net ----
pub const INPUT_NEURONS: usize = AUDIO_BANDS;
pub const OUTPUT_NEURONS: usize = AUDIO_BANDS;
pub const TOTAL_NEURONS: usize = (INPUT_NEURONS + OUTPUT_NEURONS) * 3;

pub const TRIGGER_THRESHOLD: f32 = 3.0;
pub const INPUT_NEURON_BASE_THRESHOLD: f32 = 0.5;
pub const BASELINE_REGRESSION_SPEED: f32 = 0.1;

pub const STARTING_DENDRITE_COUNT: usize = 8;
pub const DENDRITE_STRENGTHEN_FACTOR: f32 = 0.1;
pub const DENDRITE_GEN_STRENGTH: f32 = 1.0;
pub const DENDRITE_MAX_STRENGTH: f32 = 5.0;
pub const POTENTIAL_DENDRITE_ACCEPT_THRESHOLD: f32 = 0.5;
pub const DENDRITE_CORRELATION_DECAY: f32 = 0.00001;

pub const DOPAMINE_LEARNING_RATE: f32 = 0.01;
pub const DOPAMINE_MULTI: f32 = 10.0;
pub const DOPAMINE_REGRESS_RATE: f32 = 0.001;
pub const DOPAMINE_THRESHOLD: f32 = 1.0;

pub const NEURON_HISTORY_LENGTH: usize = 50;

pub const THRESHOLD_MUTATION_RANGE: f32 = 0.1;