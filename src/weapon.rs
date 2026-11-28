//! Escopeta / cañón de pulso en primera persona con tracers y retroceso.

use crate::enemy::{Enemy, EnemyKind};
use crate::particles::ParticleSystem;
use crate::player::Player;
use macroquad::prelude::*;

pub struct Tracer {
    pub start: Vec3,
    pub end: Vec3,
    pub life: f32,
    pub color: Color,
}

pub struct Weapon {
    pub recoil: f32,
    pub muzzle: f32,
    pub cooldown: f32,
    pub spread_kick: f32,
    pub tracers: Vec<Tracer>,
    pub hit_flash: f32,
}

impl Weapon {
    pub fn new() -> Self {
        Self {
            recoil: 0.0,
            muzzle: 0.0,
            cooldown: 0.0,
            spread_kick: 0.0,
            tracers: Vec::new(),
            hit_flash: 0.0,
        }
    }

    pub fn update(&mut self, dt: f32) {
        self.recoil = (self.recoil - dt * 8.0).max(0.0);
        self.muzzle = (self.muzzle - dt * 12.0).max(0.0);
        self.cooldown = (self.cooldown - dt).max(0.0);
        self.spread_kick = (self.spread_kick - dt * 5.5).max(0.0);
        self.hit_flash = (self.hit_flash - dt).max(0.0);
        for t in self.tracers.iter_mut() {
            t.life -= dt;
        }
        self.tracers.retain(|t| t.life > 0.0);
    }

    /// Devuelve `(disparó, kills)`.
    pub fn try_fire(
        &mut self,
        player: &mut Player,
        enemies: &mut [Enemy],
        particles: &mut ParticleSystem,
    ) -> (bool, u32) {
        if self.cooldown > 0.0 {
            return (false, 0);
        }
        self.recoil = 1.0;
        self.muzzle = 1.0;
        self.cooldown = 0.48;
        self.spread_kick = (self.spread_kick + 0.35).min(1.0);
        player.apply_fire_recoil();

        const PELLETS: i32 = 7;
        const RANGE: f32 = 48.0;
        const DAMAGE: f32 = 11.0;

        let eye = player.eye_pos();
        let base = player.look_dir();
        let right = player.right_xz();
        let up = vec3(0.0, 1.0, 0.0);
        let mut scored_hit = false;
        let mut kills = 0u32;

        for i in 0..PELLETS {
            let spread = 0.04 + self.spread_kick * 0.08;
            let ox = macroquad::rand::gen_range(-spread, spread)
                + (i as f32 / (PELLETS - 1) as f32 - 0.5) * spread;
            let oy = macroquad::rand::gen_range(-spread, spread);
            let dir = (base + right * ox + up * oy).normalize();

            let (hit_enemy, hit_pos) = hitscan(eye, dir, RANGE, enemies);
            self.tracers.push(Tracer {
                start: eye + dir * 0.4 + right * 0.15 - up * 0.1,
                end: hit_pos,
                life: 0.12,
                color: Color::new(0.4, 0.95, 1.0, 1.0),
            });

            if let Some(idx) = hit_enemy {
                let kind = enemies[idx].kind;
                let killed = enemies[idx].take_damage(DAMAGE);
                particles.spark(
                    hit_pos,
                    -dir,
                    match kind {
                        EnemyKind::Stalker => Color::new(1.0, 0.25, 0.55, 1.0),
                        EnemyKind::Drone => Color::new(0.4, 1.0, 0.7, 1.0),
                    },
                );
                scored_hit = true;
                if killed {
                    kills += 1;
                    particles.burst(
                        enemies[idx].pos + vec3(0.0, 0.8, 0.0),
                        28,
                        Color::new(1.0, 0.3, 0.85, 1.0),
                        9.0,
                    );
                }
            } else {
                particles.spark(hit_pos, -dir, Color::new(0.9, 0.85, 0.4, 1.0));
            }
        }

        if scored_hit {
            self.hit_flash = 0.18;
        }
        (true, kills)
    }

    pub fn draw_tracers(&self) {
        for t in &self.tracers {
            let a = (t.life / 0.12).clamp(0.0, 1.0);
            let mut c = t.color;
            c.a = a;
            draw_line_3d(t.start, t.end, c);
            draw_sphere(t.end, 0.08 * a, None, c);
        }
    }

    pub fn draw_viewmodel(&self, player: &Player) {
        let sw = screen_width();
        let sh = screen_height();
        let bob_x = if player.grounded {
            player.bob_phase.sin() * 10.0
        } else {
            0.0
        };
        let bob_y = if player.grounded {
            player.bob_phase.cos().abs() * 6.0
        } else {
            player.vel.y.clamp(-8.0, 8.0) * 1.5
        };
        // Retroceso solo en el viewmodel (rotación/elevación 2D), sin mover Camera3D.
        let kick = self.recoil;
        let recoil_y = kick * 22.0;
        let recoil_rot = kick * 8.0; // inclinación visual aproximada
        let base_x = sw * 0.58 + bob_x + recoil_rot * 0.35;
        let base_y = sh * 0.78 + bob_y - recoil_y;

        // Cuerpo del arma (neón / metal).
        draw_rectangle(
            base_x - 40.0,
            base_y - 30.0 + recoil_rot * 0.4,
            110.0,
            38.0,
            Color::new(0.12, 0.14, 0.2, 1.0),
        );
        draw_rectangle(
            base_x + 40.0 - recoil_rot * 0.5,
            base_y - 42.0 - recoil_rot,
            70.0,
            18.0,
            Color::new(0.2, 0.22, 0.28, 1.0),
        );
        draw_rectangle(
            base_x - 10.0,
            base_y + 5.0,
            28.0,
            40.0,
            Color::new(0.08, 0.09, 0.12, 1.0),
        );
        draw_rectangle(
            base_x - 35.0,
            base_y - 18.0 + recoil_rot * 0.3,
            90.0,
            6.0,
            Color::new(0.2, 0.95, 1.0, 0.9),
        );

        if self.muzzle > 0.0 {
            let a = self.muzzle;
            draw_circle(
                base_x + 115.0,
                base_y - 34.0,
                28.0 * a,
                Color::new(0.5, 1.0, 1.0, a * 0.85),
            );
            draw_circle(
                base_x + 115.0,
                base_y - 34.0,
                12.0 * a,
                Color::new(1.0, 1.0, 0.85, a),
            );
        }
    }
}

fn hitscan(
    origin: Vec3,
    dir: Vec3,
    max_dist: f32,
    enemies: &[Enemy],
) -> (Option<usize>, Vec3) {
    let step = 0.25;
    let steps = (max_dist / step) as i32;
    let mut best: Option<(usize, f32)> = None;

    for i in 1..=steps {
        let t = i as f32 * step;
        let p = origin + dir * t;

        // Paredes / techo / suelo burdos del arena.
        if p.y < 0.0 || p.y > 20.0 || p.x.abs() > 21.5 || p.z.abs() > 21.5 {
            return (
                best.map(|(i, _)| i),
                origin + dir * best.map(|(_, d)| d).unwrap_or(t),
            );
        }

        for (ei, e) in enemies.iter().enumerate() {
            if !e.alive {
                continue;
            }
            let radius = e.hit_radius();
            let center = e.pos + vec3(0.0, e.hit_height(), 0.0);
            if (p - center).length_squared() <= radius * radius {
                match best {
                    Some((_, d)) if d <= t => {}
                    _ => best = Some((ei, t)),
                }
            }
        }
    }

    if let Some((ei, d)) = best {
        (Some(ei), origin + dir * d)
    } else {
        (None, origin + dir * max_dist)
    }
}
