//! Listen Server autoritativo UDP en hilo separado (tick fijo 60 Hz, snapshots 30 Hz).
//! Reutiliza `Arena::neon_vertical()`, `Player` y `hit::ray_sphere` sin contexto gráfico.

use crate::arena::{Aabb, Arena};
use crate::hit::ray_sphere;
use crate::input::PlayerInput;
use crate::player::Player;
use crate::protocol::{
    decode, encode, ClientMessage, PlayerId, PlayerSnapshot, RoomAnnouncement, ServerMessage,
    DISCOVERY_PORT, MAX_PACKET_SIZE, PROTOCOL_VERSION,
};
use macroquad::prelude::{vec3, Vec3};
use std::collections::HashMap;
use std::io;
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub const TICK_RATE: u16 = 60;
const TICK_DT: f32 = 1.0 / TICK_RATE as f32;
const SNAPSHOT_EVERY_N_TICKS: u32 = 2; // 60 Hz / 2 = 30 Hz snapshots
pub const MAX_PLAYERS: usize = 8;
const CLIENT_TIMEOUT: Duration = Duration::from_secs(5);
const BROADCAST_INTERVAL: Duration = Duration::from_secs(1);

// Constantes de combate autoritativo PvP
const SHOTGUN_COOLDOWN: f32 = 0.48;
const SHOTGUN_PELLETS: i32 = 7;
const SHOTGUN_RANGE: f32 = 48.0;
const SHOTGUN_DAMAGE: f32 = 11.0;
const SHOTGUN_SPREAD: f32 = 0.045;

const RAILGUN_COOLDOWN: f32 = 1.15;
const RAILGUN_RANGE: f32 = 70.0;
const RAILGUN_DAMAGE: f32 = 45.0;

const HEADSHOT_MULT: f32 = 2.0;
const PLAYER_HEAD_OFFSET_Y: f32 = 1.56;
const PLAYER_HEAD_RADIUS: f32 = 0.28;
const PLAYER_BODY_OFFSET_Y: f32 = 0.92;
const PLAYER_BODY_RADIUS: f32 = 0.48;
pub const RESPAWN_DELAY: f32 = 2.5;

/// Puntos de spawn distribuidos en la arena vertical.
pub const SPAWN_POINTS: [(f32, f32); 8] = [
    (0.0, 14.0),
    (0.0, -14.0),
    (14.0, 0.0),
    (-14.0, 0.0),
    (12.0, 12.0),
    (-12.0, -12.0),
    (12.0, -12.0),
    (-12.0, 12.0),
];

/// PRNG determinista en Rust puro (Xorshift64) para dispersión de escopeta en el servidor
/// sin tocar `macroquad::rand` desde un hilo secundario.
struct ServerRng {
    state: u64,
}

impl ServerRng {
    fn new(seed: u64) -> Self {
        Self {
            state: if seed == 0 { 0x9E37_79B9_7F4A_7C15 } else { seed },
        }
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x
    }

    /// Devuelve un f32 uniforme en `[-1.0, 1.0]`.
    fn next_signed(&mut self) -> f32 {
        let v = (self.next_u64() >> 40) as f32 / ((1u32 << 24) as f32);
        v * 2.0 - 1.0
    }
}

/// Intersección rayo-AABB (método slab) para oclusión de disparos contra pilares/paredes.
fn ray_aabb(origin: Vec3, dir: Vec3, aabb: &Aabb, max_dist: f32) -> Option<f32> {
    let mut tmin = 0.0_f32;
    let mut tmax = max_dist;

    for axis in 0..3 {
        let (o, d, bmin, bmax) = match axis {
            0 => (origin.x, dir.x, aabb.min.x, aabb.max.x),
            1 => (origin.y, dir.y, aabb.min.y, aabb.max.y),
            _ => (origin.z, dir.z, aabb.min.z, aabb.max.z),
        };
        if d.abs() < 1e-6 {
            if o < bmin || o > bmax {
                return None;
            }
        } else {
            let inv = 1.0 / d;
            let mut t1 = (bmin - o) * inv;
            let mut t2 = (bmax - o) * inv;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            tmin = tmin.max(t1);
            tmax = tmax.min(t2);
            if tmin > tmax {
                return None;
            }
        }
    }
    if tmin >= 0.0 && tmin <= max_dist {
        Some(tmin)
    } else {
        None
    }
}

