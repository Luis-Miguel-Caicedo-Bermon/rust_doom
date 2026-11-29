mod arena;
mod audio;
mod boss;
mod enemy;
mod fx;
mod grapple;
mod hit;
mod hud;
mod particles;
mod player;
mod save;
mod upgrades;
mod waves;
mod weapon;

use arena::Arena;
use audio::GameAudio;
use boss::NeonColossus;
use enemy::{draw_drone_telegraphs, draw_orbs, update_orbs, Enemy, PlasmaOrb};
use fx::CombatFx;
use grapple::{detonate_node, Grapple, PlasmaNodeField, NODE_DAMAGE, NODE_EXPLODE_RADIUS};
use hud::{GameState, Hud};
use particles::ParticleSystem;
use player::Player;
use save::HighScore;
use upgrades::{PlayerUpgrades, UpgradeMenu};
use waves::WaveSystem;
use weapon::{Weapon, WeaponKind};

use macroquad::prelude::*;

const SLAM_RADIUS: f32 = 7.0;
const SLAM_DAMAGE: f32 = 35.0;
const DASH_EXPLODE_RADIUS: f32 = 2.6;
const DASH_EXPLODE_DAMAGE: f32 = 22.0;

fn window_conf() -> Conf {
    Conf {
        window_title: "RUST DOOM — Neon Vertical v1.0".to_owned(),
        window_width: 1280,
        window_height: 720,
        high_dpi: false,
        sample_count: 4,
        ..Default::default()
    }
}

struct Game {
    arena: Arena,
    player: Player,
    enemies: Vec<Enemy>,
    orbs: Vec<PlasmaOrb>,
    particles: ParticleSystem,
    weapon: Weapon,
    waves: WaveSystem,
    hud: Hud,
    upgrades: PlayerUpgrades,
    upgrade_menu: Option<UpgradeMenu>,
    boss: Option<NeonColossus>,
    grapple: Grapple,
    nodes: PlasmaNodeField,
    fx: CombatFx,
    audio: GameAudio,
    highscore: HighScore,
    state: GameState,
    time: f32,
}

impl Game {
    async fn new() -> Self {
        let audio = GameAudio::load().await;
        Self {
            arena: Arena::neon_vertical(),
            player: Player::new(0.0, 4.0),
            enemies: Vec::new(),
            orbs: Vec::new(),
            particles: ParticleSystem::new(),
            weapon: Weapon::new(),
            waves: WaveSystem::new(),
            hud: Hud::new(),
            upgrades: PlayerUpgrades::new(),
            upgrade_menu: None,
            boss: None,
            grapple: Grapple::new(),
            nodes: PlasmaNodeField::new(),
            fx: CombatFx::new(),
            audio,
            highscore: HighScore::load(),
            state: GameState::MainMenu,
            time: 0.0,
        }
    }

    fn reset_run(&mut self) {
        self.player = Player::new(0.0, 4.0);
        self.enemies.clear();
        self.orbs.clear();
        self.particles.clear();
        self.weapon = Weapon::new();
        self.upgrades = PlayerUpgrades::new();
        self.upgrade_menu = None;
        self.boss = None;
        self.grapple = Grapple::new();
        self.nodes.respawn();
        self.fx.clear();
        self.waves.reset();
        self.boss = self.waves.start_next();
        self.nodes.respawn();
        self.audio.start_ambient();
    }

    fn handle_escape(&mut self) {
        match self.state {
            GameState::Playing => {
                self.state = GameState::Paused;
                set_cursor_grab(false);
                show_mouse(true);
            }
            GameState::Paused => {
                self.state = GameState::Playing;
                set_cursor_grab(true);
                show_mouse(false);
            }
            GameState::UpgradeMenu => {}
            GameState::GameOver | GameState::MainMenu => {
                self.state = GameState::MainMenu;
                self.audio.stop_ambient();
                set_cursor_grab(false);
                show_mouse(true);
            }
        }
    }

