mod brain;
#[path = "constants/game_constants.rs"]
mod constants;
mod game;

use brain::Brain;
use constants::{ARENA_HEIGHT, ARENA_WIDTH};
use game::Game;
use macroquad::prelude::*;

fn window_conf() -> Conf {
    Conf {
        window_title: "Neural Net Circle Game".to_owned(),
        window_width: ARENA_WIDTH as i32,
        window_height: ARENA_HEIGHT as i32,
        window_resizable: false,
        ..Default::default()
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let mut brain = Brain::new(true);
    let controller = brain.get_controller();

    let mut game = Game::new();

    loop {
        let dt = get_frame_time().min(0.05);

        // Tick the brain exactly once per rendered frame so spikes stay in sync with the framerate.
        // Inputs are the ones the game computed last frame; outputs are consumed by game.update below.
        let spikes = brain.run_one_frame(controller.get_inputs(), controller.step_dopamine());
        controller.set_outputs(spikes.map(|b| if b { 1.0 } else { 0.0 }));

        game.update(dt, &controller);
        game.draw(&controller);
        next_frame().await;
    }
}
