//! Arsenal dual: escopeta de pulso + railgun láser, con headshots y sway.

use crate::enemy::{Enemy, EnemyKind};
use crate::particles::ParticleSystem;
use crate::player::Player;
use crate::waves::WaveSystem;
use macroquad::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum WeaponKind {
    PulseShotgun,
    Railgun,
}

pub struct Tracer {
    pub start: Vec3,
    pub end: Vec3,
    pub life: f32,
    pub max_life: f32,
    pub color: Color,
    pub thickness: f32,
}

pub struct FireResult {
    pub fired: bool,
    pub kills: u32,
}

pub struct Weapon {
    pub kind: WeaponKind,
    pub recoil: f32,
    pub muzzle: f32,
    pub cooldown: f32,
    pub spread_kick: f32,
    pub tracers: Vec<Tracer>,
    pub hit_flash: f32,
    pub headshot_flash: f32,
    pub cooldown_mult: f32,
    pub damage_mult: f32,
    /// Sway visual del viewmodel (no afecta mira 3D).
    pub sway_x: f32,
    pub sway_y: f32,
    prev_yaw: f32,
    prev_pitch: f32,
    yaw_init: bool,
}

impl Weapon {
    pub fn new() -> Self {
        Self {
            kind: WeaponKind::PulseShotgun,
            recoil: 0.0,
            muzzle: 0.0,
            cooldown: 0.0,
            spread_kick: 0.0,
            tracers: Vec::new(),
            hit_flash: 0.0,
            headshot_flash: 0.0,
            cooldown_mult: 1.0,
            damage_mult: 1.0,
            sway_x: 0.0,
            sway_y: 0.0,
            prev_yaw: 0.0,
            prev_pitch: 0.0,
            yaw_init: false,
        }
    }

    pub fn update(&mut self, dt: f32, player: &Player) {
        self.recoil = (self.recoil - dt * 8.0).max(0.0);
        self.muzzle = (self.muzzle - dt * 12.0).max(0.0);
        self.cooldown = (self.cooldown - dt).max(0.0);
        self.spread_kick = (self.spread_kick - dt * 5.5).max(0.0);
        self.hit_flash = (self.hit_flash - dt).max(0.0);
        self.headshot_flash = (self.headshot_flash - dt).max(0.0);
        for t in self.tracers.iter_mut() {
            t.life -= dt;
        }
        self.tracers.retain(|t| t.life > 0.0);

        // Cambio de arma: teclas 1/2 o rueda.
        if is_key_pressed(KeyCode::Key1) {
            self.kind = WeaponKind::PulseShotgun;
        }
        if is_key_pressed(KeyCode::Key2) {
            self.kind = WeaponKind::Railgun;
        }
        let (_wx, wy) = mouse_wheel();
        if wy > 0.0 {
            self.kind = WeaponKind::PulseShotgun;
        } else if wy < 0.0 {
            self.kind = WeaponKind::Railgun;
        }

        // Weapon sway suave al girar / moverse (solo viewmodel 2D).
        if !self.yaw_init {
            self.prev_yaw = player.yaw;
            self.prev_pitch = player.pitch;
            self.yaw_init = true;
        }
        let dyaw = (player.yaw - self.prev_yaw).clamp(-0.35, 0.35);
        let dpitch = (player.pitch - self.prev_pitch).clamp(-0.35, 0.35);
        self.prev_yaw = player.yaw;
        self.prev_pitch = player.pitch;

        let move_boost = if player.moving_fast { 1.4 } else { 1.0 };
        let target_x = (-dyaw * 55.0 + player.vel.x.signum() * 2.0) * move_boost;
        let target_y = (dpitch * 40.0
            + if player.grounded {
                player.bob_phase.cos() * 3.0
            } else {
                player.vel.y.clamp(-6.0, 6.0) * 0.8
            })
            * move_boost;
        self.sway_x += (target_x - self.sway_x) * (10.0 * dt).min(1.0);
        self.sway_y += (target_y - self.sway_y) * (10.0 * dt).min(1.0);
        self.sway_x *= 0.92;
        self.sway_y *= 0.92;
    }