    fn apply_node_blasts(&mut self, indices: &[usize]) {
        let mut all_origins = Vec::new();
        let mut any_chain = false;
        for &idx in indices {
            let blast = detonate_node(&mut self.nodes.nodes, idx);
            if blast.chained {
                any_chain = true;
            }
            all_origins.extend(blast.origins);
        }
        if all_origins.is_empty() {
            return;
        }
        if any_chain {
            self.fx.on_chain_explosion();
        } else {
            self.fx.add_shake(0.28);
        }
        self.audio.play_explosion();

        for origin in &all_origins {
            self.particles.burst(*origin, 36, Color::new(0.4, 1.0, 0.7, 1.0), 14.0);
            for e in self.enemies.iter_mut() {
                if !e.alive {
                    continue;
                }
                let d = (e.pos - *origin).length();
                if d < NODE_EXPLODE_RADIUS {
                    let falloff = 1.0 - d / NODE_EXPLODE_RADIUS;
                    let killed = e.take_damage(NODE_DAMAGE * falloff);
                    let dir = (e.pos - *origin + vec3(0.0, 0.5, 0.0)).normalize_or_zero();
                    e.apply_impulse(dir * (16.0 * falloff) + vec3(0.0, 7.0 * falloff, 0.0));
                    if killed {
                        self.waves
                            .on_kill(!self.player.grounded, self.player.bullet_time);
                        self.fx.on_kill(!self.player.grounded);
                        self.player.add_energy(22.0);
                        self.particles.burst(
                            e.pos + vec3(0.0, 0.8, 0.0),
                            22,
                            Color::new(1.0, 0.35, 0.9, 1.0),
                            10.0,
                        );
                    }
                }
            }
            if let Some(boss) = self.boss.as_mut() {
                if boss.alive {
                    let d = (boss.core_center() - *origin).length();
                    if d < NODE_EXPLODE_RADIUS + 1.5 {
                        let falloff = 1.0 - d / (NODE_EXPLODE_RADIUS + 1.5);
                        let (_, _, dead) =
                            boss.apply_hit(NODE_DAMAGE * 0.65 * falloff, None, true);
                        if dead {
                            self.on_boss_slain();
                        }
                    }
                }
            }
        }
    }

    fn on_boss_slain(&mut self) {
        if let Some(boss) = self.boss.as_ref() {
            self.particles.burst(
                boss.core_center(),
                80,
                Color::new(1.0, 0.45, 0.2, 1.0),
                18.0,
            );
            self.particles.burst(
                boss.core_center(),
                50,
                Color::new(1.0, 0.8, 0.2, 1.0),
                12.0,
            );
        }
        self.waves.on_boss_kill();
        self.fx.on_boss_slain();
        self.audio.play_explosion();
        self.player.add_energy(50.0);
    }

