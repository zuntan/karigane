//! Floor movement and camera settings, independent of rendering and input devices.

use bevy::prelude::*;

pub const ARENA_HALF_SIZE: f32 = 16.0;
pub const WALL_THICKNESS: f32 = 0.3;
pub const HUNTER_RADIUS: f32 = 0.35;
pub const WALK_SPEED: f32 = 3.0;
pub const RUN_SPEED: f32 = 6.0;
pub const START_POSITION: Vec3 = Vec3::new(0.0, 0.0, 5.0);
const CONTACT_MARGIN: f32 = 0.001;

#[derive(Clone, Copy)]
pub struct GroundCircle {
    pub center: Vec2,
    pub radius: f32,
}

impl GroundCircle {
    fn sweep(self, position: Vec2, delta: Vec2, radius: f32) -> Option<(f32, Vec2)> {
        let origin = position - self.center;
        let a = delta.length_squared();
        let b = origin.dot(delta);
        let c = origin.length_squared() - (self.radius + radius).powi(2);
        let discriminant = b * b - a * c;
        if b >= 0.0 || discriminant < 0.0 {
            return None;
        }
        let time = ((-b - discriminant.sqrt()) / a).max(0.0);
        (time <= 1.0).then(|| (time, (origin + delta * time).normalize_or_zero()))
    }
}

#[derive(Clone, Copy)]
pub struct CameraObstruction {
    pub pose: Transform,
    pub half_size: Vec3,
}

impl CameraObstruction {
    fn hit(self, origin: Vec3, delta: Vec3) -> Option<f32> {
        let inverse = self.pose.rotation.inverse();
        let local_origin = inverse * (origin - self.pose.translation);
        Obstacle::new(-self.half_size.xz(), self.half_size.xz())
            .with_height(-self.half_size.y, self.half_size.y)
            .camera_hit(local_origin, inverse * delta, 0.035)
    }
}

/// Axis-aligned volume used by the ground movement and the camera boom.
#[derive(Clone, Copy, Debug)]
pub struct Obstacle {
    pub min: Vec2,
    pub max: Vec2,
    bottom: f32,
    top: f32,
}

impl Obstacle {
    pub const fn new(min: Vec2, max: Vec2) -> Self {
        Self {
            min,
            max,
            bottom: 0.0,
            top: 2.0,
        }
    }

    pub const fn with_height(mut self, bottom: f32, top: f32) -> Self {
        self.bottom = bottom;
        self.top = top;
        self
    }

    fn expanded(self, radius: f32) -> Self {
        Self::new(
            self.min - Vec2::splat(radius),
            self.max + Vec2::splat(radius),
        )
    }

    fn camera_hit(self, origin: Vec3, delta: Vec3, padding: f32) -> Option<f32> {
        let padding = Vec3::splat(padding);
        let min = Vec3::new(self.min.x, self.bottom, self.min.y) - padding;
        let max = Vec3::new(self.max.x, self.top, self.max.y) + padding;
        let mut enter: f32 = 0.0;
        let mut leave: f32 = 1.0;
        for axis in 0..3 {
            if delta[axis].abs() < 1e-7 {
                if origin[axis] < min[axis] || origin[axis] > max[axis] {
                    return None;
                }
                continue;
            }
            let a = (min[axis] - origin[axis]) / delta[axis];
            let b = (max[axis] - origin[axis]) / delta[axis];
            enter = enter.max(a.min(b));
            leave = leave.min(a.max(b));
            if enter > leave {
                return None;
            }
        }
        Some(enter)
    }

    /// Sweep a point through a box. Tangential contact permits sliding.
    fn sweep(self, position: Vec2, delta: Vec2) -> Option<(f32, Vec2)> {
        let mut enter = f32::NEG_INFINITY;
        let mut leave = f32::INFINITY;
        let mut normal = Vec2::ZERO;
        for axis in 0..2 {
            if delta[axis].abs() < 1e-7 {
                if position[axis] <= self.min[axis] || position[axis] >= self.max[axis] {
                    return None;
                }
                continue;
            }
            let first = (self.min[axis] - position[axis]) / delta[axis];
            let last = (self.max[axis] - position[axis]) / delta[axis];
            let near = first.min(last);
            let far = first.max(last);
            if near > enter {
                enter = near;
                normal = Vec2::ZERO;
                normal[axis] = -delta[axis].signum();
            }
            leave = leave.min(far);
        }
        if (0.0..=1.0).contains(&enter) && enter < leave {
            Some((enter, normal))
        } else {
            None
        }
    }
}

