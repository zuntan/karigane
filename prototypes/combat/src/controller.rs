//! Device input and presentation bridge for the fixed-step movement model.

use bevy::{
    ecs::system::SystemParam,
    input::{
        InputSystems,
        mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollPixelsPerLine},
    },
    prelude::*,
    text::FontSize,
    window::PrimaryWindow,
};

use crate::locomotion::{Arena, CameraRig, HunterState, MoveIntent};

pub struct MovementPlugin;

#[derive(Component)]
pub struct HunterVisual;

#[derive(Component)]
pub struct FollowCamera;

#[derive(Component)]
struct MovementHud;

#[derive(SystemParam)]
pub struct DeviceInput<'w> {
    keys: Res<'w, ButtonInput<KeyCode>>,
    mouse: Res<'w, ButtonInput<MouseButton>>,
    motion: Res<'w, AccumulatedMouseMotion>,
    scroll: Res<'w, AccumulatedMouseScroll>,
    scroll_ratio: Res<'w, MouseScrollPixelsPerLine>,
}

impl Plugin for MovementPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Arena>()
            .init_resource::<HunterState>()
            .init_resource::<MoveIntent>()
            .init_resource::<CameraRig>()
            .insert_resource(Time::<Fixed>::from_hz(60.0))
            .add_systems(Startup, setup_hud)
            .add_systems(PreUpdate, read_controls.after(InputSystems))
            .add_systems(FixedUpdate, simulate_movement)
            .add_systems(Update, (present_movement, update_hud));
    }
}

// Read once per display frame; fixed updates can consume the same held intent.
pub fn read_controls(
    time: Res<Time>,
    devices: DeviceInput,
    window: Single<&Window, With<PrimaryWindow>>,
    mut intent: ResMut<MoveIntent>,
    mut state: ResMut<HunterState>,
    mut rig: ResMut<CameraRig>,
) {
    let keys = &devices.keys;
    *intent = MoveIntent::default();
    // Losing focus must never leave the player walking or the camera turning.
    if !window.focused {
        return;
    }
    if keys.just_pressed(KeyCode::KeyR) {
        *state = HunterState::default();
        *rig = CameraRig::default();
        return;
    }
    let axis = |positive, negative| {
        u8::from(keys.pressed(positive)) as f32 - u8::from(keys.pressed(negative)) as f32
    };
    let dt = time.delta_secs().min(0.1);
    let mut yaw = -axis(KeyCode::ArrowRight, KeyCode::ArrowLeft) * 1.7 * dt;
    let mut pitch = axis(KeyCode::ArrowDown, KeyCode::ArrowUp) * 1.2 * dt;
    if devices.mouse.pressed(MouseButton::Right) {
        yaw -= devices.motion.delta.x * 0.004;
        pitch += devices.motion.delta.y * 0.004;
    }
    rig.adjust(
        yaw,
        pitch,
        devices.scroll.to_lines(&devices.scroll_ratio).delta.y * 0.7,
    );
    *intent = MoveIntent {
        direction: Vec2::new(
            axis(KeyCode::KeyD, KeyCode::KeyA),
            axis(KeyCode::KeyW, KeyCode::KeyS),
        ),
        running: keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight),
        camera_yaw: rig.yaw,
    };
}

fn simulate_movement(
    time: Res<Time<Fixed>>,
    intent: Res<MoveIntent>,
    arena: Res<Arena>,
    mut hunter: ResMut<HunterState>,
) {
    hunter.advance(*intent, &arena, time.delta_secs());
}

fn present_movement(
    time: Res<Time<Fixed>>,
    hunter: Res<HunterState>,
    rig: Res<CameraRig>,
    arena: Res<Arena>,
    mut visual: Single<&mut Transform, (With<HunterVisual>, Without<FollowCamera>)>,
    mut camera: Single<&mut Transform, (With<FollowCamera>, Without<HunterVisual>)>,
) {
    let pose = hunter.visual_transform(time.overstep_fraction());
    **visual = pose;
    **camera = rig.transform(pose.translation, &arena);
}

