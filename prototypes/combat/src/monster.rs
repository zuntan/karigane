//! Ground movement, attack timing and shared body volumes for the training monster.

use std::f32::consts::{PI, TAU};

use bevy::prelude::*;

use crate::locomotion::{Arena, CameraObstruction, GroundCircle, HUNTER_RADIUS, HunterState};

pub const MONSTER_HP: u16 = 300;
pub const BITE_DAMAGE: u16 = 20;
pub const RIGHT_FORELEG_HP: u16 = 60;
const BODY_RADIUS: f32 = 1.78;
const APPROACH_SPEED: f32 = 2.15;
const ATTACK_DISTANCE: f32 = 3.15;
const TELL: u32 = 36;
const BITE_END: u32 = 54;
const ATTACK_END: u32 = 114;
const BROKEN_ATTACK_END: u32 = 132;
const HIT_FLASH: u32 = 26;
const LUNGE_DISTANCE: f32 = 1.80;
const BROKEN_LUNGE_DISTANCE: f32 = 1.10;
const STAGGER_TICKS: u32 = 22;
const WAIT_TICKS: u32 = 18;
const START_POSITION: Vec3 = Vec3::new(0.0, 0.0, -2.55);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Muzzle,
    Head,
    RightForeleg,
    LeftForeleg,
    Chest,
    Rump,
    RightHindleg,
    LeftHindleg,
    Tail,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitZone {
    Head,
    RightForeleg,
    Body,
}

