//! Samples device input before Bevy runs the fixed-step simulation.

use bevy::{
    ecs::system::SystemParam,
    input::{
        InputSystems,
        mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollPixelsPerLine},
    },
    prelude::*,
    window::{PrimaryWindow, WindowFocused},
};

use crate::{
    combat::{ActionIntent, ActionRequest, Combat, FIXED_HZ, advance_encounter},
    locomotion::{Arena, CameraRig, HunterState, MoveIntent},
    monster::Monster,
};

pub struct ControllerPlugin;

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct ControllerStep;

#[derive(Resource, Default)]
pub struct Controls {
    pub movement: MoveIntent,
    pub request: Option<ActionRequest>,
    pub turn: f32,
    reset: bool,
}

#[derive(Resource, Default)]
pub struct ShowHitboxes(pub bool);

#[derive(SystemParam)]
struct Devices<'w> {
    keys: Res<'w, ButtonInput<KeyCode>>,
    mouse: Res<'w, ButtonInput<MouseButton>>,
    motion: Res<'w, AccumulatedMouseMotion>,
    scroll: Res<'w, AccumulatedMouseScroll>,
    scroll_ratio: Res<'w, MouseScrollPixelsPerLine>,
}

impl Plugin for ControllerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Arena>()
            .init_resource::<HunterState>()
            .init_resource::<Combat>()
            .init_resource::<Monster>()
            .init_resource::<Controls>()
            .init_resource::<CameraRig>()
            .init_resource::<ShowHitboxes>()
            .insert_resource(Time::<Fixed>::from_hz(FIXED_HZ))
            .add_systems(PreUpdate, read_controls.after(InputSystems))
            .add_systems(FixedUpdate, simulate.in_set(ControllerStep));
    }
}

fn read_controls(
    time: Res<Time>,
    devices: Devices,
    window: Single<(Entity, &Window), With<PrimaryWindow>>,
    mut focus_events: MessageReader<WindowFocused>,
    mut input: ResMut<Controls>,
    mut rig: ResMut<CameraRig>,
    mut show_hitboxes: ResMut<ShowHitboxes>,
) {
    let (entity, window) = *window;
    let lost_focus = focus_events
        .read()
        .filter(|event| event.window == entity && !event.focused)
        .last()
        .is_some();
    if lost_focus || !window.focused {
        *input = Controls::default();
        return;
    }
    let keys = &devices.keys;
    if keys.just_pressed(KeyCode::F1) {
        show_hitboxes.0 = !show_hitboxes.0;
    }
    if keys.just_pressed(KeyCode::KeyR) {
        *input = Controls {
            reset: true,
            ..default()
        };
    }
    if input.reset {
        return;
    }
    let axis = |positive, negative| {
        u8::from(keys.pressed(positive)) as f32 - u8::from(keys.pressed(negative)) as f32
    };
    let dt = time.delta_secs().min(0.1);
    let camera_yaw = -axis(KeyCode::ArrowRight, KeyCode::ArrowLeft) * 1.7 * dt;
    let mut pitch = axis(KeyCode::ArrowDown, KeyCode::ArrowUp) * 1.2 * dt;
    let mut body_yaw = 0.0;
    if devices.mouse.pressed(MouseButton::Right) {
        body_yaw = -devices.motion.delta.x * 0.004;
        pitch += devices.motion.delta.y * 0.004;
    }
    rig.adjust(
        camera_yaw + body_yaw,
        pitch,
        devices.scroll.to_lines(&devices.scroll_ratio).delta.y * 0.7,
    );
    input.turn += body_yaw;
    input.movement = MoveIntent {
        direction: Vec2::new(
            axis(KeyCode::KeyD, KeyCode::KeyA),
            axis(KeyCode::KeyW, KeyCode::KeyS),
        ),
        running: keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight),
    };

    // One action can start per tick. Keep the first request through frames with no
    // fixed update, and let an attack take precedence when both arrive together.
    let request = if devices.mouse.just_pressed(MouseButton::Left) {
        Some(ActionRequest::Attack)
    } else if keys.just_pressed(KeyCode::Space) {
        Some(ActionRequest::Dodge(input.movement.direction))
    } else {
        None
    };
    input.request = input.request.or(request);
}

