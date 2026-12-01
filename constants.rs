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



/// How strongly dopamine changes an active dendrite's strength per tick.
pub const DOPAMINE_LEARNING_RATE: f32 = 0.01;
pub const DOPAMINE_MULTI: f32 = 10.0;
pub const DOPAMINE_REGRESS_RATE: f32 = 0.001;
pub const DOPAMINE_THRESHOLD: f32 = 1.0;




