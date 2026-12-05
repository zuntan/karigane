//! Fixed input sequences that exercise combat in the renderer or in CPU tests.

use bevy::{
    app::AppExit,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};

use crate::{
    combat::{ActionRequest, Combat, HUNTER_HP, Phase, SwingResult},
    controller::{self, ControllerStep, Controls, ShowHitboxes},
    locomotion::{CameraRig, HunterState, MoveIntent},
    monster::{BITE_DAMAGE, HitZone, MONSTER_HP, Monster, MonsterPhase},
};

pub enum SmokeTestPlugin {
    Fight,
    Parts,
}

impl Plugin for SmokeTestPlugin {
    fn build(&self, app: &mut App) {
        let script = match self {
            Self::Fight => Scenario::Fight(FightSmoke::default()),
            Self::Parts => Scenario::Parts(PartsSmoke::default()),
        };
        app.insert_resource(SmokeTest::new(script))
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

#[derive(Debug)]
enum Scenario {
    Fight(FightSmoke),
    Parts(PartsSmoke),
}

impl Scenario {
    fn image_name(&self) -> &'static str {
        match self {
            Self::Fight(_) => "karigane-combat-smoke.png",
            Self::Parts(_) => "karigane-parts-smoke.png",
        }
    }

    fn summary(&self) -> &'static str {
        match self {
            Self::Fight(_) => "axe miss, evaded bite, hunter damage, axe damage",
            Self::Parts(_) => "head 30 damage, body 20 damage, right foreleg 60 damage and broken",
        }
    }
}

#[derive(Resource)]
struct SmokeTest {
    scenario: Scenario,
    tick: u32,
    ready: bool,
    failure: Option<String>,
    capture_started: bool,
}

impl SmokeTest {
    fn new(scenario: Scenario) -> Self {
        Self {
            scenario,
            tick: 0,
            ready: false,
            failure: None,
            capture_started: false,
        }
    }

    fn drive(
        &mut self,
        input: &mut Controls,
        camera: &mut CameraRig,
        hunter: &mut HunterState,
        combat: &Combat,
        monster: &mut Monster,
    ) {
        input.movement = MoveIntent::default();
        input.request = match &mut self.scenario {
            Scenario::Fight(script) => script.drive(camera, combat, monster, self.tick),
            Scenario::Parts(script) => script.drive(camera, hunter, monster),
        };
    }

    fn check(&mut self, combat: &Combat, monster: &Monster) {
        self.tick += 1;
        let result = match &mut self.scenario {
            Scenario::Fight(script) => Ok(script.check(combat, monster)),
            Scenario::Parts(script) => script.check(combat, monster),
        };
        match result {
            Ok(ready) => self.ready = ready,
            Err(error) => self.failure = Some(error),
        }
        if !self.ready && self.failure.is_none() && self.tick >= 800 {
            self.failure = Some("scenario did not finish".into());
        }
    }
}

#[derive(Debug, Default)]
struct FightSmoke {
    saw_miss: bool,
    dodged: bool,
    saw_evade: bool,
    saw_bite: bool,
}

impl FightSmoke {
    fn drive(
        &mut self,
        camera: &mut CameraRig,
        combat: &Combat,
        monster: &Monster,
        tick: u32,
    ) -> Option<ActionRequest> {
        let phase = monster.phase(1.0);
        if tick == 0 || (self.saw_bite && combat.is_ready() && combat.hits == 0) {
            Some(ActionRequest::Attack)
        } else if self.saw_miss && !self.dodged && phase == MonsterPhase::Tell && combat.is_ready()
        {
            self.dodged = true;
            camera.adjust(-0.22, 0.13, 1.9);
            Some(ActionRequest::Dodge(Vec2::ZERO))
        } else {
            None
        }
    }

    fn check(&mut self, combat: &Combat, monster: &Monster) -> bool {
        self.saw_miss |= combat.last_swing == Some(SwingResult::Miss) && combat.hits == 0;
        if self.dodged && monster.phase(0.5) == MonsterPhase::Recovery && combat.hp == HUNTER_HP {
            self.saw_evade = true;
        }
        self.saw_bite |= combat.hp == HUNTER_HP - BITE_DAMAGE;
        self.saw_miss
            && self.saw_evade
            && self.saw_bite
            && combat.hits == 1
            && monster.hp < MONSTER_HP
            && combat.frame(0.5).phase == Phase::Swing
    }
}

#[derive(Clone, Copy)]
struct Drill {
    position: Vec3,
    zone: HitZone,
    damage: u16,
    hp: u16,
    foreleg: u16,
}

const DRILLS: [Drill; 5] = [
    Drill {
        position: Vec3::new(-1.50, 0.0, -2.598),
        zone: HitZone::Head,
        damage: 30,
        hp: 270,
        foreleg: 60,
    },
    Drill {
        position: Vec3::new(2.12, 0.0, 2.12),
        zone: HitZone::Body,
        damage: 20,
        hp: 250,
        foreleg: 60,
    },
    Drill {
        position: Vec3::new(0.0, 0.0, -3.0),
        zone: HitZone::RightForeleg,
        damage: 20,
        hp: 230,
        foreleg: 40,
    },
    Drill {
        position: Vec3::new(0.0, 0.0, -3.0),
        zone: HitZone::RightForeleg,
        damage: 20,
        hp: 210,
        foreleg: 20,
    },
    Drill {
        position: Vec3::new(0.0, 0.0, -3.0),
        zone: HitZone::RightForeleg,
        damage: 20,
        hp: 190,
        foreleg: 0,
    },
];

