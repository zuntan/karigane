//! Fixed-step actions and the shared axe animation and collision geometry.

use bevy::prelude::*;

use crate::locomotion::{Arena, HunterState, MoveIntent, TARGET_PARTS, TargetPart};

pub const FIXED_HZ: f64 = 60.0;
const WINDUP: u32 = 24;
const SWING_END: u32 = 36;
const ATTACK_END: u32 = 60;
const DODGE_END: u32 = 21;
const HIT_FLASH_TICKS: u32 = 28;
const READY_ANGLE: f32 = -0.85;
const WINDUP_ANGLE: f32 = 104.0_f32.to_radians();
const FOLLOW_THROUGH_ANGLE: f32 = -96.0_f32.to_radians();
const SWING_HEIGHT: f32 = 1.30;
const BLADE_SAMPLE_SPACING: f32 = 0.03;

// Convex outline in the shaft's local XZ plane. The outer edge is on +X, the leading
// side of the sweep. The mesh, debug outline and hit test use these same dimensions.
pub const BLADE_OUTLINE: [Vec2; 7] = [
    Vec2::new(-0.22, -1.85),
    Vec2::new(0.47, -2.14),
    Vec2::new(0.66, -2.08),
    Vec2::new(0.74, -1.89),
    Vec2::new(0.67, -1.66),
    Vec2::new(0.49, -1.52),
    Vec2::new(-0.22, -1.68),
];
pub const BLADE_THICKNESS: f32 = 0.10;
const BLADE_RADIUS: f32 = 2.24;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ActionRequest {
    Attack,
    Dodge(Vec2),
}

#[derive(Default, Clone, Copy)]
enum Action {
    #[default]
    Ready,
    Attack,
    Dodge {
        direction: Vec3,
    },
}

