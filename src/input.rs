//! Abstracción de inputs agnóstica de plataforma (PC teclado/mouse y Android táctil).
//!
//! Convención de mira FPS (ver `.cursor/rules/mouse-look-fps.mdc` — NO INVERTIR):
//! - `turn_delta > 0.0` → girar a la DERECHA (`yaw += turn_delta`)
//! - `pitch_delta > 0.0` → mirar hacia ARRIBA (`pitch += pitch_delta`)
//! - `move_forward > 0.0` → avanzar (`+forward_xz`)
//! - `move_strafe > 0.0` → derecha en pantalla (`+right_xz`)
//!
//! En red (UDP), el cliente aplica `turn_delta`/`pitch_delta` localmente y estampa
//! `yaw` y `pitch` absolutos con [`PlayerInput::with_orientation`] antes de serializar,
//! evitando desincronización permanente de mira ante pérdida de paquetes.

use macroquad::prelude::*;
use serde::{Deserialize, Serialize};

pub const MOUSE_SENS: f32 = 2.6;
const KEY_TURN_SPEED: f32 = 2.2;
/// Sensibilidad de cámara táctil en radianes por píxel arrastrado.
const TOUCH_LOOK_SENS: f32 = 0.0055;

/// Input agnóstico del jugador, serializable directamente para envío por UDP.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PlayerInput {
    /// Número de secuencia del input (usado por cliente/servidor en red).
    pub seq: u32,
    /// Movimiento longitudinal en [-1.0, 1.0]: +1 adelante (W), -1 atrás (S).
    pub move_forward: f32,
    /// Movimiento lateral en [-1.0, 1.0]: +1 derecha (D), -1 izquierda (A).
    pub move_strafe: f32,
    /// Delta horizontal de cámara en radianes (+ = girar derecha). Uso local.
    pub turn_delta: f32,
    /// Delta vertical de cámara en radianes (+ = mirar arriba). Uso local.
    pub pitch_delta: f32,
    /// Orientación horizontal absoluta (radianes) para sincronización autoritativa por UDP.
    pub yaw: f32,
    /// Orientación vertical absoluta (radianes) para sincronización autoritativa por UDP.
    pub pitch: f32,
    /// Disparo (LMB o botón táctil).
    pub shoot: bool,
    /// Salto / doble salto (Space o botón táctil).
    pub jump: bool,
    /// Dash direccional (Shift o botón táctil).
    pub dash: bool,
    /// Ground slam en el aire (Ctrl / C).
    pub slam: bool,
    /// Gancho energético (E / MMB).
    pub grapple: bool,
    /// Bullet-time (RMB). Solo activo en modo Single-Player.
    pub bullet_time: bool,
    /// Cambio de arma: 0 = sin cambio, 1 = PulseShotgun, 2 = Railgun.
    pub weapon_slot: u8,
}

impl PlayerInput {
    /// Devuelve una copia con orientación absoluta y secuencia listas para enviar por UDP.
    pub fn with_orientation(mut self, seq: u32, yaw: f32, pitch: f32) -> Self {
        self.seq = seq;
        self.yaw = yaw;
        self.pitch = pitch;
        self
    }