/// Distancia mínima hasta un sólido de la arena o el suelo.
fn ray_arena_dist(origin: Vec3, dir: Vec3, arena: &Arena, max_dist: f32) -> f32 {
    let mut best = max_dist;
    // Suelo y = floor_y
    if dir.y < -1e-6 {
        let t_floor = (arena.floor_y - origin.y) / dir.y;
        if t_floor >= 0.0 && t_floor < best {
            best = t_floor;
        }
    }
    for solid in &arena.solids {
        if let Some(t) = ray_aabb(origin, dir, solid, best) {
            if t < best {
                best = t;
            }
        }
    }
    best
}

struct ConnectedClient {
    id: PlayerId,
    #[allow(dead_code)]
    name: String,
    addr: SocketAddr,
    player: Player,
    last_seen: Instant,
    latest_input: PlayerInput,
    latched_jump: bool,
    latched_dash: bool,
    latched_slam: bool,
    latched_shoot: bool,
    latched_grapple: bool,
    latched_weapon_slot: u8,
    weapon_kind: u8,
    weapon_cooldown: f32,
    respawn_timer: f32,
    kills: u16,
    deaths: u16,
}

impl ConnectedClient {
    fn new(id: PlayerId, name: String, addr: SocketAddr, spawn_idx: usize) -> Self {
        let mut client = Self {
            id,
            name,
            addr,
            player: Player::new(0.0, 0.0),
            last_seen: Instant::now(),
            latest_input: PlayerInput::default(),
            latched_jump: false,
            latched_dash: false,
            latched_slam: false,
            latched_shoot: false,
            latched_grapple: false,
            latched_weapon_slot: 0,
            weapon_kind: 1, // PulseShotgun por defecto
            weapon_cooldown: 0.0,
            respawn_timer: 0.0,
            kills: 0,
            deaths: 0,
        };
        client.respawn_at(spawn_idx);
        client
    }

    fn respawn_at(&mut self, spawn_idx: usize) {
        let (sx, sz) = SPAWN_POINTS[spawn_idx % SPAWN_POINTS.len()];
        let mut p = Player::new(sx, sz);
        p.yaw = (-sx).atan2(-sz);
        self.player = p;
        self.weapon_cooldown = 0.0;
        self.respawn_timer = 0.0;
        self.latched_jump = false;
        self.latched_dash = false;
        self.latched_slam = false;
        self.latched_shoot = false;
        self.latched_grapple = false;
    }

    /// Acumula inputs entrantes haciendo latch booleano de eventos de un solo frame.
    fn push_input(&mut self, raw: PlayerInput) {
        let inp = raw.sanitized();
        self.last_seen = Instant::now();
        self.latest_input.seq = inp.seq;
        self.latest_input.move_forward = inp.move_forward;
        self.latest_input.move_strafe = inp.move_strafe;
        self.latest_input.yaw = inp.yaw;
        self.latest_input.pitch = inp.pitch;
        self.latched_jump |= inp.jump;
        self.latched_dash |= inp.dash;
        self.latched_slam |= inp.slam;
        self.latched_shoot |= inp.shoot;
        self.latched_grapple |= inp.grapple;
        if inp.weapon_slot == 1 || inp.weapon_slot == 2 {
            self.latched_weapon_slot = inp.weapon_slot;
        }
    }

    /// Consume los latches acumulados y devuelve el `PlayerInput` efectivo para el tick.
    fn consume_tick_input(&mut self) -> PlayerInput {
        let inp = PlayerInput {
            seq: self.latest_input.seq,
            move_forward: self.latest_input.move_forward,
            move_strafe: self.latest_input.move_strafe,
            // En el servidor nunca aplicamos deltas acumulados: solo yaw/pitch absolutos.
            turn_delta: 0.0,
            pitch_delta: 0.0,
            yaw: self.latest_input.yaw,
            pitch: self.latest_input.pitch,
            shoot: self.latched_shoot,
            jump: self.latched_jump,
            dash: self.latched_dash,
            slam: self.latched_slam,
            grapple: self.latched_grapple,
            bullet_time: false,
            weapon_slot: self.latched_weapon_slot,
        };
        self.latched_jump = false;
        self.latched_dash = false;
        self.latched_slam = false;
        self.latched_shoot = false;
        self.latched_grapple = false;
        self.latched_weapon_slot = 0;
        inp
    }

