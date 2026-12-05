//! Fixed-step actions and the shared axe animation and collision geometry.

use bevy::prelude::*;

use crate::{
    locomotion::{Arena, GroundCircle, HunterState, MoveIntent},
    monster::{BITE_DAMAGE, Monster, MovingBox, Part},
};

pub const FIXED_HZ: f64 = 60.0;
pub const HUNTER_HP: u16 = 100;
pub const AXE_DAMAGE: u16 = 20;
const WINDUP: u32 = 24;
const SWING_END: u32 = 36;
const ATTACK_END: u32 = 60;
const DODGE_END: u32 = 21;
const HURT_END: u32 = 22;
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
pub struct ActionIntent {
    pub movement: MoveIntent,
    pub request: Option<ActionRequest>,
    pub turn: f32,
}

#[derive(Default, Clone, Copy)]
enum Action {
    #[default]
    Ready,
    Attack,
    Dodge {
        direction: Vec3,
    },
    Hurt {
        push: Vec3,
    },
}

impl Action {
    fn duration(self) -> u32 {
        match self {
            Self::Ready => 0,
            Self::Attack => ATTACK_END,
            Self::Dodge { .. } => DODGE_END,
            Self::Hurt { .. } => HURT_END,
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
    Hurt,
    Down,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwingResult {
    Hit,
    Miss,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FightStatus {
    Fighting,
    Victory,
    Defeat,
}

pub fn fight_status(combat: &Combat, monster: &Monster) -> FightStatus {
    if combat.hp == 0 {
        FightStatus::Defeat
    } else if monster.hp == 0 {
        FightStatus::Victory
    } else {
        FightStatus::Fighting
    }
}

pub fn advance_encounter(
    hunter: &mut HunterState,
    combat: &mut Combat,
    monster: &mut Monster,
    arena: &Arena,
    input: ActionIntent,
    dt: f32,
) {
    if fight_status(combat, monster) != FightStatus::Fighting {
        hunter.begin_step(0.0);
        hunter.speed = 0.0;
        combat.finish();
        monster.finish();
        return;
    }
    combat.advance(hunter, arena, Some(monster.ground()), input, dt);
    monster.advance(arena, hunter, dt);

    // Both contacts are decided against the completed movement for this tick.
    // Even a lethal blow can trade with a bite that already connected this tick.
    let strike = combat.strike(hunter, monster);
    let bitten = monster.bite_hits(hunter);
    if let Some(part) = strike {
        monster.hurt(part, AXE_DAMAGE);
    }
    if bitten {
        combat.hurt(BITE_DAMAGE, hunter.position - monster.position());
    }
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

#[derive(Resource)]
pub struct Combat {
    action: Action,
    elapsed: u32,
    pub hits: u32,
    pub last_swing: Option<SwingResult>,
    pub hp: u16,
}

impl Default for Combat {
    fn default() -> Self {
        Self {
            action: Action::Ready,
            elapsed: 0,
            hits: 0,
            last_swing: None,
            hp: HUNTER_HP,
        }
    }
}

impl Combat {
    pub fn advance(
        &mut self,
        hunter: &mut HunterState,
        arena: &Arena,
        actor: Option<GroundCircle>,
        input: ActionIntent,
        dt: f32,
    ) {
        let ready = self.is_ready();
        let facing_locked = !ready
            && match self.action {
                Action::Attack => self.elapsed >= WINDUP,
                Action::Hurt { .. } => true,
                _ => false,
            };
        hunter.begin_step(if facing_locked { 0.0 } else { input.turn });
        if ready {
            self.begin(input.request, hunter);
        }

        let before = self.elapsed;
        let after = before + 1;
        match self.action {
            Action::Ready => {
                hunter.walk(input.movement, arena, actor, dt);
                return;
            }
            Action::Dodge { direction } => {
                let distance = step_distance(after) - step_distance(before);
                hunter.displace(direction * distance, arena, actor, dt);
            }
            Action::Attack => {
                let distance = lunge_distance(after) - lunge_distance(before);
                hunter.displace(hunter.world_direction(Vec2::Y) * distance, arena, actor, dt);
            }
            Action::Hurt { push } => {
                let distance = 0.70 * (smooth(after as f32 / 10.0) - smooth(before as f32 / 10.0));
                hunter.displace(push * distance, arena, actor, dt);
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

    pub fn strike(&mut self, hunter: &HunterState, monster: &Monster) -> Option<Part> {
        let before = self.elapsed.saturating_sub(1);
        if !matches!(self.action, Action::Attack)
            || !(WINDUP..SWING_END).contains(&before)
            || self.last_swing.is_some()
        {
            return None;
        }
        let parts = Part::CONTACT_ORDER.map(|part| (part, monster.volume(part)));
        let hit = swept_hit(hunter, before, self.elapsed, &parts);
        if hit.is_some() {
            self.hits = self.hits.saturating_add(1);
            self.last_swing = Some(SwingResult::Hit);
        } else if self.elapsed == SWING_END {
            self.last_swing = Some(SwingResult::Miss);
        }
        hit
    }

    pub fn hurt(&mut self, damage: u16, push: Vec3) {
        self.hp = self.hp.saturating_sub(damage);
        self.action = Action::Hurt {
            push: push.normalize_or_zero(),
        };
        self.elapsed = 0;
    }

    pub fn finish(&mut self) {
        self.action = Action::Ready;
        self.elapsed = 0;
    }

    pub fn frame(&self, alpha: f32) -> ActionFrame {
        // A finished action remains available for interpolation until the next tick.
        let tick = self.elapsed.saturating_sub(1) as f32 + alpha;
        let (phase, end) = match self.action {
            _ if self.hp == 0 => (Phase::Down, 0),
            Action::Attack if tick < WINDUP as f32 => (Phase::Windup, WINDUP),
            Action::Attack if tick < SWING_END as f32 => (Phase::Swing, SWING_END),
            Action::Attack if tick < ATTACK_END as f32 => (Phase::Recovery, ATTACK_END),
            Action::Dodge { .. } if tick < DODGE_END as f32 => (Phase::Dodge, DODGE_END),
            Action::Hurt { .. } if tick < HURT_END as f32 => (Phase::Hurt, HURT_END),
            _ => (Phase::Ready, 0),
        };
        let progress = tick / DODGE_END as f32;
        let crouch = match phase {
            Phase::Dodge => 4.0 * progress * (1.0 - progress),
            Phase::Hurt => (1.0 - smooth(tick / HURT_END as f32)) * 0.7,
            Phase::Down => 1.0,
            _ => 0.0,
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
        Phase::Dodge | Phase::Hurt | Phase::Down => {
            (READY_ANGLE - 0.12 * crouch, 1.14 - 0.28 * crouch)
        }
    };
    AxePose {
        offset: Vec3::new(0.0, height, -0.20),
        yaw,
    }
}

fn swept_hit(
    hunter: &HunterState,
    start: u32,
    end: u32,
    parts: &[(Part, MovingBox)],
) -> Option<Part> {
    let orientation = Quat::from_rotation_y(hunter.yaw);
    // Smoothstep has maximum derivative 1.5. Bound the relative travel of both the
    // blade and the farthest point of any moving body volume. A pad of half the
    // resulting subdivision length covers the unsampled motion about each midpoint.
    let blade_travel = hunter.previous_position.distance(hunter.position)
        + BLADE_RADIUS * (WINDUP_ANGLE - FOLLOW_THROUGH_ANGLE) * 1.5 * (end - start) as f32
            / (SWING_END - WINDUP) as f32;
    let target_travel = parts
        .iter()
        .map(|(_, volume)| volume.travel_bound())
        .fold(0.0, f32::max);
    let travel = blade_travel + target_travel;
    let samples = (travel / BLADE_SAMPLE_SPACING).ceil().max(1.0) as u32;
    let padding = travel / (2.0 * samples as f32);
    for sample in 0..samples {
        let alpha = (sample as f32 + 0.5) / samples as f32;
        let tick = (start as f32).lerp(end as f32, alpha);
        let position = hunter.previous_position.lerp(hunter.position, alpha);
        let blade = axe_pose(Phase::Swing, tick, 0.0)
            .blade_vertices(0.0)
            .map(|vertex| position + orientation * vertex);
        for &(part, volume) in parts {
            let target = volume.transform_at(alpha);
            let inverse = target.rotation.inverse();
            let local_blade = blade.map(|point| inverse * (point - target.translation));
            if blade_overlaps(local_blade, volume.half_size, padding) {
                return Some(part);
            }
        }
    }
    None
}

fn blade_overlaps(blade: [Vec3; BLADE_OUTLINE.len()], half_size: Vec3, padding: f32) -> bool {
    if blade[0].y.abs() > half_size.y + BLADE_THICKNESS * 0.5 + padding {
        return false;
    }

    // The blade and these body volumes are yaw-only, so height is separate from
    // the horizontal separating axes of the box and the convex blade outline.
    let vertices = blade.map(|vertex| vertex.xz());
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
    use std::f32::consts::{FRAC_PI_4, PI};

    const DT: f32 = 1.0 / FIXED_HZ as f32;

    fn step(
        combat: &mut Combat,
        hunter: &mut HunterState,
        request: Option<ActionRequest>,
        turn: f32,
    ) {
        combat.advance(
            hunter,
            &Arena::default(),
            None,
            ActionIntent {
                request,
                turn,
                ..default()
            },
            DT,
        );
    }

    fn stationary_fight() -> (HunterState, Combat, Monster) {
        let hunter = HunterState {
            position: Vec3::Z * 3.0,
            ..default()
        };
        let mut monster = Monster::default();
        monster.place_for_drill(Vec3::ZERO, PI, 200);
        (hunter, Combat::default(), monster)
    }

    #[test]
    fn attack_phase_gates_hits_and_counts_only_one_per_swing() {
        let (mut hunter, mut combat, mut monster) = stationary_fight();
        let arena = Arena::default();
        for tick in 0..WINDUP {
            let request = (tick == 0).then_some(ActionRequest::Attack);
            let intent = ActionIntent {
                request,
                ..default()
            };
            advance_encounter(&mut hunter, &mut combat, &mut monster, &arena, intent, DT);
        }
        assert_eq!(combat.frame(0.5).phase, Phase::Windup);
        assert_eq!(combat.hits, 0);
        let initial_hp = monster.hp;
        for _ in WINDUP..SWING_END {
            let intent = ActionIntent {
                request: Some(ActionRequest::Dodge(Vec2::X)),
                ..default()
            };
            advance_encounter(&mut hunter, &mut combat, &mut monster, &arena, intent, DT);
        }
        assert_eq!(combat.last_swing, Some(SwingResult::Hit));
        assert_eq!(combat.hits, 1);
        assert_eq!(monster.hp, initial_hp - AXE_DAMAGE);
        assert_eq!(
            Part::CONTACT_ORDER
                .into_iter()
                .filter(|part| monster.flashing(*part))
                .count(),
            1
        );
        for _ in SWING_END..ATTACK_END {
            let intent = ActionIntent {
                request: Some(ActionRequest::Attack),
                ..default()
            };
            advance_encounter(&mut hunter, &mut combat, &mut monster, &arena, intent, DT);
        }
        assert!(combat.is_ready());
        assert_eq!(combat.frame(0.5).phase, Phase::Recovery);
        assert_eq!(combat.hits, 1);
        assert_eq!(hunter.position.x, 0.0);
    }

    #[test]
    fn windup_can_aim_but_swing_and_recovery_lock_facing_and_lunge() {
        let mut hunter = HunterState::default();
        let mut combat = Combat::default();
        let monster = Monster::default();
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
            combat.strike(&hunter, &monster);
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

    fn blade(tick: f32) -> [Vec3; BLADE_OUTLINE.len()] {
        axe_pose(Phase::Swing, tick, 0.0).blade_vertices(0.0)
    }

    fn fixture_box(center: Vec3) -> MovingBox {
        let root = Transform::from_translation(center);
        MovingBox {
            previous_root: root,
            root,
            previous_local: Vec3::ZERO,
            local: Vec3::ZERO,
            half_size: Vec3::splat(0.005),
        }
    }

    fn overlaps_at(tick: f32, volume: MovingBox, alpha: f32) -> bool {
        let pose = volume.transform_at(alpha);
        blade_overlaps(
            blade(tick).map(|point| pose.rotation.inverse() * (point - pose.translation)),
            volume.half_size,
            0.0,
        )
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
        let center = blade(middle)[1];
        let tiny = fixture_box(center);
        assert!(!overlaps_at(before as f32, tiny, 0.0));
        assert!(!overlaps_at(before as f32 + 1.0, tiny, 1.0));
        assert_eq!(
            swept_hit(&hunter, before, before + 1, &[(Part::Head, tiny)]),
            Some(Part::Head)
        );
        let above = fixture_box(center + Vec3::Y * 0.20);
        assert_eq!(
            swept_hit(&hunter, before, before + 1, &[(Part::Head, above)]),
            None
        );
        let outward = (center - axe_pose(Phase::Swing, middle, 0.0).offset).normalize();
        let out_of_range = fixture_box(center + outward * 0.12);
        assert_eq!(
            swept_hit(&hunter, before, before + 1, &[(Part::Head, out_of_range)]),
            None
        );
        assert!(
            BLADE_OUTLINE
                .iter()
                .all(|vertex| vertex.length() <= BLADE_RADIUS)
        );
    }

    #[test]
    fn moving_and_rotating_hurtbox_can_contact_the_blade_between_ticks() {
        let hunter = HunterState {
            position: Vec3::ZERO,
            previous_position: Vec3::ZERO,
            ..default()
        };
        let before = WINDUP + 5;
        let center = blade(before as f32 + 0.5)[1];
        let mut crossing = fixture_box(center);
        crossing.previous_root.translation += Vec3::new(-0.50, -0.12, 0.0);
        crossing.root.translation += Vec3::new(0.50, 0.12, 0.0);
        crossing.previous_root.rotation = Quat::from_rotation_y(-FRAC_PI_4);
        crossing.root.rotation = Quat::from_rotation_y(FRAC_PI_4);
        assert!(!overlaps_at(before as f32, crossing, 0.0));
        assert!(!overlaps_at(before as f32 + 1.0, crossing, 1.0));
        assert_eq!(
            swept_hit(&hunter, before, before + 1, &[(Part::Muzzle, crossing)]),
            Some(Part::Muzzle)
        );
        crossing.previous_root.translation.y += 0.24;
        crossing.root.translation.y += 0.24;
        assert_eq!(
            swept_hit(&hunter, before, before + 1, &[(Part::Muzzle, crossing)]),
            None
        );
    }

    #[test]
    fn rotating_off_center_volume_sweeps_its_arc_between_ticks() {
        let hunter = HunterState {
            position: Vec3::ZERO,
            previous_position: Vec3::ZERO,
            ..default()
        };
        let before = WINDUP + 5;
        let center = blade(before as f32 + 0.5)[1];
        let radius = 0.80;
        let offset = Vec3::Z * radius;
        let mut arc = fixture_box(center - offset);
        arc.local = offset;
        arc.previous_local = offset;
        arc.previous_root.rotation = Quat::from_rotation_y(-FRAC_PI_4);
        arc.root.rotation = Quat::from_rotation_y(FRAC_PI_4);
        assert!(!overlaps_at(before as f32, arc, 0.0));
        assert!(!overlaps_at(before as f32 + 1.0, arc, 1.0));
        assert_eq!(
            swept_hit(&hunter, before, before + 1, &[(Part::Tail, arc)]),
            Some(Part::Tail)
        );
        arc.root.rotation = arc.previous_root.rotation;
        assert_eq!(
            swept_hit(&hunter, before, before + 1, &[(Part::Tail, arc)]),
            None
        );
    }

    #[test]
    fn bite_interrupts_attacks_and_steps_and_pushes_the_hunter_against_the_wall() {
        let mut hunter = HunterState {
            position: Vec3::new(0.0, 0.0, 15.2),
            ..default()
        };
        let mut combat = Combat::default();
        step(
            &mut combat,
            &mut hunter,
            Some(ActionRequest::Dodge(Vec2::X)),
            0.0,
        );
        assert_eq!(combat.frame(0.5).phase, Phase::Dodge);
        combat.hurt(BITE_DAMAGE, Vec3::Z);
        for _ in 0..HURT_END {
            step(&mut combat, &mut hunter, Some(ActionRequest::Attack), 0.0);
        }
        assert!(combat.is_ready());
        let limit = ARENA_HALF_SIZE - WALL_THICKNESS * 0.5 - HUNTER_RADIUS;
        assert!(hunter.position.z <= limit && hunter.position.z > limit - 0.003);
        step(&mut combat, &mut hunter, Some(ActionRequest::Attack), 0.0);
        assert_eq!(combat.frame(0.5).phase, Phase::Windup);
        combat.hurt(BITE_DAMAGE, Vec3::NEG_Z);
        assert_eq!(combat.frame(0.5).phase, Phase::Hurt);
        assert_eq!(combat.hp, HUNTER_HP - 2 * BITE_DAMAGE);
    }

    #[test]
    fn victory_and_defeat_stop_both_actors() {
        let (mut hunter, mut combat, mut monster) = stationary_fight();
        let arena = Arena::default();
        monster.hp = AXE_DAMAGE;
        for tick in 0..ATTACK_END {
            let request = (tick == 0).then_some(ActionRequest::Attack);
            advance_encounter(
                &mut hunter,
                &mut combat,
                &mut monster,
                &arena,
                ActionIntent {
                    request,
                    ..default()
                },
                DT,
            );
        }
        assert_eq!(fight_status(&combat, &monster), FightStatus::Victory);
        assert_eq!(monster.phase(0.5), crate::monster::MonsterPhase::Down);
        let stopped = (hunter.position, monster.position());
        advance_encounter(
            &mut hunter,
            &mut combat,
            &mut monster,
            &arena,
            ActionIntent {
                request: Some(ActionRequest::Dodge(Vec2::X)),
                ..default()
            },
            DT,
        );
        assert_eq!((hunter.position, monster.position()), stopped);

        let (mut hunter, mut combat, mut monster) = (
            HunterState::default(),
            Combat::default(),
            Monster::default(),
        );
        for _ in 0..1600 {
            advance_encounter(
                &mut hunter,
                &mut combat,
                &mut monster,
                &arena,
                ActionIntent::default(),
                DT,
            );
            if fight_status(&combat, &monster) == FightStatus::Defeat {
                break;
            }
        }
        assert_eq!(fight_status(&combat, &monster), FightStatus::Defeat);
        assert_eq!(combat.frame(0.5).phase, Phase::Down);
        let stopped = (hunter.position, monster.position());
        advance_encounter(
            &mut hunter,
            &mut combat,
            &mut monster,
            &arena,
            ActionIntent {
                request: Some(ActionRequest::Attack),
                ..default()
            },
            DT,
        );
        assert_eq!((hunter.position, monster.position()), stopped);
    }

    #[test]
    fn same_tick_bite_still_connects_when_the_axe_breaks_the_leg_and_kills_the_monster() {
        let position = Vec3::new(-0.50_f32, 0.0, -2.30_f32);
        let yaw = position.x.atan2(position.z);
        let mut hunter = HunterState {
            position,
            previous_position: position,
            yaw,
            previous_yaw: yaw,
            ..default()
        };
        let mut combat = Combat {
            hp: BITE_DAMAGE,
            ..default()
        };
        let mut monster = Monster::default();
        monster.place_for_drill(Vec3::ZERO, 0.0, 0);
        monster.hurt(Part::RightForeleg, AXE_DAMAGE);
        monster.hurt(Part::RightForeleg, AXE_DAMAGE);
        monster.hp = AXE_DAMAGE;
        let arena = Arena::default();
        for tick in 0..36 {
            let request = (tick == 8).then_some(ActionRequest::Attack);
            advance_encounter(
                &mut hunter,
                &mut combat,
                &mut monster,
                &arena,
                ActionIntent {
                    request,
                    ..default()
                },
                DT,
            );
        }
        assert_eq!(combat.hp, BITE_DAMAGE);
        assert_eq!(monster.hp, AXE_DAMAGE);
        assert!(!monster.foreleg_broken());
        advance_encounter(
            &mut hunter,
            &mut combat,
            &mut monster,
            &arena,
            ActionIntent::default(),
            DT,
        );
        assert_eq!(combat.hp, 0);
        assert_eq!(monster.hp, 0);
        assert_eq!(combat.hits, 1);
        assert!(monster.last_impact.unwrap().broke_foreleg);
        assert_eq!(fight_status(&combat, &monster), FightStatus::Defeat);
    }

    #[test]
    fn first_contact_precedes_part_priority_and_ties_choose_the_declared_order() {
        let hunter = HunterState {
            position: Vec3::ZERO,
            previous_position: Vec3::ZERO,
            ..default()
        };
        let before = WINDUP + 5;
        let early = fixture_box(blade(before as f32 + 0.21)[1]);
        let late = fixture_box(blade(before as f32 + 0.79)[1]);
        assert_eq!(
            swept_hit(
                &hunter,
                before,
                before + 1,
                &[(Part::Head, late), (Part::Chest, early)]
            ),
            Some(Part::Chest)
        );
        let parts = Part::CONTACT_ORDER.map(|part| (part, early));
        assert_eq!(
            swept_hit(&hunter, before, before + 1, &parts),
            Some(Part::Muzzle)
        );
    }
}
