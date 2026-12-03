// Owns the simulation, the thread it can run on, and the lock-free control surface
// (inputs, outputs, dopamine) shared with the outside world.
#![allow(dead_code)]
mod dopamine;
#[allow(dead_code)]
pub mod evolution;
#[allow(dead_code)]
pub mod genome;
pub mod rng;
mod sim;

use crate::constants::{INPUT_NEURONS, OUTPUT_NEURONS};
use dopamine::Dopamine;
pub use genome::Genome;
pub use sim::Simulation;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

#[inline]
fn load(a: &AtomicU32) -> f32 {
    f32::from_bits(a.load(Ordering::Relaxed))
}
#[inline]
fn store(a: &AtomicU32, v: f32) {
    a.store(v.to_bits(), Ordering::Relaxed);
}

/// Cheap, cloneable, lock-free handle for feeding the brain and reading it back.
#[derive(Clone)]
pub struct BrainControl {
    inputs: Arc<[AtomicU32; INPUT_NEURONS]>,
    outputs: Arc<[AtomicU32; OUTPUT_NEURONS]>,
    dopamine: Dopamine,
}

impl BrainControl {
    pub fn new() -> Self {
        Self {
            inputs: Arc::new(std::array::from_fn(|_| AtomicU32::new(0))),
            outputs: Arc::new(std::array::from_fn(|_| AtomicU32::new(0))),
            dopamine: Dopamine::new(),
        }
    }

    /// Inputs are always clamped to [0, 1].
    pub fn set_inputs(&self, v: [f32; INPUT_NEURONS]) {
        for (a, x) in self.inputs.iter().zip(v) {
            store(a, x.clamp(0.0, 1.0));
        }
    }
    pub fn set_input(&self, i: usize, v: f32) {
        store(&self.inputs[i], v.clamp(0.0, 1.0));
    }
    pub fn get_inputs(&self) -> [f32; INPUT_NEURONS] {
        std::array::from_fn(|i| load(&self.inputs[i]))
    }
    pub fn nudge_input(&self, i: usize, d: f32) {
        let _ = self.inputs[i].try_update(Ordering::Relaxed, Ordering::Relaxed, |b| {
            Some((f32::from_bits(b) + d).clamp(0.0, 1.0).to_bits())
        });
    }

    /// Outputs are leaky firing-rate traces in [0, 1]; a slow reader never misses activity.
    pub fn set_outputs(&self, v: [f32; OUTPUT_NEURONS]) {
        for (a, x) in self.outputs.iter().zip(v) {
            store(a, x);
        }
    }
    pub fn get_outputs(&self) -> [f32; OUTPUT_NEURONS] {
        std::array::from_fn(|i| load(&self.outputs[i]))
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
    sim: Option<Box<Simulation>>,
    control: BrainControl,
    is_running: Arc<AtomicBool>,
    handle: Option<JoinHandle<Box<Simulation>>>,
}

impl Brain {
    pub fn new(is_learning: bool) -> Self {
        Self::with_seed(is_learning, rand::random::<u64>())
    }

    /// Same seed => same wiring and same dynamics (given the same inputs and dopamine).
    pub fn with_seed(is_learning: bool, seed: u64) -> Self {
        Self::from_simulation(Simulation::new(seed, is_learning))
    }

    pub fn from_genome(genome: &Genome, is_learning: bool, seed: u64) -> Self {
        Self::from_simulation(Simulation::from_genome(genome, seed, is_learning))
    }

    fn from_simulation(sim: Simulation) -> Self {
        Self {
            sim: Some(Box::new(sim)),
            control: BrainControl::new(),
            is_running: Arc::new(AtomicBool::new(false)),
            handle: None,
        }
    }

    /// Advances the brain exactly one tick (synchronously) and returns the output firing rates.
    /// While the async loop is running this just returns the latest published outputs.
    pub fn run_one_frame(&mut self, inputs: [f32; INPUT_NEURONS], dopamine: f32) -> [f32; OUTPUT_NEURONS] {
        match self.sim.as_mut() {
            Some(sim) => {
                sim.step(&inputs, dopamine);
                sim.outputs()
            }
            None => self.control.get_outputs(),
        }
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
        let Some(mut sim) = self.sim.take() else { return };
        self.is_running.store(true, Ordering::Release);
        let running = Arc::clone(&self.is_running);
        let control = self.control.clone();

        self.handle = Some(thread::spawn(move || {
            let mut next_tick = Instant::now();
            while running.load(Ordering::Acquire) {
                if let Some(period) = tick {
                    next_tick += period;
                    wait_until(next_tick, &running);
                    if Instant::now() > next_tick + period {
                        next_tick = Instant::now(); // fell behind: resync instead of bursting
                    }
                }
                let inputs = control.get_inputs();
                let dopamine = control.step_dopamine();
                sim.step(&inputs, dopamine);
                control.set_outputs(sim.outputs());
            }
            sim
        }));
    }

    pub fn get_controller(&self) -> BrainControl {
        self.control.clone()
    }

    /// The current genome (None while the async loop owns the simulation).
    pub fn get_genome(&self) -> Option<Genome> {
        self.sim.as_ref().map(|s| s.get_genome())
    }

    /// Stops the async loop and takes the simulation back (full state preserved).
    pub fn stop(&mut self) {
        self.is_running.store(false, Ordering::Release);
        if let Some(handle) = self.handle.take() {
            match handle.join() {
                Ok(sim) => self.sim = Some(sim),
                Err(_) => eprintln!("brain thread panicked; simulation state lost"),
            }
        }
    }
}

impl Drop for Brain {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Sleeps for the bulk of the wait, then spins for the last ~2 ms (OS sleep granularity is coarse).
fn wait_until(deadline: Instant, running: &AtomicBool) {
    const SPIN: Duration = Duration::from_millis(2);
    loop {
        let now = Instant::now();
        if now >= deadline || !running.load(Ordering::Relaxed) {
            return;
        }
        let left = deadline - now;
        if left > SPIN {
            thread::sleep(left - SPIN);
        } else {
            std::hint::spin_loop();
        }
    }
}
