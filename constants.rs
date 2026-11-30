// Game Constants
pub const VISION_RAYS: usize = 5;
pub const FEELER_COUNT: usize = 4;

// Net Constants
pub const INPUT_NEURONS: usize = VISION_RAYS * 2 + FEELER_COUNT * 3;
// pub const INPUT_NEURONS: usize = 2;
pub const OUTPUT_NEURONS: usize = 4;
pub const TOTAL_NEURONS: usize = 128;

pub const OUTPUT_SAMPLE: usize = 4;

pub const TRIGGER_THRESHOLD: f32 = 5.0;
pub const INPUT_NEURON_BASE_THRESHOLD: f32 = 0.5;
pub const BASELINE_REGRESSION_SPEED: f32 = 0.1;

pub const STARTING_DENDRITE_COUNT: usize = 6;
pub const DENDRITE_STRENGTHEN_FACTOR: f32 = 0.1;
pub const DENDRITE_GEN_STRENGTH: f32 = 1.0;
pub const DENDRITE_MAX_STRENGTH: f32 = 5.0;
pub const POTENTIAL_DENDRITE_ACCEPT_THRESHOLD: f32 = 0.5;
pub const DENDRITE_CORRELATION_DECAY: f32 = 0.00001;

pub const DOPAMINE_MULTI: f32 = 10.0;
pub const DOPAMINE_REGRESS_RATE: f32 = 0.001;
pub const DOPAMINE_THRESHOLD: f32 = 1.0;

pub const NEURON_HISTORY_LENGTH: usize = 50;




// Game world constants
pub const ARENA_WIDTH: f32 = 960.0;
pub const ARENA_HEIGHT: f32 = 640.0;
pub const AGENT_RADIUS: f32 = 18.0;
pub const FOOD_RADIUS: f32 = 10.0;
pub const ENEMY_RADIUS: f32 = 14.0;
pub const VISION_RANGE: f32 = 240.0;
pub const VISION_FOV_RAD: f32 = 1.6; // ~92 degrees total field of view
pub const FEELER_LENGTH: f32 = 42.0;
pub const FOOD_COUNT: usize = 14;
pub const ENEMY_COUNT: usize = 6;
