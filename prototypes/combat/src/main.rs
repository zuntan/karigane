//! Movement practice in a small arena, before adding combat.

mod controller;
mod locomotion;

use bevy::{
    app::AppExit,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
};

use controller::{FollowCamera, HunterVisual, MovementPlugin};
use locomotion::{ARENA_HALF_SIZE, Arena, CameraRig, MoveIntent, START_POSITION, WALL_THICKNESS};

#[derive(Resource, Default)]
struct SmokeTest {
    frames: u32,
}

fn main() {
    let mut app = App::new();
    app.insert_resource(ClearColor(Color::srgb(0.075, 0.095, 0.12)))
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Karigane | Movement practice | Esc: quit".into(),
                resolution: (1280, 720).into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins(MovementPlugin)
        .add_systems(Startup, setup_arena)
        .add_systems(Update, quit_on_escape);

    if std::env::args().any(|arg| arg == "--smoke-test") {
        app.init_resource::<SmokeTest>()
            .add_systems(PreUpdate, smoke_input.after(controller::read_controls))
            .add_systems(Update, capture_smoke_test);
    }

    app.run();
}

fn setup_arena(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let ground = materials.add(Color::srgb(0.29, 0.33, 0.30));
    let grid = materials.add(Color::srgb(0.39, 0.43, 0.39));
    let stone = materials.add(Color::srgb(0.48, 0.49, 0.45));
    let hunter = materials.add(Color::srgb(0.16, 0.55, 0.58));
    let weapon = materials.add(Color::srgb(0.72, 0.77, 0.79));
    let target = materials.add(Color::srgb(0.68, 0.32, 0.20));

    commands.spawn((
        Name::new("Arena floor (32m)"),
        Mesh3d(
            meshes.add(
                Plane3d::default()
                    .mesh()
                    .size(ARENA_HALF_SIZE * 2.0, ARENA_HALF_SIZE * 2.0),
            ),
        ),
        MeshMaterial3d(ground),
    ));

    // A two-metre grid makes distance and actor scale visible from the first build.
    let grid_line = meshes.add(Cuboid::new(32.0, 0.01, 0.025));
    for step in -8..=8 {
        let offset = step as f32 * 2.0;
        commands.spawn((
            Mesh3d(grid_line.clone()),
            MeshMaterial3d(grid.clone()),
            Transform::from_xyz(0.0, 0.006, offset),
        ));
        commands.spawn((
            Mesh3d(grid_line.clone()),
            MeshMaterial3d(grid.clone()),
            Transform::from_xyz(offset, 0.006, 0.0)
                .with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)),
        ));
    }

    let wall = meshes.add(Cuboid::new(ARENA_HALF_SIZE * 2.0, 0.5, WALL_THICKNESS));
    for (position, yaw) in [
        (Vec3::new(0.0, 0.25, -16.0), 0.0),
        (Vec3::new(0.0, 0.25, 16.0), 0.0),
        (Vec3::new(-16.0, 0.25, 0.0), std::f32::consts::FRAC_PI_2),
        (Vec3::new(16.0, 0.25, 0.0), std::f32::consts::FRAC_PI_2),
    ] {
        commands.spawn((
            Name::new("Arena boundary"),
            Mesh3d(wall.clone()),
            MeshMaterial3d(stone.clone()),
            Transform::from_translation(position).with_rotation(Quat::from_rotation_y(yaw)),
        ));
    }

    commands
        .spawn((
            Name::new("Hunter"),
            HunterVisual,
            Transform::from_translation(START_POSITION),
            Visibility::default(),
        ))
        .with_children(|parent| {
            parent.spawn((
                Name::new("Hunter placeholder"),
                Mesh3d(meshes.add(Capsule3d::new(locomotion::HUNTER_RADIUS, 1.1))),
                MeshMaterial3d(hunter),
                Transform::from_xyz(0.0, 0.9, 0.0),
            ));
            parent.spawn((
                Name::new("Weapon and facing marker"),
                Mesh3d(meshes.add(Cuboid::new(0.12, 0.12, 1.6))),
                MeshMaterial3d(weapon),
                Transform::from_xyz(0.55, 0.95, -0.5),
            ));
        });
    commands.spawn((
        Name::new("Monster volume placeholder"),
        Mesh3d(meshes.add(Cuboid::new(2.4, 1.8, 3.6))),
        MeshMaterial3d(target.clone()),
        Transform::from_xyz(0.0, 0.9, -3.0),
    ));
    commands.spawn((
        Name::new("Monster facing marker"),
        Mesh3d(meshes.add(Cuboid::new(1.2, 1.0, 1.1))),
        MeshMaterial3d(target),
        Transform::from_xyz(0.0, 1.25, -0.75),
    ));

    commands.spawn((
        DirectionalLight {
            illuminance: 12_000.0,
            ..default()
        },
        Transform::from_xyz(5.0, 9.0, 4.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    commands.spawn((
        Camera3d::default(),
        FollowCamera,
        CameraRig::default().transform(START_POSITION, &Arena::default()),
    ));
    info!(
        "Movement ready. WASD: move, Shift: run, right drag/arrows: look, wheel: zoom, R: reset, Esc: quit."
    );
}

// Drive the same intent and camera resources as normal input during GPU validation.
fn smoke_input(
    time: Res<Time>,
    smoke: Res<SmokeTest>,
    mut input: ResMut<MoveIntent>,
    mut camera: ResMut<CameraRig>,
) {
    let direction = match smoke.frames {
        0..60 => Vec2::X,
        60..120 => Vec2::Y,
        _ => Vec2::ZERO,
    };
    if (120..150).contains(&smoke.frames) {
        camera.adjust(time.delta_secs() * 0.8, 0.0, 0.0);
    }
    *input = MoveIntent {
        direction,
        running: smoke.frames >= 60,
        camera_yaw: camera.yaw,
    };
}

fn quit_on_escape(input: Res<ButtonInput<KeyCode>>, mut commands: Commands) {
    if input.just_pressed(KeyCode::Escape) {
        commands.write_message(AppExit::Success);
    }
}

// Exercise the real window, renderer and screenshot readback, then exit normally.
fn capture_smoke_test(mut commands: Commands, mut smoke: ResMut<SmokeTest>) {
    smoke.frames += 1;
    if smoke.frames == 180 {
        let path = std::env::temp_dir().join("karigane-combat-smoke.png");
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path))
            .observe(|_: On<ScreenshotCaptured>, mut commands: Commands| {
                info!("Render smoke test completed.");
                commands.write_message(AppExit::Success);
            });
    }
}
