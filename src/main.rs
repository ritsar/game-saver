use libadwaita::prelude::*;
use libadwaita::Application;

mod actions;
mod models;
mod registry;
mod save_manager;
mod state;
mod ui;
mod util;

const APP_ID: &str = "org.gamesaver.GameSaver";

fn main() -> glib::ExitCode {
    env_logger::init();
    log::info!("Game Saver starting");

    let app = Application::builder()
        .application_id(APP_ID)
        .build();

    app.connect_activate(ui::build_ui);
    app.run()
}
