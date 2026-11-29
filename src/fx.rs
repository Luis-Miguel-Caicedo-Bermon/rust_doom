//! Feedback de combate: announces de estilo, daño direccional, hitstop y shake.

use macroquad::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StyleEvent {
    Headshot,
    AirborneKill,
    MultiKill,
    ChainExplosion,
    BossSlain,
}

impl StyleEvent {
    pub fn label(self) -> &'static str {
        match self {
            StyleEvent::Headshot => "HEADSHOT x2",
            StyleEvent::AirborneKill => "AIRBORNE KILL",
            StyleEvent::MultiKill => "MULTI-KILL",
            StyleEvent::ChainExplosion => "CHAIN EXPLOSION",
            StyleEvent::BossSlain => "BOSS SLAIN",
        }
    }

    pub fn color(self) -> Color {
        match self {
            StyleEvent::Headshot => Color::new(1.0, 0.85, 0.2, 1.0),
            StyleEvent::AirborneKill => Color::new(0.4, 0.95, 1.0, 1.0),
            StyleEvent::MultiKill => Color::new(1.0, 0.45, 0.2, 1.0),
            StyleEvent::ChainExplosion => Color::new(1.0, 0.35, 0.9, 1.0),
            StyleEvent::BossSlain => Color::new(1.0, 0.75, 0.2, 1.0),
        }
    }
}

struct Announce {
    event: StyleEvent,
    age: f32,
    life: f32,
}

struct DamageArc {
    /// Ángulo en pantalla: 0 = arriba, + = horario (aprox).
    angle: f32,
    life: f32,
}

pub struct CombatFx {
    announces: Vec<Announce>,
    damage_arcs: Vec<DamageArc>,
    pub hitstop: f32,
    pub shake: f32,
    kill_window: f32,
    kills_in_window: u32,
}

impl CombatFx {
    pub fn new() -> Self {
        Self {
            announces: Vec::new(),
            damage_arcs: Vec::new(),
            hitstop: 0.0,
            shake: 0.0,
            kill_window: 0.0,
            kills_in_window: 0,
        }
    }

    pub fn clear(&mut self) {
        self.announces.clear();
        self.damage_arcs.clear();
        self.hitstop = 0.0;
        self.shake = 0.0;
        self.kill_window = 0.0;
        self.kills_in_window = 0;
    }

    pub fn push(&mut self, event: StyleEvent) {
        self.announces.push(Announce {
            event,
            age: 0.0,
            life: 1.6,
        });
        if self.announces.len() > 5 {
            self.announces.remove(0);
        }
    }

    pub fn on_kill(&mut self, airborne: bool) {
        if airborne {
            self.push(StyleEvent::AirborneKill);
        }
        if self.kill_window > 0.0 {
            self.kills_in_window += 1;
        } else {
            self.kills_in_window = 1;
        }
        self.kill_window = 0.85;
        if self.kills_in_window >= 2 {
            self.push(StyleEvent::MultiKill);
        }
    }

    pub fn on_headshot(&mut self) {
        self.push(StyleEvent::Headshot);
    }

    pub fn on_boss_slain(&mut self) {
        self.push(StyleEvent::BossSlain);
        self.trigger_hitstop(0.18);
        self.add_shake(0.55);
    }

    pub fn on_chain_explosion(&mut self) {
        self.push(StyleEvent::ChainExplosion);
        self.add_shake(0.35);
    }

    pub fn trigger_hitstop(&mut self, seconds: f32) {
        self.hitstop = self.hitstop.max(seconds);
    }

    pub fn add_shake(&mut self, amount: f32) {
        self.shake = (self.shake + amount).min(1.2);
    }

    /// `from_world` = posición del atacante; proyecta arco en borde según yaw del jugador.
    pub fn on_damage_from(&mut self, player_pos: Vec3, player_yaw: f32, from: Vec3) {
        let to = from - player_pos;
        let world_angle = to.z.atan2(-to.x); // coherente con look (-sin yaw, cos yaw)
        // yaw 0 mira +Z; convertir a ángulo relativo de pantalla.
        let rel = world_angle - player_yaw;
        self.damage_arcs.push(DamageArc {
            angle: rel,
            life: 0.55,
        });
    }

    pub fn update(&mut self, dt: f32) {
        self.hitstop = (self.hitstop - dt).max(0.0);
        self.shake = (self.shake - dt * 2.2).max(0.0);
        self.kill_window = (self.kill_window - dt).max(0.0);
        if self.kill_window <= 0.0 {
            self.kills_in_window = 0;
        }
        for a in self.announces.iter_mut() {
            a.age += dt;
        }
        self.announces.retain(|a| a.age < a.life);
        for d in self.damage_arcs.iter_mut() {
            d.life -= dt;
        }
        self.damage_arcs.retain(|d| d.life > 0.0);
    }

    pub fn world_scale(&self) -> f32 {
        if self.hitstop > 0.0 {
            0.0
        } else {
            1.0
        }
    }

    pub fn shake_offset(&self) -> Vec3 {
        if self.shake <= 0.0 {
            return Vec3::ZERO;
        }
        let m = self.shake * 0.18;
        vec3(
            macroquad::rand::gen_range(-m, m),
            macroquad::rand::gen_range(-m * 0.5, m * 0.5),
            macroquad::rand::gen_range(-m, m),
        )
    }

    pub fn draw_overlay(&self) {
        let sw = screen_width();
        let sh = screen_height();
        let cx = sw * 0.5;
        let cy = sh * 0.5;

        // Arcos de daño en el borde.
        for d in &self.damage_arcs {
            let a = (d.life / 0.55).clamp(0.0, 1.0);
            let ang = d.angle - std::f32::consts::FRAC_PI_2; // 0 relativo → arriba
            let r = sh * 0.42;
            let x = cx + ang.cos() * r;
            let y = cy + ang.sin() * r;
            let col = Color::new(1.0, 0.15, 0.2, 0.75 * a);
            draw_triangle(
                vec2(x, y),
                vec2(x - 18.0, y + 28.0),
                vec2(x + 18.0, y + 28.0),
                col,
            );
            // Rotación aproximada vía segundo triángulo lateral.
            let tx = cx + ang.cos() * (r - 8.0);
            let ty = cy + ang.sin() * (r - 8.0);
            draw_circle(tx, ty, 14.0 * a, Color::new(1.0, 0.2, 0.25, 0.35 * a));
        }

        // Announces centrados arriba.
        for (i, a) in self.announces.iter().enumerate() {
            let t = (a.age / a.life).clamp(0.0, 1.0);
            let fade = if t < 0.15 {
                t / 0.15
            } else if t > 0.7 {
                (1.0 - t) / 0.3
            } else {
                1.0
            };
            let slide = (1.0 - fade) * 20.0;
            let label = a.event.label();
            let mut col = a.event.color();
            col.a = fade;
            let m = measure_text(label, None, 32, 1.0);
            draw_text(
                label,
                (sw - m.width) * 0.5,
                sh * 0.22 + i as f32 * 36.0 - slide,
                32.0,
                col,
            );
        }
    }
}
