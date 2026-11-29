//! Cliente UDP no bloqueante y renderizado 3D de jugadores remotos.

use crate::input::PlayerInput;
use crate::protocol::{
    decode, encode, ClientMessage, PlayerId, PlayerSnapshot, RoomAnnouncement, ServerMessage,
    DISCOVERY_PORT, MAX_PACKET_SIZE, PROTOCOL_VERSION,
};
use macroquad::prelude::*;
use std::collections::HashMap;
use std::io;
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

const JOIN_RETRY_INTERVAL: f32 = 0.4;
const SERVER_TIMEOUT: Duration = Duration::from_secs(5);
const ROOM_EXPIRE_AFTER: Duration = Duration::from_secs(3);
/// Duración de interpolación entre snapshots del servidor (30 Hz => ~33.3 ms,
/// con un leve margen de 1.15x para absorber jitter en Wi-Fi).
const REMOTE_INTERP_DURATION: f32 = 0.04;
const TELEPORT_SNAP_DIST: f32 = 6.0;

/// Interpolación lineal por el ángulo más corto en radianes.
pub fn lerp_angle(from: f32, to: f32, t: f32) -> f32 {
    let mut diff = (to - from) % std::f32::consts::TAU;
    if diff > std::f32::consts::PI {
        diff -= std::f32::consts::TAU;
    } else if diff < -std::f32::consts::PI {
        diff += std::f32::consts::TAU;
    }
    from + diff * t.clamp(0.0, 1.0)
}

/// Representación visual interpolada de un jugador remoto en la arena 3D.
#[derive(Clone, Debug)]
pub struct RemotePlayer {
    pub id: PlayerId,
    pub pos: Vec3,
    pub vel: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub health: f32,
    pub alive: bool,
    pub weapon: u8,
    pub kills: u16,
    pub deaths: u16,
    prev_pos: Vec3,
    target_pos: Vec3,
    prev_yaw: f32,
    target_yaw: f32,
    prev_pitch: f32,
    target_pitch: f32,
    interp_t: f32,
}

impl RemotePlayer {
    pub fn from_snapshot(s: &PlayerSnapshot) -> Self {
        let p = vec3(s.pos[0], s.pos[1], s.pos[2]);
        Self {
            id: s.id,
            pos: p,
            vel: vec3(s.vel[0], s.vel[1], s.vel[2]),
            yaw: s.yaw,
            pitch: s.pitch,
            health: s.health,
            alive: s.alive,
            weapon: s.weapon,
            kills: s.kills,
            deaths: s.deaths,
            prev_pos: p,
            target_pos: p,
            prev_yaw: s.yaw,
            target_yaw: s.yaw,
            prev_pitch: s.pitch,
            target_pitch: s.pitch,
            interp_t: 1.0,
        }
    }

    pub fn apply_snapshot(&mut self, s: &PlayerSnapshot) {
        let new_pos = vec3(s.pos[0], s.pos[1], s.pos[2]);
        let teleported = (new_pos - self.pos).length() > TELEPORT_SNAP_DIST || (!self.alive && s.alive);

        self.vel = vec3(s.vel[0], s.vel[1], s.vel[2]);
        self.health = s.health;
        self.alive = s.alive;
        self.weapon = s.weapon;
        self.kills = s.kills;
        self.deaths = s.deaths;

        if teleported {
            self.pos = new_pos;
            self.prev_pos = new_pos;
            self.target_pos = new_pos;
            self.yaw = s.yaw;
            self.prev_yaw = s.yaw;
            self.target_yaw = s.yaw;
            self.pitch = s.pitch;
            self.prev_pitch = s.pitch;
            self.target_pitch = s.pitch;
            self.interp_t = 1.0;
        } else {
            self.prev_pos = self.pos;
            self.target_pos = new_pos;
            self.prev_yaw = self.yaw;
            self.target_yaw = s.yaw;
            self.prev_pitch = self.pitch;
            self.target_pitch = s.pitch;
            self.interp_t = 0.0;
        }
    }

