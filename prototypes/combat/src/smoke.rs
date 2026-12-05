//! Runs a fixed input sequence through the real window and captures the first hit.

use bevy::{
    app::AppExit,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};

use crate::{
    combat::{ActionRequest, Combat, HUNTER_HP, Phase, SwingResult},
    controller::{self, ControllerStep, Controls, ShowHitboxes},
    locomotion::{CameraRig, MoveIntent},
    monster::{MONSTER_HP, Monster, MonsterPhase},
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
    dodged: bool,
    saw_evade: bool,
    saw_bite: bool,
    ready: bool,
    failed: bool,
    capture_started: bool,
}

impl SmokeTest {
    fn drive(
        &mut self,
        input: &mut Controls,
        camera: &mut CameraRig,
        combat: &Combat,
        monster: &Monster,
    ) {
        input.movement = MoveIntent::default();
        input.request = None;
        let phase = monster.phase(1.0);
        if self.tick == 0 {
            input.request = Some(ActionRequest::Attack);
        } else if self.saw_miss && !self.dodged && phase == MonsterPhase::Tell && combat.is_ready()
        {
            self.dodged = true;
            input.request = Some(ActionRequest::Dodge(Vec2::ZERO));
            camera.adjust(-0.22, 0.13, 1.9);
        } else if self.saw_bite && combat.is_ready() && combat.hits == 0 {
            input.request = Some(ActionRequest::Attack);
        }
    }

    fn check(&mut self, combat: &Combat, monster: &Monster) {
        self.tick += 1;
        self.saw_miss |= combat.last_swing == Some(SwingResult::Miss) && combat.hits == 0;
        if self.dodged && monster.phase(0.5) == MonsterPhase::Recovery && combat.hp == HUNTER_HP {
            self.saw_evade = true;
        }
        self.saw_bite |= combat.hp == HUNTER_HP - crate::monster::BITE_DAMAGE;
        self.ready = self.saw_miss
            && self.saw_evade
            && self.saw_bite
            && combat.hits == 1
            && monster.hp < MONSTER_HP
            && combat.frame(0.5).phase == Phase::Swing;
        self.failed = !self.ready && self.tick >= 800;
    }
}

fn script_running(smoke: Res<SmokeTest>) -> bool {
    !smoke.ready && !smoke.failed
}

fn feed_script(
    mut smoke: ResMut<SmokeTest>,
    mut input: ResMut<Controls>,
    mut camera: ResMut<CameraRig>,
    combat: Res<Combat>,
    monster: Res<Monster>,
) {
    smoke.drive(&mut input, &mut camera, &combat, &monster);
}

fn check_script(mut smoke: ResMut<SmokeTest>, combat: Res<Combat>, monster: Res<Monster>) {
    smoke.check(&combat, &monster);
}

fn capture(mut commands: Commands, mut smoke: ResMut<SmokeTest>, time: Res<Time<Real>>) {
    if smoke.failed || time.elapsed_secs() > 30.0 {
        error!(
            "Combat smoke test failed (tick {}, miss {}, evade {}, bite {}, capture {}).",
            smoke.tick, smoke.saw_miss, smoke.saw_evade, smoke.saw_bite, smoke.capture_started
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
                "Combat smoke test passed (miss, backward dodge before bite, hunter damage, axe damage). Saved {}.",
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
    use crate::{
        combat::{ActionIntent, FIXED_HZ, advance_encounter},
        locomotion::{Arena, HunterState},
    };

    #[test]
    fn smoke_script_evades_a_bite_and_checks_both_damage_directions() {
        let mut smoke = SmokeTest::default();
        let mut input = Controls::default();
        let mut camera = CameraRig::default();
        let mut hunter = HunterState::default();
        let mut combat = Combat::default();
        let mut monster = Monster::default();
        let arena = Arena::default();
        for _ in 0..800 {
            smoke.drive(&mut input, &mut camera, &combat, &monster);
            let intent = ActionIntent {
                movement: input.movement,
                request: input.request.take(),
                turn: input.turn,
            };
            advance_encounter(
                &mut hunter,
                &mut combat,
                &mut monster,
                &arena,
                intent,
                1.0 / FIXED_HZ as f32,
            );
            smoke.check(&combat, &monster);
            if smoke.ready {
                break;
            }
        }
        assert!(smoke.saw_miss);
        assert!(smoke.saw_evade);
        assert!(smoke.saw_bite);
        assert!(
            smoke.ready,
            "tick {}, hunter {:?}, enemy {:?}, hunter hp {}, enemy hp {}",
            smoke.tick,
            hunter.position,
            monster.position(),
            combat.hp,
            monster.hp
        );
    }
}
