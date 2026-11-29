//! Jefe épico: EL COLOSO NEÓN — escudos orbitando + IA por fases.

use crate::enemy::PlasmaOrb;
use crate::player::Player;
use macroquad::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BossPhase {
    One,
    Two,
    Dead,
}

#[derive(Clone, Copy)]
pub struct BossShield {
    pub angle: f32,
    pub health: f32,
    pub max_health: f32,
    pub alive: bool,
}

pub struct NeonColossus {
    pub pos: Vec3,
    pub health: f32,
    pub max_health: f32,
    pub alive: bool,
    pub phase: BossPhase,
    pub shields: [BossShield; 3],
    pub orbit_phase: f32,
    pub flash: f32,
    pub orb_cd: f32,
    pub laser_angle: f32,
    pub laser_telegraph: f32,
    pub laser_active: f32,
    pub ring_cd: f32,
    pub ring_radius: f32,
    pub ring_life: f32,
    pub just_died: bool,
}

impl NeonColossus {
    pub fn spawn(wave: u32) -> Self {
        let hp = 420.0 + wave as f32 * 40.0;
        let shield_hp = 55.0 + wave as f32 * 8.0;
        Self {
            pos: vec3(0.0, 0.0, -6.0),
            health: hp,
            max_health: hp,
            alive: true,
            phase: BossPhase::One,
            shields: [
                BossShield {
                    angle: 0.0,
                    health: shield_hp,
                    max_health: shield_hp,
                    alive: true,
                },
                BossShield {
                    angle: std::f32::consts::TAU / 3.0,
                    health: shield_hp,
                    max_health: shield_hp,
                    alive: true,
                },
                BossShield {
                    angle: 2.0 * std::f32::consts::TAU / 3.0,
                    health: shield_hp,
                    max_health: shield_hp,
                    alive: true,
                },
            ],
            orbit_phase: 0.0,
            flash: 0.0,
            orb_cd: 1.2,
            laser_angle: 0.0,
            laser_telegraph: 0.0,
            laser_active: 0.0,
            ring_cd: 1.5,
            ring_radius: 0.0,
            ring_life: 0.0,
            just_died: false,
        }
    }

    pub fn core_center(&self) -> Vec3 {
        self.pos + vec3(0.0, 2.4, 0.0)
    }

    pub fn core_radius(&self) -> f32 {
        1.15
    }

    pub fn core_top_y(&self) -> f32 {
        self.core_center().y + self.core_radius() * 0.85
    }

    pub fn shield_radius(&self) -> f32 {
        0.85
    }

    pub fn orbit_radius(&self) -> f32 {
        3.4
    }

    pub fn shield_pos(&self, index: usize) -> Vec3 {
        let spin = self.orbit_phase;
        let a = self.shields[index].angle + spin;
        let r = self.orbit_radius();
        self.core_center() + vec3(a.cos() * r, (a * 1.3).sin() * 0.35, a.sin() * r)
    }

    pub fn living_shields(&self) -> usize {
        self.shields.iter().filter(|s| s.alive).count()
    }

    /// Disparo desde arriba: eye por encima del casquete y dirección hacia abajo.
    pub fn is_top_angle_shot(&self, origin: Vec3, dir: Vec3) -> bool {
        origin.y >= self.core_top_y() - 0.15 && dir.y < -0.15
    }

    /// Aplica daño. `to_shield` si el hit fue en un escudo concreto.
    /// Devuelve (daño_aplicado_a_nucleo, escudo_destruido, jefe_muerto).
    pub fn apply_hit(
        &mut self,
        amount: f32,
        shield_index: Option<usize>,
        from_above: bool,
    ) -> (bool, bool, bool) {
        if !self.alive {
            return (false, false, false);
        }
        self.flash = 0.12;

        if let Some(si) = shield_index {
            if si < 3 && self.shields[si].alive && !from_above {
                self.shields[si].health -= amount;
                let destroyed = if self.shields[si].health <= 0.0 {
                    self.shields[si].alive = false;
                    true
                } else {
                    false
                };
                return (false, destroyed, false);
            }
        }

        // Núcleo: si hay escudos y no es ángulo superior, el daño se reduce mucho
        // (solo llega si from_above o sin escudos).
        if self.living_shields() > 0 && !from_above {
            return (false, false, false);
        }

        self.health = (self.health - amount).max(0.0);
        self.update_phase();
        if self.health <= 0.0 {
            self.alive = false;
            self.phase = BossPhase::Dead;
            self.just_died = true;
            return (true, false, true);
        }
        (true, false, false)
    }

    fn update_phase(&mut self) {
        if self.health <= self.max_health * 0.5 && self.phase == BossPhase::One {
            self.phase = BossPhase::Two;
        }
    }

