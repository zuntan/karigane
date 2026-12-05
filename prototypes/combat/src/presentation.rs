//! Arena, procedural hunter rig, and feedback for the fixed-step state.

use std::f32::consts::FRAC_PI_2;

use bevy::{prelude::*, text::FontSize};

use crate::{
    combat::{
        ActionFrame, BLADE_OUTLINE, BLADE_THICKNESS, Combat, FIXED_HZ, FightStatus, HUNTER_HP,
        Phase, SwingResult, fight_status,
    },
    controller::{Controls, ShowHitboxes},
    locomotion::{ARENA_HALF_SIZE, Arena, CameraRig, HunterState, START_POSITION, WALL_THICKNESS},
    monster::{MONSTER_HP, Monster, MonsterPhase, RIGHT_FORELEG_HP},
    monster_view::{draw_monster_hitboxes, present_monster, setup_monster},
};

pub struct PresentationPlugin;

impl Plugin for PresentationPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Startup,
            (setup_arena, setup_hunter, setup_hud, setup_monster),
        )
        .add_systems(
            Update,
            (
                present_hunter,
                follow_hunter,
                present_monster,
                draw_hitboxes,
                draw_monster_hitboxes,
                update_hud,
                update_frame_rate,
                update_health,
            ),
        );
    }
}

#[derive(Component)]
struct HunterVisual;

#[derive(Component)]
struct FollowCamera;

#[derive(Clone, Copy, Component)]
enum HunterPart {
    Chest,
    Head,
    Hips,
    UpperArm(f32),
    Forearm(f32),
    Hand(f32),
    Leg(f32),
    Boot(f32),
    Axe,
}

fn setup_arena(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let ground = materials.add(Color::srgb(0.28, 0.33, 0.30));
    let grid = materials.add(Color::srgb(0.36, 0.41, 0.36));
    let stone = materials.add(Color::srgb(0.47, 0.47, 0.42));
    commands.spawn((
        Name::new("Arena floor"),
        Mesh3d(
            meshes.add(
                Plane3d::default()
                    .mesh()
                    .size(ARENA_HALF_SIZE * 2.0, ARENA_HALF_SIZE * 2.0),
            ),
        ),
        MeshMaterial3d(ground),
    ));

    let grid_line = meshes.add(Cuboid::new(ARENA_HALF_SIZE * 2.0, 0.01, 0.025));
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
            Transform::from_xyz(offset, 0.006, 0.0).with_rotation(Quat::from_rotation_y(FRAC_PI_2)),
        ));
    }

    let wall = meshes.add(Cuboid::new(ARENA_HALF_SIZE * 2.0, 0.5, WALL_THICKNESS));
    for (x, z, yaw) in [
        (0.0, -ARENA_HALF_SIZE, 0.0),
        (0.0, ARENA_HALF_SIZE, 0.0),
        (-ARENA_HALF_SIZE, 0.0, FRAC_PI_2),
        (ARENA_HALF_SIZE, 0.0, FRAC_PI_2),
    ] {
        commands.spawn((
            Name::new("Arena boundary"),
            Mesh3d(wall.clone()),
            MeshMaterial3d(stone.clone()),
            Transform::from_xyz(x, 0.25, z).with_rotation(Quat::from_rotation_y(yaw)),
        ));
    }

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
        CameraRig::default().transform(START_POSITION, &Arena::default(), None),
    ));
}

