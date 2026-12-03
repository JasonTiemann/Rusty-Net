// Constants shared by every binary. All time-like values are expressed in simulated milliseconds and
// converted to per-tick factors with `exp(-SIM_DT_MS / tau)`, so behaviour doesn't depend on how fast
// the host happens to tick the brain.

/// Simulated milliseconds per brain tick.
pub const SIM_DT_MS: f32 = 1.0;

// ---- Neuron model (leaky integrate-and-fire) ----
pub const MEMBRANE_TAU_MS: f32 = 10.0;
pub const REFRACTORY_MS: f32 = 2.0;
/// Membrane potential after a spike (below rest, which is 0).
pub const V_RESET: f32 = -0.5;
/// Hard floor on the membrane potential.
pub const V_MIN: f32 = -2.0;
/// Background membrane noise: uniform in +/- this amount each tick.
pub const NOISE_AMPLITUDE: f32 = 0.4;
pub const TRIGGER_THRESHOLD: f32 = 3.0;
pub const THRESHOLD_MIN: f32 = 1.0;
pub const THRESHOLD_MAX: f32 = 8.0;
pub const THRESHOLD_MUTATION_RANGE: f32 = 0.1;

// ---- Homeostasis ----
/// Target firing probability per tick (~20 Hz at 1 ms ticks).
pub const TARGET_FIRING_PROB: f32 = 0.02;
pub const RATE_TAU_MS: f32 = 5000.0;
/// Threshold change per tick per unit of (rate - target).
pub const THRESHOLD_ADAPT_RATE: f32 = 0.001;

// ---- Input / output coding ----
/// Spike probability per tick of an input neuron at input value 1.0 (Poisson coding).
pub const INPUT_MAX_SPIKE_PROB: f32 = 0.3;
/// Outputs are leaky firing-rate traces with this time constant, scaled and clamped to 0..1.
pub const OUTPUT_RATE_TAU_MS: f32 = 10.0;
pub const OUTPUT_RATE_GAIN: f32 = 3.0;

// ---- Wiring ----
pub const STARTING_DENDRITE_COUNT: usize = 8;
/// Target share of initial synapses that come from input neurons (see `Genome::random`).
pub const INPUT_WIRING_SHARE: f32 = 0.25;
/// Max incoming / outgoing synapses per neuron (preallocated).
pub const IN_CAP: usize = 32;
pub const OUT_CAP: usize = 64;
/// Synaptic delay range in simulated ms (at least one tick).
pub const MAX_DELAY_MS: f32 = 8.0;
pub const INHIBITORY_FRACTION: f32 = 0.2;
/// Inhibitory synapses start this much stronger so 20% inhibitory neurons balance 80% excitatory.
pub const INHIBITORY_GAIN: f32 = 4.0;

// ---- Synapses ----
pub const DENDRITE_GEN_STRENGTH: f32 = 1.0;
pub const DENDRITE_MAX_STRENGTH: f32 = 5.0;
pub const DENDRITE_STRENGTH_MUTATION_RANGE: f32 = 0.1;
/// Strength of a freshly promoted / grown synapse (deliberately below `DENDRITE_GEN_STRENGTH`).
pub const PROMOTED_STRENGTH: f32 = 0.5;
pub const PRUNE_WEIGHT: f32 = 0.05;

// ---- Plasticity: STDP-shaped eligibility + dopamine (three-factor rule) ----
pub const TRACE_TAU_MS: f32 = 20.0;
pub const ELIG_TAU_MS: f32 = 500.0;
pub const STDP_A_PLUS: f32 = 0.5;
pub const STDP_A_MINUS: f32 = 0.25;
pub const ELIG_MAX: f32 = 2.0;
/// dw = LR * dopamine * eligibility, per tick.
pub const DOPAMINE_LEARNING_RATE: f32 = 0.0005;
/// Dopamine below this magnitude doesn't trigger a weight update pass.
pub const DOPAMINE_THRESHOLD: f32 = 0.5;

// ---- Dopamine (phasic, reward-prediction-error flavoured) ----
pub const DOPAMINE_MULTI: f32 = 10.0;
pub const DOPAMINE_TAU_MS: f32 = 100.0;
/// Expected-reward estimate: moves by this fraction toward each reward, decays with the tau below.
pub const REWARD_EXPECT_LR: f32 = 0.3;
pub const REWARD_EXPECT_TAU_MS: f32 = 3000.0;
/// A fully predicted reward still delivers at least this fraction of its size.
pub const MIN_REWARD_FRACTION: f32 = 0.1;

// ---- Candidate pool (structural plasticity) ----
pub const CAND_POOL: usize = 16;
pub const CAND_TAU_MS: f32 = 5000.0;
pub const CAND_LTP: f32 = 0.1;
pub const CAND_LTD: f32 = 0.02;
/// Presynaptic trace must exceed this for a post spike to count as "pre then post".
pub const CAND_TRACE_MIN: f32 = 0.5;
/// Postsynaptic trace must be below this for a lone pre spike to count as "pre without post".
pub const CAND_POST_QUIET: f32 = 0.1;
pub const PROMOTE_THRESHOLD: f32 = 0.5;
pub const MAINTENANCE_INTERVAL: u32 = 200;
pub const MAX_PROMOTIONS_PER_PASS: usize = 1;
pub const GROW_PROB: f32 = 0.05;
/// Promotion is only allowed while the slow reward trace is above this.
pub const PROMOTE_DOPAMINE_GATE: f32 = 0.2;
pub const REWARD_TRACE_TAU_MS: f32 = 1000.0;

// ---- Bounded adaptation (keeps long runs from drifting away from the evolved behaviour) ----
/// Adaptive thresholds stay within these factors of the genome's threshold.
pub const HOMEOSTASIS_MIN_FACTOR: f32 = 0.75;
pub const HOMEOSTASIS_MAX_FACTOR: f32 = 1.5;
/// Learned weights stay within these factors of their inherited strength.
pub const LEARNED_WEIGHT_MIN_FACTOR: f32 = 0.3;
pub const LEARNED_WEIGHT_MAX_FACTOR: f32 = 3.0;
/// Max synapses a neuron may gain on top of its inherited wiring during its lifetime.
pub const MAX_EXTRA_SYNAPSES: usize = 3;
