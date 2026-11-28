//! HUD limpio con FPS promediado cada 0.5s.

use crate::player::Player;
use crate::upgrades::UpgradeMenu;
use crate::weapon::Weapon;
use crate::waves::WaveSystem;
use macroquad::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum GameState {
    Playing,
    Paused,
    UpgradeMenu,
    GameOver,
}

pub struct Hud {
    fps_accum: f32,
    fps_frames: u32,
    fps_display: f32,
    fps_timer: f32,
}

impl Hud {
    pub fn new() -> Self {
        Self {
            fps_accum: 0.0,
            fps_frames: 0,
            fps_display: 0.0,
            fps_timer: 0.0,
        }
    }

    pub fn update_fps(&mut self, dt: f32) {
        if dt > 0.0 {
            self.fps_accum += 1.0 / dt;
            self.fps_frames += 1;
        }
        self.fps_timer += dt;
        if self.fps_timer >= 0.5 {
            if self.fps_frames > 0 {
                self.fps_display = self.fps_accum / self.fps_frames as f32;
            }
            self.fps_accum = 0.0;
            self.fps_frames = 0;
            self.fps_timer = 0.0;
        }
    }

    pub fn draw(
        &self,
        player: &Player,
        weapon: &Weapon,
        waves: &WaveSystem,
        state: GameState,
        upgrade_menu: Option<&UpgradeMenu>,
    ) {
        let sw = screen_width();
        let sh = screen_height();

        // Mira dinámica: expansión suave de pocos píxeles al disparar.
        let expand = 5.0 + weapon.spread_kick * 4.0 + weapon.recoil * 3.0;
        let headshot = weapon.headshot_flash > 0.0;
        let hit = weapon.hit_flash > 0.0 || headshot;
        let blink = hit && ((weapon.hit_flash.max(weapon.headshot_flash) * 30.0) as i32 % 2 == 0);
        let cross = if headshot {
            Color::new(1.0, 0.85, 0.15, 1.0)
        } else if blink {
            Color::new(1.0, 0.15, 0.2, 1.0)
        } else if hit {
            Color::new(1.0, 0.4, 0.35, 1.0)
        } else {
            Color::new(0.85, 0.95, 1.0, 0.9)
        };
        let cx = sw * 0.5;
        let cy = sh * 0.5;
        let gap = expand;
        let len = if headshot { 14.0 } else { 8.0 };
        let t = if headshot { 3.0 } else { 2.0 };
        draw_rectangle(cx - gap - len, cy - t * 0.5, len, t, cross);
        draw_rectangle(cx + gap, cy - t * 0.5, len, t, cross);
        draw_rectangle(cx - t * 0.5, cy - gap - len, t, len, cross);
        draw_rectangle(cx - t * 0.5, cy + gap, t, len, cross);
        if headshot {
            // Hitmarker dorado grande.
            let s = expand + 10.0;
            draw_line(cx - s, cy - s, cx - s * 0.35, cy - s * 0.35, 2.5, cross);
            draw_line(cx + s, cy - s, cx + s * 0.35, cy - s * 0.35, 2.5, cross);
            draw_line(cx - s, cy + s, cx - s * 0.35, cy + s * 0.35, 2.5, cross);
            draw_line(cx + s, cy + s, cx + s * 0.35, cy + s * 0.35, 2.5, cross);
            draw_circle_lines(cx, cy, expand + 8.0, 2.0, cross);
            draw_text("CRIT", cx - 22.0, cy - expand - 18.0, 20.0, cross);
        } else if hit {
            draw_circle_lines(cx, cy, expand + 3.0, 1.2, cross);
        }

        // Barras inferiores.
        let bar_y = sh - 52.0;
        draw_bar(
            18.0,
            bar_y,
            200.0,
            14.0,
            player.health / player.max_health,
            Color::new(0.9, 0.15, 0.25, 1.0),
            "HP",
        );
        draw_bar(
            18.0,
            bar_y + 22.0,
            200.0,
            10.0,
            player.energy_ratio(),
            Color::new(0.2, 0.85, 1.0, 1.0),
            "BT",
        );

        // Dash
        let dash = player.dash_ready_ratio();
        let dash_col = if dash >= 1.0 {
            Color::new(0.4, 1.0, 0.6, 1.0)
        } else {
            Color::new(0.5, 0.55, 0.6, 1.0)
        };
        draw_text(
            &format!("DASH {:.0}%", dash * 100.0),
            240.0,
            bar_y + 12.0,
            20.0,
            dash_col,
        );

        // Arma equipada.
        let wcol = match weapon.kind {
            crate::weapon::WeaponKind::PulseShotgun => Color::new(0.4, 0.95, 1.0, 1.0),
            crate::weapon::WeaponKind::Railgun => Color::new(1.0, 0.4, 0.95, 1.0),
        };
        draw_text(weapon.name(), 240.0, bar_y + 34.0, 18.0, wcol);
        draw_text("[1/2]", 420.0, bar_y + 34.0, 16.0, Color::new(0.6, 0.65, 0.7, 0.8));

        // Oleada / combo / FPS
        draw_text(
            &format!("WAVE {}", waves.wave),
            sw - 160.0,
            28.0,
            28.0,
            Color::new(1.0, 0.35, 0.9, 1.0),
        );
        draw_text(
            &format!("STYLE {}", waves.style),
            sw - 180.0,
            56.0,
            22.0,
            Color::new(0.9, 0.9, 0.5, 1.0),
        );
        if waves.combo > 1 {
            draw_text(
                &format!("COMBO x{}", waves.combo),
                sw - 180.0,
                84.0,
                24.0,
                Color::new(1.0, 0.55, 0.2, 1.0),
            );
        }

        draw_text(
            &format!("FPS {:.0}", self.fps_display),
            18.0,
            28.0,
            22.0,
            Color::new(0.7, 0.85, 0.75, 1.0),
        );

        if player.bullet_time {
            draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.1, 0.35, 0.7, 0.08));
            draw_text(
                "BULLET TIME",
                sw * 0.5 - 70.0,
                40.0,
                26.0,
                Color::new(0.4, 0.9, 1.0, 0.9),
            );
        }

        match state {
            GameState::Paused => overlay(
                "PAUSED",
                "ESC resume | WASD | Mouse | LMB shoot | RMB bullet-time | 1/2 weapons | Space jump | Shift dash | Ctrl slam",
            ),
            GameState::GameOver => overlay("YOU DIED", "ESC to restart"),
            GameState::UpgradeMenu => {
                if let Some(menu) = upgrade_menu {
                    menu.draw();
                }
            }
            GameState::Playing => {}
        }
    }
}