fn setup_hunter(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let armor = materials.add(Color::srgb(0.13, 0.50, 0.48));
    let cloth = materials.add(Color::srgb(0.12, 0.21, 0.23));
    let leather = materials.add(Color::srgb(0.29, 0.18, 0.12));
    let trim = materials.add(Color::srgb(0.74, 0.46, 0.19));
    let steel = materials.add(StandardMaterial {
        base_color: Color::srgb(0.77, 0.83, 0.84),
        metallic: 0.5,
        perceptual_roughness: 0.44,
        ..default()
    });
    let blade = ConvexPolygon::new(BLADE_OUTLINE).expect("axe blade must be convex");
    let blade_mesh = meshes.add(Extrusion::new(blade, BLADE_THICKNESS));
    let shoulder = Mesh3d(meshes.add(Capsule3d::new(0.11, 0.68)));
    let bracer = Mesh3d(meshes.add(Capsule3d::new(0.087, 0.74)));
    let gauntlet = Mesh3d(meshes.add(Sphere::new(0.095)));
    let leg = Mesh3d(meshes.add(Capsule3d::new(0.12, 0.72)));
    let boot = Mesh3d(meshes.add(Cuboid::new(0.25, 0.18, 0.38)));

    commands
        .spawn((
            Name::new("Hunter"),
            HunterVisual,
            Transform::from_translation(START_POSITION),
            Visibility::default(),
        ))
        .with_children(|parent| {
            parent
                .spawn((
                    HunterPart::Chest,
                    Mesh3d(meshes.add(Capsule3d::new(0.33, 0.29))),
                    MeshMaterial3d(armor.clone()),
                    Transform::default(),
                ))
                .with_children(|chest| {
                    chest.spawn((
                        Mesh3d(meshes.add(Cuboid::new(0.39, 0.26, 0.10))),
                        MeshMaterial3d(trim.clone()),
                        Transform::from_xyz(0.0, 0.045, -0.27),
                    ));
                });
            parent
                .spawn((
                    HunterPart::Head,
                    Mesh3d(meshes.add(Sphere::new(0.21))),
                    MeshMaterial3d(armor.clone()),
                    Transform::default(),
                ))
                .with_children(|head| {
                    head.spawn((
                        Mesh3d(meshes.add(Cuboid::new(0.30, 0.085, 0.12))),
                        MeshMaterial3d(cloth.clone()),
                        Transform::from_xyz(0.0, -0.005, -0.17),
                    ));
                    head.spawn((
                        Mesh3d(meshes.add(Cuboid::new(0.065, 0.085, 0.27))),
                        MeshMaterial3d(trim.clone()),
                        Transform::from_xyz(0.0, 0.181, -0.025),
                    ));
                });
            parent.spawn((
                HunterPart::Hips,
                Mesh3d(meshes.add(Cuboid::new(0.49, 0.23, 0.34))),
                MeshMaterial3d(leather.clone()),
                Transform::default(),
            ));
            for side in [-1.0, 1.0] {
                for (part, mesh, material) in [
                    (HunterPart::UpperArm(side), shoulder.clone(), armor.clone()),
                    (HunterPart::Forearm(side), bracer.clone(), leather.clone()),
                    (HunterPart::Hand(side), gauntlet.clone(), trim.clone()),
                    (HunterPart::Leg(side), leg.clone(), cloth.clone()),
                    (HunterPart::Boot(side), boot.clone(), leather.clone()),
                ] {
                    parent.spawn((part, mesh, MeshMaterial3d(material), Transform::default()));
                }
            }
            let facing_marker = meshes.add(Triangle3d::new(
                Vec3::new(-0.16, 0.0, -0.50),
                Vec3::new(0.16, 0.0, -0.50),
                Vec3::new(0.0, 0.0, -0.77),
            ));
            let facing_material = materials.add(StandardMaterial {
                base_color: Color::srgb(0.42, 0.86, 0.79),
                unlit: true,
                ..default()
            });
            parent.spawn((
                Mesh3d(facing_marker),
                MeshMaterial3d(facing_material),
                Transform::from_xyz(0.0, 0.023, 0.0),
            ));
            parent
                .spawn((
                    Name::new("Two-handed axe"),
                    HunterPart::Axe,
                    Transform::default(),
                    Visibility::default(),
                ))
                .with_children(|axe| {
                    axe.spawn((
                        Mesh3d(meshes.add(Cuboid::new(0.105, 0.095, 2.02))),
                        MeshMaterial3d(leather.clone()),
                        Transform::from_xyz(-0.035, 0.0, -0.83),
                    ));
                    axe.spawn((
                        Mesh3d(blade_mesh),
                        MeshMaterial3d(steel),
                        Transform::from_rotation(Quat::from_rotation_x(FRAC_PI_2)),
                    ));
                    axe.spawn((
                        Mesh3d(meshes.add(Cuboid::new(0.23, 0.153, 0.34))),
                        MeshMaterial3d(trim.clone()),
                        Transform::from_xyz(-0.046, 0.0, -1.65),
                    ));
                    axe.spawn((
                        Mesh3d(meshes.add(Cuboid::new(0.135, 0.13, 0.12))),
                        MeshMaterial3d(trim),
                        Transform::from_xyz(-0.035, 0.0, 0.14),
                    ));
                });
        });
}