    /// Avanza la interpolación lineal suave hacia el último snapshot recibido.
    pub fn interpolate(&mut self, dt: f32) {
        if self.interp_t >= 1.0 {
            self.pos = self.target_pos;
            self.yaw = self.target_yaw;
            self.pitch = self.target_pitch;
            return;
        }
        self.interp_t = (self.interp_t + dt / REMOTE_INTERP_DURATION).clamp(0.0, 1.0);
        self.pos = self.prev_pos.lerp(self.target_pos, self.interp_t);
        self.yaw = lerp_angle(self.prev_yaw, self.target_yaw, self.interp_t);
        self.pitch = self.prev_pitch + (self.target_pitch - self.prev_pitch) * self.interp_t;
    }

    /// Vector de mirada siguiendo la misma convención RH que `Player::look_dir()`.
    pub fn look_dir(&self) -> Vec3 {
        let pitch = self.pitch.clamp(-1.48, 1.48);
        let cp = pitch.cos();
        vec3(-self.yaw.sin() * cp, pitch.sin(), self.yaw.cos() * cp).normalize_or_zero()
    }

    pub fn forward_xz(&self) -> Vec3 {
        vec3(-self.yaw.sin(), 0.0, self.yaw.cos()).normalize_or_zero()
    }

    pub fn right_xz(&self) -> Vec3 {
        let f = self.forward_xz();
        vec3(-f.z, 0.0, f.x).normalize_or_zero()
    }

    fn accent_color(&self) -> Color {
        const PALETTE: [(f32, f32, f32); 6] = [
            (0.2, 0.95, 1.0),  // Cian
            (1.0, 0.3, 0.85),  // Magenta
            (0.35, 1.0, 0.55), // Verde neón
            (1.0, 0.7, 0.2),   // Ámbar
            (0.65, 0.45, 1.0), // Violeta
            (1.0, 0.35, 0.35), // Carmesí
        ];
        let (r, g, b) = PALETTE[(self.id as usize) % PALETTE.len()];
        Color::new(r, g, b, 1.0)
    }

    /// Dibuja silueta 3D neón: cuerpo, cabeza + visor direccional, arma y barra de vida flotante.
    pub fn draw(&self, time: f32) {
        if !self.alive {
            return;
        }
        let accent = self.accent_color();
        let look = self.look_dir();
        let right = self.right_xz();
        let pulse = 0.8 + 0.2 * (time * 5.0 + self.id as f32).sin();

        // Piernas / base
        let legs_center = self.pos + vec3(0.0, 0.42, 0.0);
        draw_cube(
            legs_center,
            vec3(0.5, 0.84, 0.36),
            None,
            Color::new(0.08, 0.1, 0.16, 1.0),
        );
        draw_cube_wires(
            legs_center,
            vec3(0.52, 0.86, 0.38),
            Color::new(accent.r, accent.g, accent.b, 0.75),
        );

        // Torso
        let torso_center = self.pos + vec3(0.0, 1.08, 0.0);
        draw_cube(
            torso_center,
            vec3(0.62, 0.56, 0.4),
            None,
            Color::new(accent.r * 0.35, accent.g * 0.35, accent.b * 0.45, 1.0),
        );
        draw_cube_wires(
            torso_center,
            vec3(0.64, 0.58, 0.42),
            Color::new(accent.r * pulse, accent.g * pulse, accent.b * pulse, 0.95),
        );

        // Cabeza
        let head_center = self.pos + vec3(0.0, 1.56, 0.0);
        draw_sphere(
            head_center,
            0.24,
            None,
            Color::new(0.14, 0.16, 0.24, 1.0),
        );
        draw_sphere_wires(head_center, 0.25, None, accent);

        // Visor luminoso orientado en dirección `look_dir` (indica hacia dónde apunta)
        let visor_pos = head_center + look * 0.21;
        draw_sphere(
            visor_pos,
            0.1,
            None,
            Color::new(1.0, 0.95, 0.45, 0.98),
        );
        draw_line_3d(
            visor_pos,
            visor_pos + look * 0.45,
            Color::new(accent.r, accent.g, accent.b, 0.85),
        );

        // Silueta simple del arma en la mano derecha
        let gun_start = torso_center + right * 0.34 + look * 0.12;
        let gun_end = gun_start + look * 0.72;
        let gun_col = if self.weapon == 2 {
            Color::new(1.0, 0.35, 0.95, 1.0)
        } else {
            Color::new(0.35, 0.95, 1.0, 1.0)
        };
        draw_line_3d(gun_start, gun_end, gun_col);
        draw_cube(gun_start + look * 0.22, vec3(0.12, 0.12, 0.12), None, gun_col);

        // Barra de vida flotante sobre la cabeza
        let hp_ratio = (self.health / 100.0).clamp(0.0, 1.0);
        let bar_y = self.pos.y + 2.05;
        let bar_w = 0.9;
        let bar_center = vec3(self.pos.x, bar_y, self.pos.z);
        draw_cube(
            bar_center,
            vec3(bar_w, 0.1, 0.08),
            None,
            Color::new(0.08, 0.08, 0.12, 0.9),
        );
        let fill_w = (bar_w * hp_ratio).max(0.01);
        let fill_col = Color::new(1.0 - hp_ratio * 0.7, 0.2 + hp_ratio * 0.8, 0.25, 1.0);
        draw_cube(
            bar_center - right * ((bar_w - fill_w) * 0.5),
            vec3(fill_w, 0.11, 0.09),
            None,
            fill_col,
        );
    }
}

