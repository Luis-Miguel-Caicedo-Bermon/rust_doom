mod arena;
mod audio;
mod boss;
mod client;
mod enemy;
mod fx;
mod grapple;
mod hit;
mod hud;
mod input;
mod particles;
mod player;
mod protocol;
mod save;
mod server;
mod upgrades;
mod waves;
mod weapon;

use arena::Arena;
use audio::GameAudio;
use boss::NeonColossus;
use client::{parse_manual_addr, LanDiscovery, NetClient};
use enemy::{draw_drone_telegraphs, draw_orbs, update_orbs, Enemy, PlasmaOrb};
use fx::CombatFx;
use grapple::{detonate_node, Grapple, PlasmaNodeField, NODE_DAMAGE, NODE_EXPLODE_RADIUS};
use hud::{GameState, Hud, JoinMenuAction, MenuAction, PauseAction};
use input::TouchControls;
use particles::ParticleSystem;
use player::Player;
use protocol::{ServerMessage, GAME_PORT};
use save::HighScore;
use server::ServerHandle;
use std::net::SocketAddr;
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
    // Multijugador LAN (Listen Server + Cliente UDP + Descubrimiento)
    server: Option<ServerHandle>,
    net_client: Option<NetClient>,
    lan_discovery: Option<LanDiscovery>,
    manual_ip: String,
    mp_spawn_synced: bool,
    mp_was_alive: bool,
    kill_feed: Vec<(String, f32)>,
    menu_error: Option<String>,
    touch_controls: TouchControls,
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
            server: None,
            net_client: None,
            lan_discovery: None,
            manual_ip: "127.0.0.1".to_string(),
            mp_spawn_synced: false,
            mp_was_alive: true,
            kill_feed: Vec::new(),
            menu_error: None,
            touch_controls: TouchControls::new(),
        }
    }

    /// Bloquea/libera el cursor solo en escritorio (sin pantalla táctil ni Android).
    fn set_gameplay_cursor(&self, locked: bool) {
        if self.touch_controls.is_enabled() || cfg!(target_os = "android") {
            return;
        }
        set_cursor_grab(locked);
        show_mouse(!locked);
    }

    fn current_weapon_slot(&self) -> u8 {
        match self.weapon.kind {
            WeaponKind::PulseShotgun => 1,
            WeaponKind::Railgun => 2,
        }
    }

    fn open_join_menu(&mut self) {
        self.menu_error = None;
        self.lan_discovery = Some(LanDiscovery::start());
        self.state = GameState::JoinMenu;
        self.set_gameplay_cursor(false);
    }

    fn close_join_menu(&mut self) {
        self.lan_discovery = None;
        self.menu_error = None;
        self.state = GameState::MainMenu;
    }

    fn poll_manual_ip_typing(&mut self) {
        while let Some(ch) = get_char_pressed() {
            if (ch.is_ascii_digit() || ch == '.' || ch == ':') && self.manual_ip.len() < 32 {
                self.manual_ip.push(ch);
            }
        }
        if is_key_pressed(KeyCode::Backspace) {
            self.manual_ip.pop();
        }
    }

    fn is_multiplayer(&self) -> bool {
        self.net_client.is_some()
    }

    fn leave_multiplayer(&mut self) {
        if let Some(mut client) = self.net_client.take() {
            client.disconnect();
        }
        if let Some(mut srv) = self.server.take() {
            srv.stop();
        }
        self.lan_discovery = None;
        self.mp_spawn_synced = false;
        self.mp_was_alive = true;
        self.kill_feed.clear();
        self.touch_controls.reset_active_touches();
        self.audio.stop_ambient();
        self.state = GameState::MainMenu;
        self.set_gameplay_cursor(false);
    }

    fn start_host_lan(&mut self) {
        self.leave_multiplayer();
        self.menu_error = None;
        match ServerHandle::start(GAME_PORT, "Sala Neon LAN".to_string()) {
            Ok(srv) => {
                let port = srv.port();
                self.server = Some(srv);
                let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
                self.connect_client_to(addr, "Host".to_string());
            }
            Err(e) => {
                self.menu_error = Some(format!("No se pudo abrir puerto {GAME_PORT}: {e}"));
            }
        }
    }

    fn join_lan_addr(&mut self, addr: SocketAddr) {
        self.leave_multiplayer();
        self.menu_error = None;
        self.connect_client_to(addr, "Jugador".to_string());
    }

    fn connect_client_to(&mut self, addr: SocketAddr, player_name: String) {
        match NetClient::connect(addr, player_name) {
            Ok(client) => {
                self.player = Player::new(0.0, 14.0);
                self.weapon = Weapon::new();
                self.particles.clear();
                self.fx.clear();
                self.mp_spawn_synced = false;
                self.mp_was_alive = true;
                self.kill_feed.clear();
                self.touch_controls.reset_active_touches();
                self.net_client = Some(client);
                self.state = GameState::MultiplayerPlaying;
                self.set_gameplay_cursor(true);
            }
            Err(e) => {
                if let Some(mut srv) = self.server.take() {
                    srv.stop();
                }
                self.menu_error = Some(format!("Error al conectar con {addr}: {e}"));
            }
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
            GameState::Playing | GameState::MultiplayerPlaying => {
                self.state = GameState::Paused;
                self.touch_controls.reset_active_touches();
                self.set_gameplay_cursor(false);
            }
            GameState::Paused => {
                self.state = if self.is_multiplayer() {
                    GameState::MultiplayerPlaying
                } else {
                    GameState::Playing
                };
                self.set_gameplay_cursor(true);
            }
            GameState::JoinMenu => {
                self.close_join_menu();
            }
            GameState::UpgradeMenu => {}
            GameState::GameOver | GameState::MainMenu => {
                self.state = GameState::MainMenu;
                self.audio.stop_ambient();
                self.set_gameplay_cursor(false);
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

        let slot = self.current_weapon_slot();
        let input = self.touch_controls.read_input(player_dt, slot);
        if self.touch_controls.take_pause_pressed() {
            self.handle_escape();
            return;
        }

        self.player.update(&input, &self.arena, player_dt, world_dt);
        self.weapon
            .update(player_dt, &self.player, input.weapon_slot);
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
        if input.grapple {
            if self
                .grapple
                .try_fire(&self.player, &self.arena, self.boss.as_ref())
            {
                self.audio.play_whoosh();
            }
        }

        // Disparo
        if input.shoot {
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
            self.set_gameplay_cursor(false);
        }

        self.particles.update(world_dt);

        if !self.player.is_alive() {
            self.highscore
                .consider(self.waves.wave, self.waves.style);
            self.state = GameState::GameOver;
            self.audio.stop_ambient();
            self.set_gameplay_cursor(false);
        }
    }

    fn update_multiplayer(&mut self, raw_dt: f32, accept_input: bool) {
        self.time += raw_dt;
        self.fx.update(raw_dt);
        self.particles.update(raw_dt);
        for (_, ttl) in self.kill_feed.iter_mut() {
            *ttl -= raw_dt;
        }
        self.kill_feed.retain(|(_, ttl)| *ttl > 0.0);

        let slot = self.current_weapon_slot();
        let mut input = if accept_input && self.player.is_alive() {
            self.touch_controls.read_input(raw_dt, slot)
        } else {
            self.touch_controls.detect_touch();
            input::PlayerInput::default()
        };
        if accept_input && self.touch_controls.take_pause_pressed() {
            self.handle_escape();
            return;
        }
        // Sin bullet-time global en multijugador PvP.
        input.bullet_time = false;

        // Predicción local suave solo si estamos vivos.
        if self.player.is_alive() {
            self.player.update(&input, &self.arena, raw_dt, raw_dt);
        }
        self.weapon
            .update(raw_dt, &self.player, input.weapon_slot);

        if self.player.dash_started {
            self.audio.play_whoosh();
        }

        let (events, my_id, local_snap, rejected_reason, remote_positions) = {
            let Some(client) = self.net_client.as_mut() else {
                return;
            };
            let seq = client.next_seq();
            let net_input = input.with_orientation(seq, self.player.yaw, self.player.pitch);
            client.send_input(net_input);
            let events = client.poll(raw_dt);
            let positions: Vec<(u32, Vec3)> = client
                .remote_players
                .iter()
                .map(|(id, rp)| (*id, rp.pos))
                .collect();
            (
                events,
                client.player_id,
                client.local_snapshot,
                client.rejected_reason.clone(),
                positions,
            )
        };

        // Procesar eventos autoritativos de combate (trazadores, impactos, audio, kill feed).
        let mut local_shotgun_sfx = false;
        let mut local_railgun_sfx = false;
        let mut local_hit_sfx = false;
        let mut local_headshot_sfx = false;

        for ev in events {
            match ev {
                ServerMessage::ShotEvent {
                    shooter_id,
                    origin,
                    end,
                    weapon,
                    hit_player,
                    headshot,
                } => {
                    let is_local = my_id == Some(shooter_id);
                    let o = vec3(origin[0], origin[1], origin[2]);
                    let e = vec3(end[0], end[1], end[2]);
                    let dir = (e - o).normalize_or_zero();
                    let tracer_start = if is_local {
                        let right = self.player.right_xz();
                        o + dir * 0.45 + right * 0.14 - vec3(0.0, 0.09, 0.0)
                    } else {
                        o + dir * 0.35
                    };
                    self.weapon.add_net_tracer(tracer_start, e, weapon, is_local);

                    if is_local {
                        if weapon == 2 {
                            local_railgun_sfx = true;
                        } else {
                            local_shotgun_sfx = true;
                        }
                    }

                    if let Some(victim_id) = hit_player {
                        let spark_col = if headshot {
                            Color::new(1.0, 0.85, 0.2, 1.0)
                        } else {
                            Color::new(1.0, 0.3, 0.65, 1.0)
                        };
                        self.particles.burst(e, if headshot { 18 } else { 10 }, spark_col, 10.0);

                        if is_local {
                            if headshot {
                                self.weapon.headshot_flash = 0.28;
                                local_headshot_sfx = true;
                            } else {
                                self.weapon.hit_flash = 0.18;
                                local_hit_sfx = true;
                            }
                        }
                        if my_id == Some(victim_id) {
                            self.fx
                                .on_damage_from(self.player.pos, self.player.yaw, o);
                        }
                    } else {
                        self.particles
                            .spark(e, -dir, Color::new(0.9, 0.85, 0.4, 1.0));
                    }
                }
                ServerMessage::PlayerKilled {
                    victim_id,
                    killer_id,
                    headshot,
                } => {
                    let killer_label = if my_id == Some(killer_id) {
                        "TU".to_string()
                    } else {
                        format!("P#{killer_id}")
                    };
                    let victim_label = if my_id == Some(victim_id) {
                        "TU".to_string()
                    } else {
                        format!("P#{victim_id}")
                    };
                    let tag = if headshot { " [HEADSHOT]" } else { "" };
                    self.kill_feed.insert(
                        0,
                        (format!("{killer_label}{tag} elimino a {victim_label}"), 4.5),
                    );
                    self.kill_feed.truncate(5);

                    let burst_pos = if my_id == Some(victim_id) {
                        self.player.pos + vec3(0.0, 1.0, 0.0)
                    } else {
                        remote_positions
                            .iter()
                            .find(|(id, _)| *id == victim_id)
                            .map(|(_, p)| *p + vec3(0.0, 1.0, 0.0))
                            .unwrap_or(vec3(0.0, 1.0, 0.0))
                    };
                    self.particles
                        .burst(burst_pos, 32, Color::new(1.0, 0.35, 0.9, 1.0), 12.0);
                    self.audio.play_explosion();
                    if my_id == Some(killer_id) {
                        self.fx.on_kill(!self.player.grounded);
                    }
                }
                _ => {}
            }
        }

        if local_railgun_sfx {
            self.audio.play_railgun();
            self.player.apply_fire_recoil();
        } else if local_shotgun_sfx {
            self.audio.play_shotgun();
            self.player.apply_fire_recoil();
        }
        if local_headshot_sfx {
            self.audio.play_headshot();
            self.fx.on_headshot();
        } else if local_hit_sfx {
            self.audio.play_hit();
        }

        // Reconciliación con el estado autoritativo del Listen Server.
        if let Some(snap) = local_snap {
            let srv_pos = vec3(snap.pos[0], snap.pos[1], snap.pos[2]);
            let srv_vel = vec3(snap.vel[0], snap.vel[1], snap.vel[2]);
            self.player.health = snap.health;

            // Detectar transición muerto -> vivo (respawn autoritativo).
            if !self.mp_was_alive && snap.alive {
                self.mp_spawn_synced = false;
            }
            self.mp_was_alive = snap.alive;

            if !self.mp_spawn_synced {
                self.player.pos = srv_pos;
                self.player.vel = srv_vel;
                self.player.set_orientation(snap.yaw, snap.pitch);
                self.mp_spawn_synced = true;
            } else if snap.alive {
                let err = (self.player.pos - srv_pos).length();
                if err > 2.5 {
                    self.player.pos = srv_pos;
                    self.player.vel = srv_vel;
                } else {
                    let blend = (18.0 * raw_dt).min(1.0);
                    self.player.pos = self.player.pos.lerp(srv_pos, blend);
                    self.player.vel = self.player.vel.lerp(srv_vel, blend);
                }
            }
        }

        if let Some(reason) = rejected_reason {
            self.leave_multiplayer();
            self.menu_error = Some(reason);
        }
    }

    fn render(&self) -> (MenuAction, JoinMenuAction, PauseAction) {
        let shake = if matches!(
            self.state,
            GameState::Playing | GameState::MultiplayerPlaying
        ) {
            self.fx.shake_offset()
        } else {
            Vec3::ZERO
        };

        let cam = match self.state {
            GameState::MainMenu | GameState::JoinMenu => Player::menu_orbit_camera(self.time),
            _ => self.player.camera_with_shake(shake),
        };
        set_camera(&cam);
        self.arena.draw(self.time);

        if self.is_multiplayer() {
            if let Some(client) = &self.net_client {
                client.draw_remote_players(self.time);
            }
            self.weapon.draw_tracers();
            self.particles.draw();
        } else {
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
        }

        set_default_camera();

        match self.state {
            GameState::MainMenu => (
                self.hud
                    .draw_main_menu(&self.highscore, self.menu_error.as_deref()),
                JoinMenuAction::None,
                PauseAction::None,
            ),
            GameState::JoinMenu => {
                let rooms = self
                    .lan_discovery
                    .as_ref()
                    .map(|d| d.rooms())
                    .unwrap_or_default();
                let warn = self
                    .lan_discovery
                    .as_ref()
                    .and_then(|d| d.bind_warning.as_deref());
                let ja = self.hud.draw_join_menu(
                    &rooms,
                    &self.manual_ip,
                    warn,
                    self.menu_error.as_deref(),
                    self.time,
                );
                (MenuAction::None, ja, PauseAction::None)
            }
            GameState::UpgradeMenu => {
                let pa = self.hud.draw(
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
                (MenuAction::None, JoinMenuAction::None, pa)
            }
            GameState::MultiplayerPlaying => {
                if self.player.is_alive() {
                    self.weapon.draw_viewmodel(&self.player);
                }
                let pa = if let Some(client) = &self.net_client {
                    self.hud.draw_multiplayer(
                        &self.player,
                        &self.weapon,
                        &self.fx,
                        client,
                        &self.kill_feed,
                        self.server.is_some(),
                        false,
                    )
                } else {
                    PauseAction::None
                };
                self.touch_controls.draw(self.current_weapon_slot());
                (MenuAction::None, JoinMenuAction::None, pa)
            }
            GameState::Paused if self.is_multiplayer() => {
                if self.player.is_alive() {
                    self.weapon.draw_viewmodel(&self.player);
                }
                let pa = if let Some(client) = &self.net_client {
                    self.hud.draw_multiplayer(
                        &self.player,
                        &self.weapon,
                        &self.fx,
                        client,
                        &self.kill_feed,
                        self.server.is_some(),
                        true,
                    )
                } else {
                    PauseAction::None
                };
                (MenuAction::None, JoinMenuAction::None, pa)
            }
            _ => {
                if self.state != GameState::GameOver {
                    self.weapon.draw_viewmodel(&self.player);
                }
                let pa = self.hud.draw(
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
                if self.state == GameState::Playing {
                    self.touch_controls.draw(self.current_weapon_slot());
                }
                (MenuAction::None, JoinMenuAction::None, pa)
            }
        }
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let mut game = Game::new().await;
    game.set_gameplay_cursor(false);

    loop {
        let raw_dt = get_frame_time().min(0.05);
        game.hud.update_fps(raw_dt);
        game.touch_controls.detect_touch();
        if matches!(game.state, GameState::MainMenu | GameState::JoinMenu) {
            game.time += raw_dt;
        }

        if is_key_pressed(KeyCode::Escape) {
            game.handle_escape();
        }

        match game.state {
            GameState::MainMenu => {}
            GameState::JoinMenu => {
                if let Some(disc) = game.lan_discovery.as_mut() {
                    disc.poll();
                }
                game.poll_manual_ip_typing();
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
                        game.set_gameplay_cursor(true);
                    }
                }
            }
            GameState::Playing => {
                game.update_playing(raw_dt);
            }
            GameState::MultiplayerPlaying => {
                game.update_multiplayer(raw_dt, true);
            }
            GameState::Paused => {
                if game.is_multiplayer() {
                    game.update_multiplayer(raw_dt, false);
                    if is_key_pressed(KeyCode::Q) {
                        game.leave_multiplayer();
                    }
                }
            }
            GameState::GameOver => {}
        }

        let (menu_action, join_action, pause_action) = game.render();
        match menu_action {
            MenuAction::None => {}
            MenuAction::PlaySinglePlayer => {
                game.menu_error = None;
                game.reset_run();
                game.state = GameState::Playing;
                game.set_gameplay_cursor(true);
            }
            MenuAction::HostLan => {
                game.start_host_lan();
            }
            MenuAction::JoinLan => {
                game.open_join_menu();
            }
        }

        match join_action {
            JoinMenuAction::None => {}
            JoinMenuAction::Connect(addr) => {
                game.join_lan_addr(addr);
            }
            JoinMenuAction::ConnectManual => {
                match parse_manual_addr(&game.manual_ip, GAME_PORT) {
                    Ok(addr) => game.join_lan_addr(addr),
                    Err(e) => game.menu_error = Some(e),
                }
            }
            JoinMenuAction::Back => {
                game.close_join_menu();
            }
        }

        match pause_action {
            PauseAction::None => {}
            PauseAction::Resume => {
                game.handle_escape();
            }
            PauseAction::ExitToMenu => {
                if game.is_multiplayer() {
                    game.leave_multiplayer();
                } else {
                    game.audio.stop_ambient();
                    game.state = GameState::MainMenu;
                    game.set_gameplay_cursor(false);
                }
            }
        }

        next_frame().await;
    }
}
