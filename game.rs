use crate::brain::BrainControl;
use crate::constants::{
    AGENT_RADIUS, ARENA_HEIGHT, ARENA_WIDTH, ENEMY_COUNT, ENEMY_RADIUS, FEELER_COUNT, FEELER_LENGTH, FOOD_COUNT, FOOD_DOPAMINE_BONUS, FOOD_RADIUS, HUNGER_DOPAMINE_DRAIN_PER_SEC, HUNGER_INPUT_MAX_SECS, INPUT_NEURONS, SMELL_RANGE, VISION_FOV_RAD, VISION_RANGE, VISION_RAYS,
};
use ::rand::{Rng, RngExt};
use macroquad::prelude::*;

// Motion model: brain outputs are spikes that push the agent (acceleration), and drag
// bleeds speed off over time, so spiky outputs integrate into smooth motion with inertia.
// Terminal speed at 100% output duty = ACCEL / DRAG (clamped to MAX).
const MOVE_ACCEL: f32 = 1200.0; // px/s^2 at output 1.0
const MOVE_DRAG: f32 = 3.0; // 1/s, higher = less inertia
const MAX_SPEED: f32 = 300.0; // px/s
const TURN_ACCEL: f32 = 40.0; // rad/s^2 at output 1.0
const TURN_DRAG: f32 = 4.0; // 1/s
const MAX_TURN_RATE: f32 = 5.0; // rad/s
const FEELER_ANGLES: [f32; FEELER_COUNT] = [-1.1, -0.4, 0.4, 1.1];

#[derive(Clone, Copy, PartialEq, Eq)]
enum HitKind {
    None,
    Food,
    Enemy,
}

struct RayVisual {
    end_x: f32,
    end_y: f32,
    kind: HitKind,
}

struct FeelerVisual {
    start_x: f32,
    start_y: f32,
    end_x: f32,
    end_y: f32,
    food_touch: f32,
    enemy_touch: f32,
    wall_touch: f32,
}

pub struct Agent {
    pub x: f32,
    pub y: f32,
    pub angle: f32,
    pub health: f32,
    pub hurt_cooldown: f32,
    /// Forward speed along the heading (px/s, negative = reversing).
    pub speed: f32,
    /// Rotation rate (rad/s).
    pub turn_rate: f32,
    /// Seconds since the agent last ate.
    pub hunger: f32,
}

pub struct Food {
    pub x: f32,
    pub y: f32,
}

pub struct Enemy {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
}

pub struct Game {
    pub agent: Agent,
    pub foods: Vec<Food>,
    pub enemies: Vec<Enemy>,
    pub score: i32,
    pub food_eaten: u32,
    pub hits_taken: u32,
    pub deaths: u32,
    ray_visuals: Vec<RayVisual>,
    feeler_visuals: Vec<FeelerVisual>,
}

impl Game {
    pub fn new() -> Self {
        let mut rng = ::rand::rng();
        let agent = Agent {
            x: ARENA_WIDTH * 0.5,
            y: ARENA_HEIGHT * 0.5,
            angle: 0.0,
            health: 100.0,
            hurt_cooldown: 0.0,
            speed: 0.0,
            turn_rate: 0.0,
            hunger: 0.0,
        };

        let foods = (0..FOOD_COUNT)
            .map(|_| Self::spawn_food(&mut rng, agent.x, agent.y))
            .collect();

        let enemies = (0..ENEMY_COUNT)
            .map(|_| Self::spawn_enemy(&mut rng, agent.x, agent.y))
            .collect();

        Self {
            agent,
            foods,
            enemies,
            score: 0,
            food_eaten: 0,
            hits_taken: 0,
            deaths: 0,
            ray_visuals: Vec::with_capacity(VISION_RAYS),
            feeler_visuals: Vec::with_capacity(FEELER_COUNT),
        }
    }

    fn spawn_food<R: Rng>(rng: &mut R, avoid_x: f32, avoid_y: f32) -> Food {
        let margin = FOOD_RADIUS + 20.0;
        loop {
            let x = rng.random_range(margin..(ARENA_WIDTH - margin));
            let y = rng.random_range(margin..(ARENA_HEIGHT - margin));
            if ((x - avoid_x).powi(2) + (y - avoid_y).powi(2)).sqrt() > AGENT_RADIUS * 3.0 {
                return Food { x, y };
            }
        }
    }