#[derive(Resource)]
pub struct Arena {
    pub obstacles: Vec<Obstacle>,
}

impl Default for Arena {
    fn default() -> Self {
        let edge = ARENA_HALF_SIZE - WALL_THICKNESS * 0.5;
        let walls = [
            Obstacle::new(Vec2::new(-1000.0, -1000.0), Vec2::new(-edge, 1000.0))
                .with_height(0.0, 0.5),
            Obstacle::new(Vec2::new(edge, -1000.0), Vec2::new(1000.0, 1000.0))
                .with_height(0.0, 0.5),
            Obstacle::new(Vec2::new(-1000.0, -1000.0), Vec2::new(1000.0, -edge))
                .with_height(0.0, 0.5),
            Obstacle::new(Vec2::new(-1000.0, edge), Vec2::new(1000.0, 1000.0))
                .with_height(0.0, 0.5),
        ];
        Self {
            obstacles: walls.into(),
        }
    }
}

impl Arena {
    pub fn move_and_slide(
        &self,
        position: Vec2,
        delta: Vec2,
        radius: f32,
        actor: Option<GroundCircle>,
    ) -> Vec2 {
        let mut position = position;
        let mut remaining = delta;
        // The extra iteration accommodates one actor contact in a wall corner.
        for _ in 0..4 {
            if remaining.length_squared() < 1e-12 {
                break;
            }
            let hit = self
                .obstacles
                .iter()
                .filter_map(|obstacle| obstacle.expanded(radius).sweep(position, remaining))
                .chain(actor.and_then(|actor| actor.sweep(position, remaining, radius)))
                .min_by(|a, b| a.0.total_cmp(&b.0));
            let Some((time, normal)) = hit else {
                position += remaining;
                break;
            };
            position += remaining * time + normal * CONTACT_MARGIN;
            remaining *= 1.0 - time;
            remaining -= normal * remaining.dot(normal).min(0.0);
        }
        position
    }
}

#[derive(Default, Clone, Copy)]
pub struct MoveIntent {
    /// x: right, y: forward, both relative to the hunter's facing.
    pub direction: Vec2,
    pub running: bool,
}

#[derive(Resource)]
pub struct HunterState {
    pub position: Vec3,
    pub previous_position: Vec3,
    pub yaw: f32,
    pub previous_yaw: f32,
    pub speed: f32,
}

impl Default for HunterState {
    fn default() -> Self {
        Self {
            position: START_POSITION,
            previous_position: START_POSITION,
            yaw: 0.0,
            previous_yaw: 0.0,
            speed: 0.0,
        }
    }
}

impl HunterState {
    pub fn begin_step(&mut self, yaw_delta: f32) {
        self.previous_position = self.position;
        self.previous_yaw = self.yaw;
        self.yaw = (self.yaw + yaw_delta).rem_euclid(std::f32::consts::TAU);
    }

    pub fn world_direction(&self, local: Vec2) -> Vec3 {
        Quat::from_rotation_y(self.yaw) * Vec3::new(local.x, 0.0, -local.y)
    }

    pub fn walk(&mut self, input: MoveIntent, arena: &Arena, actor: Option<GroundCircle>, dt: f32) {
        let heading = self.world_direction(input.direction.clamp_length_max(1.0));
        let speed = if input.running { RUN_SPEED } else { WALK_SPEED };
        self.displace(heading * speed * dt, arena, actor, dt);
    }

    pub fn displace(&mut self, delta: Vec3, arena: &Arena, actor: Option<GroundCircle>, dt: f32) {
        let next = arena.move_and_slide(self.position.xz(), delta.xz(), HUNTER_RADIUS, actor);
        // The current flat arena has no jumping or slopes: the feet stay on y=0.
        self.position = Vec3::new(next.x, 0.0, next.y);
        self.speed = if dt > 0.0 {
            self.position.distance(self.previous_position) / dt
        } else {
            0.0
        };
    }

