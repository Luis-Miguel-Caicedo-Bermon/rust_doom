//! Stalkers terrestres y Drones voladores con orbes de plasma.

use crate::arena::Arena;
use crate::player::Player;
use macroquad::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum EnemyKind {
    Stalker,
    Drone,
}

pub struct PlasmaOrb {
    pub pos: Vec3,
    pub vel: Vec3,
    pub life: f32,
    pub damage: f32,
}

pub struct Enemy {
    pub kind: EnemyKind,
    pub pos: Vec3,
    pub vel: Vec3,
    pub health: f32,
    pub max_health: f32,
    pub alive: bool,
    pub flash: f32,
    pub attack_cd: f32,
    pub hover_phase: f32,
    pub target_height: f32,
}

impl Enemy {
    pub fn stalker(pos: Vec3) -> Self {
        Self {
            kind: EnemyKind::Stalker,
            pos,
            vel: Vec3::ZERO,
            health: 45.0,
            max_health: 45.0,
            alive: true,
            flash: 0.0,
            attack_cd: 0.0,
            hover_phase: 0.0,
            target_height: 0.0,
        }
    }

    pub fn drone(pos: Vec3, height: f32) -> Self {
        Self {
            kind: EnemyKind::Drone,
            pos: vec3(pos.x, height, pos.z),
            vel: Vec3::ZERO,
            health: 30.0,
            max_health: 30.0,
            alive: true,
            flash: 0.0,
            attack_cd: macroquad::rand::gen_range(0.4, 1.2),
            hover_phase: macroquad::rand::gen_range(0.0, std::f32::consts::TAU),
            target_height: height,
        }
    }

    pub fn hit_radius(&self) -> f32 {
        match self.kind {
            EnemyKind::Stalker => 0.55,
            EnemyKind::Drone => 0.45,
        }
    }

    pub fn hit_height(&self) -> f32 {
        match self.kind {
            EnemyKind::Stalker => 0.9,
            EnemyKind::Drone => 0.0,
        }
    }

    /// Devuelve true si murió con este golpe.
    pub fn take_damage(&mut self, amount: f32) -> bool {
        if !self.alive {
            return false;
        }
        self.health = (self.health - amount).max(0.0);
        self.flash = 0.12;
        if self.health <= 0.0 {
            self.alive = false;
            return true;
        }
        false
    }

    pub fn apply_impulse(&mut self, impulse: Vec3) {
        if self.alive {
            self.vel += impulse;
        }
    }

    pub fn update(
        &mut self,
        arena: &Arena,
        player: &mut Player,
        orbs: &mut Vec<PlasmaOrb>,
        dt: f32,
    ) {
        if !self.alive {
            return;
        }
        if self.flash > 0.0 {
            self.flash = (self.flash - dt).max(0.0);
        }
        if self.attack_cd > 0.0 {
            self.attack_cd = (self.attack_cd - dt).max(0.0);
        }

        match self.kind {
            EnemyKind::Stalker => self.update_stalker(arena, player, dt),
            EnemyKind::Drone => self.update_drone(player, orbs, dt),
        }
    }

    fn update_stalker(&mut self, arena: &Arena, player: &mut Player, dt: f32) {
        let to = player.pos - self.pos;
        let dist_sq = to.x * to.x + to.z * to.z;
        let dist = dist_sq.sqrt().max(0.001);
        let dir = if dist_sq > 1e-6 {
            vec3(to.x / dist, 0.0, to.z / dist)
        } else {
            Vec3::ZERO
        };

        let speed = 5.2;
        self.vel.x = dir.x * speed;
        self.vel.z = dir.z * speed;
        self.vel.y -= 26.0 * dt;

        // Salto si hay plataforma delante más alta.
        let probe = self.pos + dir * 1.2;
        let ahead = arena.support_height(probe.x, probe.z, self.pos.y + 2.5, 0.3);
        let under = arena.support_height(self.pos.x, self.pos.z, self.pos.y + 0.5, 0.3);
        if ahead > self.pos.y + 0.4 && self.pos.y <= under + 0.1 {
            self.vel.y = 9.0 + (ahead - self.pos.y) * 0.8;
        }

        let (pos, vel, _grounded) =
            arena.move_character(self.pos, self.vel, dt, 0.4, 1.6);
        self.pos = pos;
        self.vel = vel;

        self.vel.x *= 0.92;
        self.vel.z *= 0.92;

        if dist < 1.3 && self.attack_cd <= 0.0 {
            player.take_damage(10.0);
            self.attack_cd = 0.9;
        }
    }

    fn update_drone(&mut self, player: &mut Player, orbs: &mut Vec<PlasmaOrb>, dt: f32) {
        self.hover_phase += dt * 2.2;
        let to = player.eye_pos() - self.pos;
        let dist = to.length().max(0.001);
        let dir = to / dist;

        // Mantener distancia y altura.
        let desired = player.pos
            + vec3(
                (self.hover_phase).cos() * 6.0,
                self.target_height,
                (self.hover_phase).sin() * 6.0,
            );
        let steer = (desired - self.pos) * 1.4;
        self.vel += (steer - self.vel) * (2.5 * dt);
        self.pos += self.vel * dt;
        self.pos.y = self
            .pos
            .y
            .clamp(self.target_height - 1.5, self.target_height + 2.5);

        if dist < 28.0 && self.attack_cd <= 0.0 {
            let speed = 6.5;
            orbs.push(PlasmaOrb {
                pos: self.pos,
                vel: dir * speed,
                life: 5.0,
                damage: 12.0,
            });
            self.attack_cd = macroquad::rand::gen_range(1.4, 2.2);
        }
    }