    fn spawn_enemy<R: Rng>(rng: &mut R, avoid_x: f32, avoid_y: f32) -> Enemy {
        let margin = ENEMY_RADIUS + 24.0;
        loop {
            let x = rng.random_range(margin..(ARENA_WIDTH - margin));
            let y = rng.random_range(margin..(ARENA_HEIGHT - margin));
            if ((x - avoid_x).powi(2) + (y - avoid_y).powi(2)).sqrt() > AGENT_RADIUS * 6.0 {
                let dir = rng.random_range(0.0..std::f32::consts::TAU);
                let speed = rng.random_range(45.0..85.0);
                return Enemy {
                    x,
                    y,
                    vx: dir.cos() * speed,
                    vy: dir.sin() * speed,
                };
            }
        }
    }

    pub fn update(&mut self, dt: f32, brain: &BrainControl) {
        if self.agent.hurt_cooldown > 0.0 {
            self.agent.hurt_cooldown = (self.agent.hurt_cooldown - dt).max(0.0);
        }

        // 1. Compute vision + feeler sensor inputs and feed into BrainControl
        let inputs = self.sense();
        brain.set_inputs(inputs);

        // 2. Read 4-bit movement outputs: [forward, backward, turn_left, turn_right]
		let output = brain.get_outputs();
        // 3. Move circle agent
        // Outputs apply force; drag decays velocity (frame-rate independent)
        self.agent.turn_rate += TURN_ACCEL * (output[3] - output[2]) * dt;
        self.agent.turn_rate *= (-TURN_DRAG * dt).exp();
        self.agent.turn_rate = self.agent.turn_rate.clamp(-MAX_TURN_RATE, MAX_TURN_RATE);
        self.agent.angle += self.agent.turn_rate * dt;

        self.agent.speed += MOVE_ACCEL * (output[0] - output[1]) * dt;
        self.agent.speed *= (-MOVE_DRAG * dt).exp();
        self.agent.speed = self.agent.speed.clamp(-MAX_SPEED, MAX_SPEED);

        self.agent.x += self.agent.angle.cos() * self.agent.speed * dt;
        self.agent.y += self.agent.angle.sin() * self.agent.speed * dt;

        // Walls: clamp position and kill speed when pressed against one
        let cx = self.agent.x.clamp(AGENT_RADIUS, ARENA_WIDTH - AGENT_RADIUS);
        let cy = self.agent.y.clamp(AGENT_RADIUS, ARENA_HEIGHT - AGENT_RADIUS);
        if cx != self.agent.x || cy != self.agent.y {
            self.agent.speed = 0.0;
        }
        self.agent.x = cx;
        self.agent.y = cy;

        // 4. Move enemies and bounce off arena walls
        for enemy in &mut self.enemies {
            enemy.x += enemy.vx * dt;
            enemy.y += enemy.vy * dt;

            if enemy.x < ENEMY_RADIUS {
                enemy.x = ENEMY_RADIUS;
                enemy.vx = enemy.vx.abs();
            } else if enemy.x > ARENA_WIDTH - ENEMY_RADIUS {
                enemy.x = ARENA_WIDTH - ENEMY_RADIUS;
                enemy.vx = -enemy.vx.abs();
            }

            if enemy.y < ENEMY_RADIUS {
                enemy.y = ENEMY_RADIUS;
                enemy.vy = enemy.vy.abs();
            } else if enemy.y > ARENA_HEIGHT - ENEMY_RADIUS {
                enemy.y = ARENA_HEIGHT - ENEMY_RADIUS;
                enemy.vy = -enemy.vy.abs();
            }
        }

        // 5. Handle touching food (eat -> positive dopamine) and enemies (harm -> negative dopamine)
        // Hunger grows every second without food and drains dopamine
        self.agent.hunger += dt;
        brain.dopamine_add(-HUNGER_DOPAMINE_DRAIN_PER_SEC * dt * (self.agent.hunger / HUNGER_INPUT_MAX_SECS).min(1.0) * HUNGER_INPUT_MAX_SECS);

        let mut rng = ::rand::rng();
        for food in &mut self.foods {
            let dist = ((food.x - self.agent.x).powi(2) + (food.y - self.agent.y).powi(2)).sqrt();
            if dist <= AGENT_RADIUS + FOOD_RADIUS {
                brain.dopamine_add(FOOD_DOPAMINE_BONUS);
                self.agent.hunger = 0.0;
                self.agent.health = (self.agent.health + 15.0).min(100.0);
                self.score += 10;
                self.food_eaten += 1;
                *food = Self::spawn_food(&mut rng, self.agent.x, self.agent.y);
            }
        }

        for enemy in &mut self.enemies {
            let dx = self.agent.x - enemy.x;
            let dy = self.agent.y - enemy.y;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist <= AGENT_RADIUS + ENEMY_RADIUS && self.agent.hurt_cooldown <= 0.0 {
                brain.dopamine_down();
                self.agent.health = (self.agent.health - 20.0).max(0.0);
                self.agent.hurt_cooldown = 0.6;
                self.score -= 15;
                self.hits_taken += 1;

                if dist > 0.001 {
                    let nx = dx / dist;
                    let ny = dy / dist;
                    self.agent.x = (self.agent.x + nx * 24.0)
                        .clamp(AGENT_RADIUS, ARENA_WIDTH - AGENT_RADIUS);
                    self.agent.y = (self.agent.y + ny * 24.0)
                        .clamp(AGENT_RADIUS, ARENA_HEIGHT - AGENT_RADIUS);
                }

                if self.agent.health <= 0.0 {
                    self.deaths += 1;
                    self.agent.health = 100.0;
                    self.agent.x = ARENA_WIDTH * 0.5;
                    self.agent.y = ARENA_HEIGHT * 0.5;
                }
            }
        }
    }

