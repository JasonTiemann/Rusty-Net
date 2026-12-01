
pub const TRIGGER_THRESHOLD: f32 = 3.0;
pub const INPUT_NEURON_BASE_THRESHOLD: f32 = 0.5;
pub const BASELINE_REGRESSION_SPEED: f32 = 0.1;

pub const THRESHOLD_MUTATION_RANGE: f32 = 0.1;

pub const STARTING_DENDRITE_COUNT: usize = 8;
pub const DENDRITE_STRENGTHEN_FACTOR: f32 = 0.1;
pub const DENDRITE_GEN_STRENGTH: f32 = 1.0;
pub const DENDRITE_MAX_STRENGTH: f32 = 5.0;
pub const DENDRITE_STRENGTH_MUTATION_RANGE: f32 = 0.1;
pub const POTENTIAL_DENDRITE_ACCEPT_THRESHOLD: f32 = 0.5;
pub const DENDRITE_CORRELATION_DECAY: f32 = 0.00001;


/// How strongly dopamine changes an active dendrite's strength per tick.
pub const DOPAMINE_LEARNING_RATE: f32 = 0.01;
pub const DOPAMINE_MULTI: f32 = 10.0;
pub const DOPAMINE_REGRESS_RATE: f32 = 0.001;
pub const DOPAMINE_THRESHOLD: f32 = 1.0;