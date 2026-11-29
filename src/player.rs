//! Jugador 3D cinético: yaw/pitch, salto doble, dash, ground slam y bullet-time.

use crate::arena::Arena;
use macroquad::prelude::*;

pub const PLAYER_RADIUS: f32 = 0.35;
pub const PLAYER_HEIGHT: f32 = 1.7;
pub const EYE_HEIGHT: f32 = 1.55;

const MOVE_SPEED: f32 = 8.5;
const AIR_CONTROL: f32 = 0.55;
const GRAVITY: f32 = 28.0;
const JUMP_VEL: f32 = 10.5;
const DASH_SPEED: f32 = 22.0;
const DASH_DURATION: f32 = 0.13;
const DASH_COOLDOWN: f32 = 0.95;
const SLAM_SPEED: f32 = -32.0;
const MOUSE_SENS: f32 = 2.6;
const PITCH_LIMIT: f32 = 85.0_f32.to_radians();
const CAMERA_FOVY: f32 = 75.0_f32.to_radians();
const FIRE_PITCH_KICK: f32 = 1.2_f32.to_radians();
const ENERGY_MAX: f32 = 100.0;
const BT_DRAIN: f32 = 28.0;
const BT_RECHARGE_MOVE: f32 = 12.0;
const BT_RECHARGE_IDLE: f32 = 4.0;

pub struct Player {
    pub pos: Vec3,
    pub vel: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub health: f32,
    pub max_health: f32,
    pub energy: f32,
    pub grounded: bool,
    pub jumps_left: u8,
    pub dash_timer: f32,
    pub dash_cooldown: f32,
    pub slamming: bool,
    pub slam_impact: Option<Vec3>,
    pub bullet_time: bool,
    pub moving_fast: bool,
    pub bob_phase: f32,
    /// Multiplicadores de mejoras roguelite.
    pub energy_recharge_mult: f32,
    pub dash_recharge_mult: f32,
    pub explosive_dash: bool,
    /// Se incrementa en cada dash; enemigos guardan la gen. que ya les pegó.
    pub dash_gen: u32,
    /// True solo el frame en que se inicia un dash.
    pub dash_started: bool,
    /// Origen del último golpe (para indicador direccional).
    pub last_hit_from: Option<Vec3>,
    /// Flanco de activación de bullet-time (para audio).
    pub bullet_time_started: bool,
    prev_bullet_time: bool,
}

impl Player {
    pub fn new(x: f32, z: f32) -> Self {
        Self {
            pos: vec3(x, 0.0, z),
            vel: Vec3::ZERO,
            yaw: 0.0,
            pitch: 0.0,
            health: 100.0,
            max_health: 100.0,
            energy: ENERGY_MAX,
            grounded: true,
            jumps_left: 2,
            dash_timer: 0.0,
            dash_cooldown: 0.0,
            slamming: false,
            slam_impact: None,
            bullet_time: false,
            moving_fast: false,
            bob_phase: 0.0,
            energy_recharge_mult: 1.0,
            dash_recharge_mult: 1.0,
            explosive_dash: false,
            dash_gen: 0,
            dash_started: false,
            last_hit_from: None,
            bullet_time_started: false,
            prev_bullet_time: false,
        }
    }

    pub fn eye_pos(&self) -> Vec3 {
        let y = self.pos.y.max(0.0) + EYE_HEIGHT;
        vec3(self.pos.x, y, self.pos.z)
    }

    pub fn look_dir(&self) -> Vec3 {
        let pitch = self.pitch.clamp(-PITCH_LIMIT, PITCH_LIMIT);
        let cp = pitch.cos();
        // Convención RH + look_at_rh de macroquad: +yaw mira a la DERECHA en pantalla.
        // Eje X del mundo queda a la IZQUIERDA al mirar +Z, por eso usamos -sin(yaw).
        let dir = vec3(-self.yaw.sin() * cp, pitch.sin(), self.yaw.cos() * cp);
        let len_sq = dir.length_squared();
        if len_sq > 1e-8 {
            dir * len_sq.sqrt().recip()
        } else {
            vec3(0.0, 0.0, 1.0)
        }
    }

    pub fn forward_xz(&self) -> Vec3 {
        let v = vec3(-self.yaw.sin(), 0.0, self.yaw.cos());
        let len_sq = v.length_squared();
        if len_sq > 1e-8 {
            v * len_sq.sqrt().recip()
        } else {
            vec3(0.0, 0.0, 1.0)
        }
    }

