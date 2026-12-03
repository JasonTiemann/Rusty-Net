use crate::brain::neuron::dendrite::Dendrite;
use crate::constants::{
    BASELINE_REGRESSION_SPEED, 
	POTENTIAL_DENDRITE_ACCEPT_THRESHOLD, 
	TOTAL_NEURONS, 
	TRIGGER_THRESHOLD, 
	DOPAMINE_THRESHOLD
};

pub struct LearningNeuron{
    pub dendrites: Vec<Dendrite>,
    pub potential_dendrites: Vec<Dendrite>,
    pub value: f32,
	pub learning: bool,
}

impl LearningNeuron{
    pub fn new(dendrite_targets: &Vec<usize>, learning: Option<bool>) -> Self{
        let mut dendrites = (0..TOTAL_NEURONS).map(|dt| Dendrite::new(dt, true)).collect::<Vec<Dendrite>>();
		let potential_dendrites = dendrites.extract_if(.., |d| !dendrite_targets.contains(&d.target)).collect::<Vec<Dendrite>>();
        dendrites.iter_mut().for_each(|d| d.correlation = Some(1.0));
		Self{
            dendrites,
            potential_dendrites,
            value: 0.0,
			learning: learning.unwrap_or(true),
        }
    }


	fn reorg_dendrites(&mut self) {
		// Downgrade weak dendrites
        let downgraded_dendrites: Vec<Dendrite> = self.dendrites.extract_if(.., |d| {
			if let Some(correlation) = d.correlation {
				correlation < POTENTIAL_DENDRITE_ACCEPT_THRESHOLD && correlation > -POTENTIAL_DENDRITE_ACCEPT_THRESHOLD
			} else {
				false
			}
        }).collect();

        // Upgrade strong dendrites
        let upgraded_dendrites: Vec<Dendrite> = self.potential_dendrites.extract_if(.., |d| {
			if let Some(correlation) = d.correlation {
				correlation > POTENTIAL_DENDRITE_ACCEPT_THRESHOLD || correlation < -POTENTIAL_DENDRITE_ACCEPT_THRESHOLD
			} else {
				false
			}
        }).collect();

        // Place moved dendrites
        self.dendrites.extend(upgraded_dendrites);
        self.potential_dendrites.extend(downgraded_dendrites);
	}

	pub fn learn(&mut self, is_active: bool, prior_activations: &[bool;TOTAL_NEURONS], dopamine: f32){
		// Adjust correlations
		for dendrite in &mut self.dendrites{
			dendrite.adjust_correlation(prior_activations, is_active);
		}
		for dendrite in &mut self.potential_dendrites{
			dendrite.adjust_correlation(prior_activations, is_active);
		}

		if dopamine > DOPAMINE_THRESHOLD || dopamine < -DOPAMINE_THRESHOLD {
			for dendrite in &mut self.dendrites{
				dendrite.dopamine_adjust(dopamine, prior_activations);
			}
			
			self.reorg_dendrites();
		}
	}


    pub fn activate(&mut self, prior_activations: &[bool;TOTAL_NEURONS], dopamine: f32) -> bool {
        // Gather inputs
        for dendrite in &self.dendrites{
            self.value += dendrite.get_output(prior_activations);
        }
		let active = self.value >= TRIGGER_THRESHOLD;

		if self.learning {
			self.learn(active, prior_activations, dopamine);
		}

		// Determine output and regress to mean
        if active { self.value = 0.0; }
        self.value *= 1.0 - BASELINE_REGRESSION_SPEED;

		active
    }



	pub fn mutate(&mut self){
		for dendrite in &mut self.dendrites{
			dendrite.mutate();
		}
		for dendrite in &mut self.potential_dendrites{
			dendrite.mutate();
		}
	}

	pub fn mate(n1: &LearningNeuron, n2: &LearningNeuron) -> LearningNeuron{
		let mut dendrites = n1.dendrites.clone();
		dendrites.extend(n2.dendrites.clone());
		LearningNeuron{
			dendrites,
			potential_dendrites: Vec::new(),
			value: 0.0,
			learning: n1.learning || n2.learning,
		}
	}
}