impl HitZone {
    pub fn name(self) -> &'static str {
        match self {
            Self::Head => "HEAD",
            Self::RightForeleg => "R. FORELEG",
            Self::Body => "BODY",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Impact {
    pub zone: HitZone,
    pub damage: u16,
    pub broke_foreleg: bool,
}

impl Part {
    // When two parts are touched in the same sweep subdivision, favor the distinct
    // outward parts in this order before the larger torso volumes.
    pub const CONTACT_ORDER: [Self; 9] = [
        Self::Muzzle,
        Self::Head,
        Self::RightForeleg,
        Self::LeftForeleg,
        Self::Chest,
        Self::Rump,
        Self::RightHindleg,
        Self::LeftHindleg,
        Self::Tail,
    ];

    pub fn zone(self) -> HitZone {
        match self {
            Self::Muzzle | Self::Head => HitZone::Head,
            Self::RightForeleg => HitZone::RightForeleg,
            _ => HitZone::Body,
        }
    }

    pub const fn center(self) -> Vec3 {
        match self {
            Self::Muzzle => Vec3::new(0.0, 1.08, -1.57),
            Self::Head => Vec3::new(0.0, 1.30, -1.17),
            Self::RightForeleg => Vec3::new(0.66, 0.69, -0.47),
            Self::LeftForeleg => Vec3::new(-0.66, 0.69, -0.47),
            Self::Chest => Vec3::new(0.0, 1.01, -0.26),
            Self::Rump => Vec3::new(0.0, 0.92, 0.65),
            Self::RightHindleg => Vec3::new(0.44, 0.43, 0.79),
            Self::LeftHindleg => Vec3::new(-0.44, 0.43, 0.79),
            Self::Tail => Vec3::new(0.0, 0.69, 1.39),
        }
    }

    pub const fn size(self) -> Vec3 {
        match self {
            Self::Muzzle => Vec3::new(0.73, 0.43, 0.68),
            Self::Head => Vec3::new(0.91, 0.55, 0.76),
            Self::RightForeleg | Self::LeftForeleg => Vec3::new(0.43, 1.38, 0.49),
            Self::Chest => Vec3::new(1.26, 1.10, 1.49),
            Self::Rump => Vec3::new(1.06, 0.92, 1.22),
            Self::RightHindleg | Self::LeftHindleg => Vec3::new(0.39, 0.86, 0.51),
            Self::Tail => Vec3::new(0.32, 0.26, 0.92),
        }
    }

    fn stride_sign(self) -> f32 {
        match self {
            Self::RightForeleg | Self::LeftHindleg => 1.0,
            Self::LeftForeleg | Self::RightHindleg => -1.0,
            _ => 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MonsterPhase {
    Waiting,
    Approach,
    Tell,
    Bite,
    Recovery,
    Stagger,
    Down,
}

#[derive(Clone, Copy)]
struct Pose {
    root: Transform,
    stride: f32,
    coil: f32,
    jaw: f32,
    foreleg_broken: bool,
    stumble: f32,
    down: bool,
}

impl Default for Pose {
    fn default() -> Self {
        Self {
            root: Transform::from_translation(START_POSITION)
                .with_rotation(Quat::from_rotation_y(PI)),
            stride: 0.0,
            coil: 0.0,
            jaw: 0.0,
            foreleg_broken: false,
            stumble: 0.0,
            down: false,
        }
    }
}

impl Pose {
    fn part(self, part: Part) -> Vec3 {
        let mut center = part.center();
        let foot = self.stride * part.stride_sign();
        center.z += foot;
        center.y += foot.max(0.0) * 0.40;
        match part {
            Part::Muzzle | Part::Head => {
                center.y += self.coil * 0.16 - self.jaw * 0.10;
                center.z += self.coil * 0.13 - self.jaw * 0.13;
            }
            Part::Chest | Part::Rump => center.y -= self.coil * 0.10,
            Part::Tail => center.x += self.stride * 0.75,
            _ => {}
        }
        if self.foreleg_broken {
            match part {
                Part::RightForeleg => {
                    center.y += 0.12;
                    center.z += 0.17 - foot * 0.65;
                }
                Part::Chest | Part::Head | Part::Muzzle => {
                    center.x += 0.05 + 0.11 * self.stumble;
                    center.y -= 0.06 + 0.34 * self.stumble;
                }
                _ => {}
            }
        }
        if self.down {
            center.y *= 0.32;
            center.x += 0.14 * part.stride_sign();
        }
        center
    }
}

#[derive(Clone, Copy)]
pub struct MovingBox {
    pub previous_root: Transform,
    pub root: Transform,
    pub previous_local: Vec3,
    pub local: Vec3,
    pub half_size: Vec3,
}

impl MovingBox {
    pub fn transform_at(self, alpha: f32) -> Transform {
        let rotation = self.previous_root.rotation.slerp(self.root.rotation, alpha);
        let root = self
            .previous_root
            .translation
            .lerp(self.root.translation, alpha);
        let local = self.previous_local.lerp(self.local, alpha);
        Transform::from_translation(root + rotation * local).with_rotation(rotation)
    }

    pub fn travel_bound(self) -> f32 {
        let radius =
            self.previous_local.length().max(self.local.length()) + self.half_size.length();
        self.previous_root
            .translation
            .distance(self.root.translation)
            + self.previous_local.distance(self.local)
            + radius
                * self
                    .previous_root
                    .rotation
                    .angle_between(self.root.rotation)
    }
}

#[derive(Resource)]
pub struct Monster {
    pub hp: u16,
    pub foreleg_hp: u16,
    pub last_impact: Option<Impact>,
    previous_pose: Pose,
    pose: Pose,
    yaw: f32,
    attack_tick: Option<u32>,
    stride: f32,
    tried_bite: bool,
    bite_window: bool,
    wait: u32,
    stagger: u32,
    flash: Option<(Part, u32)>,
}

impl Default for Monster {
    fn default() -> Self {
        Self {
            hp: MONSTER_HP,
            foreleg_hp: RIGHT_FORELEG_HP,
            last_impact: None,
            previous_pose: Pose::default(),
            pose: Pose::default(),
            yaw: PI,
            attack_tick: None,
            stride: 0.0,
            tried_bite: false,
            bite_window: false,
            wait: WAIT_TICKS,
            stagger: 0,
            flash: None,
        }
    }
}

impl Monster {
    pub fn place_for_drill(&mut self, position: Vec3, yaw: f32, wait: u32) {
        self.pose.root =
            Transform::from_translation(position).with_rotation(Quat::from_rotation_y(yaw));
        self.previous_pose = self.pose;
        self.yaw = yaw;
        self.wait = wait;
    }

    pub fn position(&self) -> Vec3 {
        self.pose.root.translation
    }

    pub fn ground(&self) -> GroundCircle {
        GroundCircle {
            center: self.position().xz(),
            radius: BODY_RADIUS,
        }
    }

    pub fn transform(&self, alpha: f32) -> Transform {
        Transform::from_translation(
            self.previous_pose
                .root
                .translation
                .lerp(self.position(), alpha),
        )
        .with_rotation(
            self.previous_pose
                .root
                .rotation
                .slerp(self.pose.root.rotation, alpha),
        )
    }

    pub fn part_local(&self, part: Part, alpha: f32) -> Vec3 {
        self.previous_pose
            .part(part)
            .lerp(self.pose.part(part), alpha)
    }

    pub fn volume(&self, part: Part) -> MovingBox {
        MovingBox {
            previous_root: self.previous_pose.root,
            root: self.pose.root,
            previous_local: self.previous_pose.part(part),
            local: self.pose.part(part),
            half_size: part.size() * 0.5,
        }
    }

    pub fn camera_obstacles(&self, alpha: f32) -> [CameraObstruction; Part::CONTACT_ORDER.len()] {
        Part::CONTACT_ORDER.map(|part| {
            let volume = self.volume(part);
            CameraObstruction {
                pose: volume.transform_at(alpha),
                half_size: volume.half_size,
            }
        })
    }

    pub fn foreleg_broken(&self) -> bool {
        self.foreleg_hp == 0
    }

    fn freeze(&mut self) {
        self.previous_pose = self.pose;
        self.bite_window = false;
    }

    fn update_flash(&mut self) {
        self.flash = self
            .flash
            .and_then(|(part, ticks)| (ticks > 1).then_some((part, ticks - 1)));
    }

    pub fn finish(&mut self) {
        self.freeze();
        self.update_flash();
        self.wait = 1;
        self.attack_tick = None;
        self.pose.down = self.hp == 0;
        self.pose.foreleg_broken = self.foreleg_broken();
        self.pose.stride = 0.0;
        self.pose.coil = 0.0;
        self.pose.jaw = 0.0;
        self.stagger = 0;
        self.pose.stumble = 0.0;
    }

    pub fn advance(&mut self, arena: &Arena, hunter: &HunterState, dt: f32) {
        self.freeze();
        self.update_flash();
        if self.stagger > 0 {
            // Reactions take effect after the completed movement and contact pose.
            // The last tick is still available to interpolate for rendering.
            self.pose.foreleg_broken = true;
            self.pose.stride = 0.0;
            self.pose.coil = 0.0;
            self.pose.jaw = 0.0;
            self.pose.stumble = smooth(self.stagger as f32 / STAGGER_TICKS as f32);
            self.stagger -= 1;
            return;
        }
        self.pose.stumble = 0.0;
        if self.wait > 0 {
            self.wait -= 1;
            return;
        }
        let delta = hunter.position - self.position();
        if self.attack_tick == Some(self.attack_end()) {
            self.attack_tick = None;
        }
        if self.attack_tick.is_none() && delta.length_squared() <= ATTACK_DISTANCE * ATTACK_DISTANCE
        {
            self.attack_tick = Some(0);
            self.tried_bite = false;
        }
        let displacement = if let Some(tick) = self.attack_tick {
            if tick < TELL {
                self.aim(delta, 4.4 * dt);
            }
            self.bite_window = (TELL..BITE_END).contains(&tick);
            let travel = self.lunge(tick + 1) - self.lunge(tick);
            self.attack_tick = Some(tick + 1);
            self.pose.coil = if tick < TELL {
                smooth((tick + 1) as f32 / TELL as f32)
            } else {
                1.0 - smooth((tick + 1 - TELL) as f32 / 5.0)
            };
            self.pose.jaw = if self.bite_window {
                let progress = (tick + 1 - TELL) as f32 / (BITE_END - TELL) as f32;
                4.0 * progress * (1.0 - progress)
            } else {
                0.0
            };
            self.pose.root.rotation * Vec3::NEG_Z * travel
        } else {
            self.aim(delta, 5.6 * dt);
            self.pose.coil = 0.0;
            self.pose.jaw = 0.0;
            delta.normalize_or_zero() * (APPROACH_SPEED * dt).min(delta.length())
        };
        let hunter_circle = GroundCircle {
            center: hunter.position.xz(),
            radius: HUNTER_RADIUS,
        };
        let next = arena.move_and_slide(
            self.position().xz(),
            displacement.xz(),
            BODY_RADIUS,
            Some(hunter_circle),
        );
        self.pose.root.translation = Vec3::new(next.x, 0.0, next.y);
        let travelled = self
            .position()
            .distance(self.previous_pose.root.translation);
        self.stride = (self.stride + travelled * 9.0) % TAU;
        self.pose.stride =
            self.stride.sin() * 0.17 * (travelled / (APPROACH_SPEED * dt)).clamp(0.0, 1.0);
    }

    fn aim(&mut self, delta: Vec3, max_turn: f32) {
        if delta.length_squared() > 1e-5 {
            let desired = (-delta.x).atan2(-delta.z);
            let difference = (desired - self.yaw + PI).rem_euclid(TAU) - PI;
            self.yaw = (self.yaw + difference.clamp(-max_turn, max_turn)).rem_euclid(TAU);
            self.pose.root.rotation = Quat::from_rotation_y(self.yaw);
        }
    }

    fn attack_end(&self) -> u32 {
        if self.foreleg_broken() {
            BROKEN_ATTACK_END
        } else {
            ATTACK_END
        }
    }

    fn lunge(&self, tick: u32) -> f32 {
        let distance = if self.foreleg_broken() {
            BROKEN_LUNGE_DISTANCE
        } else {
            LUNGE_DISTANCE
        };
        distance * smooth((tick as f32 - TELL as f32) / (BITE_END - TELL) as f32)
    }

    pub fn phase(&self, alpha: f32) -> MonsterPhase {
        if self.hp == 0 {
            return MonsterPhase::Down;
        }
        if self.stagger > 0 {
            return MonsterPhase::Stagger;
        }
        if self.wait > 0 {
            return MonsterPhase::Waiting;
        }
        let Some(tick) = self.attack_tick else {
            return MonsterPhase::Approach;
        };
        let tick = tick.saturating_sub(1) as f32 + alpha;
        if tick < TELL as f32 {
            MonsterPhase::Tell
        } else if tick < BITE_END as f32 {
            MonsterPhase::Bite
        } else {
            MonsterPhase::Recovery
        }
    }

    pub fn bite_hits(&mut self, hunter: &HunterState) -> bool {
        if !self.bite_window || self.tried_bite {
            return false;
        }
        let muzzle = self.volume(Part::Muzzle);
        // Facing is fixed for the bite. The relative path through this box is linear
        // between ticks, including the change in the muzzle's local position.
        let from = muzzle.transform_at(0.0);
        let to = muzzle.transform_at(1.0);
        let inverse = to.rotation.inverse();
        let relative_start = inverse * (hunter.previous_position - from.translation);
        let relative_end = inverse * (hunter.position - to.translation);
        let travel = relative_start.distance(relative_end);
        let samples = (travel / 0.025).ceil().max(1.0) as u32;
        let pad = travel / (2.0 * samples as f32);
        for index in 0..samples {
            let alpha = (index as f32 + 0.5) / samples as f32;
            let relative = relative_start.lerp(relative_end, alpha);
            let extents = muzzle.half_size.xz();
            let closest = relative.xz().clamp(-extents, extents);
            let vertical = relative.y <= muzzle.half_size.y + pad
                && relative.y + 1.72 >= -muzzle.half_size.y - pad;
            if vertical && relative.xz().distance_squared(closest) <= (HUNTER_RADIUS + pad).powi(2)
            {
                self.tried_bite = true;
                return true;
            }
        }
        false
    }

    pub fn hurt(&mut self, part: Part, damage: u16) {
        let zone = part.zone();
        let damage = if zone == HitZone::Head {
            damage.saturating_add(damage / 2)
        } else {
            damage
        };
        let mut broke_foreleg = false;
        if zone == HitZone::RightForeleg && !self.foreleg_broken() {
            self.foreleg_hp = self.foreleg_hp.saturating_sub(damage);
            if self.foreleg_broken() {
                broke_foreleg = true;
                self.attack_tick = None;
                self.bite_window = false;
                self.stagger = STAGGER_TICKS;
            }
        }
        self.last_impact = Some(Impact {
            zone,
            damage,
            broke_foreleg,
        });
        self.hp = self.hp.saturating_sub(damage);
        self.flash = Some((part, HIT_FLASH));
    }

    pub fn flashing(&self, part: Part) -> bool {
        self.flash.is_some_and(|(hit, _)| hit == part)
    }
}

fn smooth(progress: f32) -> f32 {
    let progress = progress.clamp(0.0, 1.0);
    progress * progress * (3.0 - 2.0 * progress)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        combat::FIXED_HZ,
        locomotion::{ARENA_HALF_SIZE, WALL_THICKNESS},
    };

    const DT: f32 = 1.0 / FIXED_HZ as f32;

    fn still_hunter(position: Vec3) -> HunterState {
        HunterState {
            position,
            previous_position: position,
            ..default()
        }
    }

    #[test]
    fn bite_tracks_through_the_tell_and_commits_to_its_lunge_heading() {
        let arena = Arena::default();
        let mut monster = Monster::default();
        monster.place_for_drill(Vec3::ZERO, PI, 0);
        let mut hunter = still_hunter(Vec3::new(0.62, 0.0, 2.90));
        for _ in 0..TELL {
            monster.advance(&arena, &hunter, DT);
            assert_eq!(monster.position(), Vec3::ZERO);
            assert_eq!(monster.phase(0.5), MonsterPhase::Tell);
            assert!(!monster.bite_hits(&hunter));
        }
        let heading = *monster.transform(1.0).forward();
        assert!(heading.x > 0.15 && heading.z > 0.9);
        hunter = still_hunter(Vec3::new(-3.0, 0.0, 3.0));
        for _ in TELL..BITE_END {
            monster.advance(&arena, &hunter, DT);
            assert_eq!(monster.phase(0.5), MonsterPhase::Bite);
            assert!(heading.distance(*monster.transform(1.0).forward()) < 0.001);
            assert!(!monster.bite_hits(&hunter));
        }
        assert!(monster.position().distance(heading * LUNGE_DISTANCE) < 0.002);
        monster.advance(&arena, &hunter, DT);
        assert_eq!(monster.phase(0.5), MonsterPhase::Recovery);
    }

    #[test]
    fn one_bite_can_hit_once_and_monster_stops_short_of_the_hunter() {
        let arena = Arena::default();
        let mut monster = Monster::default();
        monster.place_for_drill(Vec3::ZERO, PI, 0);
        let hunter = still_hunter(Vec3::Z * 2.70);
        let mut hits = 0;
        for _ in 0..ATTACK_END {
            monster.advance(&arena, &hunter, DT);
            let separation = monster.position().distance(hunter.position);
            assert!(separation >= BODY_RADIUS + HUNTER_RADIUS - 0.001);
            hits += u32::from(monster.bite_hits(&hunter));
            assert!(!monster.bite_hits(&hunter));
        }
        assert_eq!(hits, 1);
        assert!(monster.position().z > 0.5);
    }

    #[test]
    fn lunge_cannot_cross_the_arena_boundary_with_the_hunter_off_to_the_side() {
        let arena = Arena::default();
        let mut monster = Monster::default();
        monster.place_for_drill(Vec3::new(0.0, 0.0, 13.0), PI, 0);
        let target = still_hunter(Vec3::new(0.0, 0.0, 15.4));
        for _ in 0..TELL {
            monster.advance(&arena, &target, DT);
        }
        let sideways = still_hunter(Vec3::new(3.0, 0.0, 15.4));
        for _ in TELL..BITE_END {
            monster.advance(&arena, &sideways, DT);
        }
        let limit = ARENA_HALF_SIZE - WALL_THICKNESS * 0.5 - BODY_RADIUS;
        assert!(monster.position().z <= limit && monster.position().z > limit - 0.003);
        assert!(!monster.bite_hits(&sideways));
    }

    #[test]
    fn head_and_muzzle_share_the_weakness_and_foreleg_breaks_once() {
        let mut monster = Monster::default();
        let hunter = still_hunter(Vec3::Z * 5.0);
        let arena = Arena::default();
        for part in [Part::Head, Part::Muzzle] {
            let before = monster.hp;
            monster.hurt(part, 20);
            assert_eq!(monster.hp, before - 30);
            assert_eq!(monster.foreleg_hp, RIGHT_FORELEG_HP);
            assert_eq!(monster.last_impact.unwrap().zone, HitZone::Head);
        }
        monster.hurt(Part::LeftForeleg, 20);
        assert_eq!(monster.foreleg_hp, RIGHT_FORELEG_HP);
        for health in [40, 20, 0] {
            let before = monster.hp;
            monster.hurt(Part::RightForeleg, 20);
            assert_eq!(monster.foreleg_hp, health);
            assert_eq!(monster.hp, before - 20);
            assert_eq!(monster.last_impact.unwrap().broke_foreleg, health == 0);
        }
        assert_eq!(monster.phase(1.0), MonsterPhase::Stagger);
        for _ in 0..STAGGER_TICKS {
            monster.advance(&arena, &hunter, DT);
        }
        assert_ne!(monster.phase(1.0), MonsterPhase::Stagger);
        let before = monster.hp;
        monster.hurt(Part::RightForeleg, 20);
        assert_eq!(monster.hp, before - 20);
        assert!(!monster.last_impact.unwrap().broke_foreleg);
        assert_ne!(monster.phase(1.0), MonsterPhase::Stagger);
    }

    #[test]
    fn breaking_the_foreleg_preserves_the_contact_pose_then_updates_model_hitbox_and_camera_together()
     {
        let arena = Arena::default();
        let hunter = still_hunter(Vec3::Z * 2.7);
        let mut monster = Monster::default();
        monster.place_for_drill(Vec3::ZERO, PI, 0);
        for _ in 0..TELL + 7 {
            monster.advance(&arena, &hunter, DT);
        }
        let old_leg = monster.volume(Part::RightForeleg);
        let old_head = monster.volume(Part::Head);
        assert_ne!(old_leg.previous_root.translation, old_leg.root.translation);
        monster.hurt(Part::RightForeleg, 60);
        assert!(monster.foreleg_broken());
        for alpha in [0.0, 0.45, 1.0] {
            assert_eq!(
                monster.volume(Part::RightForeleg).transform_at(alpha),
                old_leg.transform_at(alpha)
            );
            assert_eq!(
                monster.volume(Part::Head).transform_at(alpha),
                old_head.transform_at(alpha)
            );
        }
        monster.advance(&arena, &hunter, DT);
        let new_leg = monster.volume(Part::RightForeleg);
        let new_head = monster.volume(Part::Head);
        assert_eq!(new_leg.transform_at(0.0), old_leg.transform_at(1.0));
        assert_eq!(new_head.transform_at(0.0), old_head.transform_at(1.0));
        assert!(
            new_leg.transform_at(1.0).translation.y
                > old_leg.transform_at(1.0).translation.y + 0.10
        );
        assert!(
            new_head.transform_at(1.0).translation.y
                < old_head.transform_at(1.0).translation.y - 0.25
        );
        for alpha in [0.0, 0.25, 0.70, 1.0] {
            for (part, camera) in Part::CONTACT_ORDER
                .into_iter()
                .zip(monster.camera_obstacles(alpha))
            {
                let model_center = monster
                    .transform(alpha)
                    .transform_point(monster.part_local(part, alpha));
                let hitbox = monster.volume(part).transform_at(alpha);
                assert!(hitbox.translation.distance(model_center) < 0.00001);
                assert_eq!(camera.pose, hitbox);
                assert_eq!(camera.half_size, part.size() * 0.5);
            }
        }
    }

    #[test]
    fn the_first_lunge_after_the_break_is_shorter_and_has_a_longer_recovery() {
        let arena = Arena::default();
        let target = still_hunter(Vec3::Z * 3.0);
        let sideways = still_hunter(Vec3::new(-4.0, 0.0, 3.0));
        for broken in [false, true] {
            let mut monster = Monster::default();
            monster.place_for_drill(Vec3::ZERO, PI, 0);
            if broken {
                monster.hurt(Part::RightForeleg, RIGHT_FORELEG_HP);
                for _ in 0..STAGGER_TICKS {
                    monster.advance(&arena, &target, DT);
                }
            }
            for _ in 0..TELL {
                monster.advance(&arena, &target, DT);
            }
            for _ in TELL..BITE_END {
                monster.advance(&arena, &sideways, DT);
            }
            let expected_distance = if broken { 1.10 } else { 1.80 };
            assert!((monster.position().z - expected_distance).abs() < 0.002);
            let expected_recovery = if broken { 78 } else { 60 };
            for _ in 0..expected_recovery {
                monster.advance(&arena, &sideways, DT);
                assert_eq!(monster.phase(0.5), MonsterPhase::Recovery);
            }
            monster.advance(&arena, &sideways, DT);
            assert_eq!(monster.phase(0.5), MonsterPhase::Approach);
        }
    }
}