struct HunterPose {
    hips: Vec3,
    torso: Quat,
    axe: Transform,
    gait: f32,
}

impl HunterPose {
    fn new(frame: &ActionFrame, stride: f32) -> Self {
        let turn = frame.axe.yaw * 0.28;
        Self {
            hips: Vec3::new(0.0, 0.78 - 0.24 * frame.crouch, 0.08 * frame.crouch),
            torso: Quat::from_rotation_y(turn) * Quat::from_rotation_x(-0.10 - 0.23 * frame.crouch),
            axe: frame.axe.transform(),
            gait: stride,
        }
    }

    fn transform(&self, part: HunterPart) -> Transform {
        let upper = |local| self.hips + self.torso * local;
        match part {
            HunterPart::Chest => {
                Transform::from_translation(upper(Vec3::Y * 0.38)).with_rotation(self.torso)
            }
            HunterPart::Head => {
                Transform::from_translation(upper(Vec3::Y * 0.86)).with_rotation(self.torso)
            }
            HunterPart::Hips => Transform::from_translation(self.hips),
            HunterPart::Axe => self.axe,
            HunterPart::Boot(side) => Transform::from_translation(self.foot(side))
                .with_rotation(Quat::from_rotation_y(side * -0.14)),
            HunterPart::Leg(side) => limb(
                self.hips + Vec3::X * (0.16 * side),
                self.foot(side) + Vec3::Y * 0.06,
            ),
            HunterPart::UpperArm(side) => {
                limb(upper(Vec3::new(0.30 * side, 0.57, 0.0)), self.elbow(side))
            }
            HunterPart::Forearm(side) => limb(self.elbow(side), self.hand(side)),
            HunterPart::Hand(side) => Transform::from_translation(self.hand(side)),
        }
    }

    fn hand(&self, side: f32) -> Vec3 {
        self.axe
            .transform_point(Vec3::new(-0.035, 0.0, -0.49 - 0.20 * side))
    }

    fn elbow(&self, side: f32) -> Vec3 {
        let shoulder = self.hips + self.torso * Vec3::new(0.30 * side, 0.57, 0.0);
        shoulder.lerp(self.hand(side), 0.48) + self.torso * Vec3::new(0.16 * side, -0.16, 0.05)
    }

    fn foot(&self, side: f32) -> Vec3 {
        Vec3::new(
            0.18 * side,
            0.09 + (self.gait * side).max(0.0) * 0.25,
            side * (0.10 - self.gait),
        )
    }
}

fn limb(start: Vec3, end: Vec3) -> Transform {
    let direction = end - start;
    Transform::from_translation(start.lerp(end, 0.5))
        .with_rotation(Quat::from_rotation_arc(
            Vec3::Y,
            direction.normalize_or_zero(),
        ))
        .with_scale(Vec3::new(1.0, direction.length(), 1.0))
}