    pub fn draw(&self, time: f32) {
        if !self.alive {
            return;
        }
        let flash = if self.flash > 0.0 {
            Color::new(1.0, 1.0, 1.0, 1.0)
        } else {
            match self.kind {
                EnemyKind::Stalker => Color::new(0.95, 0.15, 0.45, 1.0),
                EnemyKind::Drone => Color::new(0.25, 0.95, 0.75, 1.0),
            }
        };

        match self.kind {
            EnemyKind::Stalker => {
                let bob = (time * 8.0 + self.pos.x).sin() * 0.05;
                draw_cube(
                    self.pos + vec3(0.0, 0.85 + bob, 0.0),
                    vec3(0.7, 1.5, 0.55),
                    None,
                    flash,
                );
                draw_cube(
                    self.pos + vec3(0.0, 1.7 + bob, 0.0),
                    vec3(0.55, 0.45, 0.55),
                    None,
                    Color::new(0.15, 0.05, 0.1, 1.0),
                );
                draw_sphere(
                    self.pos + vec3(-0.15, 1.75 + bob, 0.22),
                    0.08,
                    None,
                    Color::new(1.0, 0.3, 0.2, 1.0),
                );
                draw_sphere(
                    self.pos + vec3(0.15, 1.75 + bob, 0.22),
                    0.08,
                    None,
                    Color::new(1.0, 0.3, 0.2, 1.0),
                );
                draw_cube_wires(
                    self.pos + vec3(0.0, 0.85 + bob, 0.0),
                    vec3(0.75, 1.55, 0.6),
                    Color::new(1.0, 0.4, 0.8, 0.5),
                );
            }
            EnemyKind::Drone => {
                let spin = time * 3.0 + self.hover_phase;
                draw_sphere(self.pos, 0.45, None, flash);
                draw_cube(
                    self.pos + vec3(spin.cos() * 0.7, 0.0, spin.sin() * 0.7),
                    vec3(0.15, 0.08, 0.45),
                    None,
                    Color::new(0.1, 0.4, 0.35, 1.0),
                );
                draw_cube(
                    self.pos + vec3(-spin.cos() * 0.7, 0.0, -spin.sin() * 0.7),
                    vec3(0.15, 0.08, 0.45),
                    None,
                    Color::new(0.1, 0.4, 0.35, 1.0),
                );
                draw_sphere(
                    self.pos + vec3(0.0, 0.0, 0.35),
                    0.12,
                    None,
                    Color::new(1.0, 0.9, 0.3, 1.0),
                );
                draw_sphere_wires(self.pos, 0.55, None, Color::new(0.4, 1.0, 0.85, 0.4));
            }
        }

        // Barra de vida 3D simple (billboard aproximado con cubo).
        let ratio = (self.health / self.max_health).clamp(0.0, 1.0);
        let bar_y = match self.kind {
            EnemyKind::Stalker => 2.1,
            EnemyKind::Drone => 0.85,
        };
        draw_cube(
            self.pos + vec3(0.0, bar_y, 0.0),
            vec3(0.8, 0.08, 0.08),
            None,
            Color::new(0.1, 0.05, 0.08, 0.9),
        );
        draw_cube(
            self.pos + vec3(-0.4 + ratio * 0.4, bar_y, 0.0),
            vec3(0.8 * ratio, 0.1, 0.1),
            None,
            Color::new(1.0, 0.2, 0.35, 1.0),
        );
    }
}

pub fn update_orbs(
    orbs: &mut Vec<PlasmaOrb>,
    player: &mut Player,
    dt: f32,
) {
    for orb in orbs.iter_mut() {
        orb.pos += orb.vel * dt;
        orb.life -= dt;
        // Homing leve.
        let to = player.eye_pos() - orb.pos;
        if to.length_squared() > 0.01 {
            let speed = orb.vel.length().max(0.01);
            let steered = orb.vel + to.normalize_or_zero() * 1.5 * dt;
            orb.vel = steered.normalize_or_zero() * speed;
        }
        if (orb.pos - player.eye_pos()).length() < 0.7 {
            player.take_damage(orb.damage);
            orb.life = 0.0;
        }
        if orb.pos.y < 0.0 || orb.pos.x.abs() > 22.0 || orb.pos.z.abs() > 22.0 {
            orb.life = 0.0;
        }
    }
    orbs.retain(|o| o.life > 0.0);
}

pub fn draw_orbs(orbs: &[PlasmaOrb], time: f32) {
    for orb in orbs {
        let pulse = 0.7 + 0.3 * (time * 10.0 + orb.pos.x).sin();
        draw_sphere(
            orb.pos,
            0.28 * pulse,
            None,
            Color::new(0.35, 1.0, 0.55, 0.95),
        );
        draw_sphere(
            orb.pos,
            0.45 * pulse,
            None,
            Color::new(0.2, 0.8, 0.4, 0.25),
        );
    }
}
