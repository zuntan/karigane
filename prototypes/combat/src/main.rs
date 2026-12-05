//! Third-person axe and dodge practice in a small arena.

mod combat;
mod controller;
mod locomotion;
mod monster;
mod monster_view;
mod presentation;
mod smoke;

use bevy::{app::AppExit, prelude::*};

use controller::ControllerPlugin;
use presentation::PresentationPlugin;

fn main() -> AppExit {
    let mut app = App::new();
    app.insert_resource(ClearColor(Color::srgb(0.075, 0.095, 0.12)))
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Karigane | Training hunt".into(),
                resolution: (1280, 720).into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins((ControllerPlugin, PresentationPlugin))
        .add_systems(Update, quit_on_escape);

    for argument in std::env::args().skip(1) {
        match argument.as_str() {
            "--smoke-test" => app.add_plugins(smoke::SmokeTestPlugin::Fight),
            "--parts-smoke-test" => app.add_plugins(smoke::SmokeTestPlugin::Parts),
            _ => continue,
        };
        break;
    }

    app.run()
}

fn quit_on_escape(input: Res<ButtonInput<KeyCode>>, mut commands: Commands) {
    if input.just_pressed(KeyCode::Escape) {
        commands.write_message(AppExit::Success);
    }
}