fn present_hunter(
    time: Res<Time<Fixed>>,
    render_time: Res<Time>,
    hunter: Res<HunterState>,
    combat: Res<Combat>,
    mut stride: Local<f32>,
    mut root: Single<&mut Transform, (With<HunterVisual>, Without<HunterPart>)>,
    mut parts: Query<(&HunterPart, &mut Transform)>,
) {
    let alpha = time.overstep_fraction();
    let frame = combat.frame(alpha);
    **root = hunter.visual_transform(alpha);
    if frame.phase == Phase::Down {
        root.rotation *= Quat::from_rotation_z(FRAC_PI_2 * 0.87);
    }
    let mut gait = 0.0;
    if frame.phase == Phase::Ready {
        *stride = (*stride + render_time.delta_secs() * hunter.speed * 2.5) % std::f32::consts::TAU;
        let amplitude = if hunter.speed > crate::locomotion::WALK_SPEED + 0.01 {
            0.27
        } else {
            0.17
        };
        gait = stride.sin() * hunter.speed.min(1.0) * amplitude;
    }
    let pose = HunterPose::new(&frame, gait);
    for (&part, mut transform) in &mut parts {
        *transform = pose.transform(part);
    }
}

fn follow_hunter(
    time: Res<Time<Fixed>>,
    hunter: Res<HunterState>,
    rig: Res<CameraRig>,
    arena: Res<Arena>,
    monster: Res<Monster>,
    mut camera: Single<&mut Transform, With<FollowCamera>>,
) {
    let pose = hunter.visual_transform(time.overstep_fraction());
    **camera = rig.transform(
        pose.translation,
        &arena,
        monster.camera_obstacles(time.overstep_fraction()),
    );
}

fn draw_hitboxes(
    time: Res<Time<Fixed>>,
    hunter: Res<HunterState>,
    combat: Res<Combat>,
    enabled: Res<ShowHitboxes>,
    mut gizmos: Gizmos,
) {
    if !enabled.0 {
        return;
    }
    let alpha = time.overstep_fraction();
    let body = hunter.visual_transform(alpha);
    let frame = combat.frame(alpha);
    let color = if frame.phase == Phase::Swing {
        Color::srgb(0.48, 1.0, 0.62)
    } else {
        Color::srgb(1.0, 0.66, 0.30)
    };
    let layer = |height| {
        frame
            .axe
            .blade_vertices(height)
            .map(|point| body.transform_point(point))
    };
    let top = layer(BLADE_THICKNESS * 0.5 + 0.005);
    let bottom = layer(-BLADE_THICKNESS * 0.5 - 0.005);
    for i in 0..top.len() {
        let next = (i + 1) % top.len();
        gizmos.line(top[i], top[next], color);
        gizmos.line(bottom[i], bottom[next], color);
        gizmos.line(top[i], bottom[i], color);
    }
}

#[derive(Component)]
struct CombatHud;

#[derive(Component)]
struct PerformanceHud;

#[derive(Clone, Copy, Component)]
enum HealthOwner {
    Hunter,
    Monster,
    RightForeleg,
}