fn setup_hud(mut commands: Commands) {
    commands.spawn((
        Text::new("WASD  Move    Shift  Run\nRight drag / Arrows  Look    Wheel  Zoom\nR  Reset    Esc  Quit"),
        TextFont { font_size: FontSize::Px(19.0), ..default() },
        TextColor(Color::srgb(0.94, 0.96, 0.98)),
        BackgroundColor(Color::srgba(0.035, 0.05, 0.065, 0.88)),
        Node {
            position_type: PositionType::Absolute,
            top: px(16),
            left: px(16),
            padding: UiRect::all(px(12)),
            ..default()
        },
    ));
    commands.spawn((
        MovementHud,
        Text::default(),
        TextFont {
            font_size: FontSize::Px(18.0),
            ..default()
        },
        TextColor(Color::WHITE),
        BackgroundColor(Color::srgba(0.035, 0.05, 0.065, 0.88)),
        Node {
            position_type: PositionType::Absolute,
            bottom: px(16),
            left: px(16),
            padding: UiRect::all(px(12)),
            ..default()
        },
    ));
}

fn update_hud(
    hunter: Res<HunterState>,
    input: Res<MoveIntent>,
    mut text: Single<&mut Text, With<MovementHud>>,
) {
    let action = if hunter.speed < 0.05 {
        "IDLE"
    } else if input.running {
        "RUN"
    } else {
        "WALK"
    };
    text.0 = format!(
        "{action}   {:.1} m/s   |   X {:+.1}  Z {:+.1}",
        hunter.speed, hunter.position.x, hunter.position.z
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn control_app() -> App {
        let mut app = App::new();
        app.insert_resource(Time::<()>::default())
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<AccumulatedMouseMotion>()
            .init_resource::<AccumulatedMouseScroll>()
            .init_resource::<MouseScrollPixelsPerLine>()
            .init_resource::<MoveIntent>()
            .init_resource::<HunterState>()
            .init_resource::<CameraRig>()
            .add_systems(Update, read_controls);
        app.world_mut().spawn((Window::default(), PrimaryWindow));
        app
    }

    #[test]
    fn keyboard_intent_is_cleared_when_window_loses_focus() {
        let mut app = control_app();
        {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.press(KeyCode::KeyW);
            keys.press(KeyCode::KeyD);
            keys.press(KeyCode::ShiftLeft);
        }
        app.update();
        let intent = *app.world().resource::<MoveIntent>();
        assert_eq!(intent.direction, Vec2::ONE);
        assert!(intent.running);
        let world = app.world_mut();
        let mut windows = world.query::<&mut Window>();
        windows.single_mut(world).unwrap().focused = false;
        app.update();
        assert_eq!(app.world().resource::<MoveIntent>().direction, Vec2::ZERO);
        assert!(!app.world().resource::<MoveIntent>().running);
    }

    #[test]
    fn reset_key_restores_actor_and_camera_together() {
        let mut app = control_app();
        app.world_mut().resource_mut::<HunterState>().position = Vec3::new(12.0, 0.0, 12.0);
        app.world_mut()
            .resource_mut::<CameraRig>()
            .adjust(1.0, 0.5, 3.0);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyR);
        app.update();
        let state = app.world().resource::<HunterState>();
        assert_eq!(state.position, crate::locomotion::START_POSITION);
        assert_eq!(state.previous_position, state.position);
        let rig = app.world().resource::<CameraRig>();
        let defaults = CameraRig::default();
        assert_eq!(
            (rig.yaw, rig.pitch, rig.distance),
            (defaults.yaw, defaults.pitch, defaults.distance)
        );
        assert_eq!(app.world().resource::<MoveIntent>().direction, Vec2::ZERO);
    }
}
