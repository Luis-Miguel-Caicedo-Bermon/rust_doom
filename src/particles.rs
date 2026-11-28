//! Partículas 3D con gravedad para impactos y muertes.

use macroquad::prelude::*;

pub struct Particle {
    pub pos: Vec3,
    pub vel: Vec3,
    pub life: f32,
    pub max_life: f32,
    pub size: f32,
    pub color: Color,
    pub gravity: f32,
}

pub struct ParticleSystem {
    pub particles: Vec<Particle>,
}

impl ParticleSystem {
    pub fn new() -> Self {
        Self {
            particles: Vec::with_capacity(512),
        }
    }

    pub fn clear(&mut self) {
        self.particles.clear();
    }

    pub fn burst(&mut self, origin: Vec3, count: usize, color: Color, speed: f32) {
        for _ in 0..count {
            let dir = vec3(
                macroquad::rand::gen_range(-1.0, 1.0),
                macroquad::rand::gen_range(0.2, 1.0),
                macroquad::rand::gen_range(-1.0, 1.0),
            )
            .normalize_or_zero();
            let sp = macroquad::rand::gen_range(speed * 0.4, speed);
            let life = macroquad::rand::gen_range(0.35, 0.9);
            self.particles.push(Particle {
                pos: origin,
                vel: dir * sp,
                life,
                max_life: life,
                size: macroquad::rand::gen_range(0.06, 0.16),
                color,
                gravity: 14.0,
            });
        }
    }

    pub fn spark(&mut self, origin: Vec3, dir: Vec3, color: Color) {
        for _ in 0..6 {
            let jitter = vec3(
                macroquad::rand::gen_range(-0.4, 0.4),
                macroquad::rand::gen_range(-0.4, 0.4),
                macroquad::rand::gen_range(-0.4, 0.4),
            );
            let v = (dir + jitter).normalize_or_zero() * macroquad::rand::gen_range(4.0, 10.0);
            let life = macroquad::rand::gen_range(0.12, 0.35);
            self.particles.push(Particle {
                pos: origin,
                vel: v,
                life,
                max_life: life,
                size: macroquad::rand::gen_range(0.04, 0.09),
                color,
                gravity: 6.0,
            });
        }
    }

    pub fn update(&mut self, dt: f32) {
        for p in self.particles.iter_mut() {
            p.vel.y -= p.gravity * dt;
            p.pos += p.vel * dt;
            if p.pos.y < 0.05 {
                p.pos.y = 0.05;
                p.vel.y *= -0.25;
                p.vel.x *= 0.7;
                p.vel.z *= 0.7;
            }
            p.life -= dt;
        }
        self.particles.retain(|p| p.life > 0.0);
    }

    pub fn draw(&self) {
        for p in &self.particles {
            let t = (p.life / p.max_life).clamp(0.0, 1.0);
            let mut c = p.color;
            c.a = t;
            draw_cube(p.pos, vec3(p.size, p.size, p.size) * (0.6 + 0.4 * t), None, c);
        }
    }
}