fn draw_bar(x: f32, y: f32, w: f32, h: f32, ratio: f32, fill: Color, label: &str) {
    let ratio = ratio.clamp(0.0, 1.0);
    draw_rectangle(x, y, w, h, Color::new(0.08, 0.08, 0.12, 0.85));
    draw_rectangle(x, y, w * ratio, h, fill);
    draw_rectangle_lines(x, y, w, h, 1.0, Color::new(0.5, 0.55, 0.65, 0.6));
    draw_text(
        label,
        x + 4.0,
        y + h - 2.0,
        14.0,
        Color::new(0.9, 0.9, 0.95, 0.8),
    );
}

fn overlay(title: &str, subtitle: &str) {
    let sw = screen_width();
    let sh = screen_height();
    draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.0, 0.0, 0.0, 0.55));
    let tw = measure_text(title, None, 52, 1.0);
    draw_text(
        title,
        (sw - tw.width) * 0.5,
        sh * 0.42,
        52.0,
        Color::new(1.0, 0.35, 0.85, 1.0),
    );
    let swt = measure_text(subtitle, None, 20, 1.0);
    draw_text(
        subtitle,
        (sw - swt.width) * 0.5,
        sh * 0.42 + 40.0,
        20.0,
        LIGHTGRAY,
    );
}