/// Cliente UDP no bloqueante que habla con el Listen Server.
pub struct NetClient {
    socket: UdpSocket,
    server_addr: SocketAddr,
    player_name: String,
    pub player_id: Option<PlayerId>,
    pub connected: bool,
    pub status_message: String,
    pub rejected_reason: Option<String>,
    pub local_snapshot: Option<PlayerSnapshot>,
    pub remote_players: HashMap<PlayerId, RemotePlayer>,
    seq: u32,
    last_tick: u32,
    join_retry_timer: f32,
    last_packet_at: Instant,
}

impl NetClient {
    pub fn connect(server_addr: SocketAddr, player_name: String) -> io::Result<Self> {
        let socket = UdpSocket::bind("0.0.0.0:0")?;
        socket.set_nonblocking(true)?;

        let client = Self {
            socket,
            server_addr,
            player_name,
            player_id: None,
            connected: false,
            status_message: format!("Conectando a {server_addr}..."),
            rejected_reason: None,
            local_snapshot: None,
            remote_players: HashMap::new(),
            seq: 0,
            last_tick: 0,
            join_retry_timer: 0.0,
            last_packet_at: Instant::now(),
        };
        client.send_join();
        Ok(client)
    }

    pub fn server_addr(&self) -> SocketAddr {
        self.server_addr
    }

    pub fn next_seq(&mut self) -> u32 {
        self.seq = self.seq.wrapping_add(1);
        self.seq
    }

    fn send_msg(&self, msg: &ClientMessage) {
        if let Ok(bytes) = encode(msg) {
            let _ = self.socket.send_to(&bytes, self.server_addr);
        }
    }

    fn send_join(&self) {
        self.send_msg(&ClientMessage::Join {
            name: self.player_name.clone(),
            protocol_version: PROTOCOL_VERSION,
        });
    }

    pub fn send_input(&self, input: PlayerInput) {
        if self.connected {
            self.send_msg(&ClientMessage::Input(input));
        }
    }

    pub fn disconnect(&mut self) {
        self.send_msg(&ClientMessage::Leave);
        self.connected = false;
    }

    pub fn total_players(&self) -> usize {
        self.remote_players.len() + usize::from(self.local_snapshot.is_some())
    }