    fn sense(&mut self) -> [f32; INPUT_NEURONS] {
        let mut inputs = [0.0_f32; INPUT_NEURONS];
        self.ray_visuals.clear();
        self.feeler_visuals.clear();

        // Vision rays
        for i in 0..VISION_RAYS {
            let frac = if VISION_RAYS > 1 {
                (i as f32) / ((VISION_RAYS - 1) as f32) - 0.5
            } else {
                0.0
            };
            let ray_angle = self.agent.angle + frac * VISION_FOV_RAD;
            let dx = ray_angle.cos();
            let dy = ray_angle.sin();

            let mut best_food = VISION_RANGE + 1.0;
            for f in &self.foods {
                if let Some(t) = ray_circle_hit(self.agent.x, self.agent.y, dx, dy, f.x, f.y, FOOD_RADIUS) {
                    if t <= VISION_RANGE && t < best_food {
                        best_food = t;
                    }
                }
            }

            let mut best_enemy = VISION_RANGE + 1.0;
            for e in &self.enemies {
                if let Some(t) = ray_circle_hit(self.agent.x, self.agent.y, dx, dy, e.x, e.y, ENEMY_RADIUS) {
                    if t <= VISION_RANGE && t < best_enemy {
                        best_enemy = t;
                    }
                }
            }

            let food_val = if best_food <= VISION_RANGE {
                1.0 - (best_food / VISION_RANGE)
            } else {
                0.0
            };
            let enemy_val = if best_enemy <= VISION_RANGE {
                1.0 - (best_enemy / VISION_RANGE)
            } else {
                0.0
            };

            inputs[i * 2] = food_val;
            inputs[i * 2 + 1] = enemy_val;

            let (hit_dist, kind) = if best_food <= best_enemy && best_food <= VISION_RANGE {
                (best_food, HitKind::Food)
            } else if best_enemy <= VISION_RANGE {
                (best_enemy, HitKind::Enemy)
            } else {
                (VISION_RANGE, HitKind::None)
            };

            self.ray_visuals.push(RayVisual {
                end_x: self.agent.x + dx * hit_dist,
                end_y: self.agent.y + dy * hit_dist,
                kind,
            });
        }

        // Feelers (tactile proximity sensors)
        let feeler_base = VISION_RAYS * 2;
        for (idx, &offset) in FEELER_ANGLES.iter().enumerate() {
            let angle = self.agent.angle + offset;
            let cos_a = angle.cos();
            let sin_a = angle.sin();
            let sx = self.agent.x + cos_a * AGENT_RADIUS;
            let sy = self.agent.y + sin_a * AGENT_RADIUS;
            let ex = self.agent.x + cos_a * (AGENT_RADIUS + FEELER_LENGTH);
            let ey = self.agent.y + sin_a * (AGENT_RADIUS + FEELER_LENGTH);

            let mut food_touch = 0.0_f32;
            for f in &self.foods {
                let d = point_segment_dist(f.x, f.y, sx, sy, ex, ey);
                let strength = feeler_strength(d, FOOD_RADIUS);
                if strength > food_touch {
                    food_touch = strength;
                }
            }

            let mut enemy_touch = 0.0_f32;
            for e in &self.enemies {
                let d = point_segment_dist(e.x, e.y, sx, sy, ex, ey);
                let strength = feeler_strength(d, ENEMY_RADIUS);
                if strength > enemy_touch {
                    enemy_touch = strength;
                }
            }

            let wall_dist = ex
                .min(ARENA_WIDTH - ex)
                .min(ey)
                .min(ARENA_HEIGHT - ey)
                .max(0.0);
            let wall_touch = if ex <= 0.0 || ex >= ARENA_WIDTH || ey <= 0.0 || ey >= ARENA_HEIGHT {
                1.0
            } else if wall_dist < 16.0 {
                1.0 - (wall_dist / 16.0)
            } else {
                0.0
            };

            inputs[feeler_base + idx * 3] = food_touch;
            inputs[feeler_base + idx * 3 + 1] = enemy_touch;
            inputs[feeler_base + idx * 3 + 2] = wall_touch;

            self.feeler_visuals.push(FeelerVisual {
                start_x: sx,
                start_y: sy,
                end_x: ex,
                end_y: ey,
                food_touch,
                enemy_touch,
                wall_touch,
            });
        }

        // Hunger input (0 = just ate, 1 = starving)
        let extra_base = VISION_RAYS * 2 + FEELER_COUNT * 3;
        inputs[extra_base] = (self.agent.hunger / HUNGER_INPUT_MAX_SECS).clamp(0.0, 1.0);

        // Smell: strongest nearby food / enemy within SMELL_RANGE (1 = on top, 0 = nothing)
        let smell = |positions: &mut dyn Iterator<Item = (f32, f32)>| -> f32 {
            positions
                .map(|(x, y)| {
                    let d = ((x - self.agent.x).powi(2) + (y - self.agent.y).powi(2)).sqrt();
                    if d < SMELL_RANGE { 1.0 - d / SMELL_RANGE } else { 0.0 }
                })
                .fold(0.0_f32, f32::max)
        };
        inputs[extra_base + 1] = smell(&mut self.foods.iter().map(|f| (f.x, f.y)));
        inputs[extra_base + 2] = smell(&mut self.enemies.iter().map(|e| (e.x, e.y)));

        inputs
    }

