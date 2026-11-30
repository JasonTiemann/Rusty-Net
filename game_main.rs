mod brain;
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
    brain.start();

    let mut game = Game::new();

    loop {
        let dt = get_frame_time().min(0.05);
        game.update(dt, &controller);
        game.draw(&controller);
        next_frame().await;
    }
}