    fn to_snapshot(&self) -> PlayerSnapshot {
        PlayerSnapshot {
            id: self.id,
            pos: [self.player.pos.x, self.player.pos.y, self.player.pos.z],
            vel: [self.player.vel.x, self.player.vel.y, self.player.vel.z],
            yaw: self.player.yaw,
            pitch: self.player.pitch,
            health: self.player.health,
            alive: self.player.is_alive(),
            weapon: self.weapon_kind,
            kills: self.kills,
            deaths: self.deaths,
        }
    }
}

/// Núcleo de simulación autoritativo del servidor (desacoplado del socket para testeo puro).
struct ServerState {
    arena: Arena,
    clients: HashMap<SocketAddr, ConnectedClient>,
    next_id: PlayerId,
    spawn_cursor: usize,
    tick: u32,
    rng: ServerRng,
}

impl ServerState {
    fn new() -> Self {
        Self {
            arena: Arena::neon_vertical(),
            clients: HashMap::new(),
            next_id: 1,
            spawn_cursor: 0,
            tick: 0,
            rng: ServerRng::new(0xD00D_F00D_CAFE_BABE),
        }
    }

    fn next_spawn_index(&mut self) -> usize {
        let idx = self.spawn_cursor % SPAWN_POINTS.len();
        self.spawn_cursor = self.spawn_cursor.wrapping_add(1);
        idx
    }

    fn handle_message(
        &mut self,
        src: SocketAddr,
        msg: ClientMessage,
    ) -> Option<(SocketAddr, ServerMessage)> {
        match msg {
            ClientMessage::Join {
                name,
                protocol_version,
            } => {
                if protocol_version != PROTOCOL_VERSION {
                    return Some((
                        src,
                        ServerMessage::Rejected {
                            reason: format!(
                                "Protocolo incompatible (servidor v{}, cliente v{})",
                                PROTOCOL_VERSION, protocol_version
                            ),
                        },
                    ));
                }
                if let Some(existing) = self.clients.get_mut(&src) {
                    existing.last_seen = Instant::now();
                    return Some((
                        src,
                        ServerMessage::Welcome {
                            player_id: existing.id,
                            tick_rate: TICK_RATE,
                        },
                    ));
                }
                if self.clients.len() >= MAX_PLAYERS {
                    return Some((
                        src,
                        ServerMessage::Rejected {
                            reason: "Sala llena".to_string(),
                        },
                    ));
                }
                let id = self.next_id;
                self.next_id = self.next_id.wrapping_add(1).max(1);
                let spawn_idx = self.next_spawn_index();
                let client = ConnectedClient::new(id, name, src, spawn_idx);
                self.clients.insert(src, client);
                Some((
                    src,
                    ServerMessage::Welcome {
                        player_id: id,
                        tick_rate: TICK_RATE,
                    },
                ))
            }
            ClientMessage::Input(inp) => {
                if let Some(client) = self.clients.get_mut(&src) {
                    client.push_input(inp);
                }
                None
            }
            ClientMessage::Leave => {
                self.clients.remove(&src);
                None
            }
            ClientMessage::Ping { client_time_ms } => {
                if let Some(client) = self.clients.get_mut(&src) {
                    client.last_seen = Instant::now();
                }
                Some((src, ServerMessage::Pong { client_time_ms }))
            }
        }
    }

