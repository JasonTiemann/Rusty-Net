// Game trial binary.
//   game-net                 play (loads the best evolved genome if one exists)
//   game-net evolve [opts]   evolve brains headlessly, as fast as the CPU allows
//   game-net visual [opts]   evolve brains while showing every agent of the population
//
// All three modes run the *same* simulation step (`Rollout::step`): one brain tick and one game
// update of `FRAME_DT` seconds. Rendering speed never changes the physics, so what evolves is
// exactly what you later watch play.
mod brain;
#[path = "constants/game_constants.rs"]
mod constants;
mod game;
mod game_visual;

use brain::evolution::{load_best, parse_cli, run_cli, EvoConfig};
use brain::{Brain, BrainControl, Simulation};
use constants::{ARENA_HEIGHT, ARENA_WIDTH};
use game::Game;
use macroquad::prelude::*;

const TASK_NAME: &str = "game";
/// Game seconds per simulation step (one brain tick each).
pub const FRAME_DT: f32 = 1.0 / 60.0;
/// Long enough that homeostasis and in-lifetime learning have time to show their effect;
/// otherwise evolution only ever sees (and optimises) a brain's first minute.
const EPISODE_SECS: f32 = 120.0;
pub const EPISODE_FRAMES: usize = (EPISODE_SECS / FRAME_DT) as usize;

fn base_conf(title: &str, w: i32, h: i32) -> Conf {
    Conf {
        window_title: title.to_owned(),
        window_width: w,
        window_height: h,
        window_resizable: false,
        // Unlocked framerate: swap interval 0 turns vsync off.
        platform: macroquad::miniquad::conf::Platform {
            swap_interval: Some(0),
            ..Default::default()
        },
        ..Default::default()
    }
}

fn evo_config() -> EvoConfig {
    EvoConfig { population: 48, episodes: 2, ..Default::default() }
}

/// One episode of one brain in one game. Used by both the headless and the visual evolution.
pub struct Rollout {
    control: BrainControl,
    pub game: Game,
    pub frames: usize,
}

impl Rollout {
    pub fn new() -> Self {
        Self { control: BrainControl::new(), game: Game::new(), frames: 0 }
    }

    pub fn step(&mut self, sim: &mut Simulation) {
        let dopamine = self.control.step_dopamine();
        sim.step(&self.control.get_inputs(), dopamine);
        self.control.set_outputs(sim.outputs());
        self.game.update(FRAME_DT, &self.control);
        self.frames += 1;
    }

    pub fn done(&self) -> bool {
        self.frames >= EPISODE_FRAMES
    }

    /// The game's own score (food +10, enemy hit -15).
    pub fn score(&self) -> f32 {
        self.game.score as f32
    }
}

fn episode(sim: &mut Simulation, _seed: u64) -> f32 {
    let mut rollout = Rollout::new();
    while !rollout.done() {
        rollout.step(sim);
    }
    rollout.score()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("evolve") => run_cli(TASK_NAME, &args[1..], evo_config(), episode),
        Some("visual") => {
            let setup = parse_cli(TASK_NAME, &args[1..], EvoConfig { checkpoint_every: 1, ..evo_config() });
            macroquad::Window::from_config(
                base_conf("Evolution", 1440, 860),
                game_visual::run(setup),
            );
        }
        _ => macroquad::Window::from_config(
            base_conf("Neural Net Circle Game", ARENA_WIDTH as i32, ARENA_HEIGHT as i32),
            play(),
        ),
    }
}

async fn play() {
    let mut brain = match load_best(TASK_NAME) {
        Some(genome) => {
            println!("playing with the evolved genome from evolution/{TASK_NAME}/");
            Brain::from_genome(&genome, true, ::rand::random::<u64>())
        }
        None => Brain::new(true),
    };
    let controller = brain.get_controller();
    let mut game = Game::new();

    // Same fixed step as evolution; real time by default. Up/Down change the playback speed.
    let mut speed = 1.0f32;
    let mut clock = 0.0f32;

    loop {
        if is_key_pressed(KeyCode::Up) {
            speed = (speed * 2.0).min(64.0);
        }
        if is_key_pressed(KeyCode::Down) {
            speed = (speed * 0.5).max(0.125);
        }
        clock += get_frame_time().min(0.1) * speed;
        let mut steps = 0;
        while clock >= FRAME_DT && steps < 4000 {
            clock -= FRAME_DT;
            steps += 1;
            let rates = brain.run_one_frame(controller.get_inputs(), controller.step_dopamine());
            controller.set_outputs(rates);
            game.update(FRAME_DT, &controller);
        }
        clock = clock.min(FRAME_DT);

        game.draw(&controller);
        draw_text(
            &format!("speed x{speed}  (Up/Down)   {} fps", get_fps()),
            14.0,
            ARENA_HEIGHT - 14.0,
            18.0,
            LIGHTGRAY,
        );
        next_frame().await;
    }
}