    /// Compact rendering of the whole arena into a `scale`-sized tile at (ox, oy), used to show
    /// many agents at once.
    pub fn draw_mini(&self, ox: f32, oy: f32, scale: f32, body: Color) {
        draw_rectangle(ox, oy, ARENA_WIDTH * scale, ARENA_HEIGHT * scale, Color::from_rgba(18, 22, 30, 255));
        let p = |x: f32, y: f32| (ox + x * scale, oy + y * scale);
        for food in &self.foods {
            let (x, y) = p(food.x, food.y);
            draw_circle(x, y, (FOOD_RADIUS * scale).max(1.5), Color::from_rgba(70, 220, 110, 255));
        }
        for enemy in &self.enemies {
            let (x, y) = p(enemy.x, enemy.y);
            draw_circle(x, y, (ENEMY_RADIUS * scale).max(1.5), Color::from_rgba(235, 65, 65, 255));
        }
        let (x, y) = p(self.agent.x, self.agent.y);
        let color = if self.agent.hurt_cooldown > 0.0 { ORANGE } else { body };
        let r = (AGENT_RADIUS * scale).max(2.0);
        draw_circle(x, y, r, color);
        draw_line(
            x,
            y,
            x + self.agent.angle.cos() * r * 1.4,
            y + self.agent.angle.sin() * r * 1.4,
            1.5,
            WHITE,
        );
    }

