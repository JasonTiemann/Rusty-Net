// Audio trial binary: microphone -> FFT band encoder -> brain -> oscillator bank -> speakers.
// Use headphones to avoid feedback. Up/Down adjust dopamine, Esc quits.
#[path = "constants/audio_constants.rs"]
mod constants;
mod audio_encoder;
mod audio_io;
mod audio_synth;
mod brain;

use audio_encoder::Encoder;
use audio_io::{new_synth_targets, start_input, start_output};
use audio_synth::SpikeEnvelope;
use brain::Brain;
use constants::{BRAIN_TICK_HZ, OUTPUT_NEURONS};
use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use crossterm::terminal::{disable_raw_mode, enable_raw_mode};
use ringbuf::traits::Consumer;
use std::io::{stdout, Write};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

fn main() {
    let targets = new_synth_targets();

    let mut input = match start_input() {
        Ok(i) => i,
        Err(e) => return eprintln!("audio input failed: {e}"),
    };
    let _output = match start_output(targets.clone()) {
        Ok(o) => o,
        Err(e) => return eprintln!("audio output failed: {e}"),
    };

    let mut encoder = Encoder::new(input.sample_rate);
    let mut envelope = SpikeEnvelope::new();

    let mut brain = Brain::new(true);
    let controller = brain.get_controller();
    brain.start_async_paced(BRAIN_TICK_HZ);

    println!("Running. Up/Down = dopamine, Esc = quit.");
    enable_raw_mode().unwrap();

    let period = Duration::from_secs_f32(1.0 / BRAIN_TICK_HZ);
    let mut next_tick = Instant::now();
    let mut samples: Vec<f32> = Vec::new();
    let mut frame = 0u64;

    'main: loop {
        // Drain whatever the microphone captured since the last tick.
        samples.clear();
        samples.extend(input.consumer.pop_iter());
        encoder.push_samples(&samples);
        controller.set_inputs(encoder.encode());

        // Smooth the brain's output spikes into oscillator amplitudes.
        let amps = envelope.update(&controller.get_outputs());
        for (slot, amp) in targets.iter().zip(amps) {
            slot.store(amp, Ordering::Relaxed);
        }

        frame += 1;
        if frame % 10 == 0 {
            let active = amps.iter().filter(|a| **a > 0.1).count();
            print!(
                "\rdopamine {:6.2}  active outputs {:2}/{}   ",
                controller.dopamine_get(),
                active,
                OUTPUT_NEURONS
            );
            let _ = stdout().flush();
        }

        next_tick += period;
        let now = Instant::now();
        let wait = next_tick.saturating_duration_since(now);
        if wait.is_zero() {
            next_tick = now;
        }
        if event::poll(wait).unwrap_or(false) {
            if let Ok(Event::Key(key)) = event::read() {
                if key.kind == KeyEventKind::Press {
                    match key.code {
                        KeyCode::Up => controller.dopamine_up(),
                        KeyCode::Down => controller.dopamine_down(),
                        KeyCode::Esc => break 'main,
                        _ => {}
                    }
                }
            }
        }
    }

    disable_raw_mode().unwrap();
    println!();
    brain.stop();
}