impl Action {
    fn duration(self) -> u32 {
        match self {
            Self::Ready => 0,
            Self::Attack => ATTACK_END,
            Self::Dodge { .. } => DODGE_END,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Ready,
    Windup,
    Swing,
    Recovery,
    Dodge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwingResult {
    Hit,
    Miss,
}

#[derive(Clone, Copy)]
pub struct AxePose {
    pub offset: Vec3,
    pub yaw: f32,
}

impl AxePose {
    pub fn transform(self) -> Transform {
        Transform::from_translation(self.offset).with_rotation(Quat::from_rotation_y(self.yaw))
    }

    pub fn blade_vertices(self, height: f32) -> [Vec3; BLADE_OUTLINE.len()] {
        let pose = self.transform();
        BLADE_OUTLINE.map(|vertex| pose.transform_point(Vec3::new(vertex.x, height, vertex.y)))
    }
}

pub struct ActionFrame {
    pub phase: Phase,
    pub ticks_left: f32,
    pub axe: AxePose,
    pub crouch: f32,
}

#[derive(Resource, Default)]
pub struct Combat {
    action: Action,
    elapsed: u32,
    pub hits: u32,
    pub last_swing: Option<SwingResult>,
    flash: Option<(usize, u32)>,
}

impl Combat {
    pub fn advance(
        &mut self,
        hunter: &mut HunterState,
        arena: &Arena,
        movement: MoveIntent,
        request: Option<ActionRequest>,
        turn: f32,
        dt: f32,
    ) {
        self.flash = self
            .flash
            .and_then(|(part, ticks)| (ticks > 1).then_some((part, ticks - 1)));
        let ready = self.is_ready();
        let facing_locked =
            !ready && matches!(self.action, Action::Attack) && self.elapsed >= WINDUP;
        hunter.begin_step(if facing_locked { 0.0 } else { turn });
        if ready {
            self.begin(request, hunter);
        }

        let before = self.elapsed;
        let after = before + 1;
        match self.action {
            Action::Ready => {
                hunter.walk(movement, arena, dt);
                return;
            }
            Action::Dodge { direction } => {
                let distance = step_distance(after) - step_distance(before);
                hunter.displace(direction * distance, arena, dt);
            }
            Action::Attack => {
                let distance = lunge_distance(after) - lunge_distance(before);
                hunter.displace(hunter.world_direction(Vec2::Y) * distance, arena, dt);
                if (WINDUP..SWING_END).contains(&before) && self.last_swing.is_none() {
                    if let Some(part) = swept_hit(hunter, before, after, &TARGET_PARTS) {
                        self.hits = self.hits.saturating_add(1);
                        self.last_swing = Some(SwingResult::Hit);
                        self.flash = Some((part, HIT_FLASH_TICKS));
                    } else if after == SWING_END {
                        self.last_swing = Some(SwingResult::Miss);
                    }
                }
            }
        }
        self.elapsed = after;
    }

    fn begin(&mut self, request: Option<ActionRequest>, hunter: &HunterState) {
        self.elapsed = 0;
        self.action = match request {
            Some(ActionRequest::Attack) => {
                self.last_swing = None;
                Action::Attack
            }
            Some(ActionRequest::Dodge(direction)) => {
                let local = direction.try_normalize().unwrap_or(Vec2::NEG_Y);
                Action::Dodge {
                    direction: hunter.world_direction(local),
                }
            }
            None => Action::Ready,
        };
    }

    pub fn is_ready(&self) -> bool {
        self.elapsed == self.action.duration()
    }

    pub fn flashing(&self, part: usize) -> bool {
        self.flash.is_some_and(|(index, _)| index == part)
    }

    pub fn frame(&self, alpha: f32) -> ActionFrame {
        // A finished action remains available for interpolation until the next tick.
        let tick = self.elapsed.saturating_sub(1) as f32 + alpha;
        let (phase, end) = match self.action {
            Action::Attack if tick < WINDUP as f32 => (Phase::Windup, WINDUP),
            Action::Attack if tick < SWING_END as f32 => (Phase::Swing, SWING_END),
            Action::Attack if tick < ATTACK_END as f32 => (Phase::Recovery, ATTACK_END),
            Action::Dodge { .. } if tick < DODGE_END as f32 => (Phase::Dodge, DODGE_END),
            _ => (Phase::Ready, 0),
        };
        let progress = tick / DODGE_END as f32;
        let crouch = if phase == Phase::Dodge {
            4.0 * progress * (1.0 - progress)
        } else {
            0.0
        };
        ActionFrame {
            phase,
            ticks_left: (end as f32 - tick).max(0.0),
            axe: axe_pose(phase, tick, crouch),
            crouch,
        }
    }
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn lunge_distance(tick: u32) -> f32 {
    0.75 * smooth((tick as f32 - 18.0) / 16.0)
}

fn step_distance(tick: u32) -> f32 {
    1.45 * smooth(tick as f32 / 12.0)
}

fn axe_pose(phase: Phase, tick: f32, crouch: f32) -> AxePose {
    let (yaw, height) = match phase {
        Phase::Ready => (READY_ANGLE, 1.14),
        Phase::Windup => {
            let t = smooth(tick / WINDUP as f32);
            (
                READY_ANGLE.lerp(WINDUP_ANGLE, t),
                1.14_f32.lerp(SWING_HEIGHT, t),
            )
        }
        Phase::Swing => {
            let t = smooth((tick - WINDUP as f32) / (SWING_END - WINDUP) as f32);
            (WINDUP_ANGLE.lerp(FOLLOW_THROUGH_ANGLE, t), SWING_HEIGHT)
        }
        Phase::Recovery => {
            let t = smooth((tick - SWING_END as f32) / (ATTACK_END - SWING_END) as f32);
            (
                FOLLOW_THROUGH_ANGLE.lerp(READY_ANGLE, t),
                SWING_HEIGHT.lerp(1.14, t),
            )
        }
        Phase::Dodge => (READY_ANGLE - 0.12 * crouch, 1.14 - 0.28 * crouch),
    };
    AxePose {
        offset: Vec3::new(0.0, height, -0.20),
        yaw,
    }
}

fn swept_hit(hunter: &HunterState, start: u32, end: u32, parts: &[TargetPart]) -> Option<usize> {
    let orientation = Quat::from_rotation_y(hunter.yaw);
    // The swing's smoothstep derivative is at most 1.5. Bound the distance any blade
    // point can travel from each midpoint, then pad the target by that distance. This
    // covers the continuous motion between samples, including very small targets.
    let travel = hunter.previous_position.distance(hunter.position)
        + BLADE_RADIUS * (WINDUP_ANGLE - FOLLOW_THROUGH_ANGLE) * 1.5 * (end - start) as f32
            / (SWING_END - WINDUP) as f32;
    let samples = (travel / BLADE_SAMPLE_SPACING).ceil().max(1.0) as u32;
    let padding = travel / (2.0 * samples as f32);
    for sample in 0..samples {
        let alpha = (sample as f32 + 0.5) / samples as f32;
        let tick = (start as f32).lerp(end as f32, alpha);
        let position = hunter.previous_position.lerp(hunter.position, alpha);
        let blade = axe_pose(Phase::Swing, tick, 0.0)
            .blade_vertices(0.0)
            .map(|vertex| position + orientation * vertex);
        if let Some(part) = parts
            .iter()
            .position(|part| blade_overlaps(blade, *part, padding))
        {
            return Some(part);
        }
    }
    None
}

fn blade_overlaps(blade: [Vec3; BLADE_OUTLINE.len()], part: TargetPart, padding: f32) -> bool {
    let half_size = part.size * 0.5;
    if (blade[0].y - part.center.y).abs() > half_size.y + BLADE_THICKNESS * 0.5 {
        return false;
    }

    // Separating axes for an axis-aligned box and the convex blade outline in XZ.
    let vertices = blade.map(|vertex| (vertex - part.center).xz());
    let half_size = half_size.xz() + Vec2::splat(padding);
    let edge_normals =
        (0..vertices.len()).map(|i| (vertices[(i + 1) % vertices.len()] - vertices[i]).perp());
    [Vec2::X, Vec2::Y]
        .into_iter()
        .chain(edge_normals)
        .all(|axis| {
            let (min, max) = vertices
                .iter()
                .map(|p| p.dot(axis))
                .fold((f32::INFINITY, f32::NEG_INFINITY), |(min, max), value| {
                    (min.min(value), max.max(value))
                });
            let extent = axis.abs().dot(half_size);
            min <= extent && max >= -extent
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::locomotion::{ARENA_HALF_SIZE, HUNTER_RADIUS, START_POSITION, WALL_THICKNESS};

    fn step(
        combat: &mut Combat,
        hunter: &mut HunterState,
        request: Option<ActionRequest>,
        turn: f32,
    ) {
        combat.advance(
            hunter,
            &Arena::default(),
            MoveIntent::default(),
            request,
            turn,
            1.0 / FIXED_HZ as f32,
        );
    }

    #[test]
    fn attack_phase_gates_hits_and_counts_one_hit_across_both_target_meshes() {
        let mut hunter = HunterState {
            position: Vec3::new(0.0, 0.0, 0.88),
            ..default()
        };
        let mut combat = Combat::default();
        step(&mut combat, &mut hunter, Some(ActionRequest::Attack), 0.0);
        for _ in 1..WINDUP {
            step(&mut combat, &mut hunter, None, 0.0);
        }
        assert_eq!(combat.frame(0.5).phase, Phase::Windup);
        assert_eq!(combat.hits, 0);
        // The blade would touch both the head and body during this same sweep.
        for part in TARGET_PARTS {
            assert!(swept_hit(&hunter, WINDUP, SWING_END, &[part]).is_some());
        }
        for _ in WINDUP..SWING_END {
            step(
                &mut combat,
                &mut hunter,
                Some(ActionRequest::Dodge(Vec2::X)),
                0.0,
            );
        }
        assert_eq!(combat.last_swing, Some(SwingResult::Hit));
        assert_eq!(combat.hits, 1);
        assert_ne!(combat.flashing(0), combat.flashing(1));
        for _ in SWING_END..ATTACK_END {
            step(&mut combat, &mut hunter, Some(ActionRequest::Attack), 0.0);
        }
        assert!(combat.is_ready());
        assert_eq!(combat.frame(0.5).phase, Phase::Recovery);
        assert_eq!(combat.hits, 1);
        step(&mut combat, &mut hunter, None, 0.0);
        assert_eq!(combat.frame(0.5).phase, Phase::Ready);
        assert_eq!(hunter.position.x, 0.0);
    }

    #[test]
    fn windup_can_aim_but_swing_and_recovery_lock_facing_and_lunge() {
        let mut hunter = HunterState::default();
        let mut combat = Combat::default();
        step(&mut combat, &mut hunter, Some(ActionRequest::Attack), 0.0);
        for _ in 1..WINDUP {
            step(&mut combat, &mut hunter, None, 0.018);
        }
        let locked_yaw = hunter.yaw;
        assert!(locked_yaw > 0.4);
        let at_windup_end = hunter.position;
        for _ in WINDUP..ATTACK_END {
            step(
                &mut combat,
                &mut hunter,
                Some(ActionRequest::Dodge(Vec2::ZERO)),
                1.25,
            );
            assert_eq!(hunter.yaw, locked_yaw);
        }
        let delta = hunter.position - at_windup_end;
        assert!(delta.length() > 0.4);
        assert!((delta.normalize() - hunter.world_direction(Vec2::Y)).length() < 0.001);
        assert_eq!(combat.last_swing, Some(SwingResult::Miss));
        step(&mut combat, &mut hunter, None, 0.3);
        assert!((hunter.yaw - locked_yaw - 0.3).abs() < 0.001);
    }

    #[test]
    fn dodge_stops_at_the_boundary_and_ignores_attack_until_it_is_ready() {
        let mut hunter = HunterState {
            position: Vec3::new(START_POSITION.x, 0.0, 15.0),
            ..default()
        };
        let mut combat = Combat::default();
        step(
            &mut combat,
            &mut hunter,
            Some(ActionRequest::Dodge(Vec2::ZERO)),
            0.0,
        );
        assert_eq!(combat.frame(1.0).phase, Phase::Dodge);
        for _ in 1..DODGE_END {
            step(&mut combat, &mut hunter, Some(ActionRequest::Attack), 0.0);
        }
        assert!(combat.is_ready());
        let limit = ARENA_HALF_SIZE - WALL_THICKNESS * 0.5 - HUNTER_RADIUS;
        assert!(hunter.position.z <= limit && hunter.position.z > limit - 0.003);
        assert_eq!(combat.last_swing, None);
    }

    #[test]
    fn blade_hits_between_fixed_poses_but_rejects_targets_outside_its_reach() {
        let hunter = HunterState {
            position: Vec3::ZERO,
            previous_position: Vec3::ZERO,
            ..default()
        };
        let before = WINDUP + 5;
        let middle = before as f32 + 0.5;
        let blade = |tick| axe_pose(Phase::Swing, tick, 0.0).blade_vertices(0.0);
        let center = blade(middle)[1];
        let tiny = TargetPart {
            center,
            size: Vec3::splat(0.01),
        };
        assert!(!blade_overlaps(blade(before as f32), tiny, 0.0));
        assert!(!blade_overlaps(blade(before as f32 + 1.0), tiny, 0.0));
        assert_eq!(swept_hit(&hunter, before, before + 1, &[tiny]), Some(0));
        let above = TargetPart {
            center: center + Vec3::Y * 0.20,
            ..tiny
        };
        assert_eq!(swept_hit(&hunter, before, before + 1, &[above]), None);
        let outward = (center - axe_pose(Phase::Swing, middle, 0.0).offset).normalize();
        let out_of_range = TargetPart {
            center: center + outward * 0.12,
            ..tiny
        };
        assert_eq!(
            swept_hit(&hunter, before, before + 1, &[out_of_range]),
            None
        );
        assert!(
            BLADE_OUTLINE
                .iter()
                .all(|vertex| vertex.length() <= BLADE_RADIUS)
        );
    }
}