    pub fn draw(&self, brain: &BrainControl) {
        clear_background(Color::from_rgba(18, 22, 30, 255));

        // Arena border
        draw_rectangle_lines(0.0, 0.0, ARENA_WIDTH, ARENA_HEIGHT, 4.0, GRAY);

        // Vision rays
        for ray in &self.ray_visuals {
            let color = match ray.kind {
                HitKind::Food => Color::from_rgba(80, 220, 120, 140),
                HitKind::Enemy => Color::from_rgba(240, 80, 80, 140),
                HitKind::None => Color::from_rgba(140, 160, 190, 45),
            };
            draw_line(self.agent.x, self.agent.y, ray.end_x, ray.end_y, 1.5, color);
        }

        // Feelers
        for f in &self.feeler_visuals {
            let color = if f.enemy_touch > 0.2 {
                RED
            } else if f.food_touch > 0.2 {
                GREEN
            } else if f.wall_touch > 0.2 {
                YELLOW
            } else {
                Color::from_rgba(200, 210, 230, 180)
            };
            draw_line(f.start_x, f.start_y, f.end_x, f.end_y, 2.5, color);
            draw_circle(f.end_x, f.end_y, 3.0, color);
        }

        // Food
        for food in &self.foods {
            draw_circle(food.x, food.y, FOOD_RADIUS, Color::from_rgba(70, 220, 110, 255));
        }

        // Enemies
        for enemy in &self.enemies {
            draw_circle(enemy.x, enemy.y, ENEMY_RADIUS, Color::from_rgba(235, 65, 65, 255));
        }

        // Circle agent
        let body_color = if self.agent.hurt_cooldown > 0.0 {
            ORANGE
        } else {
            SKYBLUE
        };
        draw_circle(self.agent.x, self.agent.y, AGENT_RADIUS, body_color);
        draw_circle_lines(self.agent.x, self.agent.y, AGENT_RADIUS, 2.0, WHITE);

        // Heading indicator
        let hx = self.agent.x + self.agent.angle.cos() * AGENT_RADIUS;
        let hy = self.agent.y + self.agent.angle.sin() * AGENT_RADIUS;
        draw_line(self.agent.x, self.agent.y, hx, hy, 3.0, WHITE);

        // HUD
        let dope = brain.dopamine_get();
        let hud = format!(
            "Score: {}  |  Health: {:.0}  |  Food: {}  Hits: {}  Deaths: {}  |  Hunger: {:.1}s",
            self.score, self.agent.health, self.food_eaten, self.hits_taken, self.deaths, self.agent.hunger
        );
        draw_text(&hud, 14.0, 24.0, 20.0, WHITE);

        draw_text(&format!("Dopamine: {:+.3}", dope), 14.0, 48.0, 18.0, LIGHTGRAY);

        // Input / output visualizer (numeric)
        let inputs = brain.get_inputs();
        let outputs = brain.get_outputs();

        let rays_hud = inputs[..VISION_RAYS * 2]
            .chunks(2)
            .enumerate()
            .map(|(i, c)| format!("R{}[F{:.2} E{:.2}]", i, c[0], c[1]))
            .collect::<Vec<_>>()
            .join(" ");
        draw_text(&format!("Vision  {}", rays_hud), 14.0, 72.0, 16.0, Color::from_rgba(150, 230, 170, 255));

        let feelers_end = VISION_RAYS * 2 + FEELER_COUNT * 3;
        let feelers_hud = inputs[VISION_RAYS * 2..feelers_end]
            .chunks(3)
            .enumerate()
            .map(|(i, c)| format!("T{}[F{:.2} E{:.2} W{:.2}]", i, c[0], c[1], c[2]))
            .collect::<Vec<_>>()
            .join(" ");
        draw_text(&format!("Feelers {}", feelers_hud), 14.0, 92.0, 16.0, Color::from_rgba(240, 220, 130, 255));

        let out_hud = format!(
            "Outputs FWD:{:.2}  BACK:{:.2}  LEFT:{:.2}  RIGHT:{:.2}",
            outputs[0], outputs[1], outputs[2], outputs[3]
        );
        draw_text(&out_hud, 14.0, 132.0, 16.0, Color::from_rgba(130, 200, 255, 255));

        let body_hud = format!(
            "Body    Hunger:{:.2}  SmellFood:{:.2}  SmellEnemy:{:.2}",
            inputs[feelers_end], inputs[feelers_end + 1], inputs[feelers_end + 2]
        );
        draw_text(&body_hud, 14.0, 112.0, 16.0, Color::from_rgba(255, 170, 200, 255));
    }
}

fn ray_circle_hit(
    ox: f32,
    oy: f32,
    dx: f32,
    dy: f32,
    cx: f32,
    cy: f32,
    r: f32,
) -> Option<f32> {
    let fx = ox - cx;
    let fy = oy - cy;
    let b = 2.0 * (fx * dx + fy * dy);
    let c = fx * fx + fy * fy - r * r;
    let disc = b * b - 4.0 * c;
    if disc < 0.0 {
        return None;
    }
    let sqrt_d = disc.sqrt();
    let t1 = (-b - sqrt_d) * 0.5;
    let t2 = (-b + sqrt_d) * 0.5;
    if t1 >= 0.0 {
        Some(t1)
    } else if t2 >= 0.0 {
        Some(t2)
    } else {
        None
    }
}

fn point_segment_dist(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let abx = bx - ax;
    let aby = by - ay;
    let len_sq = abx * abx + aby * aby;
    if len_sq <= 1e-6 {
        return ((px - ax).powi(2) + (py - ay).powi(2)).sqrt();
    }
    let t = (((px - ax) * abx + (py - ay) * aby) / len_sq).clamp(0.0, 1.0);
    let proj_x = ax + t * abx;
    let proj_y = ay + t * aby;
    ((px - proj_x).powi(2) + (py - proj_y).powi(2)).sqrt()
}

fn feeler_strength(dist: f32, target_radius: f32) -> f32 {
    if dist <= target_radius {
        1.0
    } else if dist < target_radius + 14.0 {
        1.0 - (dist - target_radius) / 14.0
    } else {
        0.0
    }
}