    /// Forzar evaluación de fase (tests / daño directo al núcleo).
    #[allow(dead_code)]
    pub fn damage_core_direct(&mut self, amount: f32) -> bool {
        if !self.alive {
            return false;
        }
        self.health = (self.health - amount).max(0.0);
        self.update_phase();
        if self.health <= 0.0 {
            self.alive = false;
            self.phase = BossPhase::Dead;
            self.just_died = true;
            return true;
        }
        false
    }

    pub fn update(
        &mut self,
        player: &mut Player,
        orbs: &mut Vec<PlasmaOrb>,
        dt: f32,
    ) {
        if !self.alive {
            return;
        }
        self.just_died = false;
        if self.flash > 0.0 {
            self.flash = (self.flash - dt).max(0.0);
        }

        let spin_speed = if self.phase == BossPhase::Two {
            1.8
        } else {
            1.1
        };
        self.orbit_phase += dt * spin_speed;

        match self.phase {
            BossPhase::One => self.update_phase_one(player, orbs, dt),
            BossPhase::Two => self.update_phase_two(player, dt),
            BossPhase::Dead => {}
        }
    }

    fn update_phase_one(
        &mut self,
        player: &mut Player,
        orbs: &mut Vec<PlasmaOrb>,
        dt: f32,
    ) {
        self.orb_cd -= dt;
        if self.orb_cd <= 0.0 {
            let to = player.eye_pos() - self.core_center();
            let dir = to.normalize_or_zero();
            for k in 0..3 {
                let spread = (k as f32 - 1.0) * 0.18;
                let right = vec3(-dir.z, 0.0, dir.x);
                let d = (dir + right * spread).normalize_or_zero();
                orbs.push(PlasmaOrb {
                    pos: self.core_center() + d * 1.5,
                    vel: d * 7.5,
                    life: 5.0,
                    damage: 14.0,
                });
            }
            self.orb_cd = 2.1;
        }

        // Ciclo láser: telegraph → active.
        if self.laser_active > 0.0 {
            self.laser_active -= dt;
            self.laser_angle += dt * 1.6;
            self.try_laser_damage(player, dt);
        } else if self.laser_telegraph > 0.0 {
            self.laser_telegraph -= dt;
            self.laser_angle += dt * 0.6;
            if self.laser_telegraph <= 0.0 {
                self.laser_active = 1.4;
            }
        } else {
            // Arranca telegraph periódicamente.
            self.laser_telegraph = 1.1;
        }
    }

    fn try_laser_damage(&self, player: &mut Player, dt: f32) {
        // Láser horizontal a altura ~1.2; saltar lo esquiva.
        let laser_y = 1.15;
        if player.pos.y > laser_y + 0.9 {
            return;
        }
        let dir = vec3(self.laser_angle.cos(), 0.0, self.laser_angle.sin());
        let to = player.pos - self.pos;
        let along = to.x * dir.x + to.z * dir.z;
        if !(0.0..=18.0).contains(&along) {
            return;
        }
        let closest = vec3(self.pos.x, laser_y, self.pos.z) + dir * along;
        let dist = ((player.pos.x - closest.x).powi(2) + (player.pos.z - closest.z).powi(2)).sqrt();
        if dist < 1.1 {
            player.take_damage(28.0 * dt, Some(closest));
        }
    }

    fn update_phase_two(&mut self, player: &mut Player, dt: f32) {
        self.laser_telegraph = 0.0;
        self.laser_active = 0.0;

        if self.ring_life > 0.0 {
            self.ring_life -= dt;
            self.ring_radius += dt * 14.0;
            let d = ((player.pos.x - self.pos.x).powi(2) + (player.pos.z - self.pos.z).powi(2))
                .sqrt();
            let band = 1.2;
            if player.grounded && (d - self.ring_radius).abs() < band {
                player.take_damage(12.0 * dt * 8.0, Some(self.pos));
            }
            if self.ring_life <= 0.0 {
                self.ring_radius = 0.0;
            }
        } else {
            self.ring_cd -= dt;
            if self.ring_cd <= 0.0 {
                self.ring_life = 1.6;
                self.ring_radius = 1.0;
                self.ring_cd = 2.4;
            }
        }
    }

