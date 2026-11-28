mod arena;
mod enemy;
mod hud;
mod particles;
mod player;
mod upgrades;
mod waves;
mod weapon;

use arena::Arena;
use enemy::{draw_drone_telegraphs, draw_orbs, update_orbs, Enemy, PlasmaOrb};
use hud::{GameState, Hud};
use particles::ParticleSystem;
use player::Player;
use upgrades::{PlayerUpgrades, UpgradeMenu};
use waves::WaveSystem;
use weapon::Weapon;

use macroquad::prelude::*;

const SLAM_RADIUS: f32 = 7.0;
const SLAM_DAMAGE: f32 = 35.0;
const DASH_EXPLODE_RADIUS: f32 = 2.6;
const DASH_EXPLODE_DAMAGE: f32 = 22.0;

fn window_conf() -> Conf {
    Conf {
        window_title: "RUST DOOM — Neon Vertical".to_owned(),
        window_width: 1280,
        window_height: 720,
        high_dpi: false,
        sample_count: 4,
        ..Default::default()
    }
}

fn reset_game(
    player: &mut Player,
    enemies: &mut Vec<Enemy>,
    orbs: &mut Vec<PlasmaOrb>,
    particles: &mut ParticleSystem,
    weapon: &mut Weapon,
    waves: &mut WaveSystem,
    upgrades: &mut PlayerUpgrades,
    upgrade_menu: &mut Option<UpgradeMenu>,
) {
    *player = Player::new(0.0, 4.0);
    enemies.clear();
    orbs.clear();
    particles.clear();
    *weapon = Weapon::new();
    *upgrades = PlayerUpgrades::new();
    *upgrade_menu = None;
    waves.reset();
    waves.start_next();
}

