//! railui-studio: freeform screen builder.

use std::path::Path;
use std::time::Instant;

use railui_ui::gpui::QuitMode;
use railui_ui::gpui_platform::application;

mod app;
mod canvas;
mod panels;
pub mod state;

/// Open the Studio window for a project. Prints a diagnostic and exits with
/// status 1 when the project or requested screen is invalid.
pub fn run(project_dir: impl AsRef<Path>, screen: Option<String>) {
    let started = Instant::now();
    let state = match state::StudioState::open(project_dir, screen.as_deref()) {
        Ok(state) => state,
        Err(err) => {
            eprintln!("railui studio: {err}");
            std::process::exit(1);
        }
    };

    let smoke = std::env::var("RAILUI_SMOKE")
        .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
        .unwrap_or(false);

    application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx| {
            railui_ui::init(cx);
            railui_ui::open_window(cx, "railui studio", 1400.0, 900.0, move |window, cx| {
                app::StudioApp::new(window, cx, state, started)
            });
            if smoke {
                eprintln!("railui: window opened");
            }
        });
}