    /// Drena paquetes del servidor y devuelve los mensajes de eventos adicionales (p. ej. combate).
    pub fn poll(&mut self, dt: f32) -> Vec<ServerMessage> {
        let mut events = Vec::new();

        if !self.connected && self.rejected_reason.is_none() {
            self.join_retry_timer += dt;
            if self.join_retry_timer >= JOIN_RETRY_INTERVAL {
                self.join_retry_timer = 0.0;
                self.send_join();
            }
        }

        let mut buf = [0u8; MAX_PACKET_SIZE + 128];
        loop {
            match self.socket.recv_from(&mut buf) {
                Ok((len, src)) => {
                    if src != self.server_addr {
                        continue;
                    }
                    self.last_packet_at = Instant::now();
                    if let Ok(msg) = decode::<ServerMessage>(&buf[..len]) {
                        match msg {
                            ServerMessage::Welcome { player_id, .. } => {
                                self.player_id = Some(player_id);
                                self.connected = true;
                                self.status_message = format!("Conectado (ID #{player_id})");
                            }
                            ServerMessage::Snapshot { tick, players } => {
                                if tick == self.last_tick {
                                    continue;
                                }
                                // Descarta snapshots viejos fuera de orden.
                                if tick.wrapping_sub(self.last_tick) > u32::MAX / 2
                                    && self.last_tick != 0
                                {
                                    continue;
                                }
                                self.last_tick = tick;
                                self.apply_snapshot_list(&players);
                            }
                            ServerMessage::Rejected { reason } => {
                                self.connected = false;
                                self.status_message = format!("Rechazado: {reason}");
                                self.rejected_reason = Some(reason);
                            }
                            other => events.push(other),
                        }
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(_) => break,
            }
        }

        if self.connected && self.last_packet_at.elapsed() > SERVER_TIMEOUT {
            self.connected = false;
            self.status_message = "Conexión perdida con el Host".to_string();
        }

        for remote in self.remote_players.values_mut() {
            remote.interpolate(dt);
        }

        events
    }

    fn apply_snapshot_list(&mut self, players: &[PlayerSnapshot]) {
        let my_id = self.player_id;
        let mut seen_ids = Vec::with_capacity(players.len());

        for snap in players {
            if Some(snap.id) == my_id {
                self.local_snapshot = Some(*snap);
                continue;
            }
            seen_ids.push(snap.id);
            if let Some(remote) = self.remote_players.get_mut(&snap.id) {
                remote.apply_snapshot(snap);
            } else {
                self.remote_players
                    .insert(snap.id, RemotePlayer::from_snapshot(snap));
            }
        }

        self.remote_players.retain(|id, _| seen_ids.contains(id));
    }

    pub fn draw_remote_players(&self, time: f32) {
        for remote in self.remote_players.values() {
            remote.draw(time);
        }
    }
}

impl Drop for NetClient {
    fn drop(&mut self) {
        if self.connected {
            self.disconnect();
        }
    }
}

/// Sala descubierta en la red local mediante UDP Broadcast (`DISCOVERY_PORT`).
#[derive(Clone, Debug)]
pub struct DiscoveredRoom {
    pub addr: SocketAddr,
    pub room_name: String,
    pub player_count: u8,
    pub max_players: u8,
    pub last_seen: Instant,
}

/// Escáner pasivo UDP no bloqueante para detectar salas activas en Wi-Fi / LAN.
pub struct LanDiscovery {
    socket: Option<UdpSocket>,
    pub bind_warning: Option<String>,
    rooms: HashMap<SocketAddr, DiscoveredRoom>,
}

impl LanDiscovery {
    pub fn start() -> Self {
        match UdpSocket::bind(("0.0.0.0", DISCOVERY_PORT)) {
            Ok(sock) => {
                let _ = sock.set_nonblocking(true);
                let _ = sock.set_broadcast(true);
                Self {
                    socket: Some(sock),
                    bind_warning: None,
                    rooms: HashMap::new(),
                }
            }
            Err(e) => Self {
                socket: None,
                bind_warning: Some(format!(
                    "Puerto LAN {DISCOVERY_PORT} ocupado ({e}); usa IP manual."
                )),
                rooms: HashMap::new(),
            },
        }
    }

    /// Drena anuncios UDP entrantes y expira salas inactivas (>3s).
    pub fn poll(&mut self) {
        let now = Instant::now();
        let mut incoming = Vec::new();
        if let Some(sock) = self.socket.as_ref() {
            let mut buf = [0u8; MAX_PACKET_SIZE];
            loop {
                match sock.recv_from(&mut buf) {
                    Ok((len, src)) => {
                        if let Ok(ann) = decode::<RoomAnnouncement>(&buf[..len]) {
                            incoming.push((src.ip(), ann));
                        }
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                    Err(_) => break,
                }
            }
        }
        for (ip, ann) in incoming {
            self.ingest(ip, ann, now);
        }
        self.prune(now);
    }

    pub fn ingest(&mut self, src_ip: IpAddr, ann: RoomAnnouncement, now: Instant) {
        if ann.protocol_version != PROTOCOL_VERSION {
            return;
        }
        let addr = SocketAddr::new(src_ip, ann.game_port);
        self.rooms.insert(
            addr,
            DiscoveredRoom {
                addr,
                room_name: ann.room_name,
                player_count: ann.player_count,
                max_players: ann.max_players,
                last_seen: now,
            },
        );
    }

    pub fn prune(&mut self, now: Instant) {
        self.rooms
            .retain(|_, room| now.duration_since(room.last_seen) <= ROOM_EXPIRE_AFTER);
    }

    pub fn rooms(&self) -> Vec<DiscoveredRoom> {
        let mut list: Vec<DiscoveredRoom> = self.rooms.values().cloned().collect();
        list.sort_by(|a, b| a.room_name.cmp(&b.room_name).then_with(|| a.addr.cmp(&b.addr)));
        list
    }
}

/// Parsea `"IP"` (añadiendo `default_port`) o `"IP:PUERTO"` para conexión manual / Tailscale.
pub fn parse_manual_addr(raw: &str, default_port: u16) -> Result<SocketAddr, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Ingresa una IP valida (ej. 127.0.0.1 o 192.168.1.20)".to_string());
    }
    if let Ok(addr) = trimmed.parse::<SocketAddr>() {
        return Ok(addr);
    }
    if let Ok(ip) = trimmed.parse::<IpAddr>() {
        return Ok(SocketAddr::new(ip, default_port));
    }
    Err(format!("IP invalida: '{trimmed}'"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    #[test]
    fn discovery_ingests_and_expires_stale_rooms() {
        let mut disc = LanDiscovery {
            socket: None,
            bind_warning: None,
            rooms: HashMap::new(),
        };
        let t0 = Instant::now();
        let ann = RoomAnnouncement {
            protocol_version: PROTOCOL_VERSION,
            room_name: "Sala LAN".into(),
            game_port: 27015,
            player_count: 2,
            max_players: 8,
        };
        disc.ingest(IpAddr::V4(Ipv4Addr::new(192, 168, 1, 50)), ann, t0);
        assert_eq!(disc.rooms().len(), 1);
        assert_eq!(disc.rooms()[0].addr.to_string(), "192.168.1.50:27015");

        // A los 2 segundos sigue viva.
        disc.prune(t0 + Duration::from_secs(2));
        assert_eq!(disc.rooms().len(), 1);

        // A los 4 segundos (>3s) expira automáticamente.
        disc.prune(t0 + Duration::from_secs(4));
        assert!(disc.rooms().is_empty());
    }

    #[test]
    fn parse_manual_addr_handles_ip_and_ip_port() {
        let a = parse_manual_addr("127.0.0.1", 27015).unwrap();
        assert_eq!(a.to_string(), "127.0.0.1:27015");
        let b = parse_manual_addr("100.64.1.9:28000", 27015).unwrap();
        assert_eq!(b.to_string(), "100.64.1.9:28000");
        assert!(parse_manual_addr("not-an-ip", 27015).is_err());
    }

    #[test]
    fn remote_player_interpolates_smoothly_and_snaps_on_respawn() {
        let s0 = PlayerSnapshot {
            id: 2,
            pos: [0.0, 0.0, 0.0],
            vel: [0.0, 0.0, 0.0],
            yaw: 0.0,
            pitch: 0.0,
            health: 100.0,
            alive: true,
            weapon: 1,
            kills: 0,
            deaths: 0,
        };
        let mut rp = RemotePlayer::from_snapshot(&s0);

        let mut s1 = s0;
        s1.pos = [2.0, 0.0, 0.0];
        s1.yaw = 1.0;
        rp.apply_snapshot(&s1);

        // Mitad de la duración de interpolación => ~mitad del recorrido.
        rp.interpolate(REMOTE_INTERP_DURATION * 0.5);
        assert!((rp.pos.x - 1.0).abs() < 1e-3);
        assert!((rp.yaw - 0.5).abs() < 1e-3);

        // Respawn lejano (>6m) => snap inmediato sin volar por el mapa.
        let mut s2 = s1;
        s2.pos = [14.0, 0.0, -14.0];
        rp.apply_snapshot(&s2);
        assert!((rp.pos.x - 14.0).abs() < 1e-3);
        assert!((rp.pos.z - (-14.0)).abs() < 1e-3);
    }

    #[test]
    fn lerp_angle_takes_shortest_arc_across_pi() {
        let a = std::f32::consts::PI - 0.1;
        let b = -std::f32::consts::PI + 0.1;
        let mid = lerp_angle(a, b, 0.5);
        // El punto medio más corto está cerca de ±π, no cerca de 0.
        assert!(mid.abs() > 3.0);
    }
}