    fn update_playing(&mut self, raw_dt: f32) {
        let player_dt = raw_dt;
        let mut world_dt = if self.player.bullet_time {
            raw_dt * 0.25
        } else {
            raw_dt
        };
        world_dt *= self.fx.world_scale();
        self.time += world_dt;

        self.player.update(&self.arena, player_dt, world_dt);
        self.weapon.update(player_dt, &self.player);
        self.grapple.update(&mut self.player, player_dt);
        self.fx.update(player_dt);
        self.audio.update_bullet_time(self.player.bullet_time);

        if self.player.bullet_time_started {
            self.audio.play_bass_drop();
        }
        if self.player.dash_started {
            self.audio.play_whoosh();
        }
        if let Some(from) = self.player.last_hit_from {
            self.fx
                .on_damage_from(self.player.pos, self.player.yaw, from);
        }

        // Gancho
        if is_key_pressed(KeyCode::E) || is_mouse_button_pressed(MouseButton::Middle) {
            if self
                .grapple
                .try_fire(&self.player, &self.arena, self.boss.as_ref())
            {
                self.audio.play_whoosh();
            }
        }

        // Disparo
        if is_mouse_button_pressed(MouseButton::Left) {
            let result = self.weapon.try_fire(
                &mut self.player,
                &mut self.enemies,
                self.boss.as_mut(),
                &mut self.nodes.nodes,
                &mut self.particles,
                &mut self.waves,
            );
            if result.fired {
                match self.weapon.kind {
                    WeaponKind::PulseShotgun => self.audio.play_shotgun(),
                    WeaponKind::Railgun => self.audio.play_railgun(),
                }
                if result.headshots > 0 {
                    self.audio.play_headshot();
                    self.fx.on_headshot();
                } else if result.hit_something {
                    self.audio.play_hit();
                }
                for _ in 0..result.kills {
                    self.waves
                        .on_kill(!self.player.grounded, self.player.bullet_time);
                    self.fx.on_kill(!self.player.grounded);
                    self.player.add_energy(22.0);
                }
                if !result.node_hits.is_empty() {
                    self.apply_node_blasts(&result.node_hits);
                }
                if result.boss_killed {
                    self.on_boss_slain();
                }
            }
        }

        for e in self.enemies.iter_mut() {
            e.update(&self.arena, &mut self.player, &mut self.orbs, world_dt);
        }
        update_orbs(&mut self.orbs, &mut self.player, world_dt);

        if let Some(boss) = self.boss.as_mut() {
            boss.update(&mut self.player, &mut self.orbs, world_dt);
            if boss.just_died {
                self.on_boss_slain();
            }
        }

        // Dash explosivo
        if self.player.explosive_dash && self.player.dash_timer > 0.0 {
            for e in self.enemies.iter_mut() {
                if !e.alive || e.dash_hit_gen == self.player.dash_gen {
                    continue;
                }
                let d = (e.pos - self.player.pos).length();
                if d < DASH_EXPLODE_RADIUS {
                    e.dash_hit_gen = self.player.dash_gen;
                    let falloff = 1.0 - d / DASH_EXPLODE_RADIUS;
                    let killed = e.take_damage(DASH_EXPLODE_DAMAGE * falloff);
                    let dir =
                        (e.pos - self.player.pos + vec3(0.0, 0.4, 0.0)).normalize_or_zero();
                    e.apply_impulse(dir * (14.0 * falloff) + vec3(0.0, 6.0 * falloff, 0.0));
                    self.particles.spark(
                        e.pos + vec3(0.0, 0.6, 0.0),
                        dir,
                        Color::new(1.0, 0.4, 0.9, 1.0),
                    );
                    if killed {
                        self.particles.burst(
                            e.pos + vec3(0.0, 0.8, 0.0),
                            22,
                            Color::new(1.0, 0.35, 0.9, 1.0),
                            11.0,
                        );
                        self.waves
                            .on_kill(!self.player.grounded, self.player.bullet_time);
                        self.fx.on_kill(!self.player.grounded);
                        self.player.add_energy(22.0);
                    }
                }
            }
        }

        // Ground slam
        if let Some(impact) = self.player.slam_impact {
            self.particles.burst(
                impact + vec3(0.0, 0.3, 0.0),
                40,
                Color::new(0.4, 0.9, 1.0, 1.0),
                12.0,
            );
            self.fx.add_shake(0.2);
            for e in self.enemies.iter_mut() {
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
                        self.particles.burst(
                            e.pos + vec3(0.0, 0.8, 0.0),
                            24,
                            Color::new(1.0, 0.4, 0.9, 1.0),
                            10.0,
                        );
                        self.waves
                            .on_kill(!self.player.grounded, self.player.bullet_time);
                        self.fx.on_kill(!self.player.grounded);
                        self.player.add_energy(22.0);
                    }
                }
            }
        }

        let boss_alive = self.boss.as_ref().map(|b| b.alive).unwrap_or(false);
        self.waves
            .update(&mut self.enemies, boss_alive, world_dt);
        if self.waves.awaiting_upgrade {
            self.upgrade_menu = Some(UpgradeMenu::roll());
            self.state = GameState::UpgradeMenu;
            set_cursor_grab(false);
            show_mouse(true);
        }

        self.particles.update(world_dt);

        if !self.player.is_alive() {
            self.highscore
                .consider(self.waves.wave, self.waves.style);
            self.state = GameState::GameOver;
            self.audio.stop_ambient();
            set_cursor_grab(false);
            show_mouse(true);
        }
    }

    fn render(&self) {
        let shake = if self.state == GameState::Playing {
            self.fx.shake_offset()
        } else {
            Vec3::ZERO
        };

        let cam = match self.state {
            GameState::MainMenu => Player::menu_orbit_camera(self.time),
            _ => self.player.camera_with_shake(shake),
        };
        set_camera(&cam);
        self.arena.draw(self.time);
        for e in &self.enemies {
            e.draw(self.time);
        }
        if let Some(boss) = &self.boss {
            boss.draw(self.time);
        }
        self.nodes.draw(self.time);
        draw_drone_telegraphs(&self.enemies, self.player.eye_pos());
        draw_orbs(&self.orbs, self.time);
        self.weapon.draw_tracers();
        self.grapple.draw(self.player.eye_pos());
        self.particles.draw();

        if let Some(impact) = self.player.slam_impact {
            draw_cube_wires(
                impact + vec3(0.0, 0.2, 0.0),
                vec3(SLAM_RADIUS * 2.0, 0.2, SLAM_RADIUS * 2.0),
                Color::new(0.5, 1.0, 1.0, 0.8),
            );
        }

        set_default_camera();

        match self.state {
            GameState::MainMenu => {
                let _ = self.hud.draw_main_menu(&self.highscore);
            }
            GameState::UpgradeMenu => {
                self.hud.draw(
                    &self.player,
                    &self.weapon,
                    &self.waves,
                    &self.grapple,
                    self.boss.as_ref(),
                    &self.fx,
                    self.state,
                    self.upgrade_menu.as_ref(),
                    &self.highscore,
                );
            }
            _ => {
                if self.state != GameState::GameOver {
                    self.weapon.draw_viewmodel(&self.player);
                }
                self.hud.draw(
                    &self.player,
                    &self.weapon,
                    &self.waves,
                    &self.grapple,
                    self.boss.as_ref(),
                    &self.fx,
                    self.state,
                    self.upgrade_menu.as_ref(),
                    &self.highscore,
                );
            }
        }
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let mut game = Game::new().await;
    set_cursor_grab(false);
    show_mouse(true);

    loop {
        let raw_dt = get_frame_time().min(0.05);
        game.hud.update_fps(raw_dt);
        if game.state == GameState::MainMenu {
            game.time += raw_dt;
        }

        if is_key_pressed(KeyCode::Escape) {
            game.handle_escape();
        }

        match game.state {
            GameState::MainMenu => {
                // El menú se dibuja tras 3D; input aquí.
                // render dibuja UI; comprobamos play con snapshot del hover en draw —
                // mejor: check botón aquí duplicando lógica ligera.
                let sw = screen_width();
                let sh = screen_height();
                let bw = 220.0;
                let bh = 56.0;
                let bx = (sw - bw) * 0.5;
                let by = sh * 0.42;
                let (mx, my) = mouse_position();
                let hover = mx >= bx && mx <= bx + bw && my >= by && my <= by + bh;
                if (hover && is_mouse_button_pressed(MouseButton::Left))
                    || is_key_pressed(KeyCode::Enter)
                    || is_key_pressed(KeyCode::Space)
                {
                    game.reset_run();
                    game.state = GameState::Playing;
                    set_cursor_grab(true);
                    show_mouse(false);
                }
            }
            GameState::UpgradeMenu => {
                if let Some(menu) = game.upgrade_menu.as_ref() {
                    if let Some(idx) = menu.poll_choice() {
                        let id = menu.choices[idx];
                        game.upgrades
                            .apply(id, &mut game.player, &mut game.weapon);
                        game.upgrade_menu = None;
                        game.boss = game.waves.start_next();
                        game.nodes.respawn();
                        game.state = GameState::Playing;
                        set_cursor_grab(true);
                        show_mouse(false);
                    }
                }
            }
            GameState::Playing => {
                game.update_playing(raw_dt);
            }
            GameState::Paused | GameState::GameOver => {}
        }

        game.render();
        next_frame().await;
    }
}
