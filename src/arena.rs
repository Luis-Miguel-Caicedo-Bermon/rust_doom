//! Arena 3D neón: suelo, pilares, plataformas elevadas y jump pads.
//! Colisión AABB por ejes separados + hard clamps de arena.

use macroquad::prelude::*;

#[derive(Clone, Copy)]
pub struct Aabb {
    pub min: Vec3,
    pub max: Vec3,
}

impl Aabb {
    pub fn from_center_size(center: Vec3, size: Vec3) -> Self {
        let half = size * 0.5;
        Self {
            min: center - half,
            max: center + half,
        }
    }

    pub fn center(self) -> Vec3 {
        (self.min + self.max) * 0.5
    }

    pub fn size(self) -> Vec3 {
        self.max - self.min
    }

    pub fn top_y(self) -> f32 {
        self.max.y
    }

    pub fn overlaps_xz_circle(self, x: f32, z: f32, radius: f32) -> bool {
        let cx = x.clamp(self.min.x, self.max.x);
        let cz = z.clamp(self.min.z, self.max.z);
        let dx = x - cx;
        let dz = z - cz;
        dx * dx + dz * dz <= radius * radius
    }
}

#[derive(Clone, Copy)]
pub struct JumpPad {
    pub bounds: Aabb,
    pub launch_velocity: Vec3,
}

pub struct Arena {
    pub solids: Vec<Aabb>,
    pub platforms: Vec<Aabb>,
    pub jump_pads: Vec<JumpPad>,
    pub floor_y: f32,
    /// Límites jugables interiores (pies / centro XZ), ya descontando muros.
    pub play_min_x: f32,
    pub play_max_x: f32,
    pub play_min_z: f32,
    pub play_max_z: f32,
    pub max_y: f32,
}

impl Arena {
    pub fn neon_vertical() -> Self {
        let floor_y = 0.0;
        let mut solids = Vec::new();
        let mut platforms = Vec::new();
        let mut jump_pads = Vec::new();

        // Paredes perimetrales. Cara interior ≈ ±21.5.
        let wall_h = 14.0;
        let wall_t = 1.0;
        let half = 22.0;
        solids.push(Aabb::from_center_size(
            vec3(0.0, wall_h * 0.5, -half),
            vec3(half * 2.0 + wall_t * 2.0, wall_h, wall_t),
        ));
        solids.push(Aabb::from_center_size(
            vec3(0.0, wall_h * 0.5, half),
            vec3(half * 2.0 + wall_t * 2.0, wall_h, wall_t),
        ));
        solids.push(Aabb::from_center_size(
            vec3(-half, wall_h * 0.5, 0.0),
            vec3(wall_t, wall_h, half * 2.0),
        ));
        solids.push(Aabb::from_center_size(
            vec3(half, wall_h * 0.5, 0.0),
            vec3(wall_t, wall_h, half * 2.0),
        ));

        let pillar_positions = [
            vec3(-8.0, 0.0, -8.0),
            vec3(8.0, 0.0, -8.0),
            vec3(-8.0, 0.0, 8.0),
            vec3(8.0, 0.0, 8.0),
            vec3(0.0, 0.0, 0.0),
            vec3(-14.0, 0.0, 0.0),
            vec3(14.0, 0.0, 0.0),
            vec3(0.0, 0.0, -14.0),
            vec3(0.0, 0.0, 14.0),
        ];
        for p in pillar_positions {
            let h = if p.length() < 1.0 { 6.0 } else { 4.5 };
            let pillar = Aabb::from_center_size(vec3(p.x, h * 0.5, p.z), vec3(1.4, h, 1.4));
            solids.push(pillar);
        }

        let plats = [
            (vec3(-6.0, 2.5, -4.0), vec3(5.0, 0.4, 4.0)),
            (vec3(7.0, 3.5, 5.0), vec3(4.5, 0.4, 3.5)),
            (vec3(-3.0, 5.0, 8.0), vec3(4.0, 0.4, 3.0)),
            (vec3(10.0, 2.0, -10.0), vec3(3.5, 0.4, 3.5)),
            (vec3(-12.0, 4.0, -6.0), vec3(3.0, 0.35, 6.0)),
            (vec3(4.0, 6.5, -2.0), vec3(3.0, 0.35, 3.0)),
            (vec3(-1.0, 8.0, 2.0), vec3(2.5, 0.3, 2.5)),
        ];
        for (center, size) in plats {
            let aabb = Aabb::from_center_size(center, size);
            platforms.push(aabb);
            solids.push(aabb);
        }

        let pads = [
            (vec3(0.0, 0.15, -6.0), vec3(2.2, 0.3, 2.2), vec3(0.0, 16.0, 4.0)),
            (vec3(-10.0, 0.15, 10.0), vec3(2.2, 0.3, 2.2), vec3(6.0, 14.0, -4.0)),
            (vec3(12.0, 0.15, 6.0), vec3(2.2, 0.3, 2.2), vec3(-5.0, 15.0, -3.0)),
            (vec3(7.0, 3.7, 5.0), vec3(1.8, 0.25, 1.8), vec3(-2.0, 12.0, -6.0)),
            (vec3(-6.0, 2.7, -4.0), vec3(1.8, 0.25, 1.8), vec3(4.0, 13.0, 5.0)),
        ];
        for (center, size, launch) in pads {
            jump_pads.push(JumpPad {
                bounds: Aabb::from_center_size(center, size),
                launch_velocity: launch,
            });
        }

        // Cara interior de muro ≈ 21.5; margen + radio típico ⇒ zona jugable ±21.0.
        let play = 21.0;
        Self {
            solids,
            platforms,
            jump_pads,
            floor_y,
            play_min_x: -play,
            play_max_x: play,
            play_min_z: -play,
            play_max_z: play,
            max_y: 40.0,
        }
    }