fn setup_hud(mut commands: Commands) {
    let panel = |top, left, bottom, right| Node {
        position_type: PositionType::Absolute,
        top,
        left,
        bottom,
        right,
        padding: UiRect::axes(px(14), px(10)),
        ..default()
    };
    let background = BackgroundColor(Color::srgba(0.035, 0.05, 0.06, 0.90));
    let font = |size| TextFont {
        font_size: FontSize::Px(size),
        ..default()
    };
    commands.spawn((
        Text::new("WASD  Move     Shift  Run\nLeft click  Axe sweep     Space  Dodge step\nRight drag  Turn     Arrows  Look     Wheel  Zoom\nF1  Hitboxes     R  Reset     Esc  Quit"),
        font(17.0),
        TextColor(Color::srgb(0.91, 0.96, 0.94)),
        background,
        panel(px(16), px(16), Val::Auto, Val::Auto),
    ));
    commands.spawn((
        CombatHud,
        Text::default(),
        font(20.0),
        TextColor(Color::WHITE),
        background,
        panel(Val::Auto, px(16), px(16), Val::Auto),
    ));
    commands.spawn((
        PerformanceHud,
        Text::default(),
        font(16.0),
        TextColor(Color::srgb(0.80, 0.86, 0.85)),
        background,
        panel(Val::Auto, Val::Auto, px(16), px(16)),
    ));
    commands
        .spawn((
            Node {
                width: px(244),
                flex_direction: FlexDirection::Column,
                row_gap: px(5),
                ..panel(px(16), Val::Auto, Val::Auto, px(16))
            },
            background,
        ))
        .with_children(|parent| {
            for (owner, tint) in [
                (HealthOwner::Hunter, Color::srgb(0.35, 0.78, 0.66)),
                (HealthOwner::Monster, Color::srgb(0.88, 0.49, 0.25)),
                (HealthOwner::RightForeleg, Color::srgb(0.58, 0.64, 0.91)),
            ] {
                parent.spawn((owner, Text::default(), font(16.0), TextColor(Color::WHITE)));
                parent
                    .spawn((
                        Node {
                            height: px(7),
                            width: percent(100),
                            margin: UiRect::bottom(px(5)),
                            ..default()
                        },
                        BackgroundColor(Color::srgb(0.18, 0.23, 0.22)),
                    ))
                    .with_children(|bar| {
                        bar.spawn((
                            owner,
                            Node {
                                height: percent(100),
                                width: percent(100),
                                ..default()
                            },
                            BackgroundColor(tint),
                        ));
                    });
            }
        });
}

#[derive(Default)]
struct FrameRate {
    elapsed: f32,
    frames: u32,
}

fn update_hud(
    fixed: Res<Time<Fixed>>,
    hunter: Res<HunterState>,
    combat: Res<Combat>,
    monster: Res<Monster>,
    input: Res<Controls>,
    enabled: Res<ShowHitboxes>,
    mut status: Single<(&mut Text, &mut TextColor), With<CombatHud>>,
) {
    let frame = combat.frame(fixed.overstep_fraction());
    let label = match frame.phase {
        Phase::Ready if hunter.speed < 0.05 => "READY",
        Phase::Ready if input.movement.running => "RUN",
        Phase::Ready => "WALK",
        Phase::Windup => "WINDUP",
        Phase::Swing => "SWING",
        Phase::Recovery => "RECOVERY",
        Phase::Dodge => "DODGE",
        Phase::Hurt => "HIT STUN",
        Phase::Down => "HUNTER DOWN",
    };
    let result = match combat.last_swing {
        Some(SwingResult::Hit) => monster.last_impact.map_or_else(String::new, |impact| {
            let zone = impact.zone.name();
            if impact.broke_foreleg {
                format!("   |   {zone} BROKEN")
            } else {
                format!("   |   {zone}  {} DMG", impact.damage)
            }
        }),
        Some(SwingResult::Miss) => "   |   LAST  MISS".into(),
        None => String::new(),
    };
    let mut line = match fight_status(&combat, &monster) {
        FightStatus::Fighting => format!("{label}   |   HITS  {}{result}", combat.hits),
        FightStatus::Victory => "MONSTER SLAIN   |   R  Rematch".to_owned(),
        FightStatus::Defeat => "HUNTER DOWN   |   R  Retry".to_owned(),
    };
    if enabled.0
        && fight_status(&combat, &monster) == FightStatus::Fighting
        && frame.phase != Phase::Ready
    {
        let window = if frame.phase == Phase::Swing {
            "ACTIVE"
        } else {
            "INACTIVE"
        };
        line.push_str(&format!(
            "\n{window}  {:.2} s",
            frame.ticks_left / FIXED_HZ as f32
        ));
    }
    if status.0.0 != line {
        status.0.0 = line;
        status.1.0 = if frame.phase == Phase::Swing {
            Color::srgb(0.59, 1.0, 0.72)
        } else {
            Color::WHITE
        };
    }
}