    pub fn right_xz(&self) -> Vec3 {
        // cross(forward, world_up) → derecha en pantalla (no cross(up, forward)).
        let f = self.forward_xz();
        let v = vec3(-f.z, 0.0, f.x);
        let len_sq = v.length_squared();
        if len_sq > 1e-8 {
            v * len_sq.sqrt().recip()
        } else {
            vec3(-1.0, 0.0, 0.0)
        }
    }

    /// Shake solo desplaza position/target; no toca yaw/pitch.
    pub fn camera_with_shake(&self, shake: Vec3) -> Camera3D {
        let eye = self.eye_pos() + shake;
        let target = eye + self.look_dir();
        Camera3D {
            position: eye,
            target,
            up: vec3(0.0, 1.0, 0.0),
            fovy: CAMERA_FOVY,
            ..Default::default()
        }
    }

    /// Cámara orbital del menú principal (no usa mira del jugador).
    pub fn menu_orbit_camera(time: f32) -> Camera3D {
        let radius = 26.0;
        let angle = time * 0.22;
        let height = 10.0 + (time * 0.4).sin() * 1.5;
        let position = vec3(angle.cos() * radius, height, angle.sin() * radius);
        Camera3D {
            position,
            target: vec3(0.0, 3.0, 0.0),
            up: vec3(0.0, 1.0, 0.0),
            fovy: 55.0_f32.to_radians(),
            ..Default::default()
        }
    }

    /// Retroceso de mira: solo pitch sutil hacia arriba (sin zoom ni dolly).
    pub fn apply_fire_recoil(&mut self) {
        self.pitch = (self.pitch + FIRE_PITCH_KICK).clamp(-PITCH_LIMIT, PITCH_LIMIT);
    }

