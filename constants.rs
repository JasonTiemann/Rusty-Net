// Game Constants
pub const VISION_RAYS: usize = 5;
pub const FEELER_COUNT: usize = 4;

// Net Constants
// Extra inputs: hunger (1) + smell food/enemy (2)
pub const EXTRA_INPUTS: usize = 3;
pub const INPUT_NEURONS: usize = VISION_RAYS * 2 + FEELER_COUNT * 3 + EXTRA_INPUTS;
// pub const INPUT_NEURONS: usize = 2;
pub const OUTPUT_NEURONS: usize = 4;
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

/// How strongly dopamine changes an active dendrite's strength per tick.
pub const DOPAMINE_LEARNING_RATE: f32 = 0.01;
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

/// Distance (world units) within which food/enemies can be smelled.
pub const SMELL_RANGE: f32 = 160.0;
/// Seconds without food at which the hunger input saturates at 1.0.
pub const HUNGER_INPUT_MAX_SECS: f32 = 30.0;

/// Dopamine lost per second while the agent goes without eating.
pub const HUNGER_DOPAMINE_DRAIN_PER_SEC: f32 = 0.1;
pub const FOOD_DOPAMINE_BONUS: f32 = 10.0;
pub const OUTPUT_SENSITIVITY: f32 = 0.25;