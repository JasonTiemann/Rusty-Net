// Visual evolution: every individual of the current generation plays its own copy of the game in a
// tile, all at once, using exactly the same step as headless evolution (`Rollout::step`).
//
// Keys: Up/Down = speed (x1 .. x64), T = turbo (as many steps as fit in a frame), Space = pause,
// Esc = save the best genome and quit.
use crate::brain::evolution::{CliSetup, Episode, Evolver};
use crate::brain::Simulation;
use crate::constants::{ARENA_HEIGHT, ARENA_WIDTH};
use crate::{Rollout, FRAME_DT};
use macroquad::prelude::*;

const HUD_HEIGHT: f32 = 92.0;
const COLS: usize = 8;
/// Wall-clock budget for simulation per rendered frame in turbo mode.
const TURBO_BUDGET_SECS: f64 = 0.012;

struct Slot {
    sim: Simulation,
    rollout: Rollout,
    done: Vec<Episode>,
    finished: bool,
}

fn new_slots(ev: &Evolver) -> Vec<Slot> {
    ev.population()
        .iter()
        .enumerate()
        .map(|(id, g)| Slot {
            sim: Simulation::from_genome(g, ev.episode_seed(id, 0), true),
            rollout: Rollout::new(),
            done: Vec::new(),
            finished: false,
        })
        .collect()
}

/// Advances one slot by one step, rolling over to its next episode (or finishing) when due.
fn step_slot(slot: &mut Slot, ev: &Evolver, id: usize) {
    if slot.finished {
        return;
    }
    slot.rollout.step(&mut slot.sim);
    if slot.rollout.done() {
        slot.done.push(Episode::from_sim(slot.rollout.score(), &slot.sim));
        if slot.done.len() >= ev.config().episodes.max(1) {
            slot.finished = true;
        } else {
            let seed = ev.episode_seed(id, slot.done.len());
            slot.sim = Simulation::from_genome(&ev.population()[id], seed, true);
            slot.rollout = Rollout::new();
        }
    }
}

pub async fn run(setup: CliSetup) {
    let CliSetup { cfg, initial, .. } = setup;
    let mut ev = Evolver::new(cfg, initial);
    let mut slots = new_slots(&ev);

    let mut speed = 4.0f32;
    let mut turbo = false;
    let mut paused = false;
    let mut clock = 0.0f32;

    loop {
        if is_key_pressed(KeyCode::Escape) {
            ev.save_best();
            return;
        }
        if is_key_pressed(KeyCode::Space) {
            paused = !paused;
        }
        if is_key_pressed(KeyCode::T) {
            turbo = !turbo;
        }
        if is_key_pressed(KeyCode::Up) {
            speed = (speed * 2.0).min(64.0);
            turbo = false;
        }
        if is_key_pressed(KeyCode::Down) {
            speed = (speed * 0.5).max(0.5);
            turbo = false;
        }

        // ---- advance the simulation ----
        if !paused {
            let started = get_time();
            clock += get_frame_time().min(0.1) * speed;
            let mut steps = 0usize;
            loop {
                let due = if turbo { get_time() - started < TURBO_BUDGET_SECS } else { clock >= FRAME_DT && steps < 4000 };
                if !due {
                    break;
                }
                clock = (clock - FRAME_DT).max(0.0);
                steps += 1;
                for (id, slot) in slots.iter_mut().enumerate() {
                    step_slot(slot, &ev, id);
                }
                if slots.iter().all(|s| s.finished) {
                    let results: Vec<Vec<Episode>> = slots.iter().map(|s| s.done.clone()).collect();
                    ev.finish_generation(&results);
                    slots = new_slots(&ev);
                    clock = 0.0;
                    break;
                }
            }
            if !turbo {
                clock = clock.min(FRAME_DT);
            }
        }

        draw_frame(&ev, &slots, speed, turbo, paused);
        next_frame().await;
    }
}