    /// Altura de soporte bajo (x,z) considerando suelo y tops de sólidos.
    pub fn support_height(&self, x: f32, z: f32, from_y: f32, radius: f32) -> f32 {
        let mut best = self.floor_y;
        for solid in &self.solids {
            if !solid.overlaps_xz_circle(x, z, radius) {
                continue;
            }
            let top = solid.top_y();
            // Solo aterrizar si venimos desde arriba (o casi).
            if top <= from_y + 0.45 && top >= best {
                best = top;
            }
        }
        best
    }

    /// ¿El cuerpo (cilindro AABB) solapa un sólido en XZ e Y?
    fn body_hits_solid(solid: &Aabb, x: f32, y: f32, z: f32, radius: f32, height: f32) -> bool {
        let body_min_y = y;
        let body_max_y = y + height;
        if body_max_y <= solid.min.y + 1e-4 || body_min_y >= solid.max.y - 1e-4 {
            return false;
        }
        solid.overlaps_xz_circle(x, z, radius)
    }

    /// Empuja en un eje horizontal (X o Z) fuera del sólido.
    fn push_axis(pos: f32, radius: f32, axis_min: f32, axis_max: f32) -> f32 {
        let closest = pos.clamp(axis_min, axis_max);
        let delta = pos - closest;
        if delta.abs() >= radius {
            return pos;
        }
        if delta.abs() < 1e-6 {
            let left = (pos - axis_min).abs();
            let right = (axis_max - pos).abs();
            if left < right {
                axis_min - radius
            } else {
                axis_max + radius
            }
        } else {
            let sign = delta.signum();
            closest + sign * radius
        }
    }

    /// Resuelve solo X contra sólidos (Y/Z fijos).
    pub fn resolve_x(&self, mut p: Vec3, radius: f32, height: f32) -> Vec3 {
        for solid in &self.solids {
            // Standing on top: no lateral push from that solid.
            if p.y >= solid.top_y() - 0.02 && solid.overlaps_xz_circle(p.x, p.z, radius) {
                continue;
            }
            if !Self::body_hits_solid(solid, p.x, p.y, p.z, radius, height) {
                continue;
            }
            p.x = Self::push_axis(p.x, radius, solid.min.x, solid.max.x);
        }
        p.x = p.x.clamp(self.play_min_x, self.play_max_x);
        p
    }

    /// Resuelve solo Z contra sólidos (X/Y fijos).
    pub fn resolve_z(&self, mut p: Vec3, radius: f32, height: f32) -> Vec3 {
        for solid in &self.solids {
            if p.y >= solid.top_y() - 0.02 && solid.overlaps_xz_circle(p.x, p.z, radius) {
                continue;
            }
            if !Self::body_hits_solid(solid, p.x, p.y, p.z, radius, height) {
                continue;
            }
            p.z = Self::push_axis(p.z, radius, solid.min.z, solid.max.z);
        }
        p.z = p.z.clamp(self.play_min_z, self.play_max_z);
        p
    }