    pub fn draw(&self, time: f32) {
        if !self.alive && self.phase == BossPhase::Dead {
            return;
        }
        let enraged = self.phase == BossPhase::Two;
        let flash = self.flash > 0.0;
        let core_col = if flash {
            Color::new(1.0, 1.0, 1.0, 1.0)
        } else if enraged {
            Color::new(1.0, 0.35, 0.15, 1.0)
        } else {
            Color::new(0.45, 0.15, 0.85, 1.0)
        };
        let accent = if enraged {
            Color::new(1.0, 0.75, 0.2, 0.9)
        } else {
            Color::new(0.4, 0.9, 1.0, 0.85)
        };

        let c = self.core_center();
        // Cuerpo imponente.
        draw_cube(
            self.pos + vec3(0.0, 1.2, 0.0),
            vec3(2.2, 2.4, 2.2),
            None,
            Color::new(0.08, 0.05, 0.14, 1.0),
        );
        draw_sphere(c, self.core_radius(), None, core_col);
        draw_sphere(c, self.core_radius() * 0.55, None, accent);
        draw_sphere_wires(c, self.core_radius() * 1.15, None, accent);
        draw_cube_wires(
            self.pos + vec3(0.0, 1.2, 0.0),
            vec3(2.4, 2.6, 2.4),
            Color::new(accent.r, accent.g, accent.b, 0.5),
        );

        // Escudos orbitando.
        for i in 0..3 {
            if !self.shields[i].alive {
                continue;
            }
            let p = self.shield_pos(i);
            let pulse = 0.7 + 0.3 * (time * 4.0 + i as f32).sin();
            draw_sphere(p, self.shield_radius() * pulse, None, Color::new(0.2, 0.7, 1.0, 0.85));
            draw_sphere_wires(p, self.shield_radius() * 1.15, None, Color::new(0.6, 1.0, 1.0, 0.6));
            let ratio = self.shields[i].health / self.shields[i].max_health;
            draw_cube(
                p + vec3(0.0, 1.1, 0.0),
                vec3(0.9 * ratio, 0.08, 0.08),
                None,
                Color::new(0.3, 0.9, 1.0, 1.0),
            );
        }

        // Láser telegraph / activo.
        if self.laser_telegraph > 0.0 || self.laser_active > 0.0 {
            let active = self.laser_active > 0.0;
            let dir = vec3(self.laser_angle.cos(), 0.0, self.laser_angle.sin());
            let y = 1.15;
            let start = vec3(self.pos.x, y, self.pos.z) + dir * 1.5;
            let end = start + dir * 18.0;
            let a = if active {
                0.95
            } else {
                0.25 + 0.35 * (time * 12.0).sin().abs()
            };
            let col = if active {
                Color::new(1.0, 0.25, 0.55, a)
            } else {
                Color::new(1.0, 0.7, 0.3, a)
            };
            draw_line_3d(start, end, col);
            if active {
                draw_cube(
                    (start + end) * 0.5,
                    vec3(
                        (end.x - start.x).abs().max(0.3),
                        0.25,
                        (end.z - start.z).abs().max(0.3),
                    ),
                    None,
                    Color::new(1.0, 0.2, 0.4, 0.25),
                );
            }
        }

        // Anillo de fase 2.
        if self.ring_life > 0.0 {
            let r = self.ring_radius;
            let segments = 24;
            for i in 0..segments {
                let a0 = i as f32 / segments as f32 * std::f32::consts::TAU;
                let a1 = (i + 1) as f32 / segments as f32 * std::f32::consts::TAU;
                let p0 = self.pos + vec3(a0.cos() * r, 0.15, a0.sin() * r);
                let p1 = self.pos + vec3(a1.cos() * r, 0.15, a1.sin() * r);
                draw_line_3d(p0, p1, Color::new(1.0, 0.55, 0.15, 0.9));
            }
            draw_cube_wires(
                self.pos + vec3(0.0, 0.2, 0.0),
                vec3(r * 2.0, 0.3, r * 2.0),
                Color::new(1.0, 0.4, 0.1, 0.5),
            );
        }
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shield_hit_does_not_damage_core() {
        let mut boss = NeonColossus::spawn(3);
        let hp = boss.health;
        let (core, _destroyed, dead) = boss.apply_hit(40.0, Some(0), false);
        assert!(!core);
        assert!(!dead);
        assert_eq!(boss.health, hp);
        assert!(boss.shields[0].health < boss.shields[0].max_health);
    }

    #[test]
    fn core_takes_damage_without_shields() {
        let mut boss = NeonColossus::spawn(3);
        for s in boss.shields.iter_mut() {
            s.alive = false;
            s.health = 0.0;
        }
        let hp = boss.health;
        let (core, _, _) = boss.apply_hit(50.0, None, false);
        assert!(core);
        assert!(boss.health < hp);
    }

    #[test]
    fn phase_changes_below_half() {
        let mut boss = NeonColossus::spawn(3);
        assert_eq!(boss.phase, BossPhase::One);
        let half = boss.max_health * 0.5;
        boss.damage_core_direct(boss.max_health - half + 1.0);
        assert_eq!(boss.phase, BossPhase::Two);
        assert!(boss.alive);
    }

    #[test]
    fn top_angle_bypasses_shields() {
        let boss = NeonColossus::spawn(3);
        let origin = vec3(0.0, boss.core_top_y() + 2.0, -6.0);
        let dir = (boss.core_center() - origin).normalize();
        assert!(boss.is_top_angle_shot(origin, dir));
    }
}
