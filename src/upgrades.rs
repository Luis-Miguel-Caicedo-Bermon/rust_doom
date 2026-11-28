//! Cartas de mejora roguelite entre oleadas.

use crate::player::Player;
use crate::weapon::Weapon;
use macroquad::prelude::*;
use macroquad::rand::gen_range;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum UpgradeId {
    RapidReload,
    EnergySiphon,
    ArmorHeal,
    Firepower,
    ExplosiveDash,
}

impl UpgradeId {
    pub const ALL: [UpgradeId; 5] = [
        UpgradeId::RapidReload,
        UpgradeId::EnergySiphon,
        UpgradeId::ArmorHeal,
        UpgradeId::Firepower,
        UpgradeId::ExplosiveDash,
    ];

    pub fn title(self) -> &'static str {
        match self {
            UpgradeId::RapidReload => "RECARGA RAPIDA",
            UpgradeId::EnergySiphon => "SIFON DE ENERGIA",
            UpgradeId::ArmorHeal => "BLINDAJE + CURA",
            UpgradeId::Firepower => "POTENCIA DE FUEGO",
            UpgradeId::ExplosiveDash => "DASH EXPLOSIVO",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            UpgradeId::RapidReload => "-20% cooldown de disparo",
            UpgradeId::EnergySiphon => "+30% recarga de Bullet-Time y Dash",
            UpgradeId::ArmorHeal => "+25 HP maximo y recupera vida",
            UpgradeId::Firepower => "+25% dano en ambas armas",
            UpgradeId::ExplosiveDash => "Dash cerca de enemigos dania y empuja",
        }
    }

    pub fn accent(self) -> Color {
        match self {
            UpgradeId::RapidReload => Color::new(0.35, 0.95, 1.0, 1.0),
            UpgradeId::EnergySiphon => Color::new(0.45, 0.75, 1.0, 1.0),
            UpgradeId::ArmorHeal => Color::new(0.35, 1.0, 0.55, 1.0),
            UpgradeId::Firepower => Color::new(1.0, 0.45, 0.25, 1.0),
            UpgradeId::ExplosiveDash => Color::new(1.0, 0.35, 0.9, 1.0),
        }
    }
}

#[derive(Clone)]
pub struct PlayerUpgrades {
    pub cooldown_mult: f32,
    pub damage_mult: f32,
    pub energy_recharge_mult: f32,
    pub dash_recharge_mult: f32,
    pub explosive_dash: bool,
}

impl PlayerUpgrades {
    pub fn new() -> Self {
        Self {
            cooldown_mult: 1.0,
            damage_mult: 1.0,
            energy_recharge_mult: 1.0,
            dash_recharge_mult: 1.0,
            explosive_dash: false,
        }
    }

    pub fn apply(&mut self, id: UpgradeId, player: &mut Player, weapon: &mut Weapon) {
        match id {
            UpgradeId::RapidReload => {
                self.cooldown_mult *= 0.8;
                weapon.cooldown_mult = self.cooldown_mult;
            }
            UpgradeId::EnergySiphon => {
                self.energy_recharge_mult *= 1.3;
                self.dash_recharge_mult *= 1.3;
                player.energy_recharge_mult = self.energy_recharge_mult;
                player.dash_recharge_mult = self.dash_recharge_mult;
            }
            UpgradeId::ArmorHeal => {
                player.max_health += 25.0;
                player.health = player.max_health;
            }
            UpgradeId::Firepower => {
                self.damage_mult *= 1.25;
                weapon.damage_mult = self.damage_mult;
            }
            UpgradeId::ExplosiveDash => {
                self.explosive_dash = true;
                player.explosive_dash = true;
            }
        }
    }
}

pub struct UpgradeMenu {
    pub choices: [UpgradeId; 3],
}

impl UpgradeMenu {
    pub fn roll() -> Self {
        let mut pool = UpgradeId::ALL.to_vec();
        // Fisher–Yates parcial para 3 cartas distintas.
        for i in 0..3 {
            let j = gen_range(i, pool.len());
            pool.swap(i, j);
        }
        Self {
            choices: [pool[0], pool[1], pool[2]],
        }
    }