    /// Integra Y con detección de aterrizaje/techo (anti-tunneling en plataformas finas).
    /// Devuelve (pos, vel_y, grounded).
    pub fn resolve_y(
        &self,
        mut p: Vec3,
        mut vel_y: f32,
        dy: f32,
        radius: f32,
        height: f32,
    ) -> (Vec3, f32, bool) {
        let old_y = p.y;
        let new_y = old_y + dy;
        let mut grounded = false;

        if dy <= 0.0 {
            // Caída / aterrizaje: snap al soporte más alto cruzado en este paso.
            let probe_from = old_y.max(new_y) + 0.05;
            let support = self.support_height(p.x, p.z, probe_from, radius * 0.9);

            // Si el segmento [new_y, old_y] cruza el soporte, aterrizar.
            if new_y <= support && old_y >= support - 0.02 {
                p.y = support;
                vel_y = 0.0;
                grounded = true;
            } else if new_y < support {
                // Ya atravesamos (tunneling): forzar snap.
                p.y = support;
                vel_y = 0.0;
                grounded = true;
            } else {
                p.y = new_y;
            }
        } else {
            // Subida: techos.
            p.y = new_y;
            let head = p.y + height;
            for solid in &self.solids {
                if !solid.overlaps_xz_circle(p.x, p.z, radius) {
                    continue;
                }
                // ¿Cabeza cruza el fondo del sólido?
                if old_y + height <= solid.min.y + 0.02 && head > solid.min.y {
                    p.y = solid.min.y - height;
                    vel_y = 0.0;
                    break;
                }
                // Empuje si ya estamos dentro.
                if p.y < solid.max.y && head > solid.min.y && p.y + height * 0.5 > solid.min.y {
                    // Si el centro del cuerpo está más cerca del techo que del suelo del sólido…
                    let penetrate_up = head - solid.min.y;
                    let penetrate_down = solid.max.y - p.y;
                    if penetrate_up > 0.0 && penetrate_up < penetrate_down && penetrate_up < height {
                        p.y = solid.min.y - height;
                        vel_y = vel_y.min(0.0);
                    }
                }
            }
        }

        // Hard floor clamp: los pies NUNCA bajo y=0.
        if p.y < self.floor_y {
            p.y = self.floor_y;
            vel_y = vel_y.max(0.0);
            grounded = true;
        }

        // Techo de arena (anti-fuga vertical).
        if p.y > self.max_y {
            p.y = self.max_y;
            vel_y = vel_y.min(0.0);
        }

        // Clamp XZ duro siempre.
        p.x = p.x.clamp(self.play_min_x, self.play_max_x);
        p.z = p.z.clamp(self.play_min_z, self.play_max_z);

        (p, vel_y, grounded)
    }

    /// Movimiento completo: X → resolve → Z → resolve → Y → resolve.
    pub fn move_character(
        &self,
        mut pos: Vec3,
        mut vel: Vec3,
        dt: f32,
        radius: f32,
        height: f32,
    ) -> (Vec3, Vec3, bool) {
        // Subpasos para dashes/slams rápidos (anti-tunneling).
        let speed = vel.length();
        let max_step = 0.25_f32;
        let steps = ((speed * dt) / max_step).ceil().max(1.0).min(8.0) as i32;
        let step_dt = dt / steps as f32;
        let mut grounded = false;

        for _ in 0..steps {
            // X
            pos.x += vel.x * step_dt;
            pos = self.resolve_x(pos, radius, height);

            // Z
            pos.z += vel.z * step_dt;
            pos = self.resolve_z(pos, radius, height);

            // Y
            let dy = vel.y * step_dt;
            let (np, nvy, g) = self.resolve_y(pos, vel.y, dy, radius, height);
            pos = np;
            vel.y = nvy;
            grounded = g;
        }

        // Re-check grounded al final con snap fino.
        let support = self.support_height(pos.x, pos.z, pos.y + 0.25, radius * 0.9);
        if vel.y <= 0.0 && pos.y <= support + 0.04 {
            pos.y = support.max(self.floor_y);
            vel.y = 0.0;
            grounded = true;
        } else if pos.y > support + 0.06 {
            grounded = false;
        }

        // Hard clamps finales (imposible salir / atravesar suelo).
        pos.y = pos.y.max(self.floor_y);
        pos.x = pos.x.clamp(self.play_min_x, self.play_max_x);
        pos.z = pos.z.clamp(self.play_min_z, self.play_max_z);

        // Sanitizar NaN.
        if !pos.x.is_finite() || !pos.y.is_finite() || !pos.z.is_finite() {
            pos = vec3(0.0, self.floor_y, 0.0);
            vel = Vec3::ZERO;
            grounded = true;
        }
        if !vel.x.is_finite() || !vel.y.is_finite() || !vel.z.is_finite() {
            vel = Vec3::ZERO;
        }

        (pos, vel, grounded)
    }

