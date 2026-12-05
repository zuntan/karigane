//! Procedural monster rig. The visible body volumes follow the combat pose.

use bevy::prelude::*;

use crate::{
    controller::ShowHitboxes,
    monster::{Monster, MonsterPhase, Part},
};

#[derive(Component)]
pub(crate) struct MonsterRoot;

#[derive(Component)]
pub(crate) struct MonsterMesh {
    part: Part,
    normal: Handle<StandardMaterial>,
    flash: Handle<StandardMaterial>,
    threat: Handle<StandardMaterial>,
}

pub fn setup_monster(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let coat = materials.add(Color::srgb(0.47, 0.27, 0.16));
    let dark = materials.add(Color::srgb(0.28, 0.16, 0.13));
    let muzzle = materials.add(Color::srgb(0.66, 0.46, 0.27));
    let ear_inner = materials.add(Color::srgb(0.77, 0.58, 0.35));
    let eye = materials.add(StandardMaterial {
        base_color: Color::srgb(0.95, 0.81, 0.41),
        emissive: LinearRgba::rgb(0.65, 0.35, 0.075),
        ..default()
    });
    let flash = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.75, 0.32),
        emissive: LinearRgba::rgb(1.55, 0.64, 0.12),
        ..default()
    });
    let threat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.80, 0.28, 0.12),
        emissive: LinearRgba::rgb(0.50, 0.06, 0.018),
        ..default()
    });
    let ears = meshes.add(Cuboid::new(0.19, 0.23, 0.17));
    let eyes = meshes.add(Cuboid::new(0.16, 0.082, 0.11));
    let mouth = meshes.add(Cuboid::new(0.61, 0.051, 0.55));
    let nose = meshes.add(Cuboid::new(0.23, 0.125, 0.081));

    commands
        .spawn((
            Name::new("Training monster"),
            MonsterRoot,
            Monster::default().transform(1.0),
            Visibility::default(),
        ))
        .with_children(|root| {
            for part in Part::CONTACT_ORDER {
                let material = match part {
                    Part::Muzzle => &muzzle,
                    Part::Chest | Part::Rump | Part::Head => &coat,
                    _ => &dark,
                };
                root.spawn((
                    MonsterMesh {
                        part,
                        normal: material.clone(),
                        flash: flash.clone(),
                        threat: threat.clone(),
                    },
                    Mesh3d(meshes.add(Cuboid::from_size(part.size()))),
                    MeshMaterial3d(material.clone()),
                    Transform::from_translation(part.center()),
                ))
                .with_children(|piece| {
                    if part == Part::Head {
                        for side in [-1.0, 1.0] {
                            piece.spawn((
                                Mesh3d(ears.clone()),
                                MeshMaterial3d(ear_inner.clone()),
                                Transform::from_xyz(0.30 * side, 0.31, 0.128)
                                    .with_rotation(Quat::from_rotation_z(-0.25 * side)),
                            ));
                            piece.spawn((
                                Mesh3d(eyes.clone()),
                                MeshMaterial3d(eye.clone()),
                                Transform::from_xyz(0.33 * side, 0.095, -0.36),
                            ));
                        }
                    }
                    if part == Part::Muzzle {
                        piece.spawn((
                            Mesh3d(mouth.clone()),
                            MeshMaterial3d(dark.clone()),
                            Transform::from_xyz(0.0, -0.12, -0.071),
                        ));
                        piece.spawn((
                            Mesh3d(nose.clone()),
                            MeshMaterial3d(dark.clone()),
                            Transform::from_xyz(0.0, 0.065, -0.323),
                        ));
                    }
                });
            }
        });
}

pub fn present_monster(
    fixed: Res<Time<Fixed>>,
    monster: Res<Monster>,
    mut root: Single<&mut Transform, (With<MonsterRoot>, Without<MonsterMesh>)>,
    mut parts: Query<(
        &MonsterMesh,
        &mut Transform,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
) {
    let alpha = fixed.overstep_fraction();
    **root = monster.transform(alpha);
    let phase = monster.phase(alpha);
    for (mesh, mut transform, mut material) in &mut parts {
        transform.translation = monster.part_local(mesh.part, alpha);
        let tint = if monster.flashing(mesh.part) {
            &mesh.flash
        } else if matches!(phase, MonsterPhase::Tell | MonsterPhase::Bite)
            && matches!(mesh.part, Part::Head | Part::Muzzle)
        {
            &mesh.threat
        } else {
            &mesh.normal
        };
        if tint != &material.0 {
            material.0 = tint.clone();
        }
    }
}

pub fn draw_monster_hitboxes(
    fixed: Res<Time<Fixed>>,
    monster: Res<Monster>,
    enabled: Res<ShowHitboxes>,
    mut gizmos: Gizmos,
) {
    if !enabled.0 {
        return;
    }
    let alpha = fixed.overstep_fraction();
    for part in Part::CONTACT_ORDER {
        let pose = monster
            .volume(part)
            .transform_at(alpha)
            .with_scale(part.size() + Vec3::splat(0.012));
        let tint = if part == Part::Muzzle && monster.phase(alpha) == MonsterPhase::Bite {
            Color::srgb(1.0, 0.41, 0.27)
        } else {
            Color::srgb(0.39, 0.85, 0.92)
        };
        gizmos.cube(pose, tint);
    }
}