    /// Avanza 1 tick fijo (60 Hz) y devuelve todos los mensajes a difundir a los clientes
    /// (`ShotEvent`, `PlayerKilled` y `Snapshot` cada 2 ticks).
    fn step_tick(&mut self, now: Instant) -> Vec<ServerMessage> {
        self.tick = self.tick.wrapping_add(1);
        let mut broadcasts = Vec::new();

        // Desconectar clientes inactivos (>5s sin paquetes).
        self.clients
            .retain(|_, c| now.duration_since(c.last_seen) <= CLIENT_TIMEOUT);

        // 1) Movimiento, cooldowns, respawn y recolección de disparos pendientes.
        let mut pending_shots: Vec<(SocketAddr, PlayerId, Vec3, Vec3, Vec3, u8)> = Vec::new();
        let mut respawn_addrs: Vec<SocketAddr> = Vec::new();

        for (addr, client) in self.clients.iter_mut() {
            client.weapon_cooldown = (client.weapon_cooldown - TICK_DT).max(0.0);
            let tick_input = client.consume_tick_input();

            if !client.player.is_alive() {
                client.respawn_timer -= TICK_DT;
                if client.respawn_timer <= 0.0 {
                    respawn_addrs.push(*addr);
                }
                continue;
            }

            if tick_input.weapon_slot == 1 || tick_input.weapon_slot == 2 {
                client.weapon_kind = tick_input.weapon_slot;
            }
            client
                .player
                .set_orientation(tick_input.yaw, tick_input.pitch);
            client
                .player
                .update(&tick_input, &self.arena, TICK_DT, TICK_DT);

            if tick_input.shoot && client.weapon_cooldown <= 0.0 {
                client.weapon_cooldown = if client.weapon_kind == 2 {
                    RAILGUN_COOLDOWN
                } else {
                    SHOTGUN_COOLDOWN
                };
                pending_shots.push((
                    *addr,
                    client.id,
                    client.player.eye_pos(),
                    client.player.look_dir(),
                    client.player.right_xz(),
                    client.weapon_kind,
                ));
            }
        }

        // Aplicar respawns con índices rotativos de spawn.
        for addr in respawn_addrs {
            let idx = self.next_spawn_index();
            if let Some(client) = self.clients.get_mut(&addr) {
                client.respawn_at(idx);
            }
        }

        // 2) Resolver combate hitscan autoritativo para cada disparo del tick.
        for (shooter_addr, shooter_id, origin, base_dir, right, weapon) in pending_shots {
            self.resolve_shot(
                shooter_addr,
                shooter_id,
                origin,
                base_dir,
                right,
                weapon,
                &mut broadcasts,
            );
        }

        // 3) Emitir snapshots a 30 Hz.
        if self.tick % SNAPSHOT_EVERY_N_TICKS == 0 && !self.clients.is_empty() {
            let snapshots: Vec<PlayerSnapshot> =
                self.clients.values().map(|c| c.to_snapshot()).collect();
            broadcasts.push(ServerMessage::Snapshot {
                tick: self.tick,
                players: snapshots,
            });
        }

        broadcasts
    }

    #[allow(clippy::too_many_arguments)]
    fn resolve_shot(
        &mut self,
        shooter_addr: SocketAddr,
        shooter_id: PlayerId,
        origin: Vec3,
        base_dir: Vec3,
        right: Vec3,
        weapon: u8,
        out_events: &mut Vec<ServerMessage>,
    ) {
        let up = vec3(0.0, 1.0, 0.0);
        let (pellets, range, base_damage) = if weapon == 2 {
            (1, RAILGUN_RANGE, RAILGUN_DAMAGE)
        } else {
            (SHOTGUN_PELLETS, SHOTGUN_RANGE, SHOTGUN_DAMAGE)
        };

        for i in 0..pellets {
            let dir = if pellets == 1 {
                base_dir.normalize_or_zero()
            } else {
                let ox = self.rng.next_signed() * SHOTGUN_SPREAD
                    + (i as f32 / (pellets - 1) as f32 - 0.5) * SHOTGUN_SPREAD;
                let oy = self.rng.next_signed() * SHOTGUN_SPREAD;
                (base_dir + right * ox + up * oy).normalize_or_zero()
            };

            let wall_dist = ray_arena_dist(origin, dir, &self.arena, range);
            let mut best_hit: Option<(SocketAddr, PlayerId, f32, bool)> = None;

            for (target_addr, target) in self.clients.iter() {
                if target.id == shooter_id || !target.player.is_alive() {
                    continue;
                }
                let head_center = target.player.pos + vec3(0.0, PLAYER_HEAD_OFFSET_Y, 0.0);
                let body_center = target.player.pos + vec3(0.0, PLAYER_BODY_OFFSET_Y, 0.0);

                if let Some(t) = ray_sphere(origin, dir, head_center, PLAYER_HEAD_RADIUS) {
                    if t <= wall_dist {
                        let is_closer = best_hit.map(|(_, _, bt, _)| t < bt).unwrap_or(true);
                        if is_closer {
                            best_hit = Some((*target_addr, target.id, t, true));
                        }
                    }
                }
                if let Some(t) = ray_sphere(origin, dir, body_center, PLAYER_BODY_RADIUS) {
                    if t <= wall_dist {
                        let is_closer = best_hit.map(|(_, _, bt, _)| t < bt).unwrap_or(true);
                        if is_closer {
                            best_hit = Some((*target_addr, target.id, t, false));
                        }
                    }
                }
            }

            if let Some((victim_addr, victim_id, dist, headshot)) = best_hit {
                let end = origin + dir * dist;
                let dmg = base_damage * if headshot { HEADSHOT_MULT } else { 1.0 };
                let mut killed = false;

                if let Some(victim) = self.clients.get_mut(&victim_addr) {
                    if victim.player.is_alive() {
                        victim.player.take_damage(dmg, Some(origin));
                        if !victim.player.is_alive() {
                            victim.deaths = victim.deaths.saturating_add(1);
                            victim.respawn_timer = RESPAWN_DELAY;
                            killed = true;
                        }
                    }
                }

                if killed {
                    if let Some(shooter) = self.clients.get_mut(&shooter_addr) {
                        shooter.kills = shooter.kills.saturating_add(1);
                    }
                }

                out_events.push(ServerMessage::ShotEvent {
                    shooter_id,
                    origin: [origin.x, origin.y, origin.z],
                    end: [end.x, end.y, end.z],
                    weapon,
                    hit_player: Some(victim_id),
                    headshot,
                });

                if killed {
                    out_events.push(ServerMessage::PlayerKilled {
                        victim_id,
                        killer_id: shooter_id,
                        headshot,
                    });
                }
            } else {
                let end = origin + dir * wall_dist;
                out_events.push(ServerMessage::ShotEvent {
                    shooter_id,
                    origin: [origin.x, origin.y, origin.z],
                    end: [end.x, end.y, end.z],
                    weapon,
                    hit_player: None,
                    headshot: false,
                });
            }
        }
    }
}