#[macroquad::main(window_conf)]
async fn main() {
    let arena = Arena::neon_vertical();
    let mut player = Player::new(0.0, 4.0);
    let mut enemies: Vec<Enemy> = Vec::new();
    let mut orbs: Vec<PlasmaOrb> = Vec::new();
    let mut particles = ParticleSystem::new();
    let mut weapon = Weapon::new();
    let mut waves = WaveSystem::new();
    let mut hud = Hud::new();
    let mut upgrades = PlayerUpgrades::new();
    let mut upgrade_menu: Option<UpgradeMenu> = None;
    let mut state = GameState::Playing;
    let mut time = 0.0;

    waves.start_next();
    set_cursor_grab(true);
    show_mouse(false);

    loop {
        // Clamp duro de dt para evitar tunneling con tirones de FPS.
        let raw_dt = get_frame_time().min(0.05);
        hud.update_fps(raw_dt);

        if is_key_pressed(KeyCode::Escape) {
            match state {
                GameState::Playing => {
                    state = GameState::Paused;
                    set_cursor_grab(false);
                    show_mouse(true);
                }
                GameState::Paused => {
                    state = GameState::Playing;
                    set_cursor_grab(true);
                    show_mouse(false);
                }
                GameState::UpgradeMenu => {
                    // No cerrar el menú de mejoras con ESC: hay que elegir carta.
                }
                GameState::GameOver => {
                    reset_game(
                        &mut player,
                        &mut enemies,
                        &mut orbs,
                        &mut particles,
                        &mut weapon,
                        &mut waves,
                        &mut upgrades,
                        &mut upgrade_menu,
                    );
                    state = GameState::Playing;
                    set_cursor_grab(true);
                    show_mouse(false);
                }
            }
        }

        if state == GameState::UpgradeMenu {
            if let Some(menu) = upgrade_menu.as_ref() {
                if let Some(idx) = menu.poll_choice() {
                    let id = menu.choices[idx];
                    upgrades.apply(id, &mut player, &mut weapon);
                    upgrade_menu = None;
                    waves.start_next();
                    state = GameState::Playing;
                    set_cursor_grab(true);
                    show_mouse(false);
                }
            }
        }

        if state == GameState::Playing {
            // Mira/input a tiempo real; mundo a 25% en bullet-time.
            let player_dt = raw_dt;
            let world_dt = if player.bullet_time {
                raw_dt * 0.25
            } else {
                raw_dt
            };
            time += world_dt;

            player.update(&arena, player_dt, world_dt);
            weapon.update(player_dt, &player);

            // Disparo (tiempo jugador).
            if is_mouse_button_pressed(MouseButton::Left) {
                let result = weapon.try_fire(&mut player, &mut enemies, &mut particles, &mut waves);
                if result.fired {
                    for _ in 0..result.kills {
                        waves.on_kill(!player.grounded, player.bullet_time);
                        player.add_energy(22.0);
                    }
                }
            }

            for e in enemies.iter_mut() {
                e.update(&arena, &mut player, &mut orbs, world_dt);
            }
            update_orbs(&mut orbs, &mut player, world_dt);

            // Dash explosivo (mejora).
            if player.explosive_dash && player.dash_timer > 0.0 {
                for e in enemies.iter_mut() {
                    if !e.alive || e.dash_hit_gen == player.dash_gen {
                        continue;
                    }
                    let d = (e.pos - player.pos).length();
                    if d < DASH_EXPLODE_RADIUS {
                        e.dash_hit_gen = player.dash_gen;
                        let falloff = 1.0 - d / DASH_EXPLODE_RADIUS;
                        let killed = e.take_damage(DASH_EXPLODE_DAMAGE * falloff);
                        let dir = (e.pos - player.pos + vec3(0.0, 0.4, 0.0)).normalize_or_zero();
                        e.apply_impulse(dir * (14.0 * falloff) + vec3(0.0, 6.0 * falloff, 0.0));
                        particles.spark(
                            e.pos + vec3(0.0, 0.6, 0.0),
                            dir,
                            Color::new(1.0, 0.4, 0.9, 1.0),
                        );
                        if killed {
                            particles.burst(
                                e.pos + vec3(0.0, 0.8, 0.0),
                                22,
                                Color::new(1.0, 0.35, 0.9, 1.0),
                                11.0,
                            );
                            waves.on_kill(!player.grounded, player.bullet_time);
                            player.add_energy(22.0);
                        }
                    }
                }
            }

            // Ground slam shockwave.
            if let Some(impact) = player.slam_impact {
                particles.burst(impact + vec3(0.0, 0.3, 0.0), 40, Color::new(0.4, 0.9, 1.0, 1.0), 12.0);
                for e in enemies.iter_mut() {
                    if !e.alive {
                        continue;
                    }
                    let d = (e.pos - impact).length();
                    if d < SLAM_RADIUS {
                        let falloff = 1.0 - d / SLAM_RADIUS;
                        let killed = e.take_damage(SLAM_DAMAGE * falloff);
                        let dir = (e.pos - impact + vec3(0.0, 0.5, 0.0)).normalize_or_zero();
                        e.apply_impulse(dir * (18.0 * falloff) + vec3(0.0, 8.0 * falloff, 0.0));
                        if killed {
                            particles.burst(
                                e.pos + vec3(0.0, 0.8, 0.0),
                                24,
                                Color::new(1.0, 0.4, 0.9, 1.0),
                                10.0,
                            );
                            waves.on_kill(!player.grounded, player.bullet_time);
                            player.add_energy(22.0);
                        }
                    }
                }
            }

            waves.update(&mut enemies, world_dt);
            if waves.awaiting_upgrade {
                upgrade_menu = Some(UpgradeMenu::roll());
                state = GameState::UpgradeMenu;
                set_cursor_grab(false);
                show_mouse(true);
            }

            particles.update(world_dt);

            if !player.is_alive() {
                state = GameState::GameOver;
                set_cursor_grab(false);
                show_mouse(true);
            }
        }

        // --- Render 3D ---
        let cam = player.camera();
        set_camera(&cam);
        arena.draw(time);
        for e in &enemies {
            e.draw(time);
        }
        draw_drone_telegraphs(&enemies, player.eye_pos());
        draw_orbs(&orbs, time);
        weapon.draw_tracers();
        particles.draw();

        // Anillo visual del slam residual.
        if let Some(impact) = player.slam_impact {
            draw_cube_wires(
                impact + vec3(0.0, 0.2, 0.0),
                vec3(SLAM_RADIUS * 2.0, 0.2, SLAM_RADIUS * 2.0),
                Color::new(0.5, 1.0, 1.0, 0.8),
            );
        }

        set_default_camera();

        if state != GameState::UpgradeMenu {
            weapon.draw_viewmodel(&player);
        }
        hud.draw(
            &player,
            &weapon,
            &waves,
            state,
            upgrade_menu.as_ref(),
        );

        next_frame().await;
    }
}
