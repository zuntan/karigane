//! Runs a fixed input sequence through the real window and captures the first hit.

use bevy::{
    app::AppExit,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};

use crate::{
    combat::{ActionRequest, Combat, Phase, SwingResult},
    controller::{self, ControllerStep, Controls, ShowHitboxes},
    locomotion::{CameraRig, HunterState, MoveIntent},
};

pub struct SmokeTestPlugin;

impl Plugin for SmokeTestPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SmokeTest>()
            .insert_resource(ShowHitboxes(true))
            .configure_sets(FixedUpdate, ControllerStep.run_if(script_running))
            .add_systems(
                FixedUpdate,
                (
                    feed_script.before(controller::simulate),
                    check_script.after(controller::simulate),
                )
                    .in_set(ControllerStep),
            )
            .add_systems(Update, capture);
    }
}

#[derive(Default, Resource)]
struct SmokeTest {
    tick: u32,
    saw_miss: bool,
    saw_dodge: bool,
    ready: bool,
    failed: bool,
    capture_started: bool,
}

impl SmokeTest {
    fn drive(&self, input: &mut Controls, camera: &mut CameraRig) {
        input.movement = MoveIntent {
            direction: if (65..105).contains(&self.tick) {
                Vec2::Y
            } else {
                Vec2::ZERO
            },
            running: true,
        };
        input.request = match self.tick {
            0 | 132 => Some(ActionRequest::Attack),
            105 => Some(ActionRequest::Dodge(Vec2::ZERO)),
            _ => None,
        };
        if (109..122).contains(&self.tick) {
            camera.adjust(-0.045, 0.006, 0.18);
        }
    }

    fn check(&mut self, hunter: &HunterState, combat: &Combat) {
        self.tick += 1;
        self.saw_miss |= combat.last_swing == Some(SwingResult::Miss) && combat.hits == 0;
        let phase = combat.frame(0.5).phase;
        self.saw_dodge |= phase == Phase::Dodge && hunter.position.z > hunter.previous_position.z;
        self.ready = self.saw_miss && self.saw_dodge && combat.hits == 1 && phase == Phase::Swing;
        self.failed = !self.ready && self.tick >= 180;
    }
}

fn script_running(smoke: Res<SmokeTest>) -> bool {
    !smoke.ready && !smoke.failed
}

fn feed_script(smoke: Res<SmokeTest>, mut input: ResMut<Controls>, mut camera: ResMut<CameraRig>) {
    smoke.drive(&mut input, &mut camera);
}

fn check_script(mut smoke: ResMut<SmokeTest>, hunter: Res<HunterState>, combat: Res<Combat>) {
    smoke.check(&hunter, &combat);
}

fn capture(mut commands: Commands, mut smoke: ResMut<SmokeTest>, time: Res<Time<Real>>) {
    if smoke.failed || time.elapsed_secs() > 30.0 {
        error!(
            "Combat smoke test failed (tick {}, miss {}, dodge {}, capture {}).",
            smoke.tick, smoke.saw_miss, smoke.saw_dodge, smoke.capture_started
        );
        commands.write_message(AppExit::error());
    } else if smoke.ready && !smoke.capture_started {
        smoke.capture_started = true;
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_capture);
    }
}

fn save_capture(event: On<ScreenshotCaptured>, mut commands: Commands) {
    let path = std::env::temp_dir().join("karigane-combat-smoke.png");
    let saved = event
        .image
        .clone()
        .try_into_dynamic()
        .map_err(|error| error.to_string())
        .and_then(|image| {
            image
                .to_rgb8()
                .save(&path)
                .map_err(|error| error.to_string())
        });
    match saved {
        Ok(()) => {
            info!(
                "Combat smoke test passed (miss, backward dodge, hit). Saved {}.",
                path.display()
            );
            commands.write_message(AppExit::Success);
        }
        Err(error) => {
            error!("Could not save combat smoke test capture: {error}");
            commands.write_message(AppExit::error());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{combat::FIXED_HZ, locomotion::Arena};

    #[test]
    fn smoke_script_records_a_miss_dodge_and_hit() {
        let mut smoke = SmokeTest::default();
        let mut input = Controls::default();
        let mut camera = CameraRig::default();
        let mut hunter = HunterState::default();
        let mut combat = Combat::default();
        let arena = Arena::default();
        for _ in 0..180 {
            smoke.drive(&mut input, &mut camera);
            combat.advance(
                &mut hunter,
                &arena,
                input.movement,
                input.request.take(),
                input.turn,
                1.0 / FIXED_HZ as f32,
            );
            smoke.check(&hunter, &combat);
            if smoke.ready {
                break;
            }
        }
        assert!(smoke.saw_miss);
        assert!(smoke.saw_dodge);
        assert!(
            smoke.ready,
            "tick {}, hunter {:?}, hits {}",
            smoke.tick, hunter.position, combat.hits
        );
    }
}
