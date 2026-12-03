use rand::RngExt;

use crate::constants::{INPUT_NEURONS, INPUT_NEURON_BASE_THRESHOLD, THRESHOLD_MUTATION_RANGE};
use rand::prelude::IndexedRandom;

pub struct InputNeuron{
    pub threshold: f32,
    pub position: usize,
}

impl InputNeuron{
    pub fn new(position: usize) -> Self{
        Self{
            threshold: INPUT_NEURON_BASE_THRESHOLD,
            position,
        }
    }

    pub fn activate(&self, input_values: [f32; INPUT_NEURONS]) -> bool {
        input_values[self.position] >= self.threshold
    }

    pub fn mutate(&mut self){
        self.threshold += rand::rng().random_range(-THRESHOLD_MUTATION_RANGE..THRESHOLD_MUTATION_RANGE).clamp(0.0, 1.0);
    }

	pub fn mate(n1: &InputNeuron, n2: &InputNeuron) -> InputNeuron{
		if n1.position != n2.position{
			panic!("Cannot mate input neurons with different positions");
		}
		
		let mut rng = rand::rng();

		let threshold: f32;
		if rng.random_range(0.0..1.0) < 0.5 {
			threshold = (n1.threshold + n2.threshold) / 2.0;
		} else {
			threshold = *[n1.threshold, n2.threshold].choose(&mut rng).unwrap();
		}
		
		InputNeuron{
			threshold,
			position: n1.position,
		}
	}
}