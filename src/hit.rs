//! Funciones puras de hitscan / headshot / suelo para combate y tests.

use macroquad::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)] // usado en tests y API de combate
pub enum HitZone {
    Body,
    Head,
}

/// Intersección rayo-esfera. Devuelve distancia t >= 0 si hay hit.
pub fn ray_sphere(origin: Vec3, dir: Vec3, center: Vec3, radius: f32) -> Option<f32> {
    let oc = origin - center;
    let a = dir.dot(dir);
    if a < 1e-8 {
        return None;
    }
    let b = 2.0 * oc.dot(dir);
    let c = oc.dot(oc) - radius * radius;
    let disc = b * b - 4.0 * a * c;
    if disc < 0.0 {
        return None;
    }
    let s = disc.sqrt();
    let t0 = (-b - s) / (2.0 * a);
    let t1 = (-b + s) / (2.0 * a);
    if t0 >= 0.0 {
        Some(t0)
    } else if t1 >= 0.0 {
        Some(t1)
    } else {
        None
    }
}

/// Clasifica si un punto de impacto cae en cabeza o cuerpo.
#[allow(dead_code)]
pub fn classify_enemy_hit(
    point: Vec3,
    body_center: Vec3,
    body_radius: f32,
    head_center: Vec3,
    head_radius: f32,
) -> Option<HitZone> {
    if (point - head_center).length_squared() <= head_radius * head_radius {
        return Some(HitZone::Head);
    }
    if (point - body_center).length_squared() <= body_radius * body_radius {
        return Some(HitZone::Body);
    }
    None
}

/// Headshot si el rayo golpea la cabeza antes (o en vez) del cuerpo dentro de max_dist.
#[allow(dead_code)]
pub fn is_headshot_ray(
    origin: Vec3,
    dir: Vec3,
    max_dist: f32,
    body_center: Vec3,
    body_radius: f32,
    head_center: Vec3,
    head_radius: f32,
) -> bool {
    let head_t = ray_sphere(origin, dir, head_center, head_radius);
    let body_t = ray_sphere(origin, dir, body_center, body_radius);
    match (head_t, body_t) {
        (Some(ht), _) if ht <= max_dist => true,
        (None, Some(bt)) if bt <= max_dist => false,
        (Some(ht), Some(bt)) => ht <= bt && ht <= max_dist,
        _ => false,
    }
}

/// Clamp duro de pies al suelo (misma semántica que el hard floor del arena).
#[allow(dead_code)]
pub fn clamp_floor_y(y: f32, floor_y: f32) -> f32 {
    y.max(floor_y)
}

/// Clamp XZ a la zona jugable.
#[allow(dead_code)]
pub fn clamp_play_xz(x: f32, z: f32, min_x: f32, max_x: f32, min_z: f32, max_z: f32) -> (f32, f32) {
    (x.clamp(min_x, max_x), z.clamp(min_z, max_z))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ray_sphere_hits_front() {
        let t = ray_sphere(
            vec3(0.0, 0.0, 0.0),
            vec3(0.0, 0.0, 1.0),
            vec3(0.0, 0.0, 5.0),
            1.0,
        );
        assert!(t.is_some());
        let t = t.unwrap();
        assert!((t - 4.0).abs() < 1e-3);
    }

    #[test]
    fn ray_sphere_misses() {
        let t = ray_sphere(
            vec3(0.0, 0.0, 0.0),
            vec3(0.0, 0.0, 1.0),
            vec3(3.0, 0.0, 5.0),
            0.5,
        );
        assert!(t.is_none());
    }

    #[test]
    fn headshot_when_aiming_at_head() {
        let origin = vec3(0.0, 1.7, 0.0);
        let head = vec3(0.0, 1.7, 5.0);
        let body = vec3(0.0, 0.9, 5.0);
        let dir = (head - origin).normalize();
        assert!(is_headshot_ray(origin, dir, 20.0, body, 0.55, head, 0.28));
    }

    #[test]
    fn body_shot_not_headshot() {
        let origin = vec3(0.0, 0.9, 0.0);
        let head = vec3(0.0, 1.7, 5.0);
        let body = vec3(0.0, 0.9, 5.0);
        let dir = (body - origin).normalize();
        assert!(!is_headshot_ray(origin, dir, 20.0, body, 0.55, head, 0.28));
    }

    #[test]
    fn classify_zones() {
        let body_c = vec3(0.0, 0.9, 0.0);
        let head_c = vec3(0.0, 1.7, 0.0);
        assert_eq!(
            classify_enemy_hit(head_c, body_c, 0.55, head_c, 0.28),
            Some(HitZone::Head)
        );
        assert_eq!(
            classify_enemy_hit(body_c, body_c, 0.55, head_c, 0.28),
            Some(HitZone::Body)
        );
        assert_eq!(
            classify_enemy_hit(vec3(10.0, 0.0, 0.0), body_c, 0.55, head_c, 0.28),
            None
        );
    }

    #[test]
    fn floor_and_play_clamps() {
        assert_eq!(clamp_floor_y(-2.0, 0.0), 0.0);
        assert_eq!(clamp_floor_y(3.0, 0.0), 3.0);
        let (x, z) = clamp_play_xz(50.0, -50.0, -21.0, 21.0, -21.0, 21.0);
        assert_eq!(x, 21.0);
        assert_eq!(z, -21.0);
    }
}
