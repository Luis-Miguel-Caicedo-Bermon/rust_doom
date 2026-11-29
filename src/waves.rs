//! Oleadas infinitas y contador de combo/estilo.

use crate::boss::NeonColossus;
use crate::enemy::Enemy;
use macroquad::prelude::*;

pub struct WaveSystem {
    pub wave: u32,
    pub combo: u32,
    pub style: u32,
    pub combo_timer: f32,
    pub spawn_timer: f32,
    pub to_spawn: u32,
    pub alive_cap: u32,
    /// True cuando la oleada terminó y espera elección de carta.
    pub awaiting_upgrade: bool,
    pub is_boss_wave: bool,
}

impl WaveSystem {
    pub fn new() -> Self {
        Self {
            wave: 0,
            combo: 0,
            style: 0,
            combo_timer: 0.0,
            spawn_timer: 0.0,
            to_spawn: 0,
            alive_cap: 8,
            awaiting_upgrade: false,
            is_boss_wave: false,
        }
    }

    pub fn reset(&mut self) {
        *self = Self::new();
    }

    pub fn start_next(&mut self) -> Option<NeonColossus> {
        self.wave += 1;
        self.is_boss_wave = self.wave.is_multiple_of(3);
        if self.is_boss_wave {
            self.to_spawn = 2 + self.wave / 3;
            self.alive_cap = 6;
        } else {
            self.to_spawn = 4 + self.wave * 2;
            self.alive_cap = (6 + self.wave).min(16);
        }
        self.spawn_timer = 0.4;
        self.awaiting_upgrade = false;
        if self.is_boss_wave {
            Some(NeonColossus::spawn(self.wave))
        } else {
            None
        }
    }

    pub fn on_kill(&mut self, airborne_kill: bool, bullet_time: bool) {
        self.combo += 1;
        self.combo_timer = 3.0;
        let mut points = 100 + self.combo * 15;
        if airborne_kill {
            points += 50;
        }
        if bullet_time {
            points += 40;
        }
        self.style += points;
    }

    pub fn on_headshot(&mut self) {
        self.style += 75 + self.combo * 5;
    }

    pub fn on_boss_kill(&mut self) {
        self.combo += 3;
        self.combo_timer = 4.0;
        self.style += 1500 + self.wave * 200;
    }

    pub fn update(
        &mut self,
        enemies: &mut Vec<Enemy>,
        boss_alive: bool,
        dt: f32,
    ) {
        if self.awaiting_upgrade {
            return;
        }

        if self.combo_timer > 0.0 {
            self.combo_timer = (self.combo_timer - dt).max(0.0);
            if self.combo_timer <= 0.0 {
                self.combo = 0;
            }
        }

        let alive = enemies.iter().filter(|e| e.alive).count() as u32;
        let boss_blocking = self.is_boss_wave && boss_alive;

        if self.to_spawn == 0 && alive == 0 && self.wave > 0 && !boss_blocking {
            self.awaiting_upgrade = true;
            enemies.retain(|e| e.alive);
            return;
        }

        self.spawn_timer -= dt;
        while self.spawn_timer <= 0.0 && self.to_spawn > 0 {
            let living = enemies.iter().filter(|e| e.alive).count() as u32;
            if living >= self.alive_cap {
                self.spawn_timer = 0.25;
                break;
            }
            enemies.push(spawn_for_wave(self.wave));
            self.to_spawn -= 1;
            self.spawn_timer += (1.1 - self.wave as f32 * 0.05).max(0.35);
        }

        enemies.retain(|e| e.alive);
    }
}

fn spawn_for_wave(wave: u32) -> Enemy {
    let angle = macroquad::rand::gen_range(0.0, std::f32::consts::TAU);
    let radius = macroquad::rand::gen_range(10.0, 18.0);
    let x = angle.cos() * radius;
    let z = angle.sin() * radius;

    let drone_chance = (0.25 + wave as f32 * 0.05).min(0.55);
    if macroquad::rand::gen_range(0.0, 1.0) < drone_chance {
        let h = macroquad::rand::gen_range(3.5, 9.0);
        Enemy::drone(vec3(x, 0.0, z), h)
    } else {
        Enemy::stalker(vec3(x, 0.0, z))
    }
}