    pub fn try_fire(
        &mut self,
        player: &mut Player,
        enemies: &mut [Enemy],
        particles: &mut ParticleSystem,
        waves: &mut WaveSystem,
    ) -> FireResult {
        if self.cooldown > 0.0 {
            return FireResult {
                fired: false,
                kills: 0,
            };
        }

        match self.kind {
            WeaponKind::PulseShotgun => self.fire_shotgun(player, enemies, particles, waves),
            WeaponKind::Railgun => self.fire_railgun(player, enemies, particles, waves),
        }
    }

    fn fire_shotgun(
        &mut self,
        player: &mut Player,
        enemies: &mut [Enemy],
        particles: &mut ParticleSystem,
        waves: &mut WaveSystem,
    ) -> FireResult {
        self.recoil = 1.0;
        self.muzzle = 1.0;
        self.cooldown = 0.48 * self.cooldown_mult;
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

            let hit = hitscan(eye, dir, RANGE, enemies);
            self.tracers.push(Tracer {
                start: eye + dir * 0.4 + right * 0.15 - up * 0.1,
                end: hit.pos,
                life: 0.12,
                max_life: 0.12,
                color: Color::new(0.4, 0.95, 1.0, 1.0),
                thickness: 1.0,
            });

            if let Some(idx) = hit.enemy {
                let kind = enemies[idx].kind;
                let dmg = DAMAGE * self.damage_mult * if hit.headshot { 2.0 } else { 1.0 };
                if hit.headshot {
                    waves.on_headshot();
                    self.headshot_flash = 0.28;
                    particles.burst(
                        hit.pos,
                        18,
                        Color::new(1.0, 0.85, 0.2, 1.0),
                        14.0,
                    );
                }
                let killed = enemies[idx].take_damage(dmg);
                particles.spark(
                    hit.pos,
                    -dir,
                    if hit.headshot {
                        Color::new(1.0, 0.85, 0.25, 1.0)
                    } else {
                        match kind {
                            EnemyKind::Stalker => Color::new(1.0, 0.25, 0.55, 1.0),
                            EnemyKind::Drone => Color::new(0.4, 1.0, 0.7, 1.0),
                        }
                    },
                );
                scored_hit = true;
                if killed {
                    kills += 1;
                    particles.burst(
                        enemies[idx].pos + vec3(0.0, 0.8, 0.0),
                        if hit.headshot { 42 } else { 28 },
                        Color::new(1.0, 0.3, 0.85, 1.0),
                        if hit.headshot { 13.0 } else { 9.0 },
                    );
                }
            } else {
                particles.spark(hit.pos, -dir, Color::new(0.9, 0.85, 0.4, 1.0));
            }
        }

