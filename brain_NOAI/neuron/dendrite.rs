use rand::RngExt;

use crate::constants::{
    DENDRITE_CORRELATION_DECAY, DENDRITE_GEN_STRENGTH, DENDRITE_MAX_STRENGTH, DENDRITE_STRENGTH_MUTATION_RANGE, DENDRITE_STRENGTHEN_FACTOR, DOPAMINE_LEARNING_RATE, TOTAL_NEURONS,
};

#[derive(Clone)]
pub struct Dendrite {
    pub target: usize,
    pub strength: f32,
    pub correlation: Option<f32>,
}

impl Dendrite {
    pub fn new(target: usize, is_learning: bool) -> Self {
        Self {
            target,
            strength: DENDRITE_GEN_STRENGTH,
            correlation: if is_learning { Some(0.0) } else { None },
        }
    }

    pub fn adjust_correlation(&mut self, last_fire: &[bool; TOTAL_NEURONS], self_fire: bool) {
        if let Some(correlation) = &mut self.correlation {
            *correlation *= 1.0 - DENDRITE_CORRELATION_DECAY;

			if !self_fire {
				return;
			}

			if last_fire[self.target] {
				*correlation += DENDRITE_STRENGTHEN_FACTOR;
				*correlation = (*correlation).clamp(0.0, 1.0);
			} 
        }
    }

    /// Dopamine only changes dendrites that actually carried a signal this tick
    /// (their target neuron was firing), so unrelated dendrites aren't rewarded or punished.
    pub fn dopamine_adjust(&mut self, dopamine: f32, last_fire: &[bool; TOTAL_NEURONS]) {
        if !last_fire[self.target] {
            return;
        }
        if let Some(correlation) = self.correlation {
            self.strength += dopamine * correlation * DOPAMINE_LEARNING_RATE;
            self.strength = self.strength.clamp(-DENDRITE_MAX_STRENGTH, DENDRITE_MAX_STRENGTH);
        }
    }

    pub fn get_output(&self, last_fire: &[bool; TOTAL_NEURONS]) -> f32 {
        if last_fire[self.target] {
            return self.strength;
        }

        0.0
    }

	pub fn mutate(&mut self){
		self.strength += rand::rng().random_range(-DENDRITE_STRENGTH_MUTATION_RANGE..DENDRITE_STRENGTH_MUTATION_RANGE).clamp(0.0, 1.0);
		self.strength = self.strength.clamp(0.0, 1.0);
	}
}
