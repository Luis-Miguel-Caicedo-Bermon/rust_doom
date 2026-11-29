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
    /// Temporizador de telegráfo del drone (láser de aviso antes de disparar).
    pub charge_timer: f32,
    /// Generación del dash que ya golpeó a este enemigo (anti-multi-hit).
    pub dash_hit_gen: u32,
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
            charge_timer: 0.0,
            dash_hit_gen: 0,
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
            charge_timer: 0.0,
            dash_hit_gen: 0,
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

    /// Centro de la zona débil (cabeza / núcleo superior).
    pub fn head_center(&self) -> Vec3 {
        match self.kind {
            EnemyKind::Stalker => self.pos + vec3(0.0, 1.72, 0.0),
            EnemyKind::Drone => self.pos + vec3(0.0, 0.22, 0.0),
        }
    }

    pub fn head_radius(&self) -> f32 {
        match self.kind {
            EnemyKind::Stalker => 0.28,
            EnemyKind::Drone => 0.22,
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
            player.take_damage(10.0, Some(self.pos));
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

        // Telegráfo: brillo/láser ~0.55s antes de soltar el orbe.
        if self.charge_timer > 0.0 {
            self.charge_timer = (self.charge_timer - dt).max(0.0);
            if self.charge_timer <= 0.0 {
                let speed = 6.5;
                orbs.push(PlasmaOrb {
                    pos: self.pos + dir * 0.5,
                    vel: dir * speed,
                    life: 5.0,
                    damage: 12.0,
                });
                self.attack_cd = macroquad::rand::gen_range(1.4, 2.2);
            }
        } else if dist < 28.0 && self.attack_cd <= 0.0 {
            self.charge_timer = 0.55;
        }
    }

    pub fn draw(&self, time: f32) {
        if !self.alive {
            return;
        }
        let flashing = self.flash > 0.0;
        let body = if flashing {
            Color::new(1.0, 1.0, 1.0, 1.0)
        } else {
            match self.kind {
                EnemyKind::Stalker => Color::new(0.55, 0.08, 0.28, 1.0),
                EnemyKind::Drone => Color::new(0.08, 0.35, 0.32, 1.0),
            }
        };

        match self.kind {
            EnemyKind::Stalker => self.draw_stalker(time, body, flashing),
            EnemyKind::Drone => self.draw_drone(time, body, flashing),
        }

        // Barra de vida 3D simple (billboard aproximado con cubo).
        let ratio = (self.health / self.max_health).clamp(0.0, 1.0);
        let bar_y = match self.kind {
            EnemyKind::Stalker => 2.25,
            EnemyKind::Drone => 0.95,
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

    fn draw_stalker(&self, time: f32, body: Color, flashing: bool) {
        let bob = (time * 8.0 + self.pos.x).sin() * 0.05;
        let core = if flashing {
            Color::new(1.0, 1.0, 1.0, 1.0)
        } else {
            Color::new(1.0, 0.25, 0.55, 1.0)
        };
        let accent = Color::new(1.0, 0.4, 0.85, 0.65);

        // Piernas / torso bajo.
        draw_cube(
            self.pos + vec3(-0.18, 0.35 + bob * 0.3, 0.0),
            vec3(0.22, 0.7, 0.28),
            None,
            Color::new(0.2, 0.05, 0.12, 1.0),
        );
        draw_cube(
            self.pos + vec3(0.18, 0.35 + bob * 0.3, 0.0),
            vec3(0.22, 0.7, 0.28),
            None,
            Color::new(0.2, 0.05, 0.12, 1.0),
        );

        // Torso con núcleo brillante.
        draw_cube(
            self.pos + vec3(0.0, 0.95 + bob, 0.0),
            vec3(0.62, 0.85, 0.42),
            None,
            body,
        );
        draw_sphere(
            self.pos + vec3(0.0, 0.95 + bob, 0.18),
            0.18,
            None,
            core,
        );
        draw_sphere(
            self.pos + vec3(0.0, 0.95 + bob, 0.18),
            0.28,
            None,
            Color::new(1.0, 0.2, 0.55, 0.28),
        );

        // Hombros definidos.
        draw_cube(
            self.pos + vec3(-0.42, 1.25 + bob, 0.0),
            vec3(0.28, 0.22, 0.38),
            None,
            Color::new(0.35, 0.08, 0.22, 1.0),
        );
        draw_cube(
            self.pos + vec3(0.42, 1.25 + bob, 0.0),
            vec3(0.28, 0.22, 0.38),
            None,
            Color::new(0.35, 0.08, 0.22, 1.0),
        );
        draw_cube_wires(
            self.pos + vec3(-0.42, 1.25 + bob, 0.0),
            vec3(0.32, 0.26, 0.42),
            accent,
        );
        draw_cube_wires(
            self.pos + vec3(0.42, 1.25 + bob, 0.0),
            vec3(0.32, 0.26, 0.42),
            accent,
        );

        // Cabeza separada + visor luminoso.
        let head = self.pos + vec3(0.0, 1.72 + bob, 0.0);
        draw_cube(head, vec3(0.42, 0.38, 0.42), None, Color::new(0.12, 0.04, 0.08, 1.0));
        draw_cube_wires(head, vec3(0.46, 0.42, 0.46), accent);
        // Visor.
        draw_cube(
            head + vec3(0.0, 0.02, 0.22),
            vec3(0.34, 0.1, 0.06),
            None,
            Color::new(1.0, 0.35, 0.2, 1.0),
        );
        draw_sphere(
            head + vec3(-0.1, 0.02, 0.24),
            0.055,
            None,
            Color::new(1.0, 0.85, 0.4, 1.0),
        );
        draw_sphere(
            head + vec3(0.1, 0.02, 0.24),
            0.055,
            None,
            Color::new(1.0, 0.85, 0.4, 1.0),
        );

        draw_cube_wires(
            self.pos + vec3(0.0, 0.95 + bob, 0.0),
            vec3(0.68, 0.92, 0.48),
            Color::new(1.0, 0.35, 0.75, 0.35),
        );
    }

    fn draw_drone(&self, time: f32, body: Color, flashing: bool) {
        let spin = time * 3.4 + self.hover_phase;
        let core = if flashing {
            Color::new(1.0, 1.0, 1.0, 1.0)
        } else {
            Color::new(0.3, 1.0, 0.85, 1.0)
        };

        // Núcleo geométrico.
        draw_sphere(self.pos, 0.32, None, body);
        draw_sphere(self.pos, 0.18, None, core);
        draw_cube(
            self.pos,
            vec3(0.55, 0.18, 0.55),
            None,
            Color::new(0.06, 0.22, 0.2, 1.0),
        );

        // Anillos / aletas rotando (aproximados con cubos y wireframes).
        for k in 0..3 {
            let a = spin + k as f32 * (std::f32::consts::TAU / 3.0);
            let r = 0.62;
            let fin = self.pos + vec3(a.cos() * r, (a * 2.0).sin() * 0.08, a.sin() * r);
            draw_cube(
                fin,
                vec3(0.12, 0.06, 0.42),
                None,
                Color::new(0.1, 0.45, 0.4, 1.0),
            );
            draw_cube_wires(fin, vec3(0.14, 0.08, 0.46), Color::new(0.4, 1.0, 0.85, 0.55));
        }

        // Anillo ecuatorial wireframe.
        draw_sphere_wires(self.pos, 0.55, None, Color::new(0.35, 1.0, 0.8, 0.4));
        draw_sphere_wires(
            self.pos,
            0.72,
            None,
            Color::new(0.2, 0.9, 0.75, 0.22 + 0.1 * (time * 5.0).sin().abs()),
        );

        // Ojo / emisor frontal.
        draw_sphere(
            self.pos + vec3(0.0, 0.0, 0.28),
            0.1,
            None,
            Color::new(1.0, 0.95, 0.35, 1.0),
        );

        // Láser de aviso mientras carga.
        if self.charge_timer > 0.0 {
            let t = 1.0 - (self.charge_timer / 0.55);
            let pulse = 0.5 + 0.5 * (time * 18.0).sin().abs();
            let warn = Color::new(1.0, 0.35 + 0.4 * t, 0.15, 0.55 + 0.4 * t * pulse);
            let tip = self.pos + vec3(0.0, 0.0, 0.35);
            // Haz corto hacia delante (dirección aproximada al jugador se dibuja en main si hace falta).
            // Aquí un cono/brillo local + rayo hacia abajo del emisor.
            draw_sphere(tip, 0.16 + 0.1 * t, None, warn);
            draw_line_3d(
                tip,
                tip + vec3(0.0, -0.05, 1.8 + t * 2.5),
                Color::new(1.0, 0.5, 0.2, 0.35 + 0.5 * t),
            );
            draw_cube_wires(
                self.pos,
                vec3(0.9 + t * 0.3, 0.9 + t * 0.3, 0.9 + t * 0.3),
                Color::new(1.0, 0.4, 0.2, 0.4 * pulse),
            );
        }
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
            player.take_damage(orb.damage, Some(orb.pos));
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

/// Dibuja el láser de aviso del drone apuntando al jugador.
pub fn draw_drone_telegraphs(enemies: &[Enemy], player_eye: Vec3) {
    for e in enemies {
        if !e.alive || e.kind != EnemyKind::Drone || e.charge_timer <= 0.0 {
            continue;
        }
        let t = 1.0 - (e.charge_timer / 0.55);
        let dir = (player_eye - e.pos).normalize_or_zero();
        let start = e.pos + dir * 0.4;
        let end = e.pos + dir * (4.0 + t * 10.0);
        let a = 0.25 + 0.55 * t;
        draw_line_3d(start, end, Color::new(1.0, 0.35, 0.15, a));
        draw_sphere(end, 0.08 + 0.06 * t, None, Color::new(1.0, 0.6, 0.2, a));
    }
}