    /// Anclas de gancho: tops de pilares + centros de plataformas (solo gameplay).
    pub fn grapple_anchors(&self) -> Vec<Vec3> {
        let mut out = Vec::new();
        for p in &self.platforms {
            let c = p.center();
            out.push(vec3(c.x, p.top_y() + 0.15, c.z));
        }
        for solid in &self.solids {
            let size = solid.size();
            let is_pillar = size.x < 2.0 && size.z < 2.0 && size.y < 8.0 && size.y > 2.0;
            if is_pillar {
                let c = solid.center();
                out.push(vec3(c.x, solid.top_y() + 0.2, c.z));
            }
        }
        out
    }

    pub fn jump_pad_at(&self, pos: Vec3, radius: f32) -> Option<Vec3> {
        for pad in &self.jump_pads {
            let b = pad.bounds;
            if pos.x + radius >= b.min.x
                && pos.x - radius <= b.max.x
                && pos.z + radius >= b.min.z
                && pos.z - radius <= b.max.z
                && pos.y <= b.max.y + 0.4
                && pos.y >= b.min.y - 0.25
            {
                return Some(pad.launch_velocity);
            }
        }
        None
    }

    pub fn draw(&self, time: f32) {
        clear_background(Color::new(0.015, 0.01, 0.05, 1.0));

        // Atmósfera synthwave: sol lejano + bandas de horizonte (solo visual).
        Self::draw_synthwave_sky(time);

        draw_cube(
            vec3(0.0, -0.05, 0.0),
            vec3(44.0, 0.1, 44.0),
            None,
            Color::new(0.04, 0.05, 0.09, 1.0),
        );

        let grid = 22i32;
        let pulse = 0.55 + 0.25 * (time * 1.7).sin();
        let line_col = Color::new(0.1, 0.85 * pulse, 0.95 * pulse, 0.85);
        for i in -grid..=grid {
            let a = i as f32;
            draw_line_3d(vec3(a, 0.02, -grid as f32), vec3(a, 0.02, grid as f32), line_col);
            draw_line_3d(vec3(-grid as f32, 0.02, a), vec3(grid as f32, 0.02, a), line_col);
        }

        for (i, solid) in self.solids.iter().enumerate() {
            let size = solid.size();
            let center = solid.center();
            let is_wall = size.y > 8.0 && (size.x < 2.0 || size.z < 2.0);
            let is_pillar = size.x < 2.0 && size.z < 2.0 && size.y < 8.0;
            let color = if is_wall {
                Color::new(0.08, 0.1, 0.16, 1.0)
            } else if is_pillar {
                let glow = 0.4 + 0.3 * ((time * 2.0 + i as f32).sin());
                Color::new(0.35 * glow, 0.1, 0.55 + 0.3 * glow, 1.0)
            } else {
                Color::new(0.12, 0.18, 0.28, 1.0)
            };
            draw_cube(center, size, None, color);

            if is_pillar || (!is_wall && size.y < 1.0) {
                draw_cube_wires(
                    center,
                    size + vec3(0.02, 0.02, 0.02),
                    Color::new(0.2, 0.95, 1.0, 0.55),
                );
            }
        }

        for p in &self.platforms {
            let c = p.center();
            let s = p.size();
            draw_cube_wires(
                c + vec3(0.0, 0.02, 0.0),
                s + vec3(0.05, 0.05, 0.05),
                Color::new(0.95, 0.2, 0.85, 0.7),
            );
        }

        for (i, pad) in self.jump_pads.iter().enumerate() {
            let t = time * 4.0 + i as f32;
            let glow = 0.55 + 0.45 * t.sin().abs();
            let c = pad.bounds.center();
            let s = pad.bounds.size();
            draw_cube(
                c,
                s,
                None,
                Color::new(0.15, 0.95 * glow, 0.45 * glow, 1.0),
            );
            draw_cube_wires(c, s * 1.08, Color::new(0.6, 1.0, 0.8, glow));
            draw_sphere(
                c + vec3(0.0, 0.6 + 0.2 * t.sin(), 0.0),
                0.18,
                None,
                Color::new(0.4, 1.0, 0.7, 0.55 * glow),
            );
        }
    }

