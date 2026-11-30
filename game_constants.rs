pub const VISION_RAYS: usize = 5;
pub const FEELER_COUNT: usize = 4;

// 5 vision rays * 2 (food, enemy) + 4 feelers * 3 (food, enemy, wall) = 22 inputs
pub const INPUT_NEURONS: usize = VISION_RAYS * 2 + FEELER_COUNT * 3;

// 4-bit movement output: [forward, backward, turn_left, turn_right]
pub const OUTPUT_NEURONS: usize = 4;

pub const OUTPUT_SAMPLE: usize = 4;
pub const STARTING_DENDRITE_COUNT: usize = 6;
pub const TOTAL_NEURONS: usize = 128;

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