    pub fn visual_transform(&self, alpha: f32) -> Transform {
        Transform::from_translation(self.previous_position.lerp(self.position, alpha))
            .with_rotation(
                Quat::from_rotation_y(self.previous_yaw)
                    .slerp(Quat::from_rotation_y(self.yaw), alpha),
            )
    }
}

#[derive(Resource, Clone)]
pub struct CameraRig {
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
}

impl Default for CameraRig {
    fn default() -> Self {
        Self {
            yaw: 0.55,
            pitch: 0.48,
            distance: 9.0,
        }
    }
}

impl CameraRig {
    pub fn adjust(&mut self, yaw: f32, pitch: f32, zoom: f32) {
        self.yaw = (self.yaw + yaw).rem_euclid(std::f32::consts::TAU);
        self.pitch = (self.pitch + pitch).clamp(0.2, 1.15);
        self.distance = (self.distance - zoom).clamp(4.0, 14.0);
    }

    pub fn transform(
        &self,
        hunter_position: Vec3,
        arena: &Arena,
        actors: impl IntoIterator<Item = CameraObstruction>,
    ) -> Transform {
        let target = hunter_position + Vec3::Y * 1.1;
        let horizontal = self.distance * self.pitch.cos();
        let desired = target
            + Vec3::new(
                self.yaw.sin() * horizontal,
                self.distance * self.pitch.sin(),
                self.yaw.cos() * horizontal,
            );
        // Keep the camera above the floor and inside the boundary markers.
        let edge = ARENA_HALF_SIZE - WALL_THICKNESS;
        let position = Vec3::new(
            desired.x.clamp(-edge, edge),
            desired.y.max(0.65),
            desired.z.clamp(-edge, edge),
        );
        let boom = position - target;
        let fraction = arena
            .obstacles
            .iter()
            .filter_map(|obstacle| obstacle.camera_hit(target, boom, 0.15))
            .chain(
                actors
                    .into_iter()
                    .filter_map(|obstacle| obstacle.hit(target, boom)),
            )
            .min_by(f32::total_cmp)
            .unwrap_or(1.0);
        Transform::from_translation(target + boom * fraction).looking_at(target, Vec3::Y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty_arena() -> Arena {
        Arena { obstacles: vec![] }
    }

    fn input(direction: Vec2) -> MoveIntent {
        MoveIntent {
            direction,
            ..default()
        }
    }

    fn step(hunter: &mut HunterState, input: MoveIntent, arena: &Arena, dt: f32) {
        hunter.begin_step(0.0);
        hunter.walk(input, arena, None, dt);
    }

    fn assert_near(a: Vec3, b: Vec3) {
        assert!(a.distance(b) < 0.002, "{a:?} != {b:?}");
    }

    #[test]
    fn diagonal_does_not_move_faster_and_run_is_twice_walk() {
        let mut forward = HunterState::default();
        let mut diagonal = HunterState::default();
        let mut running = HunterState::default();
        step(&mut forward, input(Vec2::Y), &empty_arena(), 1.0);
        step(&mut diagonal, input(Vec2::ONE), &empty_arena(), 1.0);
        step(
            &mut running,
            MoveIntent {
                running: true,
                ..input(Vec2::Y)
            },
            &empty_arena(),
            1.0,
        );
        assert!((forward.position.distance(START_POSITION) - 3.0).abs() < 0.001);
        assert!((diagonal.position.distance(START_POSITION) - 3.0).abs() < 0.001);
        assert!((running.position.distance(START_POSITION) - 6.0).abs() < 0.001);
    }

    #[test]
    fn strafing_and_backpedaling_keep_facing_and_release_stops_immediately() {
        let mut state = HunterState::default();
        state.begin_step(std::f32::consts::FRAC_PI_2);
        step(&mut state, input(-Vec2::Y), &empty_arena(), 1.0);
        assert_near(state.position, START_POSITION + Vec3::X * WALK_SPEED);
        step(&mut state, input(Vec2::X), &empty_arena(), 1.0);
        assert_near(
            state.position,
            START_POSITION + (Vec3::X - Vec3::Z) * WALK_SPEED,
        );
        assert_near(Quat::from_rotation_y(state.yaw) * Vec3::NEG_Z, Vec3::NEG_X);
        let stopped_at = state.position;
        step(&mut state, MoveIntent::default(), &empty_arena(), 1.0);
        assert_near(state.position, stopped_at);
        assert_eq!(state.speed, 0.0);
    }

    #[test]
    fn fixed_time_steps_produce_the_same_free_movement() {
        let mut once = HunterState::default();
        let mut many = HunterState::default();
        step(&mut once, input(Vec2::new(0.6, 0.8)), &empty_arena(), 1.0);
        for _ in 0..60 {
            step(
                &mut many,
                input(Vec2::new(0.6, 0.8)),
                &empty_arena(),
                1.0 / 60.0,
            );
        }
        assert_near(once.position, many.position);
        assert_eq!(many.position.y, 0.0);
    }

    #[test]
    fn fast_motion_cannot_tunnel_through_monster_or_boundary() {
        let arena = Arena::default();
        let blocker = GroundCircle {
            center: Vec2::ZERO,
            radius: 1.25,
        };
        let end = arena.move_and_slide(
            Vec2::new(0.0, 5.0),
            Vec2::new(0.0, -60.0),
            HUNTER_RADIUS,
            Some(blocker),
        );
        assert!((end.y - 1.601).abs() < 0.002);
        let end = arena.move_and_slide(
            Vec2::new(4.0, 5.0),
            Vec2::new(100.0, 100.0),
            HUNTER_RADIUS,
            None,
        );
        let limit = ARENA_HALF_SIZE - WALL_THICKNESS * 0.5 - HUNTER_RADIUS;
        assert!(end.x <= limit && end.y <= limit);
        assert!(end.x > limit - 0.01 && end.y > limit - 0.01);
    }

    #[test]
    fn diagonal_collision_slides_and_allows_moving_away() {
        let arena = Arena {
            obstacles: vec![Obstacle::new(Vec2::new(1.0, -100.0), Vec2::new(2.0, 100.0))],
        };
        let stopped = arena.move_and_slide(Vec2::ZERO, Vec2::new(4.0, 3.0), HUNTER_RADIUS, None);
        assert!((stopped.x - 0.649).abs() < 0.002);
        assert!((stopped.y - 3.0).abs() < 0.002);
        let away = arena.move_and_slide(stopped, Vec2::new(-1.0, 0.0), HUNTER_RADIUS, None);
        assert!((away.x - (stopped.x - 1.0)).abs() < 0.002);
    }

    #[test]
    fn camera_limits_prevent_flipping_and_keep_it_inside_arena() {
        let mut rig = CameraRig::default();
        rig.adjust(1000.0, 1000.0, -1000.0);
        assert_eq!(rig.pitch, 1.15);
        assert_eq!(rig.distance, 14.0);
        assert!((0.0..std::f32::consts::TAU).contains(&rig.yaw));
        rig.adjust(0.0, -1000.0, 1000.0);
        assert_eq!(rig.pitch, 0.2);
        assert_eq!(rig.distance, 4.0);
        let pose = rig.transform(Vec3::new(15.5, 0.0, 15.5), &Arena::default(), None);
        assert!(pose.translation.y > 0.65);
        assert!(pose.translation.x.abs() <= 15.7 && pose.translation.z.abs() <= 15.7);
        let direction = (Vec3::new(15.5, 1.1, 15.5) - pose.translation).normalize();
        assert_near(*pose.forward(), direction);
    }

    #[test]
    fn camera_stops_before_obstacle_but_can_look_over_it() {
        let arena = Arena {
            obstacles: vec![
                Obstacle::new(Vec2::new(-2.0, 3.0), Vec2::new(2.0, 4.0)).with_height(0.0, 3.0),
            ],
        };
        let mut rig = CameraRig {
            yaw: 0.0,
            pitch: 0.2,
            distance: 9.0,
        };
        let blocked = rig.transform(Vec3::ZERO, &arena, None);
        assert!(blocked.translation.z < 3.0);
        assert!(blocked.translation.is_finite());
        rig.pitch = 1.15;
        let above = rig.transform(Vec3::ZERO, &arena, None);
        assert!(above.translation.y > 8.0);
    }
}