#[derive(Debug, Default)]
struct PartsSmoke {
    trial: usize,
    launched: bool,
    break_frames: u32,
}

impl PartsSmoke {
    fn drive(
        &mut self,
        camera: &mut CameraRig,
        hunter: &mut HunterState,
        monster: &mut Monster,
    ) -> Option<ActionRequest> {
        if self.launched {
            return None;
        }
        let position = DRILLS[self.trial].position;
        let yaw = position.x.atan2(position.z);
        monster.place_for_drill(Vec3::ZERO, 0.0, 75);
        *hunter = HunterState {
            position,
            previous_position: position,
            yaw,
            previous_yaw: yaw,
            ..default()
        };
        *camera = CameraRig {
            yaw: yaw - 0.69,
            pitch: 0.54,
            distance: 6.1,
        };
        self.launched = true;
        Some(ActionRequest::Attack)
    }

    fn check(&mut self, combat: &Combat, monster: &Monster) -> Result<bool, String> {
        let expected = DRILLS[self.trial];
        if combat.last_swing == Some(SwingResult::Miss) {
            return Err(format!(
                "missed {} in drill {}",
                expected.zone.name(),
                self.trial + 1
            ));
        }
        if combat.hits <= self.trial as u32 {
            return Ok(false);
        }
        let correct = monster.last_impact.is_some_and(|impact| {
            impact.zone == expected.zone
                && impact.damage == expected.damage
                && impact.broke_foreleg == (expected.foreleg == 0)
        });
        if !correct || monster.hp != expected.hp || monster.foreleg_hp != expected.foreleg {
            return Err(format!(
                "drill {} expected {} damage to {}, HP {} and leg {}, got {:?}, HP {} and leg {}",
                self.trial + 1,
                expected.damage,
                expected.zone.name(),
                expected.hp,
                expected.foreleg,
                monster.last_impact,
                monster.hp,
                monster.foreleg_hp
            ));
        }
        if expected.foreleg == 0 {
            if monster.phase(1.0) != MonsterPhase::Stagger {
                return Err("the foreleg broke without staggering the monster".into());
            }
            self.break_frames += 1;
            return Ok(self.break_frames >= 5);
        }
        if combat.is_ready() {
            self.trial += 1;
            self.launched = false;
        }
        Ok(false)
    }
}

fn script_running(smoke: Res<SmokeTest>) -> bool {
    !smoke.ready && smoke.failure.is_none()
}

fn feed_script(
    mut smoke: ResMut<SmokeTest>,
    mut input: ResMut<Controls>,
    mut camera: ResMut<CameraRig>,
    mut hunter: ResMut<HunterState>,
    combat: Res<Combat>,
    mut monster: ResMut<Monster>,
) {
    smoke.drive(&mut input, &mut camera, &mut hunter, &combat, &mut monster);
}

fn check_script(mut smoke: ResMut<SmokeTest>, combat: Res<Combat>, monster: Res<Monster>) {
    smoke.check(&combat, &monster);
}

fn capture(mut commands: Commands, mut smoke: ResMut<SmokeTest>, time: Res<Time<Real>>) {
    if smoke.failure.is_some() || time.elapsed_secs() > 30.0 {
        let reason = smoke.failure.as_deref().unwrap_or("renderer timeout");
        error!(
            "Combat smoke test failed at tick {} with {:?}: {reason}.",
            smoke.tick, smoke.scenario
        );
        commands.write_message(AppExit::error());
    } else if smoke.ready && !smoke.capture_started {
        smoke.capture_started = true;
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_capture);
    }
}

fn save_capture(event: On<ScreenshotCaptured>, mut commands: Commands, smoke: Res<SmokeTest>) {
    let path = std::env::temp_dir().join(smoke.scenario.image_name());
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
                "Combat smoke test passed ({}). Saved {}.",
                smoke.scenario.summary(),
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
        locomotion::Arena,
    };

    fn run_drill(scenario: Scenario) -> (SmokeTest, Combat, Monster) {
        let mut smoke = SmokeTest::new(scenario);
        let mut input = Controls::default();
        let mut camera = CameraRig::default();
        let mut hunter = HunterState::default();
        let mut combat = Combat::default();
        let mut monster = Monster::default();
        let arena = Arena::default();
        for _ in 0..800 {
            smoke.drive(&mut input, &mut camera, &mut hunter, &combat, &mut monster);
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
            if smoke.ready || smoke.failure.is_some() {
                break;
            }
        }
        assert!(
            smoke.ready,
            "tick {}, {:?}, hunter {:?}, enemy {:?}, hunter HP {}, enemy HP {}, failure {:?}",
            smoke.tick,
            smoke.scenario,
            hunter.position,
            monster.position(),
            combat.hp,
            monster.hp,
            smoke.failure
        );
        (smoke, combat, monster)
    }

    #[test]
    fn smoke_script_evades_a_bite_and_checks_both_damage_directions() {
        let (_, combat, monster) = run_drill(Scenario::Fight(FightSmoke::default()));
        assert_eq!(combat.hits, 1);
        assert!(monster.hp < MONSTER_HP);
    }

    #[test]
    fn parts_smoke_distinguishes_head_leg_and_body_and_breaks_the_leg_with_three_axe_strikes() {
        let (_, combat, monster) = run_drill(Scenario::Parts(PartsSmoke::default()));
        assert_eq!(combat.hits, 5);
        assert_eq!(monster.hp, 190);
        assert_eq!(monster.foreleg_hp, 0);
        assert_eq!(monster.phase(1.0), MonsterPhase::Stagger);
    }
}