    /// Sol / horizonte / pilares decorativos fuera de la arena + motas flotantes.
    /// No añade colisión: solo profundidad visual.
    fn draw_synthwave_sky(time: f32) {
        let sun = vec3(0.0, 14.0, -70.0);
        let pulse = 0.85 + 0.15 * (time * 0.8).sin();

        // Disco solar.
        draw_sphere(sun, 7.5, None, Color::new(1.0, 0.25, 0.55, 0.95 * pulse));
        draw_sphere(sun, 9.5, None, Color::new(1.0, 0.45, 0.2, 0.28));
        draw_sphere_wires(sun, 8.2, None, Color::new(1.0, 0.7, 0.35, 0.35));

        // Bandas horizontales tipo synthwave sobre el sol.
        for i in 0..7 {
            let y = sun.y - 2.0 - i as f32 * 1.35;
            let w = 14.0 - i as f32 * 0.6;
            draw_cube(
                vec3(sun.x, y, sun.z + 0.5),
                vec3(w, 0.35, 0.2),
                None,
                Color::new(0.02, 0.01, 0.05, 0.85),
            );
        }

        // Horizonte neón lejano.
        draw_cube(
            vec3(0.0, 0.5, -55.0),
            vec3(90.0, 0.15, 0.4),
            None,
            Color::new(1.0, 0.2, 0.75, 0.55),
        );
        draw_cube(
            vec3(0.0, 1.2, -54.0),
            vec3(70.0, 0.08, 0.3),
            None,
            Color::new(0.3, 0.9, 1.0, 0.35),
        );

        // Pilares luminosos decorativos fuera del perímetro jugable.
        let decor = [
            vec3(-32.0, 0.0, -28.0),
            vec3(32.0, 0.0, -26.0),
            vec3(-30.0, 0.0, 30.0),
            vec3(34.0, 0.0, 28.0),
            vec3(0.0, 0.0, -38.0),
            vec3(-38.0, 0.0, 0.0),
            vec3(38.0, 0.0, 4.0),
            vec3(18.0, 0.0, -36.0),
            vec3(-20.0, 0.0, -36.0),
        ];
        for (i, p) in decor.iter().enumerate() {
            let h = 10.0 + ((i * 3) % 7) as f32 * 1.4;
            let glow = 0.45 + 0.35 * ((time * 1.6 + i as f32 * 0.7).sin());
            let magenta = i % 2 == 0;
            let col = if magenta {
                Color::new(0.85 * glow, 0.15, 0.7 + 0.2 * glow, 0.85)
            } else {
                Color::new(0.15, 0.7 * glow, 0.95 * glow, 0.85)
            };
            draw_cube(vec3(p.x, h * 0.5, p.z), vec3(1.0, h, 1.0), None, col);
            draw_cube_wires(
                vec3(p.x, h * 0.5, p.z),
                vec3(1.15, h + 0.2, 1.15),
                Color::new(col.r, col.g, col.b, 0.55),
            );
            draw_sphere(
                vec3(p.x, h + 0.4, p.z),
                0.45,
                None,
                Color::new(col.r, col.g, col.b, 0.7),
            );
        }

        // Partículas ambientales flotando en el cielo oscuro.
        for i in 0..48 {
            let seed = i as f32 * 1.918;
            let drift = time * (0.15 + (i % 5) as f32 * 0.03);
            let x = ((seed * 1.3 + drift).sin() * 28.0) + (seed * 0.7).cos() * 8.0;
            let z = ((seed * 0.9 + drift * 0.8).cos() * 28.0) + (seed).sin() * 6.0;
            let y = 3.0
                + ((seed + time * 0.4).sin() * 0.5 + 0.5) * 12.0
                + (i % 4) as f32 * 1.5;
            let twinkle = 0.25 + 0.55 * ((time * 2.2 + seed).sin() * 0.5 + 0.5);
            let pink = i % 3 != 0;
            let c = if pink {
                Color::new(1.0, 0.45, 0.85, twinkle * 0.55)
            } else {
                Color::new(0.4, 0.9, 1.0, twinkle * 0.5)
            };
            draw_cube(vec3(x, y, z), vec3(0.08, 0.08, 0.08), None, c);
        }
    }
}

#[cfg(test)]
mod arena_clamp_tests {
    use super::*;

    #[test]
    fn resolve_y_never_below_floor() {
        let arena = Arena::neon_vertical();
        let (p, vy, grounded) =
            arena.resolve_y(vec3(0.0, 0.5, 4.0), -10.0, -5.0, 0.35, 1.7);
        assert!(p.y >= arena.floor_y - 1e-4);
        assert!(grounded);
        assert!(vy >= 0.0);
    }

    #[test]
    fn move_character_clamps_xz() {
        let arena = Arena::neon_vertical();
        let (p, _, _) = arena.move_character(
            vec3(0.0, 0.0, 4.0),
            vec3(200.0, 0.0, 0.0),
            0.05,
            0.35,
            1.7,
        );
        assert!(p.x <= arena.play_max_x + 1e-3);
        assert!(p.x >= arena.play_min_x - 1e-3);
        assert!(p.y >= arena.floor_y - 1e-4);
    }
}