    /// Garantiza valores finitos y ejes de movimiento en [-1.0, 1.0].
    pub fn sanitized(mut self) -> Self {
        self.move_forward = if self.move_forward.is_finite() {
            self.move_forward.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        self.move_strafe = if self.move_strafe.is_finite() {
            self.move_strafe.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        if !self.turn_delta.is_finite() {
            self.turn_delta = 0.0;
        }
        if !self.pitch_delta.is_finite() {
            self.pitch_delta = 0.0;
        }
        if !self.yaw.is_finite() {
            self.yaw = 0.0;
        }
        if !self.pitch.is_finite() {
            self.pitch = 0.0;
        }
        self
    }
}

/// Captura el input físico actual en PC (teclado + mouse) y lo traduce a `PlayerInput`.
pub fn read_desktop_input(player_dt: f32) -> PlayerInput {
    // Mira FPS estándar (bloqueado — ver .cursor/rules/mouse-look-fps.mdc):
    // macroquad mouse_delta_position = (last - current).
    // look_dx > 0 = mouse derecha | look_dy > 0 = mouse abajo.
    let mut turn_delta = 0.0;
    let mut pitch_delta = 0.0;
    let raw = mouse_delta_position();
    if raw.x.is_finite() && raw.y.is_finite() {
        let look_dx = -raw.x; // + = mouse derecha
        let look_dy = -raw.y; // + = mouse abajo
        turn_delta += look_dx * MOUSE_SENS;
        pitch_delta -= look_dy * MOUSE_SENS; // + = mirar arriba
    }

    if is_key_down(KeyCode::Left) {
        turn_delta -= KEY_TURN_SPEED * player_dt;
    }
    if is_key_down(KeyCode::Right) {
        turn_delta += KEY_TURN_SPEED * player_dt;
    }

    let mut move_forward = 0.0;
    if is_key_down(KeyCode::W) {
        move_forward += 1.0;
    }
    if is_key_down(KeyCode::S) {
        move_forward -= 1.0;
    }

    let mut move_strafe = 0.0;
    if is_key_down(KeyCode::D) {
        move_strafe += 1.0;
    }
    if is_key_down(KeyCode::A) {
        move_strafe -= 1.0;
    }

    let mut weapon_slot = 0u8;
    if is_key_pressed(KeyCode::Key1) {
        weapon_slot = 1;
    } else if is_key_pressed(KeyCode::Key2) {
        weapon_slot = 2;
    } else {
        let (_wx, wy) = mouse_wheel();
        if wy > 0.0 {
            weapon_slot = 1;
        } else if wy < 0.0 {
            weapon_slot = 2;
        }
    }

    PlayerInput {
        seq: 0,
        move_forward,
        move_strafe,
        turn_delta,
        pitch_delta,
        yaw: 0.0,
        pitch: 0.0,
        shoot: is_mouse_button_pressed(MouseButton::Left),
        jump: is_key_pressed(KeyCode::Space),
        dash: is_key_pressed(KeyCode::LeftShift) || is_key_pressed(KeyCode::RightShift),
        slam: is_key_pressed(KeyCode::LeftControl)
            || is_key_pressed(KeyCode::RightControl)
            || is_key_pressed(KeyCode::C),
        grapple: is_key_pressed(KeyCode::E) || is_mouse_button_pressed(MouseButton::Middle),
        bullet_time: is_mouse_button_down(MouseButton::Right),
        weapon_slot,
    }
    .sanitized()
}

/// Convierte un desplazamiento de dedo `(dx, dy)` en pantalla en `(turn_delta, pitch_delta)`
/// respetando `.cursor/rules/mouse-look-fps.mdc` (+X derecha gira derecha, -Y arriba mira arriba).
pub fn touch_delta_to_look(dx: f32, dy: f32) -> (f32, f32) {
    let turn_delta = dx * TOUCH_LOOK_SENS;
    let pitch_delta = -dy * TOUCH_LOOK_SENS;
    (turn_delta, pitch_delta)
}

/// Convierte el desplazamiento del joystick virtual `(dx, dy)` relativo al centro en
/// `(move_forward, move_strafe)` dentro del círculo unitario.
pub fn joystick_offset_to_axes(dx: f32, dy: f32, radius: f32) -> (f32, f32) {
    if radius <= 1e-4 {
        return (0.0, 0.0);
    }
    let mut sx = dx / radius;
    let mut sy = -dy / radius; // Arriba en pantalla (-Y) = avanzar (+move_forward)
    let len_sq = sx * sx + sy * sy;
    if len_sq > 1.0 {
        let inv = len_sq.sqrt().recip();
        sx *= inv;
        sy *= inv;
    }
    // Pequeña zona muerta para evitar deriva al descansar el pulgar.
    if len_sq < 0.02 {
        return (0.0, 0.0);
    }
    (sy.clamp(-1.0, 1.0), sx.clamp(-1.0, 1.0))
}

#[derive(Clone, Copy)]
struct CircleButton {
    center: Vec2,
    radius: f32,
}

impl CircleButton {
    fn contains(self, p: Vec2) -> bool {
        (p - self.center).length_squared() <= self.radius * self.radius
    }
}

struct TouchLayout {
    joy_center: Vec2,
    joy_radius: f32,
    fire: CircleButton,
    jump: CircleButton,
    dash: CircleButton,
    weapon: CircleButton,
    pause: CircleButton,
}

impl TouchLayout {
    fn compute(sw: f32, sh: f32) -> Self {
        let unit = sh.min(sw * 0.65);
        let joy_radius = (unit * 0.135).clamp(58.0, 96.0);
        let margin = (unit * 0.055).clamp(24.0, 44.0);
        let joy_center = vec2(margin + joy_radius, sh - margin - joy_radius);

        let fire_r = (unit * 0.095).clamp(44.0, 68.0);
        let aux_r = (unit * 0.068).clamp(32.0, 48.0);

        let fire = CircleButton {
            center: vec2(sw - margin - fire_r * 1.15, sh - margin - fire_r * 1.15),
            radius: fire_r,
        };
        let jump = CircleButton {
            center: vec2(
                fire.center.x - fire_r - aux_r * 1.25,
                fire.center.y + aux_r * 0.35,
            ),
            radius: aux_r,
        };
        let dash = CircleButton {
            center: vec2(
                fire.center.x - fire_r * 0.2,
                fire.center.y - fire_r - aux_r * 1.3,
            ),
            radius: aux_r,
        };
        let weapon = CircleButton {
            center: vec2(
                jump.center.x - aux_r * 0.25,
                dash.center.y + aux_r * 0.2,
            ),
            radius: aux_r * 0.88,
        };
        let pause = CircleButton {
            center: vec2(sw * 0.5, margin + 14.0),
            radius: 26.0,
        };

        Self {
            joy_center,
            joy_radius,
            fire,
            jump,
            dash,
            weapon,
            pause,
        }
    }

    fn hits_any_button(&self, p: Vec2) -> bool {
        self.fire.contains(p)
            || self.jump.contains(p)
            || self.dash.contains(p)
            || self.weapon.contains(p)
            || self.pause.contains(p)
    }
}

/// Controlador multi-touch para Android / pantallas táctiles.
/// Se activa automáticamente en Android (`target_os = "android"`) o al detectar toques.
pub struct TouchControls {
    enabled: bool,
    joy_touch_id: Option<u64>,
    joy_knob: Vec2,
    look_touch_id: Option<u64>,
    look_last_pos: Vec2,
    fire_active: bool,
    jump_active: bool,
    dash_active: bool,
    pause_pressed: bool,
}

impl TouchControls {
    pub fn new() -> Self {
        Self {
            enabled: cfg!(target_os = "android"),
            joy_touch_id: None,
            joy_knob: Vec2::ZERO,
            look_touch_id: None,
            look_last_pos: Vec2::ZERO,
            fire_active: false,
            jump_active: false,
            dash_active: false,
            pause_pressed: false,
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Detecta automáticamente uso de pantalla táctil en tiempo de ejecución.
    pub fn detect_touch(&mut self) -> bool {
        if !touches().is_empty() {
            self.enabled = true;
        }
        self.enabled
    }

    /// Devuelve `true` si el usuario pulsó el botón táctil de pausa en el frame actual.
    pub fn take_pause_pressed(&mut self) -> bool {
        let p = self.pause_pressed;
        self.pause_pressed = false;
        p
    }

    pub fn reset_active_touches(&mut self) {
        self.joy_touch_id = None;
        self.look_touch_id = None;
        self.fire_active = false;
        self.jump_active = false;
        self.dash_active = false;
        self.pause_pressed = false;
    }

    /// Lee `PlayerInput` unificado: en PC sin toques usa `read_desktop_input`; en Android /
    /// modo táctil lee joystick virtual, zona de cámara derecha y botones táctiles.
    pub fn read_input(&mut self, player_dt: f32, current_weapon_slot: u8) -> PlayerInput {
        self.detect_touch();
        if !self.enabled {
            return read_desktop_input(player_dt);
        }

        let sw = screen_width();
        let sh = screen_height();
        let layout = TouchLayout::compute(sw, sh);
        let active_touches = touches();

        let mut move_forward = 0.0_f32;
        let mut move_strafe = 0.0_f32;
        let mut turn_delta = 0.0_f32;
        let mut pitch_delta = 0.0_f32;
        let mut shoot = false;
        let mut jump = false;
        let mut dash = false;
        let mut weapon_slot = 0u8;

        self.fire_active = false;
        self.jump_active = false;
        self.dash_active = false;
        self.pause_pressed = false;
        self.joy_knob = layout.joy_center;

        let mut joy_still_present = false;
        let mut look_still_present = false;

        for t in &active_touches {
            let p = t.position;
            let ended = matches!(t.phase, TouchPhase::Ended | TouchPhase::Cancelled);

            // 1) Botones táctiles de acción
            if !ended {
                if layout.fire.contains(p) {
                    shoot = true;
                    self.fire_active = true;
                    continue;
                }
                if layout.jump.contains(p) {
                    self.jump_active = true;
                    if t.phase == TouchPhase::Started {
                        jump = true;
                    }
                    continue;
                }
                if layout.dash.contains(p) {
                    self.dash_active = true;
                    if t.phase == TouchPhase::Started {
                        dash = true;
                    }
                    continue;
                }
                if layout.weapon.contains(p) {
                    if t.phase == TouchPhase::Started {
                        weapon_slot = if current_weapon_slot == 1 { 2 } else { 1 };
                    }
                    continue;
                }
                if layout.pause.contains(p) {
                    if t.phase == TouchPhase::Started {
                        self.pause_pressed = true;
                    }
                    continue;
                }
            }

            // 2) Asignación inicial de dedos a joystick izquierdo o zona de mira derecha
            if t.phase == TouchPhase::Started && !layout.hits_any_button(p) {
                if p.x < sw * 0.45 && self.joy_touch_id.is_none() {
                    self.joy_touch_id = Some(t.id);
                } else if p.x >= sw * 0.45 && self.look_touch_id.is_none() {
                    self.look_touch_id = Some(t.id);
                    self.look_last_pos = p;
                }
            }

            // 3) Seguimiento del joystick virtual
            if self.joy_touch_id == Some(t.id) {
                if ended {
                    self.joy_touch_id = None;
                } else {
                    joy_still_present = true;
                    let delta = p - layout.joy_center;
                    let dist = delta.length();
                    let clamped = if dist > layout.joy_radius {
                        delta * (layout.joy_radius / dist)
                    } else {
                        delta
                    };
                    self.joy_knob = layout.joy_center + clamped;
                    let (fwd, strafe) =
                        joystick_offset_to_axes(delta.x, delta.y, layout.joy_radius);
                    move_forward = fwd;
                    move_strafe = strafe;
                }
            }

            // 4) Seguimiento de zona táctil de cámara
            if self.look_touch_id == Some(t.id) {
                if ended {
                    self.look_touch_id = None;
                } else {
                    look_still_present = true;
                    let dx = p.x - self.look_last_pos.x;
                    let dy = p.y - self.look_last_pos.y;
                    self.look_last_pos = p;
                    let (td, pd) = touch_delta_to_look(dx, dy);
                    turn_delta += td;
                    pitch_delta += pd;
                }
            }
        }

        if !joy_still_present {
            self.joy_touch_id = None;
        }
        if !look_still_present {
            self.look_touch_id = None;
        }

        // Permitir teclas físicas de respaldo si hay teclado conectado en modo táctil.
        if is_key_down(KeyCode::W) {
            move_forward = 1.0;
        } else if is_key_down(KeyCode::S) {
            move_forward = -1.0;
        }
        if is_key_down(KeyCode::D) {
            move_strafe = 1.0;
        } else if is_key_down(KeyCode::A) {
            move_strafe = -1.0;
        }
        if is_key_pressed(KeyCode::Space) {
            jump = true;
        }
        if is_key_pressed(KeyCode::LeftShift) {
            dash = true;
        }

        PlayerInput {
            seq: 0,
            move_forward,
            move_strafe,
            turn_delta,
            pitch_delta,
            yaw: 0.0,
            pitch: 0.0,
            shoot,
            jump,
            dash,
            slam: false,
            grapple: false,
            bullet_time: false,
            weapon_slot,
        }
        .sanitized()
    }

    /// Dibuja el joystick virtual izquierdo y los botones táctiles derechos sobre el HUD.
    pub fn draw(&self, current_weapon_slot: u8) {
        if !self.enabled {
            return;
        }
        let layout = TouchLayout::compute(screen_width(), screen_height());

        // Joystick virtual izquierdo
        let jc = layout.joy_center;
        let jr = layout.joy_radius;
        draw_circle(jc.x, jc.y, jr, Color::new(0.08, 0.14, 0.24, 0.35));
        draw_circle_lines(jc.x, jc.y, jr, 2.5, Color::new(0.3, 0.9, 1.0, 0.65));

        let knob = if self.joy_touch_id.is_some() {
            self.joy_knob
        } else {
            jc
        };
        draw_circle(
            knob.x,
            knob.y,
            jr * 0.42,
            Color::new(0.35, 0.95, 1.0, if self.joy_touch_id.is_some() { 0.72 } else { 0.42 }),
        );

        // Botones táctiles derechos
        draw_touch_btn(
            layout.fire,
            "FIRE",
            Color::new(1.0, 0.25, 0.45, 1.0),
            self.fire_active,
        );
        draw_touch_btn(
            layout.jump,
            "SALTO",
            Color::new(0.3, 1.0, 0.6, 1.0),
            self.jump_active,
        );
        draw_touch_btn(
            layout.dash,
            "DASH",
            Color::new(0.3, 0.85, 1.0, 1.0),
            self.dash_active,
        );
        let wlabel = if current_weapon_slot == 2 { "RAIL" } else { "SHOT" };
        draw_touch_btn(
            layout.weapon,
            wlabel,
            Color::new(1.0, 0.45, 0.95, 1.0),
            false,
        );
        draw_touch_btn(
            layout.pause,
            "II",
            Color::new(0.85, 0.88, 0.95, 1.0),
            false,
        );
    }
}

fn draw_touch_btn(btn: CircleButton, label: &str, accent: Color, active: bool) {
    let fill_alpha = if active { 0.58 } else { 0.28 };
    draw_circle(
        btn.center.x,
        btn.center.y,
        btn.radius,
        Color::new(accent.r * 0.6, accent.g * 0.6, accent.b * 0.6, fill_alpha),
    );
    draw_circle_lines(
        btn.center.x,
        btn.center.y,
        btn.radius,
        if active { 3.0 } else { 2.0 },
        Color::new(accent.r, accent.g, accent.b, 0.82),
    );
    let font_size = (btn.radius * 0.46).clamp(15.0, 22.0);
    let m = measure_text(label, None, font_size as u16, 1.0);
    draw_text(
        label,
        btn.center.x - m.width * 0.5,
        btn.center.y + m.height * 0.35,
        font_size,
        Color::new(0.96, 0.98, 1.0, 0.92),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitized_clamps_axes_and_clears_nan() {
        let dirty = PlayerInput {
            move_forward: 3.5,
            move_strafe: -2.0,
            turn_delta: f32::NAN,
            pitch_delta: f32::INFINITY,
            yaw: f32::NEG_INFINITY,
            pitch: 0.5,
            ..Default::default()
        };
        let clean = dirty.sanitized();
        assert_eq!(clean.move_forward, 1.0);
        assert_eq!(clean.move_strafe, -1.0);
        assert_eq!(clean.turn_delta, 0.0);
        assert_eq!(clean.pitch_delta, 0.0);
        assert_eq!(clean.yaw, 0.0);
        assert_eq!(clean.pitch, 0.5);
    }

    #[test]
    fn with_orientation_stamps_absolute_aim() {
        let inp = PlayerInput::default().with_orientation(42, 1.25, -0.3);
        assert_eq!(inp.seq, 42);
        assert_eq!(inp.yaw, 1.25);
        assert_eq!(inp.pitch, -0.3);
    }

    #[test]
    fn touch_look_respects_fps_sign_convention() {
        // Dedo hacia la derecha (+dx) => turn_delta > 0 (girar derecha).
        let (turn_r, _) = touch_delta_to_look(20.0, 0.0);
        assert!(turn_r > 0.0);
        // Dedo hacia arriba (-dy) => pitch_delta > 0 (mirar arriba).
        let (_, pitch_up) = touch_delta_to_look(0.0, -20.0);
        assert!(pitch_up > 0.0);
    }

    #[test]
    fn virtual_joystick_axes_clamp_and_respect_up_forward() {
        // Arriba en pantalla (dy = -80) => move_forward = +1.0, move_strafe = 0.0.
        let (fwd, strafe) = joystick_offset_to_axes(0.0, -80.0, 80.0);
        assert!((fwd - 1.0).abs() < 1e-4);
        assert!(strafe.abs() < 1e-4);

        // Derecha en pantalla (dx = +80) => move_strafe = +1.0.
        let (fwd_r, strafe_r) = joystick_offset_to_axes(80.0, 0.0, 80.0);
        assert!(fwd_r.abs() < 1e-4);
        assert!((strafe_r - 1.0).abs() < 1e-4);

        // Diagonal fuera del radio se normaliza al círculo unitario.
        let (fd, sd) = joystick_offset_to_axes(120.0, -120.0, 80.0);
        let mag = (fd * fd + sd * sd).sqrt();
        assert!((mag - 1.0).abs() < 1e-3);
    }
}