        if scored_hit {
            self.hit_flash = 0.18;
        }
        FireResult {
            fired: true,
            kills,
        }
    }

    fn fire_railgun(
        &mut self,
        player: &mut Player,
        enemies: &mut [Enemy],
        particles: &mut ParticleSystem,
        waves: &mut WaveSystem,
    ) -> FireResult {
        self.recoil = 1.2;
        self.muzzle = 1.0;
        self.cooldown = 1.15 * self.cooldown_mult;
        self.spread_kick = (self.spread_kick + 0.15).min(0.6);
        player.apply_fire_recoil();

        const RANGE: f32 = 70.0;
        const DAMAGE: f32 = 38.0;

        let eye = player.eye_pos();
        let dir = player.look_dir();
        let right = player.right_xz();
        let up = vec3(0.0, 1.0, 0.0);

        let hits = hitscan_pierce(eye, dir, RANGE, enemies);
        let end = hits.last().map(|h| h.pos).unwrap_or(eye + dir * RANGE);

        // Rayo neón brillante que flota ~0.6s.
        self.tracers.push(Tracer {
            start: eye + dir * 0.5 + right * 0.12 - up * 0.08,
            end,
            life: 0.6,
            max_life: 0.6,
            color: Color::new(1.0, 0.35, 0.95, 1.0),
            thickness: 2.5,
        });
        self.tracers.push(Tracer {
            start: eye + dir * 0.5 + right * 0.12 - up * 0.08,
            end,
            life: 0.35,
            max_life: 0.35,
            color: Color::new(0.85, 0.95, 1.0, 1.0),
            thickness: 1.0,
        });

        let mut kills = 0u32;
        let mut scored = false;

        for hit in &hits {
            if let Some(idx) = hit.enemy {
                if !enemies[idx].alive {
                    continue;
                }
                let kind = enemies[idx].kind;
                let dmg = DAMAGE * self.damage_mult * if hit.headshot { 2.0 } else { 1.0 };
                if hit.headshot {
                    waves.on_headshot();
                    self.headshot_flash = 0.32;
                    particles.burst(hit.pos, 22, Color::new(1.0, 0.9, 0.25, 1.0), 16.0);
                }
                let killed = enemies[idx].take_damage(dmg);
                particles.spark(
                    hit.pos,
                    -dir,
                    if hit.headshot {
                        Color::new(1.0, 0.9, 0.3, 1.0)
                    } else {
                        Color::new(1.0, 0.4, 0.95, 1.0)
                    },
                );
                scored = true;
                if killed {
                    kills += 1;
                    particles.burst(
                        enemies[idx].pos + vec3(0.0, 0.8, 0.0),
                        if hit.headshot { 48 } else { 32 },
                        match kind {
                            EnemyKind::Stalker => Color::new(1.0, 0.3, 0.85, 1.0),
                            EnemyKind::Drone => Color::new(0.4, 1.0, 0.75, 1.0),
                        },
                        if hit.headshot { 14.0 } else { 10.0 },
                    );
                }
            } else {
                particles.spark(hit.pos, -dir, Color::new(1.0, 0.5, 0.9, 1.0));
            }
        }

        if scored {
            self.hit_flash = 0.2;
        }
        FireResult {
            fired: true,
            kills,
        }
    }

    pub fn draw_tracers(&self) {
        for t in &self.tracers {
            let a = (t.life / t.max_life).clamp(0.0, 1.0);
            let mut c = t.color;
            c.a = a;
            draw_line_3d(t.start, t.end, c);
            if t.thickness > 1.5 {
                // Halo del railgun.
                let mut halo = c;
                halo.a = a * 0.35;
                let offset = vec3(0.0, 0.04, 0.0);
                draw_line_3d(t.start + offset, t.end + offset, halo);
                draw_line_3d(t.start - offset, t.end - offset, halo);
            }
            draw_sphere(t.end, 0.08 * a * t.thickness, None, c);
        }
    }

    pub fn ready_ratio(&self) -> f32 {
        let max_cd = match self.kind {
            WeaponKind::PulseShotgun => 0.48,
            WeaponKind::Railgun => 1.15,
        } * self.cooldown_mult;
        if max_cd <= 0.001 || self.cooldown <= 0.0 {
            1.0
        } else {
            1.0 - (self.cooldown / max_cd).clamp(0.0, 1.0)
        }
    }

    pub fn name(&self) -> &'static str {
        match self.kind {
            WeaponKind::PulseShotgun => "PULSE SHOTGUN",
            WeaponKind::Railgun => "RAILGUN LASER",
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
        let kick = self.recoil;
        let recoil_y = kick * 22.0;
        let recoil_rot = kick * 8.0;
        let base_x = sw * 0.58 + bob_x + recoil_rot * 0.35 + self.sway_x;
        let base_y = sh * 0.78 + bob_y - recoil_y + self.sway_y;

        let energy = self.ready_ratio();
        match self.kind {
            WeaponKind::PulseShotgun => {
                self.draw_shotgun_vm(base_x, base_y, recoil_rot, energy);
            }
            WeaponKind::Railgun => {
                self.draw_railgun_vm(base_x, base_y, recoil_rot, energy);
            }
        }
    }

    fn draw_shotgun_vm(&self, base_x: f32, base_y: f32, recoil_rot: f32, energy: f32) {
        // Culata.
        draw_rectangle(
            base_x - 55.0,
            base_y - 18.0 + recoil_rot * 0.3,
            36.0,
            28.0,
            Color::new(0.1, 0.11, 0.16, 1.0),
        );
        // Cuerpo.
        draw_rectangle(
            base_x - 28.0,
            base_y - 32.0 + recoil_rot * 0.4,
            100.0,
            36.0,
            Color::new(0.14, 0.16, 0.22, 1.0),
        );
        // Cañón doble.
        draw_rectangle(
            base_x + 55.0 - recoil_rot * 0.5,
            base_y - 44.0 - recoil_rot,
            78.0,
            12.0,
            Color::new(0.22, 0.24, 0.3, 1.0),
        );
        draw_rectangle(
            base_x + 55.0 - recoil_rot * 0.5,
            base_y - 28.0 - recoil_rot * 0.5,
            72.0,
            10.0,
            Color::new(0.18, 0.2, 0.26, 1.0),
        );
        // Empuñadura.
        draw_rectangle(
            base_x - 8.0,
            base_y + 4.0,
            26.0,
            42.0,
            Color::new(0.08, 0.09, 0.12, 1.0),
        );
        // Barra de energía / enfriamiento.
        draw_rectangle(
            base_x - 22.0,
            base_y - 20.0 + recoil_rot * 0.3,
            86.0,
            7.0,
            Color::new(0.05, 0.08, 0.1, 0.95),
        );
        draw_rectangle(
            base_x - 22.0,
            base_y - 20.0 + recoil_rot * 0.3,
            86.0 * energy,
            7.0,
            Color::new(0.25, 0.95, 1.0, 0.95),
        );
        // Detalle neón.
        draw_rectangle(
            base_x - 20.0,
            base_y - 36.0 + recoil_rot * 0.3,
            70.0,
            3.0,
            Color::new(0.3, 1.0, 1.0, 0.7),
        );

        if self.muzzle > 0.0 {
            let a = self.muzzle;
            draw_circle(
                base_x + 138.0,
                base_y - 36.0,
                30.0 * a,
                Color::new(0.5, 1.0, 1.0, a * 0.85),
            );
            draw_circle(
                base_x + 138.0,
                base_y - 36.0,
                12.0 * a,
                Color::new(1.0, 1.0, 0.85, a),
            );
        }
    }

    fn draw_railgun_vm(&self, base_x: f32, base_y: f32, recoil_rot: f32, energy: f32) {
        // Cuerpo largo y angular.
        draw_rectangle(
            base_x - 40.0,
            base_y - 28.0 + recoil_rot * 0.35,
            120.0,
            26.0,
            Color::new(0.12, 0.08, 0.18, 1.0),
        );
        draw_rectangle(
            base_x + 50.0 - recoil_rot * 0.4,
            base_y - 48.0 - recoil_rot,
            95.0,
            14.0,
            Color::new(0.28, 0.1, 0.35, 1.0),
        );
        // Aletas laterales.
        draw_rectangle(
            base_x + 10.0,
            base_y - 52.0 - recoil_rot * 0.6,
            40.0,
            8.0,
            Color::new(0.7, 0.2, 0.85, 0.9),
        );
        draw_rectangle(
            base_x + 10.0,
            base_y - 8.0,
            40.0,
            8.0,
            Color::new(0.7, 0.2, 0.85, 0.9),
        );
        // Empuñadura.
        draw_rectangle(
            base_x - 5.0,
            base_y + 0.0,
            22.0,
            44.0,
            Color::new(0.08, 0.06, 0.12, 1.0),
        );
        // Núcleo de carga.
        draw_circle(
            base_x + 30.0,
            base_y - 16.0,
            10.0,
            Color::new(0.15, 0.05, 0.2, 1.0),
        );
        draw_circle(
            base_x + 30.0,
            base_y - 16.0,
            7.0 * energy,
            Color::new(1.0, 0.35, 0.95, 0.9),
        );
        // Barra de energía magenta.
        draw_rectangle(
            base_x - 30.0,
            base_y - 18.0 + recoil_rot * 0.25,
            100.0,
            6.0,
            Color::new(0.08, 0.04, 0.1, 0.95),
        );
        draw_rectangle(
            base_x - 30.0,
            base_y - 18.0 + recoil_rot * 0.25,
            100.0 * energy,
            6.0,
            Color::new(1.0, 0.3, 0.9, 0.95),
        );

        if self.muzzle > 0.0 {
            let a = self.muzzle;
            draw_circle(
                base_x + 155.0,
                base_y - 42.0,
                22.0 * a,
                Color::new(1.0, 0.4, 0.95, a * 0.9),
            );
            draw_circle(
                base_x + 155.0,
                base_y - 42.0,
                8.0 * a,
                Color::new(1.0, 0.95, 1.0, a),
            );
        }
    }
}

