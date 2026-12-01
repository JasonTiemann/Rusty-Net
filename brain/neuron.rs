mod dendrite;
mod learning_neuron;
mod input_neuron;
mod base_neuron;

use base_neuron::BaseNeuron;
use learning_neuron::LearningNeuron;
use input_neuron::InputNeuron;
use dendrite::Dendrite;
use rand::seq::IteratorRandom;

use crate::constants::{
	INPUT_NEURONS, STARTING_DENDRITE_COUNT, TOTAL_NEURONS,
};


pub enum Neuron{
    Base(BaseNeuron),
    Input(InputNeuron),
    Learning(LearningNeuron),
}

impl Neuron{
    pub fn new_input(position: usize) -> Self{
        Neuron::Input(InputNeuron::new(position))
    }
    pub fn new_learning(dendrite_targets: &Vec<usize>, chromosome: usize) -> Self{
        Neuron::Learning(LearningNeuron::new(dendrite_targets, chromosome))
    }
    pub fn new_base(dendrite_targets: &Vec<usize>, chromosome: usize) -> Self{
        Neuron::Base(BaseNeuron::new(dendrite_targets, chromosome))
    }

    pub fn to_learning(self) -> Neuron{
        match self{
            Neuron::Input(n) => panic!("Cannot convert input neuron to learning neuron"),
            Neuron::Base(n) => Neuron::Learning(LearningNeuron::from_base(n)),
            Neuron::Learning(n) => Neuron::Learning(n),
        }
    }

    pub fn activate(&mut self, input_values: [f32; INPUT_NEURONS], prior_activations: &[bool;TOTAL_NEURONS], dopamine: f32) -> bool{
        match self{
            Neuron::Input(n) => n.activate(input_values),
            Neuron::Base(n) => n.activate(prior_activations),
            Neuron::Learning(n) => n.activate(prior_activations, dopamine)
        }
    }

	pub fn mutate(&mut self){
		match self{
			Neuron::Input(n) => n.mutate(),
			Neuron::Base(n) => n.mutate(),
			Neuron::Learning(n) => n.mutate(),
		}
	}

	pub fn mate_nodes<T>(node1: &T, node2: &T) -> T{
		match (node1, node2){
			(Neuron::Input(n1), Neuron::Input(n2)) => Neuron::Input(InputNeuron::mate(n1, n2)),
			(Neuron::Base(n1), Neuron::Base(n2)) => Neuron::Base(BaseNeuron::mate(n1, n2)),
			(Neuron::Learning(n1), Neuron::Learning(n2)) => Neuron::Learning(LearningNeuron::mate(n1, n2)),
			_ => panic!("Cannot mate nodes of different types"),
		}
	}
}