    /// Devuelve el índice 0..2 si el jugador eligió, o None.
    pub fn poll_choice(&self) -> Option<usize> {
        if is_key_pressed(KeyCode::Key1) {
            return Some(0);
        }
        if is_key_pressed(KeyCode::Key2) {
            return Some(1);
        }
        if is_key_pressed(KeyCode::Key3) {
            return Some(2);
        }
        if is_mouse_button_pressed(MouseButton::Left) {
            let (mx, my) = mouse_position();
            for i in 0..3 {
                let (x, y, w, h) = Self::card_rect(i);
                if mx >= x && mx <= x + w && my >= y && my <= y + h {
                    return Some(i);
                }
            }
        }
        None
    }

    fn card_rect(index: usize) -> (f32, f32, f32, f32) {
        let sw = screen_width();
        let sh = screen_height();
        let w = 220.0;
        let h = 280.0;
        let gap = 28.0;
        let total = w * 3.0 + gap * 2.0;
        let start_x = (sw - total) * 0.5;
        let x = start_x + index as f32 * (w + gap);
        let y = sh * 0.5 - h * 0.5;
        (x, y, w, h)
    }

    pub fn draw(&self) {
        let sw = screen_width();
        let sh = screen_height();
        draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.02, 0.01, 0.06, 0.72));

        let title = "ELIGE UNA MEJORA";
        let tw = measure_text(title, None, 40, 1.0);
        draw_text(
            title,
            (sw - tw.width) * 0.5,
            sh * 0.18,
            40.0,
            Color::new(1.0, 0.4, 0.95, 1.0),
        );
        let sub = "Click o teclas 1 / 2 / 3";
        let swt = measure_text(sub, None, 22, 1.0);
        draw_text(
            sub,
            (sw - swt.width) * 0.5,
            sh * 0.18 + 32.0,
            22.0,
            Color::new(0.75, 0.8, 0.9, 0.9),
        );

        let (mx, my) = mouse_position();
        for (i, id) in self.choices.iter().enumerate() {
            let (x, y, w, h) = Self::card_rect(i);
            let hover = mx >= x && mx <= x + w && my >= y && my <= y + h;
            let accent = id.accent();
            let bg = if hover {
                Color::new(0.12, 0.1, 0.2, 0.95)
            } else {
                Color::new(0.07, 0.06, 0.12, 0.92)
            };
            draw_rectangle(x, y, w, h, bg);
            draw_rectangle_lines(x, y, w, h, if hover { 3.0 } else { 2.0 }, accent);

            // Franja superior.
            draw_rectangle(x, y, w, 8.0, accent);

            let key = format!("[{}]", i + 1);
            draw_text(&key, x + 14.0, y + 40.0, 26.0, accent);

            let title_m = measure_text(id.title(), None, 22, 1.0);
            draw_text(
                id.title(),
                x + (w - title_m.width) * 0.5,
                y + 100.0,
                22.0,
                Color::new(0.95, 0.95, 1.0, 1.0),
            );

            // Descripción con wrap manual simple.
            let desc = id.description();
            let mut line_y = y + 150.0;
            let max_w = w - 28.0;
            let mut line = String::new();
            for word in desc.split_whitespace() {
                let trial = if line.is_empty() {
                    word.to_string()
                } else {
                    format!("{line} {word}")
                };
                if measure_text(&trial, None, 18, 1.0).width > max_w {
                    draw_text(&line, x + 14.0, line_y, 18.0, Color::new(0.7, 0.75, 0.85, 1.0));
                    line_y += 22.0;
                    line = word.to_string();
                } else {
                    line = trial;
                }
            }
            if !line.is_empty() {
                draw_text(&line, x + 14.0, line_y, 18.0, Color::new(0.7, 0.75, 0.85, 1.0));
            }

            // Icono geométrico decorativo.
            let ix = x + w * 0.5;
            let iy = y + h - 55.0;
            draw_circle(ix, iy, 18.0, Color::new(accent.r, accent.g, accent.b, 0.25));
            draw_circle_lines(ix, iy, 18.0, 2.0, accent);
            draw_circle(ix, iy, 6.0, accent);
        }
    }
}