struct HitInfo {
    enemy: Option<usize>,
    pos: Vec3,
    headshot: bool,
}

fn hitscan(
    origin: Vec3,
    dir: Vec3,
    max_dist: f32,
    enemies: &[Enemy],
) -> HitInfo {
    let step = 0.2;
    let steps = (max_dist / step) as i32;
    let mut best_body: Option<(usize, f32)> = None;
    let mut best_head: Option<(usize, f32)> = None;

    for i in 1..=steps {
        let t = i as f32 * step;
        let p = origin + dir * t;

        if p.y < 0.0 || p.y > 20.0 || p.x.abs() > 21.5 || p.z.abs() > 21.5 {
            let wall_t = t;
            if let Some((ei, d)) = best_head {
                if d <= wall_t {
                    return HitInfo {
                        enemy: Some(ei),
                        pos: origin + dir * d,
                        headshot: true,
                    };
                }
            }
            if let Some((ei, d)) = best_body {
                if d <= wall_t {
                    return HitInfo {
                        enemy: Some(ei),
                        pos: origin + dir * d,
                        headshot: false,
                    };
                }
            }
            return HitInfo {
                enemy: None,
                pos: origin + dir * wall_t,
                headshot: false,
            };
        }

        for (ei, e) in enemies.iter().enumerate() {
            if !e.alive {
                continue;
            }
            // Cabeza / núcleo primero.
            let head_r = e.head_radius();
            if (p - e.head_center()).length_squared() <= head_r * head_r {
                match best_head {
                    Some((_, d)) if d <= t => {}
                    _ => best_head = Some((ei, t)),
                }
            }
            let radius = e.hit_radius();
            let center = e.pos + vec3(0.0, e.hit_height(), 0.0);
            if (p - center).length_squared() <= radius * radius {
                match best_body {
                    Some((_, d)) if d <= t => {}
                    _ => best_body = Some((ei, t)),
                }
            }
        }
    }

    if let Some((ei, d)) = best_head {
        HitInfo {
            enemy: Some(ei),
            pos: origin + dir * d,
            headshot: true,
        }
    } else if let Some((ei, d)) = best_body {
        HitInfo {
            enemy: Some(ei),
            pos: origin + dir * d,
            headshot: false,
        }
    } else {
        HitInfo {
            enemy: None,
            pos: origin + dir * max_dist,
            headshot: false,
        }
    }
}

