//! Gancho energético + nodos de plasma explosivos.

use crate::arena::Arena;
use crate::boss::NeonColossus;
use crate::player::Player;
use macroquad::prelude::*;

pub const GRAPPLE_RANGE: f32 = 28.0;
pub const GRAPPLE_COOLDOWN: f32 = 1.35;
pub const NODE_EXPLODE_RADIUS: f32 = 5.5;
pub const NODE_CHAIN_RADIUS: f32 = 7.0;
pub const NODE_DAMAGE: f32 = 45.0;

pub struct Grapple {
    pub cooldown: f32,
    pub active: bool,
    pub target: Vec3,
    pub line_life: f32,
    pub beam_start: Vec3,
}

impl Grapple {
    pub fn new() -> Self {
        Self {
            cooldown: 0.0,
            active: false,
            target: Vec3::ZERO,
            line_life: 0.0,
            beam_start: Vec3::ZERO,
        }
    }

    pub fn ready_ratio(&self) -> f32 {
        if self.cooldown <= 0.0 {
            1.0
        } else {
            1.0 - self.cooldown / GRAPPLE_COOLDOWN
        }
    }

    pub fn update(&mut self, player: &mut Player, dt: f32) {
        self.cooldown = (self.cooldown - dt).max(0.0);
        if self.line_life > 0.0 {
            self.line_life = (self.line_life - dt).max(0.0);
        }

        if self.active {
            let to = self.target - player.pos;
            let dist = to.length();
            if dist < 1.4 {
                self.active = false;
                player.vel *= 0.35;
                player.vel.y = player.vel.y.max(2.0);
            } else {
                let dir = to / dist.max(0.001);
                // Impulso en arco: tira fuerte + lift.
                player.vel = dir * 28.0 + vec3(0.0, 6.0, 0.0);
                player.grounded = false;
                player.slamming = false;
                self.beam_start = player.eye_pos();
            }
        }
    }

    pub fn try_fire(
        &mut self,
        player: &Player,
        arena: &Arena,
        boss: Option<&NeonColossus>,
    ) -> bool {
        if self.cooldown > 0.0 || self.active {
            return false;
        }
        let origin = player.eye_pos();
        let dir = player.look_dir();
        let Some(target) = find_grapple_target(origin, dir, arena, boss) else {
            return false;
        };
        self.active = true;
        self.target = target;
        self.cooldown = GRAPPLE_COOLDOWN;
        self.line_life = 0.45;
        self.beam_start = origin;
        true
    }

    pub fn draw(&self, player_eye: Vec3) {
        if !self.active && self.line_life <= 0.0 {
            return;
        }
        let a = if self.active {
            0.95
        } else {
            (self.line_life / 0.45).clamp(0.0, 1.0)
        };
        let start = if self.active {
            player_eye
        } else {
            self.beam_start
        };
        draw_line_3d(start, self.target, Color::new(0.3, 1.0, 0.95, a));
        draw_sphere(self.target, 0.25, None, Color::new(0.5, 1.0, 1.0, a));
        // Halo.
        draw_line_3d(
            start + vec3(0.0, 0.05, 0.0),
            self.target,
            Color::new(0.8, 0.4, 1.0, a * 0.4),
        );
    }
}

fn find_grapple_target(
    origin: Vec3,
    dir: Vec3,
    arena: &Arena,
    boss: Option<&NeonColossus>,
) -> Option<Vec3> {
    let mut best: Option<(f32, Vec3)> = None;
    let anchors = arena.grapple_anchors();
    for anchor in anchors {
        let to = anchor - origin;
        let dist = to.length();
        if dist < 1.5 || dist > GRAPPLE_RANGE {
            continue;
        }
        let nd = to.normalize_or_zero();
        let align = nd.dot(dir);
        if align < 0.82 {
            continue;
        }
        // Penaliza desalineación.
        let score = dist / align.max(0.01);
        match best {
            Some((s, _)) if s <= score => {}
            _ => best = Some((score, anchor)),
        }
    }

    if let Some(b) = boss {
        if b.alive {
            let anchor = b.core_center();
            let to = anchor - origin;
            let dist = to.length();
            if dist >= 1.5 && dist <= GRAPPLE_RANGE {
                let nd = to.normalize_or_zero();
                let align = nd.dot(dir);
                if align >= 0.75 {
                    let score = dist / align.max(0.01) * 0.9;
                    match best {
                        Some((s, _)) if s <= score => {}
                        _ => best = Some((score, anchor)),
                    }
                }
            }
        }
    }

    best.map(|(_, p)| p)
}

#[derive(Clone, Copy)]
pub struct PlasmaNode {
    pub pos: Vec3,
    pub alive: bool,
}

pub struct PlasmaNodeField {
    pub nodes: Vec<PlasmaNode>,
}

impl PlasmaNodeField {
    pub fn new() -> Self {
        Self {
            nodes: default_node_layout(),
        }
    }

    pub fn respawn(&mut self) {
        self.nodes = default_node_layout();
    }

    pub fn draw(&self, time: f32) {
        for (i, n) in self.nodes.iter().enumerate() {
            if !n.alive {
                continue;
            }
            let bob = (time * 3.0 + i as f32).sin() * 0.15;
            let p = n.pos + vec3(0.0, bob, 0.0);
            let glow = 0.6 + 0.4 * (time * 5.0 + i as f32).sin().abs();
            draw_cube(p, vec3(0.55, 0.9, 0.55), None, Color::new(0.15, 0.9 * glow, 0.55, 1.0));
            draw_sphere(p + vec3(0.0, 0.55, 0.0), 0.35, None, Color::new(0.4, 1.0, 0.7, 0.85));
            draw_cube_wires(p, vec3(0.65, 1.0, 0.65), Color::new(0.5, 1.0, 0.85, 0.7));
        }
    }
}

fn default_node_layout() -> Vec<PlasmaNode> {
    let spots = [
        vec3(-9.0, 0.45, -5.0),
        vec3(9.0, 0.45, 4.0),
        vec3(-5.0, 2.9, -4.0),
        vec3(7.0, 3.9, 5.0),
        vec3(-1.0, 8.4, 2.0),
    ];
    spots
        .into_iter()
        .map(|pos| PlasmaNode {
            pos,
            alive: true,
        })
        .collect()
}

/// Resultado de detonación en cadena.
pub struct NodeBlast {
    pub origins: Vec<Vec3>,
    pub chained: bool,
}

/// Detona el nodo `index` y propaga cadena. Marca nodos muertos.
pub fn detonate_node(nodes: &mut [PlasmaNode], index: usize) -> NodeBlast {
    let mut origins = Vec::new();
    let mut chained = false;
    if index >= nodes.len() || !nodes[index].alive {
        return NodeBlast { origins, chained };
    }

    let mut queue = vec![index];
    let mut visited = vec![false; nodes.len()];

    while let Some(i) = queue.pop() {
        if visited[i] || !nodes[i].alive {
            continue;
        }
        visited[i] = true;
        nodes[i].alive = false;
        let origin = nodes[i].pos;
        origins.push(origin);

        for (j, other) in nodes.iter().enumerate() {
            if visited[j] || !other.alive {
                continue;
            }
            if (other.pos - origin).length() <= NODE_CHAIN_RADIUS {
                chained = true;
                queue.push(j);
            }
        }
    }

    NodeBlast { origins, chained }
}
