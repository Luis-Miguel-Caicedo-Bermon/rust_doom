//! HUD limpio con FPS promediado cada 0.5s.

use crate::boss::NeonColossus;
use crate::client::{DiscoveredRoom, NetClient};
use crate::fx::CombatFx;
use crate::grapple::Grapple;
use crate::player::Player;
use crate::save::HighScore;
use crate::upgrades::UpgradeMenu;
use crate::waves::WaveSystem;
use crate::weapon::Weapon;
use macroquad::prelude::*;
use std::net::SocketAddr;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum GameState {
    MainMenu,
    JoinMenu,
    Playing,
    MultiplayerPlaying,
    Paused,
    UpgradeMenu,
    GameOver,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MenuAction {
    None,
    PlaySinglePlayer,
    HostLan,
    JoinLan,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum JoinMenuAction {
    None,
    Connect(SocketAddr),
    ConnectManual,
    Back,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PauseAction {
    None,
    Resume,
    ExitToMenu,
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

    pub fn draw_main_menu(&self, highscore: &HighScore, status_banner: Option<&str>) -> MenuAction {
        let sw = screen_width();
        let sh = screen_height();

        draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.0, 0.0, 0.05, 0.35));

        let title = "RUST DOOM";
        let tw = measure_text(title, None, 72, 1.0);
        draw_text(
            title,
            (sw - tw.width) * 0.5,
            sh * 0.18,
            72.0,
            Color::new(1.0, 0.35, 0.95, 1.0),
        );
        let sub = "NEON VERTICAL  v1.0  |  SOLO + LAN";
        let swt = measure_text(sub, None, 24, 1.0);
        draw_text(
            sub,
            (sw - swt.width) * 0.5,
            sh * 0.18 + 38.0,
            24.0,
            Color::new(0.4, 0.95, 1.0, 0.9),
        );

        let bw = 300.0;
        let bh = 52.0;
        let gap = 14.0;
        let bx = (sw - bw) * 0.5;
        let start_y = sh * 0.33;

        let mut action = MenuAction::None;

        if draw_menu_button(
            bx,
            start_y,
            bw,
            bh,
            "JUGAR (SOLO)",
            Color::new(1.0, 0.4, 0.95, 1.0),
        ) || is_key_pressed(KeyCode::Enter)
            || is_key_pressed(KeyCode::Space)
        {
            action = MenuAction::PlaySinglePlayer;
        }

        if draw_menu_button(
            bx,
            start_y + (bh + gap),
            bw,
            bh,
            "CREAR SALA (LAN)",
            Color::new(0.25, 0.95, 1.0, 1.0),
        ) {
            action = MenuAction::HostLan;
        }

        if draw_menu_button(
            bx,
            start_y + (bh + gap) * 2.0,
            bw,
            bh,
            "UNIRSE (LAN)",
            Color::new(0.35, 1.0, 0.6, 1.0),
        ) {
            action = MenuAction::JoinLan;
        }

        let after_buttons_y = start_y + (bh + gap) * 3.0 + 18.0;

        if let Some(msg) = status_banner {
            let mw = measure_text(msg, None, 20, 1.0);
            draw_text(
                msg,
                (sw - mw.width) * 0.5,
                after_buttons_y,
                20.0,
                Color::new(1.0, 0.45, 0.35, 1.0),
            );
        }

        let hs = format!(
            "MEJOR RECORD  Wave {}  |  Style {}",
            highscore.max_wave, highscore.max_style
        );
        let hw = measure_text(&hs, None, 21, 1.0);
        draw_text(
            &hs,
            (sw - hw.width) * 0.5,
            after_buttons_y + 28.0,
            21.0,
            Color::new(0.9, 0.85, 0.4, 1.0),
        );

        let controls = [
            "WASD moverse  |  Mouse mira  |  LMB disparar  |  RMB bullet-time (Solo)",
            "1/2 armas  |  E / MMB gancho  |  Space salto  |  Shift dash  |  Ctrl slam",
            "ESC pausa",
        ];
        for (i, line) in controls.iter().enumerate() {
            let m = measure_text(line, None, 17, 1.0);
            draw_text(
                line,
                (sw - m.width) * 0.5,
                sh * 0.80 + i as f32 * 22.0,
                17.0,
                Color::new(0.7, 0.75, 0.85, 0.9),
            );
        }

        action
    }

    pub fn draw_join_menu(
        &self,
        rooms: &[DiscoveredRoom],
        manual_ip: &str,
        bind_warning: Option<&str>,
        error_msg: Option<&str>,
        time: f32,
    ) -> JoinMenuAction {
        let sw = screen_width();
        let sh = screen_height();
        draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.01, 0.01, 0.05, 0.62));

        let title = "UNIRSE A SALA (LAN)";
        let tw = measure_text(title, None, 44, 1.0);
        draw_text(
            title,
            (sw - tw.width) * 0.5,
            sh * 0.13,
            44.0,
            Color::new(0.35, 1.0, 0.7, 1.0),
        );

        let panel_w = (sw * 0.62).clamp(440.0, 680.0);
        let panel_x = (sw - panel_w) * 0.5;
        let list_y = sh * 0.19;
        let list_h = (sh * 0.36).clamp(180.0, 260.0);

        draw_rectangle(
            panel_x,
            list_y,
            panel_w,
            list_h,
            Color::new(0.06, 0.06, 0.12, 0.9),
        );
        draw_rectangle_lines(
            panel_x,
            list_y,
            panel_w,
            list_h,
            2.0,
            Color::new(0.25, 0.9, 1.0, 0.8),
        );
        draw_text(
            "SALAS DETECTADAS EN WI-FI / LAN (UDP Broadcast :27016)",
            panel_x + 16.0,
            list_y + 26.0,
            19.0,
            Color::new(0.4, 0.95, 1.0, 1.0),
        );

        let mut action = JoinMenuAction::None;

        if let Some(warn) = bind_warning {
            draw_text(
                warn,
                panel_x + 16.0,
                list_y + 52.0,
                16.0,
                Color::new(1.0, 0.75, 0.3, 0.95),
            );
        }

        if rooms.is_empty() {
            let dots = ".".repeat(((time * 2.0) as usize % 4) + 1);
            let searching = format!("Buscando salas en la red local{dots}");
            let sm = measure_text(&searching, None, 20, 1.0);
            draw_text(
                &searching,
                panel_x + (panel_w - sm.width) * 0.5,
                list_y + list_h * 0.55,
                20.0,
                Color::new(0.7, 0.78, 0.88, 0.9),
            );
        } else {
            let row_h = 44.0;
            let row_gap = 8.0;
            let max_rows = ((list_h - 54.0) / (row_h + row_gap)).floor().max(1.0) as usize;
            for (idx, room) in rooms.iter().take(max_rows).enumerate() {
                let ry = list_y + 42.0 + idx as f32 * (row_h + row_gap);
                let label = format!(
                    "{}  |  {}  |  {}/{} jugadores",
                    room.room_name, room.addr, room.player_count, room.max_players
                );
                if draw_menu_button(
                    panel_x + 14.0,
                    ry,
                    panel_w - 28.0,
                    row_h,
                    &label,
                    Color::new(0.35, 1.0, 0.65, 1.0),
                ) {
                    action = JoinMenuAction::Connect(room.addr);
                }
            }
        }

        // Sección de IP manual (respaldo para localhost / Tailscale / ZeroTier)
        let manual_y = list_y + list_h + 28.0;
        draw_text(
            "CONEXION MANUAL (Localhost / Tailscale / ZeroTier — escribe IP y pulsa ENTER):",
            panel_x,
            manual_y,
            18.0,
            Color::new(0.85, 0.88, 0.95, 0.95),
        );

        let input_y = manual_y + 12.0;
        let btn_w = 170.0;
        let input_w = panel_w - btn_w - 14.0;
        let input_h = 46.0;
        draw_rectangle(
            panel_x,
            input_y,
            input_w,
            input_h,
            Color::new(0.08, 0.08, 0.16, 0.95),
        );
        draw_rectangle_lines(
            panel_x,
            input_y,
            input_w,
            input_h,
            2.0,
            Color::new(1.0, 0.4, 0.95, 0.9),
        );
        let cursor = if (time * 2.5) as i32 % 2 == 0 {
            "_"
        } else {
            ""
        };
        draw_text(
            &format!("{manual_ip}{cursor}"),
            panel_x + 14.0,
            input_y + 31.0,
            24.0,
            Color::new(0.95, 0.98, 1.0, 1.0),
        );

        if draw_menu_button(
            panel_x + input_w + 14.0,
            input_y,
            btn_w,
            input_h,
            "CONECTAR",
            Color::new(1.0, 0.4, 0.95, 1.0),
        ) || is_key_pressed(KeyCode::Enter)
        {
            action = JoinMenuAction::ConnectManual;
        }

        if let Some(err) = error_msg {
            draw_text(
                err,
                panel_x,
                input_y + input_h + 24.0,
                19.0,
                Color::new(1.0, 0.4, 0.35, 1.0),
            );
        }

        let back_w = 200.0;
        let back_h = 46.0;
        if draw_menu_button(
            (sw - back_w) * 0.5,
            input_y + input_h + 46.0,
            back_w,
            back_h,
            "VOLVER (ESC)",
            Color::new(0.7, 0.75, 0.85, 0.9),
        ) {
            action = JoinMenuAction::Back;
        }

        action
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_multiplayer(
        &self,
        player: &Player,
        weapon: &Weapon,
        fx: &CombatFx,
        client: &NetClient,
        kill_feed: &[(String, f32)],
        is_host: bool,
        paused: bool,
    ) -> PauseAction {
        let sw = screen_width();
        let sh = screen_height();

        // Mira central
        let expand = 5.0 + weapon.spread_kick * 4.0 + weapon.recoil * 3.0;
        let headshot = weapon.headshot_flash > 0.0;
        let hit = weapon.hit_flash > 0.0 || headshot;
        let cross = if headshot {
            Color::new(1.0, 0.85, 0.15, 1.0)
        } else if hit {
            Color::new(1.0, 0.25, 0.3, 1.0)
        } else {
            Color::new(0.85, 0.95, 1.0, 0.9)
        };
        let cx = sw * 0.5;
        let cy = sh * 0.5;
        let len = if headshot { 14.0 } else { 8.0 };
        let t = if headshot { 3.0 } else { 2.0 };
        draw_rectangle(cx - expand - len, cy - t * 0.5, len, t, cross);
        draw_rectangle(cx + expand, cy - t * 0.5, len, t, cross);
        draw_rectangle(cx - t * 0.5, cy - expand - len, t, len, cross);
        draw_rectangle(cx - t * 0.5, cy + expand, t, len, cross);
        if headshot {
            draw_circle_lines(cx, cy, expand + 8.0, 2.0, cross);
            draw_text("CRIT", cx - 22.0, cy - expand - 18.0, 20.0, cross);
        } else if hit {
            draw_circle_lines(cx, cy, expand + 3.0, 1.2, cross);
        }

        // FPS + kill feed (arriba izquierda)
        draw_text(
            &format!("FPS {:.0}", self.fps_display),
            18.0,
            28.0,
            22.0,
            Color::new(0.7, 0.85, 0.75, 1.0),
        );
        for (i, (entry, ttl)) in kill_feed.iter().take(4).enumerate() {
            let alpha = (*ttl / 1.0).clamp(0.25, 1.0);
            draw_text(
                entry,
                18.0,
                56.0 + i as f32 * 22.0,
                18.0,
                Color::new(1.0, 0.75, 0.35, alpha),
            );
        }

        // Badge de red + marcador K/D en vivo (arriba derecha)
        let role_label = if is_host {
            format!("HOST LAN ({})", client.server_addr())
        } else {
            format!("CLIENTE LAN ({})", client.server_addr())
        };
        let r_col = if client.connected {
            Color::new(0.35, 1.0, 0.7, 1.0)
        } else {
            Color::new(1.0, 0.75, 0.3, 1.0)
        };
        let rw = measure_text(&role_label, None, 20, 1.0);
        draw_text(&role_label, sw - rw.width - 18.0, 28.0, 20.0, r_col);

        let players_txt = format!(
            "JUGADORES: {}  |  {}",
            client.total_players(),
            client.status_message
        );
        let pw = measure_text(&players_txt, None, 18, 1.0);
        draw_text(
            &players_txt,
            sw - pw.width - 18.0,
            52.0,
            18.0,
            Color::new(0.8, 0.9, 1.0, 0.9),
        );

        let mut rows: Vec<(u32, bool, u16, u16)> = Vec::new();
        if let Some(local) = client.local_snapshot {
            rows.push((local.id, true, local.kills, local.deaths));
        }
        for rp in client.remote_players.values() {
            rows.push((rp.id, false, rp.kills, rp.deaths));
        }
        rows.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.3.cmp(&b.3)).then_with(|| a.0.cmp(&b.0)));

        if !rows.is_empty() {
            let box_w = 210.0;
            let box_h = 26.0 + rows.len() as f32 * 20.0;
            let bx = sw - box_w - 18.0;
            let by = 66.0;
            draw_rectangle(bx, by, box_w, box_h, Color::new(0.05, 0.05, 0.1, 0.65));
            draw_rectangle_lines(bx, by, box_w, box_h, 1.0, Color::new(0.35, 0.85, 1.0, 0.5));
            draw_text("MARCADOR  K / D", bx + 10.0, by + 18.0, 16.0, SKYBLUE);
            for (idx, (id, is_me, kills, deaths)) in rows.iter().enumerate() {
                let tag = if *is_me {
                    format!("TU (#{id})")
                } else {
                    format!("P#{id}")
                };
                let line = format!("{tag:<10}  {kills} / {deaths}");
                let col = if *is_me {
                    Color::new(1.0, 0.9, 0.4, 1.0)
                } else {
                    Color::new(0.85, 0.9, 0.95, 0.9)
                };
                draw_text(&line, bx + 10.0, by + 38.0 + idx as f32 * 20.0, 16.0, col);
            }
        }

        // Barras inferiores (HP, Dash, Arma)
        let bar_y = sh - 52.0;
        draw_bar(
            18.0,
            bar_y,
            200.0,
            16.0,
            player.health / player.max_health,
            Color::new(0.9, 0.15, 0.25, 1.0),
            "HP",
        );

        let dash = player.dash_ready_ratio();
        let dash_col = if dash >= 1.0 {
            Color::new(0.4, 1.0, 0.6, 1.0)
        } else {
            Color::new(0.5, 0.55, 0.6, 1.0)
        };
        draw_text(
            &format!("DASH {:.0}%", dash * 100.0),
            240.0,
            bar_y + 14.0,
            20.0,
            dash_col,
        );

        let wcol = match weapon.kind {
            crate::weapon::WeaponKind::PulseShotgun => Color::new(0.4, 0.95, 1.0, 1.0),
            crate::weapon::WeaponKind::Railgun => Color::new(1.0, 0.4, 0.95, 1.0),
        };
        draw_text(weapon.name(), 380.0, bar_y + 14.0, 18.0, wcol);

        if let Some(snap) = client.local_snapshot {
            let kd = format!("KILLS {}  |  DEATHS {}", snap.kills, snap.deaths);
            draw_text(&kd, 18.0, bar_y + 38.0, 18.0, Color::new(1.0, 0.85, 0.35, 1.0));
        }

        fx.draw_overlay();

        if !player.is_alive() && !paused {
            overlay("ELIMINADO", "Reapareciendo en la arena...");
        }

        if paused {
            overlay("PAUSA LAN", "ESC reanudar  |  Q volver al menu principal");
            return draw_pause_buttons();
        }
        PauseAction::None
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        player: &Player,
        weapon: &Weapon,
        waves: &WaveSystem,
        grapple: &Grapple,
        boss: Option<&NeonColossus>,
        fx: &CombatFx,
        state: GameState,
        upgrade_menu: Option<&UpgradeMenu>,
        highscore: &HighScore,
    ) -> PauseAction {
        let sw = screen_width();
        let sh = screen_height();

        if state == GameState::MainMenu {
            return PauseAction::None;
        }

        // Mira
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

        // Boss HP
        if let Some(b) = boss {
            if b.alive {
                let bar_w = sw * 0.55;
                let bar_x = (sw - bar_w) * 0.5;
                let bar_y = 28.0;
                let ratio = (b.health / b.max_health).clamp(0.0, 1.0);
                draw_text(
                    "EL COLOSO NEON",
                    bar_x,
                    bar_y - 6.0,
                    20.0,
                    Color::new(1.0, 0.45, 0.9, 1.0),
                );
                draw_rectangle(bar_x, bar_y, bar_w, 16.0, Color::new(0.08, 0.05, 0.1, 0.9));
                let fill = if b.phase == crate::boss::BossPhase::Two {
                    Color::new(1.0, 0.35, 0.15, 1.0)
                } else {
                    Color::new(0.7, 0.25, 1.0, 1.0)
                };
                draw_rectangle(bar_x, bar_y, bar_w * ratio, 16.0, fill);
                draw_rectangle_lines(bar_x, bar_y, bar_w, 16.0, 1.5, Color::new(1.0, 0.8, 0.4, 0.7));
                let shields = format!("SHIELDS {}", b.living_shields());
                draw_text(&shields, bar_x + bar_w - 110.0, bar_y - 6.0, 18.0, SKYBLUE);
            }
        }

        // Barras inferiores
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

        let g = grapple.ready_ratio();
        let gcol = if g >= 1.0 {
            Color::new(0.4, 1.0, 0.95, 1.0)
        } else {
            Color::new(0.5, 0.55, 0.6, 1.0)
        };
        draw_text(
            &format!("GRAPPLE {:.0}%", g * 100.0),
            240.0,
            bar_y + 34.0,
            18.0,
            gcol,
        );

        let wcol = match weapon.kind {
            crate::weapon::WeaponKind::PulseShotgun => Color::new(0.4, 0.95, 1.0, 1.0),
            crate::weapon::WeaponKind::Railgun => Color::new(1.0, 0.4, 0.95, 1.0),
        };
        draw_text(weapon.name(), 420.0, bar_y + 12.0, 18.0, wcol);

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

        fx.draw_overlay();

        match state {
            GameState::Paused => {
                overlay(
                    "PAUSED",
                    "ESC resume | WASD | Mouse | LMB | RMB BT | E gancho | 1/2 armas | Shift dash",
                );
                return draw_pause_buttons();
            }
            GameState::GameOver => {
                overlay(
                    "YOU DIED",
                    &format!(
                        "ESC menu  |  Best Wave {}  Style {}",
                        highscore.max_wave, highscore.max_style
                    ),
                );
                let bw = 240.0;
                let bh = 46.0;
                if draw_menu_button(
                    (sw - bw) * 0.5,
                    sh * 0.56,
                    bw,
                    bh,
                    "MENU PRINCIPAL",
                    Color::new(1.0, 0.4, 0.95, 1.0),
                ) {
                    return PauseAction::ExitToMenu;
                }
            }
            GameState::UpgradeMenu => {
                if let Some(menu) = upgrade_menu {
                    menu.draw();
                }
            }
            GameState::Playing
            | GameState::MultiplayerPlaying
            | GameState::MainMenu
            | GameState::JoinMenu => {}
        }
        PauseAction::None
    }
}