fn draw_frame(ev: &Evolver, slots: &[Slot], speed: f32, turbo: bool, paused: bool) {
    clear_background(Color::from_rgba(10, 12, 18, 255));
    let (sw, sh) = (screen_width(), screen_height());
    let rows = slots.len().div_ceil(COLS).max(1);
    let tile_w = sw / COLS as f32;
    let tile_h = (sh - HUD_HEIGHT) / rows as f32;
    let scale = ((tile_w - 6.0) / ARENA_WIDTH).min((tile_h - 6.0) / ARENA_HEIGHT);

    // Live score per individual: finished episodes plus the one in progress, averaged.
    let live: Vec<f32> = slots
        .iter()
        .map(|s| {
            let done: f32 = s.done.iter().map(|e| e.score).sum();
            if s.finished {
                done / s.done.len().max(1) as f32
            } else {
                (done + s.rollout.score()) / (s.done.len() + 1) as f32
            }
        })
        .collect();
    let leader = live
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
        .map(|(i, _)| i)
        .unwrap_or(0);

    for (i, slot) in slots.iter().enumerate() {
        let (col, row) = (i % COLS, i / COLS);
        let ox = col as f32 * tile_w + 3.0;
        let oy = HUD_HEIGHT + row as f32 * tile_h + 3.0;
        let body = if i == leader { GOLD } else { SKYBLUE };
        slot.rollout.game.draw_mini(ox, oy, scale, body);
        let border = if i == leader { GOLD } else { Color::from_rgba(60, 70, 90, 255) };
        draw_rectangle_lines(ox, oy, ARENA_WIDTH * scale, ARENA_HEIGHT * scale, if i == leader { 3.0 } else { 1.0 }, border);
        let tag = format!(
            "#{i} {:+.0}{}",
            live[i],
            if slot.finished { " done" } else { "" }
        );
        draw_text(&tag, ox + 4.0, oy + 14.0, 16.0, WHITE);
    }

    // ---- HUD ----
    let progress = slots
        .iter()
        .map(|s| (s.done.len() * crate::EPISODE_FRAMES + s.rollout.frames) as f32)
        .sum::<f32>()
        / (slots.len().max(1) * ev.config().episodes.max(1) * crate::EPISODE_FRAMES) as f32;
    let pace = if paused { "PAUSED".to_string() } else if turbo { "TURBO".to_string() } else { format!("x{speed}") };
    draw_text(
        &format!(
            "Generation {}   progress {:.0}%   speed {}   {} fps   best now {:+.0}",
            ev.generation(),
            progress * 100.0,
            pace,
            get_fps(),
            live.iter().cloned().fold(f32::MIN, f32::max),
        ),
        12.0,
        24.0,
        24.0,
        WHITE,
    );
    draw_text("Up/Down speed   T turbo   Space pause   Esc save & quit   (gold = current leader)", 12.0, 46.0, 16.0, LIGHTGRAY);

    if let Some(last) = ev.history().last() {
        draw_text(
            &format!(
                "last gen {}: best {:+.1}  mean {:+.1}  worst {:+.1}   synapses {:.0}  neurons {:.0}",
                last.generation, last.best, last.mean, last.worst, last.mean_synapses, last.mean_neurons
            ),
            12.0,
            68.0,
            18.0,
            Color::from_rgba(150, 230, 170, 255),
        );
    }

    // Best / mean fitness history sparkline (top right).
    let hist = ev.history();
    if hist.len() >= 2 {
        let (x0, y0, w, h) = (sw - 380.0, 8.0, 360.0, HUD_HEIGHT - 20.0);
        let lo = hist.iter().map(|g| g.mean.min(g.best)).fold(f32::MAX, f32::min);
        let hi = hist.iter().map(|g| g.best).fold(f32::MIN, f32::max);
        let span = (hi - lo).max(1e-3);
        let at = |i: usize, v: f32| (x0 + w * i as f32 / (hist.len() - 1) as f32, y0 + h - h * (v - lo) / span);
        draw_rectangle_lines(x0, y0, w, h, 1.0, Color::from_rgba(60, 70, 90, 255));
        for i in 1..hist.len() {
            let (a, b) = (at(i - 1, hist[i - 1].best), at(i, hist[i].best));
            draw_line(a.0, a.1, b.0, b.1, 2.0, GOLD);
            let (a, b) = (at(i - 1, hist[i - 1].mean), at(i, hist[i].mean));
            draw_line(a.0, a.1, b.0, b.1, 1.5, SKYBLUE);
        }
    }
}