    /// `player_dt` para mira/input; `world_dt` (ya clampeado) para física.
    pub fn update(&mut self, arena: &Arena, player_dt: f32, world_dt: f32) {
        self.slam_impact = None;
        self.dash_started = false;
        self.last_hit_from = None;
        self.bullet_time_started = false;

        // =====================================================================
        // MIRA FPS ESTÁNDAR — BLOQUEADO / NO INVERTIR SIGNOS
        // ---------------------------------------------------------------------
        // macroquad mouse_delta_position = (last - current). Convertir a estándar:
        //   look_dx > 0 = mouse derecha | look_dy > 0 = mouse abajo
        // look_dir = (-sin(yaw)*cp, sin(pitch), cos(yaw)*cp)  [ver look_dir()]
        //   yaw   += look_dx → derecha gira derecha
        //   pitch -= look_dy → arriba mira arriba
        // A/D usan right_xz = cross(forward, up). NO invertir A/D ni yaw “a ojo”.
        // =====================================================================
        let raw = mouse_delta_position();
        if raw.x.is_finite() && raw.y.is_finite() {
            let look_dx = -raw.x; // + = mouse derecha
            let look_dy = -raw.y; // + = mouse abajo
            self.yaw += look_dx * MOUSE_SENS;
            self.pitch -= look_dy * MOUSE_SENS;
        }
        self.pitch = self.pitch.clamp(-PITCH_LIMIT, PITCH_LIMIT);

        if is_key_down(KeyCode::Left) {
            self.yaw -= 2.2 * player_dt;
        }
        if is_key_down(KeyCode::Right) {
            self.yaw += 2.2 * player_dt;
        }

        // Bullet-time (clic derecho).
        let want_bt = is_mouse_button_down(MouseButton::Right) && self.energy > 1.0;
        self.bullet_time = want_bt;
        if self.bullet_time {
            self.energy = (self.energy - BT_DRAIN * player_dt).max(0.0);
            if self.energy <= 0.0 {
                self.bullet_time = false;
            }
        }
        if self.bullet_time && !self.prev_bullet_time {
            self.bullet_time_started = true;
        }
        self.prev_bullet_time = self.bullet_time;

        if self.dash_cooldown > 0.0 {
            self.dash_cooldown =
                (self.dash_cooldown - world_dt * self.dash_recharge_mult).max(0.0);
        }
        if self.dash_timer > 0.0 {
            self.dash_timer = (self.dash_timer - world_dt).max(0.0);
        }

        let forward = self.forward_xz();
        let right = self.right_xz();
        let mut wish = Vec3::ZERO;
        if is_key_down(KeyCode::W) {
            wish += forward;
        }
        if is_key_down(KeyCode::S) {
            wish -= forward;
        }
        if is_key_down(KeyCode::D) {
            wish += right;
        }
        if is_key_down(KeyCode::A) {
            wish -= right;
        }
        let wish_len_sq = wish.length_squared();
        if wish_len_sq > 1e-6 {
            wish *= wish_len_sq.sqrt().recip();
        } else {
            wish = Vec3::ZERO;
        }

        // Dash
        if (is_key_pressed(KeyCode::LeftShift) || is_key_pressed(KeyCode::RightShift))
            && self.dash_cooldown <= 0.0
        {
            let dir = if wish.length_squared() > 0.0 {
                wish
            } else {
                forward
            };
            self.vel.x = dir.x * DASH_SPEED;
            self.vel.z = dir.z * DASH_SPEED;
            self.vel.y = self.vel.y.max(2.0);
            self.dash_timer = DASH_DURATION;
            self.dash_cooldown = DASH_COOLDOWN;
            self.dash_gen = self.dash_gen.wrapping_add(1);
            self.dash_started = true;
            self.slamming = false;
        }

        // Salto / doble salto
        if is_key_pressed(KeyCode::Space) && self.jumps_left > 0 {
            self.vel.y = JUMP_VEL;
            self.jumps_left -= 1;
            self.grounded = false;
            self.slamming = false;
        }

        // Ground slam
        if !self.grounded
            && (is_key_pressed(KeyCode::LeftControl)
                || is_key_pressed(KeyCode::RightControl)
                || is_key_pressed(KeyCode::C))
        {
            self.slamming = true;
            self.vel.y = SLAM_SPEED;
            self.vel.x *= 0.35;
            self.vel.z *= 0.35;
        }

        // Aceleración horizontal
        let control = if self.grounded { 1.0 } else { AIR_CONTROL };
        let target_speed = if self.dash_timer > 0.0 {
            DASH_SPEED
        } else {
            MOVE_SPEED
        };

        if self.dash_timer <= 0.0 {
            let accel = 55.0 * control * world_dt;
            let desired = wish * target_speed;
            self.vel.x = move_toward(self.vel.x, desired.x, accel);
            self.vel.z = move_toward(self.vel.z, desired.z, accel);
        }

        // Gravedad
        if !self.grounded {
            let g = if self.slamming { GRAVITY * 1.8 } else { GRAVITY };
            self.vel.y -= g * world_dt;
        } else if self.vel.y < 0.0 {
            self.vel.y = 0.0;
        }

        let was_slamming = self.slamming;
        let (new_pos, new_vel, grounded) =
            arena.move_character(self.pos, self.vel, world_dt, PLAYER_RADIUS, PLAYER_HEIGHT);

        if grounded && was_slamming && !self.grounded {
            self.slam_impact = Some(new_pos);
            self.slamming = false;
        } else if grounded {
            self.slamming = false;
        }

        self.pos = new_pos;
        self.vel = new_vel;
        self.grounded = grounded;

        // Hard floor clamp de seguridad (doble candado).
        if self.pos.y < arena.floor_y {
            self.pos.y = arena.floor_y;
            self.vel.y = self.vel.y.max(0.0);
            self.grounded = true;
            self.slamming = false;
        }

        if self.grounded {
            self.jumps_left = 2;
        }

        // Jump pads
        if let Some(launch) = arena.jump_pad_at(self.pos, PLAYER_RADIUS) {
            self.vel = launch;
            self.grounded = false;
            self.jumps_left = 1;
            self.slamming = false;
        }

        let speed_xz = (self.vel.x * self.vel.x + self.vel.z * self.vel.z).sqrt();
        self.moving_fast = speed_xz > 6.0 || self.dash_timer > 0.0;
        if self.grounded && wish.length_squared() > 0.0 {
            self.bob_phase += world_dt * 9.0;
        }

        if !self.bullet_time {
            let rate = if self.moving_fast {
                BT_RECHARGE_MOVE
            } else {
                BT_RECHARGE_IDLE
            };
            self.energy = (self.energy
                + rate * self.energy_recharge_mult * player_dt)
                .min(ENERGY_MAX);
        }
    }

    pub fn add_energy(&mut self, amount: f32) {
        self.energy = (self.energy + amount).min(ENERGY_MAX);
    }

    pub fn take_damage(&mut self, amount: f32, from: Option<Vec3>) {
        self.health = (self.health - amount).max(0.0);
        if let Some(p) = from {
            self.last_hit_from = Some(p);
        }
    }

    pub fn is_alive(&self) -> bool {
        self.health > 0.0
    }

    pub fn dash_ready_ratio(&self) -> f32 {
        if self.dash_cooldown <= 0.0 {
            1.0
        } else {
            1.0 - self.dash_cooldown / DASH_COOLDOWN
        }
    }

    pub fn energy_ratio(&self) -> f32 {
        self.energy / ENERGY_MAX
    }
}

fn move_toward(current: f32, target: f32, max_delta: f32) -> f32 {
    let delta = target - current;
    if delta.abs() <= max_delta {
        target
    } else {
        current + delta.signum() * max_delta
    }
}