/// Controlador del hilo Listen Server. Al detenerse o soltarse (`Drop`), cierra el hilo
/// limpiamente y libera el puerto UDP.
pub struct ServerHandle {
    running: Arc<AtomicBool>,
    join_handle: Option<JoinHandle<()>>,
    port: u16,
}

impl ServerHandle {
    /// Abre el socket UDP en `0.0.0.0:port` y levanta el hilo autoritativo a 60 Hz.
    pub fn start(port: u16, room_name: String) -> io::Result<Self> {
        let socket = UdpSocket::bind(("0.0.0.0", port))?;
        socket.set_nonblocking(true)?;
        let _ = socket.set_broadcast(true);
        let actual_port = socket.local_addr()?.port();

        let running = Arc::new(AtomicBool::new(true));
        let running_clone = Arc::clone(&running);

        let handle = thread::Builder::new()
            .name("listen-server".to_string())
            .spawn(move || {
                run_server_loop(socket, running_clone, room_name, actual_port);
            })?;

        Ok(Self {
            running,
            join_handle: Some(handle),
            port: actual_port,
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// Señaliza apagado limpio y espera a que el hilo libere el socket UDP.
    pub fn stop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        if let Some(handle) = self.join_handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for ServerHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

fn send_msg(socket: &UdpSocket, addr: SocketAddr, msg: &ServerMessage) {
    if let Ok(bytes) = encode(msg) {
        let _ = socket.send_to(&bytes, addr);
    }
}

fn run_server_loop(
    socket: UdpSocket,
    running: Arc<AtomicBool>,
    room_name: String,
    game_port: u16,
) {
    let mut state = ServerState::new();
    let tick_duration = Duration::from_secs_f64(1.0 / TICK_RATE as f64);
    let mut next_tick_at = Instant::now();
    // Anunciar inmediatamente al arrancar y luego cada ~1 segundo.
    let mut last_broadcast = Instant::now() - BROADCAST_INTERVAL;
    let mut buf = [0u8; MAX_PACKET_SIZE + 128];

    while running.load(Ordering::Relaxed) {
        // 1) Drenar todos los paquetes UDP pendientes sin bloquear.
        loop {
            match socket.recv_from(&mut buf) {
                Ok((len, src)) => {
                    if let Ok(msg) = decode::<ClientMessage>(&buf[..len]) {
                        if let Some((dst, reply)) = state.handle_message(src, msg) {
                            send_msg(&socket, dst, &reply);
                        }
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(_) => break,
            }
        }

        // 2) Avanzar ticks fijos acumulados (cap a 4 ticks para evitar spiral-of-death).
        let now = Instant::now();
        let mut steps = 0;
        while now >= next_tick_at && steps < 4 {
            next_tick_at += tick_duration;
            steps += 1;

            let broadcasts = state.step_tick(now);
            for msg in &broadcasts {
                if let Ok(bytes) = encode(msg) {
                    for client in state.clients.values() {
                        let _ = socket.send_to(&bytes, client.addr);
                    }
                }
            }
        }
        if now >= next_tick_at {
            next_tick_at = now + tick_duration;
        }

        // 3) Emitir anuncio UDP Broadcast LAN cada ~1 segundo.
        if now.duration_since(last_broadcast) >= BROADCAST_INTERVAL {
            last_broadcast = now;
            let ann = RoomAnnouncement {
                protocol_version: PROTOCOL_VERSION,
                room_name: room_name.clone(),
                game_port,
                player_count: state.clients.len().min(u8::MAX as usize) as u8,
                max_players: MAX_PLAYERS as u8,
            };
            if let Ok(bytes) = encode(&ann) {
                let broadcast_res = socket.send_to(&bytes, ("255.255.255.255", DISCOVERY_PORT));
                if broadcast_res.is_err() {
                    let _ = socket.send_to(&bytes, ("127.0.0.1", DISCOVERY_PORT));
                }
            }
        }

        // Dormir brevemente para bajo uso de CPU y apagado ágil.
        thread::sleep(Duration::from_millis(2));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latch_preserves_one_frame_inputs_across_packets() {
        let addr: SocketAddr = "127.0.0.1:40000".parse().unwrap();
        let mut c = ConnectedClient::new(1, "Tester".into(), addr, 0);

        c.push_input(PlayerInput {
            seq: 1,
            move_forward: 1.0,
            yaw: 0.5,
            pitch: 0.1,
            jump: true,
            shoot: true,
            ..Default::default()
        });
        c.push_input(PlayerInput {
            seq: 2,
            move_forward: 1.0,
            yaw: 0.7,
            pitch: -0.2,
            jump: false,
            dash: true,
            ..Default::default()
        });

        let tick_inp = c.consume_tick_input();
        assert!(tick_inp.jump);
        assert!(tick_inp.shoot);
        assert!(tick_inp.dash);
        assert_eq!(tick_inp.yaw, 0.7);
        assert_eq!(tick_inp.pitch, -0.2);
        assert_eq!(tick_inp.turn_delta, 0.0);
        assert_eq!(tick_inp.pitch_delta, 0.0);

        let next_inp = c.consume_tick_input();
        assert!(!next_inp.jump);
        assert!(!next_inp.dash);
        assert!(!next_inp.shoot);
    }

    #[test]
    fn server_state_join_simulate_and_snapshot() {
        let mut state = ServerState::new();
        let addr1: SocketAddr = "127.0.0.1:40001".parse().unwrap();
        let addr2: SocketAddr = "127.0.0.1:40002".parse().unwrap();

        let (_, resp) = state
            .handle_message(
                addr1,
                ClientMessage::Join {
                    name: "Host".into(),
                    protocol_version: PROTOCOL_VERSION,
                },
            )
            .expect("welcome");
        assert_eq!(
            resp,
            ServerMessage::Welcome {
                player_id: 1,
                tick_rate: TICK_RATE
            }
        );

        let (_, rej) = state
            .handle_message(
                addr2,
                ClientMessage::Join {
                    name: "Old".into(),
                    protocol_version: 999,
                },
            )
            .expect("rejected");
        assert!(matches!(rej, ServerMessage::Rejected { .. }));

        state.handle_message(
            addr1,
            ClientMessage::Input(PlayerInput {
                seq: 1,
                move_forward: 1.0,
                yaw: 1.2,
                pitch: -0.3,
                ..Default::default()
            }),
        );

        let now = Instant::now();
        assert!(state.step_tick(now).is_empty()); // tick 1 (no snapshot)
        let msgs = state.step_tick(now);
        assert_eq!(msgs.len(), 1);
        match &msgs[0] {
            ServerMessage::Snapshot { tick, players } => {
                assert_eq!(*tick, 2);
                assert_eq!(players.len(), 1);
                assert!((players[0].yaw - 1.2).abs() < 1e-4);
                assert!((players[0].pitch - (-0.3)).abs() < 1e-4);
            }
            other => panic!("esperaba Snapshot, recibi {other:?}"),
        }
    }

    #[test]
    fn authoritative_railgun_headshot_kills_and_respawns_victim() {
        let mut state = ServerState::new();
        let a1: SocketAddr = "127.0.0.1:41001".parse().unwrap();
        let a2: SocketAddr = "127.0.0.1:41002".parse().unwrap();

        state.handle_message(
            a1,
            ClientMessage::Join {
                name: "P1".into(),
                protocol_version: PROTOCOL_VERSION,
            },
        );
        state.handle_message(
            a2,
            ClientMessage::Join {
                name: "P2".into(),
                protocol_version: PROTOCOL_VERSION,
            },
        );

        // Colocar a ambos en línea despejada (sin pilar entre ellos): x=4, z=2 -> z=8 (+Z => yaw=0)
        state.clients.get_mut(&a1).unwrap().player.pos = vec3(4.0, 0.0, 2.0);
        state.clients.get_mut(&a2).unwrap().player.pos = vec3(4.0, 0.0, 8.0);
        // Bajar vida a 80 para que 1 headshot de Railgun (90 dmg) mate de inmediato.
        state.clients.get_mut(&a2).unwrap().player.health = 80.0;

        state.handle_message(
            a1,
            ClientMessage::Input(PlayerInput {
                seq: 1,
                yaw: 0.0,
                pitch: 0.0,
                shoot: true,
                weapon_slot: 2, // Railgun
                ..Default::default()
            }),
        );

        let now = Instant::now();
        let events = state.step_tick(now);

        let saw_headshot = events.iter().any(|m| {
            matches!(
                m,
                ServerMessage::ShotEvent {
                    shooter_id: 1,
                    hit_player: Some(2),
                    headshot: true,
                    weapon: 2,
                    ..
                }
            )
        });
        let saw_kill = events.iter().any(|m| {
            matches!(
                m,
                ServerMessage::PlayerKilled {
                    victim_id: 2,
                    killer_id: 1,
                    headshot: true,
                }
            )
        });
        assert!(saw_headshot, "debe emitir ShotEvent de headshot autoritativo");
        assert!(saw_kill, "debe emitir PlayerKilled");
        assert_eq!(state.clients[&a1].kills, 1);
        assert_eq!(state.clients[&a2].deaths, 1);
        assert!(!state.clients[&a2].player.is_alive());

        // Avanzar ~2.6s en ticks (156 ticks a 60 Hz) manteniendo last_seen fresco.
        for _ in 0..160 {
            let t = Instant::now();
            for c in state.clients.values_mut() {
                c.last_seen = t;
            }
            state.step_tick(t);
        }
        assert!(
            state.clients[&a2].player.is_alive(),
            "la víctima debe reaparecer tras RESPAWN_DELAY"
        );
        assert_eq!(state.clients[&a2].player.health, 100.0);
    }

    #[test]
    fn arena_pillar_occludes_shots() {
        let mut state = ServerState::new();
        let a1: SocketAddr = "127.0.0.1:42001".parse().unwrap();
        let a2: SocketAddr = "127.0.0.1:42002".parse().unwrap();

        state.handle_message(
            a1,
            ClientMessage::Join {
                name: "P1".into(),
                protocol_version: PROTOCOL_VERSION,
            },
        );
        state.handle_message(
            a2,
            ClientMessage::Join {
                name: "P2".into(),
                protocol_version: PROTOCOL_VERSION,
            },
        );

        // Pilar central está en (0, 0..6, 0). P1 en (0,0,-4) mirando +Z hacia P2 en (0,0,4).
        state.clients.get_mut(&a1).unwrap().player.pos = vec3(0.0, 0.0, -4.0);
        state.clients.get_mut(&a2).unwrap().player.pos = vec3(0.0, 0.0, 4.0);

        state.handle_message(
            a1,
            ClientMessage::Input(PlayerInput {
                seq: 1,
                yaw: 0.0,
                pitch: 0.0,
                shoot: true,
                weapon_slot: 2,
                ..Default::default()
            }),
        );

        let events = state.step_tick(Instant::now());
        let hit_p2 = events.iter().any(|m| {
            matches!(
                m,
                ServerMessage::ShotEvent {
                    hit_player: Some(2),
                    ..
                }
            )
        });
        assert!(!hit_p2, "el pilar central debe bloquear el disparo");
        assert_eq!(state.clients[&a2].player.health, 100.0);
    }

    #[test]
    fn server_handle_starts_and_releases_port_on_stop() {
        let mut server = ServerHandle::start(0, "TestRoom".into()).expect("start server");
        let port = server.port();
        assert_ne!(port, 0);
        server.stop();
        let rebound = UdpSocket::bind(("0.0.0.0", port));
        assert!(rebound.is_ok(), "el puerto UDP debe liberarse tras stop()");
    }
}