fn update_health(
    time: Res<Time<Fixed>>,
    combat: Res<Combat>,
    monster: Res<Monster>,
    mut labels: Query<(&HealthOwner, &mut Text, &mut TextColor)>,
    mut bars: Query<(&HealthOwner, &mut Node), Without<Text>>,
) {
    let (phase, color) = match monster.phase(time.overstep_fraction()) {
        MonsterPhase::Waiting => ("WAITING", Color::WHITE),
        MonsterPhase::Approach => ("APPROACH", Color::WHITE),
        MonsterPhase::Tell => ("WINDUP", Color::srgb(1.0, 0.70, 0.33)),
        MonsterPhase::Bite => ("BITE", Color::srgb(1.0, 0.47, 0.39)),
        MonsterPhase::Recovery => ("RECOVERY", Color::WHITE),
        MonsterPhase::Stagger => ("STAGGER", Color::srgb(0.79, 0.70, 1.0)),
        MonsterPhase::Down => ("DOWN", Color::srgb(0.69, 0.74, 0.72)),
    };
    for (owner, mut text, mut tint) in &mut labels {
        let (line, desired) = match owner {
            HealthOwner::Hunter => (format!("HUNTER  {} / {HUNTER_HP}", combat.hp), Color::WHITE),
            HealthOwner::Monster => (
                format!("MONSTER  {} / {MONSTER_HP}\n{phase}", monster.hp),
                color,
            ),
            HealthOwner::RightForeleg => {
                let (label, tint) = if monster.foreleg_broken() {
                    ("R. FORELEG  BROKEN".into(), Color::srgb(0.78, 0.70, 0.94))
                } else {
                    (
                        format!("R. FORELEG  {} / {RIGHT_FORELEG_HP}", monster.foreleg_hp),
                        Color::WHITE,
                    )
                };
                (label, tint)
            }
        };
        if text.0 != line {
            text.0 = line;
        }
        if tint.0 != desired {
            tint.0 = desired;
        }
    }
    for (owner, mut bar) in &mut bars {
        let ratio = match owner {
            HealthOwner::Hunter => combat.hp as f32 / HUNTER_HP as f32,
            HealthOwner::Monster => monster.hp as f32 / MONSTER_HP as f32,
            HealthOwner::RightForeleg => monster.foreleg_hp as f32 / RIGHT_FORELEG_HP as f32,
        };
        let width = percent(ratio * 100.0);
        if bar.width != width {
            bar.width = width;
        }
    }
}

fn update_frame_rate(
    real: Res<Time<Real>>,
    mut rate: Local<FrameRate>,
    mut fps: Single<&mut Text, With<PerformanceHud>>,
) {
    rate.elapsed += real.delta_secs();
    rate.frames += 1;
    if rate.elapsed >= 0.25 {
        let seconds = rate.elapsed / rate.frames as f32;
        fps.0 = format!("{:.0} FPS  /  {:.1} ms", seconds.recip(), seconds * 1000.0);
        *rate = FrameRate::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::time::TimePlugin;

    #[test]
    fn procedural_scene_updates_without_a_render_device() {
        let mut app = App::new();
        app.add_plugins(TimePlugin)
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>()
            .init_resource::<HunterState>()
            .init_resource::<Combat>()
            .init_resource::<Arena>()
            .init_resource::<CameraRig>()
            .init_resource::<Monster>()
            .add_systems(Startup, (setup_arena, setup_hunter, setup_monster))
            .add_systems(Update, (present_hunter, follow_hunter, present_monster));
        app.update();
        let world = app.world_mut();
        let mut parts = world.query::<(&HunterPart, &Transform)>();
        assert_eq!(parts.iter(world).count(), 14);
        assert!(
            parts
                .iter(world)
                .all(|(_, pose)| pose.translation.is_finite() && pose.rotation.is_finite())
        );
    }
}