pub fn simulate(
    time: Res<Time<Fixed>>,
    arena: Res<Arena>,
    mut input: ResMut<Controls>,
    mut hunter: ResMut<HunterState>,
    mut combat: ResMut<Combat>,
    mut rig: ResMut<CameraRig>,
    mut monster: ResMut<Monster>,
) {
    if input.reset {
        *input = Controls::default();
        *hunter = HunterState::default();
        *combat = Combat::default();
        *monster = Monster::default();
        *rig = CameraRig::default();
        return;
    }
    // Taking the request even when busy keeps it from starting a later action.
    let intent = ActionIntent {
        movement: input.movement,
        request: input.request.take(),
        turn: std::mem::take(&mut input.turn),
    };
    advance_encounter(
        &mut hunter,
        &mut combat,
        &mut monster,
        &arena,
        intent,
        time.delta_secs(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::{
        input::{
            ButtonState, InputPlugin,
            keyboard::{Key, KeyboardInput},
            mouse::{MouseButtonInput, MouseMotion},
        },
        time::{TimePlugin, TimeUpdateStrategy},
    };

    use crate::{combat::Phase, locomotion::START_POSITION};

    struct TestApp {
        app: App,
        window: Entity,
    }

    impl TestApp {
        fn new() -> Self {
            let mut app = App::new();
            app.add_plugins((TimePlugin, InputPlugin, ControllerPlugin))
                .add_message::<WindowFocused>()
                .insert_resource(TimeUpdateStrategy::FixedTimesteps(0));
            let window = app
                .world_mut()
                .spawn((Window::default(), PrimaryWindow))
                .id();
            app.update();
            Self { app, window }
        }

        fn frame(&mut self, steps: u32) {
            self.app
                .insert_resource(TimeUpdateStrategy::FixedTimesteps(steps))
                .update();
        }

        fn key(&mut self, key_code: KeyCode, state: ButtonState) {
            self.app.world_mut().write_message(KeyboardInput {
                key_code,
                logical_key: Key::Space,
                state,
                text: None,
                repeat: false,
                window: self.window,
            });
        }

        fn mouse(&mut self, button: MouseButton, state: ButtonState) {
            self.app.world_mut().write_message(MouseButtonInput {
                button,
                state,
                window: self.window,
            });
        }

        fn click(&mut self) {
            self.mouse(MouseButton::Left, ButtonState::Pressed);
            self.mouse(MouseButton::Left, ButtonState::Released);
        }

        fn state<T: Resource>(&self) -> &T {
            self.app.world().resource::<T>()
        }
    }

    #[test]
    fn click_survives_zero_fixed_updates_and_is_consumed_once() {
        let mut test = TestApp::new();
        test.click();
        test.frame(0);
        assert!(test.state::<Combat>().is_ready());
        test.frame(0);
        assert_eq!(
            test.state::<Controls>().request,
            Some(ActionRequest::Attack)
        );
        test.frame(3);
        assert_eq!(test.state::<Combat>().frame(1.0).phase, Phase::Windup);
        assert!((test.state::<Combat>().frame(1.0).ticks_left - 21.0).abs() < 0.001);
        assert_eq!(test.state::<Controls>().request, None);
        for _ in 0..6 {
            test.frame(10);
        }
        assert!(test.state::<Combat>().is_ready());
    }

    #[test]
    fn action_requests_during_the_last_busy_tick_do_not_start_on_the_next_tick() {
        let mut test = TestApp::new();
        test.click();
        for steps in [10, 10, 10, 10, 10, 9] {
            test.frame(steps);
        }
        assert_eq!(test.state::<Combat>().frame(1.0).phase, Phase::Recovery);
        test.key(KeyCode::Space, ButtonState::Pressed);
        test.frame(0);
        test.click();
        test.frame(4);
        assert!(test.state::<Combat>().is_ready());
        assert!(
            test.state::<HunterState>()
                .position
                .distance(START_POSITION - Vec3::Z * 0.75)
                < 0.002
        );
    }

    #[test]
    fn dodge_keeps_the_direction_sampled_with_the_press() {
        let mut test = TestApp::new();
        test.key(KeyCode::KeyD, ButtonState::Pressed);
        test.key(KeyCode::Space, ButtonState::Pressed);
        test.frame(0);
        test.key(KeyCode::KeyD, ButtonState::Released);
        test.key(KeyCode::KeyS, ButtonState::Pressed);
        test.frame(0);
        test.frame(12);
        assert_eq!(test.state::<Combat>().frame(1.0).phase, Phase::Dodge);
        assert!(
            test.state::<HunterState>()
                .position
                .distance(START_POSITION + Vec3::X * 1.45)
                < 0.002
        );
        test.frame(9);
        assert!(test.state::<Combat>().is_ready());
        test.frame(1);
        assert!(test.state::<Combat>().is_ready());
        assert!(test.state::<HunterState>().position.z > START_POSITION.z);
    }

    #[test]
    fn arrows_turn_only_the_camera_and_right_drag_turns_both_once() {
        let mut test = TestApp::new();
        test.key(KeyCode::ArrowLeft, ButtonState::Pressed);
        test.frame(2);
        assert!(test.state::<CameraRig>().yaw > CameraRig::default().yaw);
        assert_eq!(test.state::<HunterState>().yaw, 0.0);
        test.key(KeyCode::ArrowLeft, ButtonState::Released);
        let before = test.state::<CameraRig>().yaw;
        test.mouse(MouseButton::Right, ButtonState::Pressed);
        test.app.world_mut().write_message(MouseMotion {
            delta: Vec2::new(-100.0, 0.0),
        });
        test.frame(0);
        assert!((test.state::<CameraRig>().yaw - before - 0.4).abs() < 0.001);
        assert_eq!(test.state::<HunterState>().yaw, 0.0);
        test.frame(4);
        assert!((test.state::<HunterState>().yaw - 0.4).abs() < 0.001);
    }

    #[test]
    fn focus_loss_clears_held_and_pending_controls_even_if_focus_returns_in_the_frame() {
        let mut test = TestApp::new();
        test.click();
        test.key(KeyCode::KeyW, ButtonState::Pressed);
        test.key(KeyCode::ShiftLeft, ButtonState::Pressed);
        test.mouse(MouseButton::Right, ButtonState::Pressed);
        test.app.world_mut().write_message(MouseMotion {
            delta: Vec2::new(-100.0, 0.0),
        });
        test.frame(0);
        let input = test.state::<Controls>();
        assert_eq!(input.movement.direction, Vec2::Y);
        assert!(input.movement.running);
        assert_ne!(input.turn, 0.0);
        let window = test.window;
        for focused in [false, true] {
            test.app
                .world_mut()
                .write_message(WindowFocused { window, focused });
        }
        test.frame(3);
        let input = test.state::<Controls>();
        assert_eq!(input.movement.direction, Vec2::ZERO);
        assert!(!input.movement.running);
        assert_eq!(input.request, None);
        assert_eq!(input.turn, 0.0);
        assert_eq!(test.state::<HunterState>().position, START_POSITION);
        assert_eq!(test.state::<HunterState>().yaw, 0.0);
        assert!(test.state::<Combat>().is_ready());
    }

    #[test]
    fn reset_clears_the_actor_camera_active_swing_pending_action_and_hit_history() {
        let mut test = TestApp::new();
        test.app
            .world_mut()
            .resource_mut::<HunterState>()
            .position
            .z = 1.50;
        test.app
            .world_mut()
            .resource_mut::<CameraRig>()
            .adjust(1.0, 0.5, 3.0);
        test.click();
        for steps in [10, 10, 10, 5] {
            test.frame(steps);
        }
        assert_eq!(test.state::<Combat>().hits, 1);
        assert_eq!(test.state::<Combat>().frame(1.0).phase, Phase::Swing);
        test.key(KeyCode::Space, ButtonState::Pressed);
        test.frame(0);
        test.key(KeyCode::KeyR, ButtonState::Pressed);
        test.frame(0);
        test.frame(3);
        let hunter = test.state::<HunterState>();
        assert_eq!(hunter.position, START_POSITION);
        assert_eq!(hunter.previous_position, hunter.position);
        let camera = test.state::<CameraRig>();
        let defaults = CameraRig::default();
        assert_eq!(
            (camera.yaw, camera.pitch, camera.distance),
            (defaults.yaw, defaults.pitch, defaults.distance)
        );
        let combat = test.state::<Combat>();
        assert!(combat.is_ready());
        assert_eq!(combat.hits, 0);
        assert_eq!(combat.last_swing, None);
        let monster = test.state::<Monster>();
        assert_eq!(monster.hp, crate::monster::MONSTER_HP);
        assert_eq!(monster.position(), Monster::default().position());
        assert!(
            crate::monster::Part::CONTACT_ORDER
                .into_iter()
                .all(|part| !monster.flashing(part))
        );
        assert_eq!(test.state::<Controls>().request, None);
    }

    #[test]
    fn reset_restarts_an_encounter_after_defeat() {
        let mut test = TestApp::new();
        test.app.world_mut().resource_mut::<Combat>().hp = 0;
        test.app
            .world_mut()
            .resource_mut::<Monster>()
            .hurt(crate::monster::Part::Head, 60);
        let before = test.state::<Monster>().position();
        test.frame(5);
        assert_eq!(test.state::<Monster>().position(), before);
        test.key(KeyCode::KeyR, ButtonState::Pressed);
        test.frame(1);
        assert_eq!(test.state::<Combat>().hp, crate::combat::HUNTER_HP);
        assert_eq!(test.state::<Monster>().hp, crate::monster::MONSTER_HP);
        assert_eq!(
            test.state::<Monster>().phase(1.0),
            crate::monster::MonsterPhase::Waiting
        );
        assert_eq!(test.state::<HunterState>().position, START_POSITION);
    }

    #[test]
    fn reset_restores_a_staggered_monsters_leg_hit_history_and_every_pose() {
        use crate::monster::{MONSTER_HP, MonsterPhase, Part, RIGHT_FORELEG_HP};

        let mut test = TestApp::new();
        test.app
            .world_mut()
            .resource_mut::<Monster>()
            .hurt(Part::RightForeleg, RIGHT_FORELEG_HP);
        test.frame(5);
        let broken = test.state::<Monster>();
        let fresh = Monster::default();
        assert!(broken.foreleg_broken());
        assert_eq!(broken.phase(1.0), MonsterPhase::Stagger);
        assert_ne!(
            broken.part_local(Part::RightForeleg, 1.0),
            fresh.part_local(Part::RightForeleg, 1.0)
        );
        test.key(KeyCode::KeyR, ButtonState::Pressed);
        test.frame(1);
        let reset = test.state::<Monster>();
        assert_eq!(reset.hp, MONSTER_HP);
        assert_eq!(reset.foreleg_hp, RIGHT_FORELEG_HP);
        assert_eq!(reset.last_impact, None);
        assert_eq!(reset.phase(1.0), MonsterPhase::Waiting);
        for part in Part::CONTACT_ORDER {
            assert!(!reset.flashing(part));
            for alpha in [0.0, 0.5, 1.0] {
                assert_eq!(
                    reset.volume(part).transform_at(alpha),
                    fresh.volume(part).transform_at(alpha)
                );
            }
        }
    }

    #[test]
    fn reset_cancels_an_open_bite_window_and_restores_the_initial_stance() {
        let mut test = TestApp::new();
        test.app.world_mut().resource_mut::<HunterState>().position = Vec3::Z * 3.0;
        test.app
            .world_mut()
            .resource_mut::<Monster>()
            .place_for_drill(Vec3::ZERO, std::f32::consts::PI, 0);
        for steps in [10, 10, 10, 7] {
            test.frame(steps);
        }
        assert_eq!(
            test.state::<Monster>().phase(0.5),
            crate::monster::MonsterPhase::Bite
        );
        test.key(KeyCode::KeyR, ButtonState::Pressed);
        test.frame(1);
        assert_eq!(
            test.state::<Monster>().phase(0.5),
            crate::monster::MonsterPhase::Waiting
        );
        assert_eq!(
            test.state::<Monster>().position(),
            Monster::default().position()
        );
        assert_eq!(test.state::<Combat>().hp, crate::combat::HUNTER_HP);
        assert_eq!(test.state::<HunterState>().position, START_POSITION);
    }
}
