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
/// Hidden neurons between the input bands and the output oscillators. Bigger = more capacity, slower.
pub const HIDDEN_NEURONS: usize = 1024;
pub const TOTAL_NEURONS: usize = INPUT_NEURONS + HIDDEN_NEURONS + OUTPUT_NEURONS;
/// Denser starting wiring than the shared default, since the net is much larger.
pub const STARTING_DENDRITE_COUNT: usize = 16;
/// Weaker starting synapses: with this many recurrent connections the shared default reverberates
/// (noisy even in silence); at 0.5 the net is dead. 0.7 starts sparse but responsive.
pub const DENDRITE_GEN_STRENGTH: f32 = 0.7;