fn draw_pause_buttons() -> PauseAction {
    let sw = screen_width();
    let sh = screen_height();
    let bw = 240.0;
    let bh = 46.0;
    let bx = (sw - bw) * 0.5;
    let by = sh * 0.55;
    if draw_menu_button(bx, by, bw, bh, "REANUDAR", Color::new(0.35, 1.0, 0.65, 1.0)) {
        return PauseAction::Resume;
    }
    if draw_menu_button(
        bx,
        by + bh + 12.0,
        bw,
        bh,
        "SALIR AL MENU",
        Color::new(1.0, 0.4, 0.45, 1.0),
    ) {
        return PauseAction::ExitToMenu;
    }
    PauseAction::None
}

pub fn draw_menu_button(x: f32, y: f32, w: f32, h: f32, label: &str, border: Color) -> bool {
    let (mx, my) = mouse_position();
    let hover = mx >= x && mx <= x + w && my >= y && my <= y + h;
    let touch_hit = touches().iter().any(|t| {
        t.phase == TouchPhase::Started
            && t.position.x >= x
            && t.position.x <= x + w
            && t.position.y >= y
            && t.position.y <= y + h
    });
    let bg = if hover {
        Color::new(border.r * 0.32, border.g * 0.25, border.b * 0.38, 0.95)
    } else {
        Color::new(0.09, 0.08, 0.16, 0.92)
    };
    draw_rectangle(x, y, w, h, bg);
    draw_rectangle_lines(x, y, w, h, if hover { 3.0 } else { 2.0 }, border);
    let m = measure_text(label, None, 26, 1.0);
    draw_text(
        label,
        x + (w - m.width) * 0.5,
        y + (h + m.height) * 0.5 - 2.0,
        26.0,
        Color::new(0.95, 0.97, 1.0, 1.0),
    );
    (hover && is_mouse_button_pressed(MouseButton::Left)) || touch_hit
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
