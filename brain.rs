// Holds all the neurons, controls the tick speed and dopamine
mod dopamine;
mod neuron;

use crate::brain::neuron::Neuron;
use crate::constants::{
    INPUT_NEURONS, OUTPUT_NEURONS, STARTING_DENDRITE_COUNT, TOTAL_NEURONS,
};
use dopamine::Dopamine;
use rand::seq::IteratorRandom;
use rand::RngExt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

#[derive(Clone)]
pub struct BrainControl {
    inputs: Arc<Mutex<[f32; INPUT_NEURONS]>>,
    outputs: Arc<Mutex<[f32; OUTPUT_NEURONS]>>,
    dopamine: Dopamine,
}
impl BrainControl {
    pub fn set_inputs(&self, v: [f32; INPUT_NEURONS]) {
        *self.inputs.lock().unwrap() = v;
    }
    pub fn set_input(&self, i: usize, v: f32) {
        self.inputs.lock().unwrap()[i] = v;
    }
    pub fn get_inputs(&self) -> [f32; INPUT_NEURONS] {
        *self.inputs.lock().unwrap()
    }

    pub fn set_outputs(&self, v: [f32; OUTPUT_NEURONS]) {
        *self.outputs.lock().unwrap() = v;
    }
    pub fn get_outputs(&self) -> [f32; OUTPUT_NEURONS] {
        *self.outputs.lock().unwrap()
    }

    pub fn nudge_input(&self, i: usize, d: f32) {
        let mut g = self.inputs.lock().unwrap();
        g[i] = (g[i] + d).clamp(0.0, 1.0);
    }

    pub fn dopamine_up(&self) {
        self.dopamine.up();
    }
    pub fn dopamine_down(&self) {
        self.dopamine.down();
    }
    pub fn dopamine_add(&self, delta: f32) {
        self.dopamine.add(delta);
    }
    pub fn dopamine_get(&self) -> f32 {
        self.dopamine.get()
    }
    pub fn step_dopamine(&self) -> f32 {
        self.dopamine.step()
    }
}

pub struct Brain {
    neurons: Option<[Neuron; TOTAL_NEURONS]>,
    control: BrainControl,
    is_running: Arc<AtomicBool>,
    handle: Option<JoinHandle<[Neuron; TOTAL_NEURONS]>>,
    last_frame: Option<[bool; TOTAL_NEURONS]>,
}

impl Brain {
    pub fn new(is_learning: bool) -> Self {
        let mut rng = rand::rng();
        let neurons: [Neuron; TOTAL_NEURONS] = std::array::from_fn(|i| {
            if i < INPUT_NEURONS {
                Neuron::new_input(i)
            } else {
                let targets = (0..i).sample(&mut rng, STARTING_DENDRITE_COUNT);

                if is_learning {
                    Neuron::new_learning(&targets)
                } else {
                    Neuron::new_base(&targets)
                }
            }
        });

        Self {
            neurons: Some(neurons),
            is_running: Arc::new(AtomicBool::new(false)),
            handle: None,
            control: BrainControl {
                inputs: Arc::new(Mutex::new([0.0; INPUT_NEURONS])),
                outputs: Arc::new(Mutex::new([0.0; OUTPUT_NEURONS])),
                dopamine: Dopamine::new(),
            },
            last_frame: None,
        }
    }

	fn step(neurons: &mut [Neuron; TOTAL_NEURONS], last_run: [bool; TOTAL_NEURONS], inputs: [f32; INPUT_NEURONS], dopamine: f32) -> [bool; TOTAL_NEURONS] {
		neurons
			.each_mut()
			.map(|n| n.activate(inputs, &last_run, dopamine))
	}

	/// Advances the brain exactly one tick (synchronously) and returns the output spikes.
	/// Do not mix with `start_async`.
	pub fn run_one_frame(&mut self, inputs: [f32; INPUT_NEURONS], dopamine: f32) -> [bool; OUTPUT_NEURONS] {
		let Some(neurons) = self.neurons.as_mut() else {
            return [false; OUTPUT_NEURONS];
        };

		let last_run = self.last_frame.unwrap_or([false; TOTAL_NEURONS]);

		let current_run = Self::step(neurons, last_run, inputs, dopamine);
		self.last_frame = Some(current_run);

		let output = current_run
			.last_chunk::<OUTPUT_NEURONS>()
			.copied()
			.unwrap_or([false; OUTPUT_NEURONS]);

		Self::resolve_opposing_outputs(output)
	}

	/// Outputs come in opposing pairs (forward/back, left/right). If both of a pair fire on the
	/// same tick they'd cancel to zero motion, so one is picked at random instead. That keeps the
	/// agent exploring (motor babbling) until the net learns to prefer one side.
	fn resolve_opposing_outputs(mut output: [bool; OUTPUT_NEURONS]) -> [bool; OUTPUT_NEURONS] {
		let mut rng = rand::rng();
		for pair in output.chunks_exact_mut(2) {
			if pair[0] && pair[1] {
				let first_wins = rng.random_bool(0.5);
				pair[0] = first_wins;
				pair[1] = !first_wins;
			}
		}
		output
	}

    /// Runs the brain on a background thread as fast as possible.
    pub fn start_async(&mut self) {
        self.spawn_loop(None);
    }

    /// Runs the brain on a background thread at a fixed tick rate (ticks per second).
    pub fn start_async_paced(&mut self, tick_hz: f32) {
        self.spawn_loop(Some(Duration::from_secs_f32(1.0 / tick_hz.max(0.001))));
    }

    fn spawn_loop(&mut self, tick: Option<Duration>) {
        let Some(mut neurons) = self.neurons.take() else {
            return;
        };

        self.is_running.store(true, Ordering::Release);

        let running = Arc::clone(&self.is_running);
        let local_control = self.control.clone();

        self.handle = Some(thread::spawn(move || {
            let mut last_run = [false; TOTAL_NEURONS];

            let mut next_tick = Instant::now();

            while running.load(Ordering::Acquire) {
                if let Some(period) = tick {
                    // Sleep until the next tick boundary; if we fell behind, resync instead of bursting.
                    next_tick += period;
                    let now = Instant::now();
                    if next_tick > now {
                        thread::sleep(next_tick - now);
                    } else {
                        next_tick = now;
                    }
                }
                let input_snapshot = local_control.get_inputs();
                let dope = local_control.step_dopamine();
                let current_run = Self::step(&mut neurons, last_run, input_snapshot, dope);

				if let Some(&output) = current_run.last_chunk::<OUTPUT_NEURONS>() {
					local_control.set_outputs(output.map(|b| if b {1.0} else {0.0}));
                }

                last_run = current_run;
            }

            neurons
        }));
    }

    pub fn get_controller(&self) -> BrainControl {
        self.control.clone()
    }

    pub fn stop(&mut self) {
        self.is_running.store(false, Ordering::Release);
        if let Some(handle) = self.handle.take() {
            self.neurons = Some(handle.join().unwrap());
        }
    }
}

impl Drop for Brain {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opposing_outputs_never_cancel() {
        for _ in 0..200 {
            let out = Brain::resolve_opposing_outputs([true; OUTPUT_NEURONS]);
            for pair in out.chunks_exact(2) {
                assert_ne!(pair[0], pair[1], "opposing outputs should not both fire or both be off");
            }
        }
        // Single-side outputs are left alone
        // Pattern [true, false, false, true, ...]: exactly one side of every pair is set.
        let single: [bool; OUTPUT_NEURONS] = std::array::from_fn(|i| i % 4 == 0 || i % 4 == 3);
        assert_eq!(Brain::resolve_opposing_outputs(single), single);
    }
}