/// Hitscan que atraviesa múltiples enemigos; el último elemento puede ser pared.
fn hitscan_pierce(
    origin: Vec3,
    dir: Vec3,
    max_dist: f32,
    enemies: &[Enemy],
) -> Vec<HitInfo> {
    let step = 0.2;
    let steps = (max_dist / step) as i32;
    let mut hits = Vec::new();
    let mut hit_set = [false; 256];
    let mut last_t = max_dist;

    for i in 1..=steps {
        let t = i as f32 * step;
        let p = origin + dir * t;

        if p.y < 0.0 || p.y > 20.0 || p.x.abs() > 21.5 || p.z.abs() > 21.5 {
            last_t = t;
            break;
        }

        for (ei, e) in enemies.iter().enumerate() {
            if !e.alive || ei >= hit_set.len() || hit_set[ei] {
                continue;
            }
            let head_r = e.head_radius();
            let head_hit = (p - e.head_center()).length_squared() <= head_r * head_r;
            let radius = e.hit_radius();
            let center = e.pos + vec3(0.0, e.hit_height(), 0.0);
            let body_hit = (p - center).length_squared() <= radius * radius;
            if head_hit || body_hit {
                hit_set[ei] = true;
                hits.push(HitInfo {
                    enemy: Some(ei),
                    pos: p,
                    headshot: head_hit,
                });
            }
        }
    }

    if hits.is_empty() {
        hits.push(HitInfo {
            enemy: None,
            pos: origin + dir * last_t,
            headshot: false,
        });
    } else {
        // Extiende el rayo visual hasta el final / pared.
        let end = origin + dir * last_t;
        if hits.last().map(|h| (h.pos - end).length()).unwrap_or(0.0) > 0.5 {
            hits.push(HitInfo {
                enemy: None,
                pos: end,
                headshot: false,
            });
        }
    }
    hits
}
