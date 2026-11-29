//! Protocolo de red UDP (Listen Server Host-Cliente) serializado con `serde` + `bincode`.
//! Diseñado para cross-play PC + Android sin dependencias C/C++.

#![allow(dead_code)]

use crate::input::PlayerInput;
use serde::{Deserialize, Serialize};

/// Versión del protocolo para rechazar clientes/servidores incompatibles.
pub const PROTOCOL_VERSION: u16 = 1;
/// Puerto UDP principal de juego (Client <-> Listen Server).
pub const GAME_PORT: u16 = 27015;
/// Puerto UDP para descubrimiento automático de salas en LAN (Broadcast).
pub const DISCOVERY_PORT: u16 = 27016;
/// Tamaño máximo seguro de datagrama UDP bajo MTU estándar (~1500 bytes).
pub const MAX_PACKET_SIZE: usize = 1200;

pub type PlayerId = u32;

/// Estado replicado de un jugador enviado en cada snapshot autoritativo del Host.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlayerSnapshot {
    pub id: PlayerId,
    pub pos: [f32; 3],
    pub vel: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub health: f32,
    pub alive: bool,
    pub weapon: u8,
    pub kills: u16,
    pub deaths: u16,
}

/// Mensajes enviados del Cliente al Listen Server.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ClientMessage {
    Join {
        name: String,
        protocol_version: u16,
    },
    Input(PlayerInput),
    Leave,
    Ping {
        client_time_ms: u64,
    },
}

/// Mensajes enviados del Listen Server a los Clientes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ServerMessage {
    Welcome {
        player_id: PlayerId,
        tick_rate: u16,
    },
    Snapshot {
        tick: u32,
        players: Vec<PlayerSnapshot>,
    },
    ShotEvent {
        shooter_id: PlayerId,
        origin: [f32; 3],
        end: [f32; 3],
        weapon: u8,
        hit_player: Option<PlayerId>,
        headshot: bool,
    },
    PlayerKilled {
        victim_id: PlayerId,
        killer_id: PlayerId,
        headshot: bool,
    },
    Pong {
        client_time_ms: u64,
    },
    Rejected {
        reason: String,
    },
}

/// Anuncio periódico enviado por UDP Broadcast (255.255.255.255:DISCOVERY_PORT).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoomAnnouncement {
    pub protocol_version: u16,
    pub room_name: String,
    pub game_port: u16,
    pub player_count: u8,
    pub max_players: u8,
}

/// Serializa un mensaje de protocolo a bytes compactos con `bincode`.
pub fn encode<T: Serialize>(msg: &T) -> Result<Vec<u8>, bincode::Error> {
    bincode::serialize(msg)
}

/// Deserializa un datagrama recibido a un mensaje de protocolo.
pub fn decode<'a, T: Deserialize<'a>>(bytes: &'a [u8]) -> Result<T, bincode::Error> {
    bincode::deserialize(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_client_input_with_absolute_aim() {
        let input = PlayerInput {
            seq: 128,
            move_forward: 1.0,
            move_strafe: -0.5,
            turn_delta: 0.04,
            pitch_delta: -0.02,
            yaw: 1.57,
            pitch: 0.25,
            shoot: true,
            jump: true,
            dash: false,
            slam: false,
            grapple: false,
            bullet_time: false,
            weapon_slot: 2,
        };
        let msg = ClientMessage::Input(input);
        let bytes = encode(&msg).expect("encode ClientMessage::Input");
        assert!(bytes.len() < MAX_PACKET_SIZE);
        let decoded: ClientMessage = decode(&bytes).expect("decode ClientMessage::Input");
        assert_eq!(decoded, msg);
    }

    #[test]
    fn roundtrip_server_snapshot_fits_mtu() {
        let players = (1..=8)
            .map(|id| PlayerSnapshot {
                id,
                pos: [id as f32, 0.0, -4.0],
                vel: [0.0, 0.0, 0.0],
                yaw: 0.5,
                pitch: -0.1,
                health: 100.0,
                alive: true,
                weapon: 1,
                kills: 2,
                deaths: 1,
            })
            .collect();
        let msg = ServerMessage::Snapshot { tick: 900, players };
        let bytes = encode(&msg).expect("encode ServerMessage::Snapshot");
        assert!(
            bytes.len() < MAX_PACKET_SIZE,
            "snapshot too large: {} bytes",
            bytes.len()
        );
        let decoded: ServerMessage = decode(&bytes).expect("decode ServerMessage::Snapshot");
        assert_eq!(decoded, msg);
    }

    #[test]
    fn roundtrip_room_announcement() {
        let ann = RoomAnnouncement {
            protocol_version: PROTOCOL_VERSION,
            room_name: "Neon Arena LAN".to_string(),
            game_port: GAME_PORT,
            player_count: 2,
            max_players: 8,
        };
        let bytes = encode(&ann).expect("encode RoomAnnouncement");
        assert!(bytes.len() < MAX_PACKET_SIZE);
        let decoded: RoomAnnouncement = decode(&bytes).expect("decode RoomAnnouncement");
        assert_eq!(decoded, ann);
    }
}
