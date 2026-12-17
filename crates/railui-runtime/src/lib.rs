//! railui-runtime: native desktop runtime for railui projects.

pub mod actions;
mod app;
pub mod model;
pub mod store;
pub mod watch;

pub use actions::{ActionContext, ActionHandler, ActionOutcome, ActionRegistry};
pub use model::{DeleteArm, FormValues, blank_form, display_value, form_to_record, record_to_form};
pub use store::{RuntimeStore, UiError, map_data_error};
pub use watch::ScreenWatcher;

use std::path::Path;
use std::time::Instant;

use anyhow::anyhow;
use railui_core::{ValidationError, load_all_screens, load_schema};
use railui_ui::gpui::QuitMode;

use app::RuntimeApp;

/// Environment switches used by scripts and smoke checks.
pub(crate) fn flag_enabled(name: &str) -> bool {
    std::env::var(name)
        .map(|value| value == "1")
        .unwrap_or(false)
}

#[derive(Clone, Debug)]
pub struct RunOptions {
    pub watch: bool,
    pub start_screen: Option<String>,
}

impl Default for RunOptions {
    fn default() -> Self {
        Self {
            watch: true,
            start_screen: None,
        }
    }
}

impl RunOptions {
    pub fn from_env() -> Self {
        let watch = std::env::var("RAILUI_NO_WATCH")
            .map(|value| value != "1")
            .unwrap_or(true);
        let start_screen = std::env::var("RAILUI_START_SCREEN")
            .ok()
            .filter(|value| !value.trim().is_empty());
        Self {
            watch,
            start_screen,
        }
    }
}

fn format_validation(errors: &[ValidationError]) -> String {
    errors
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Entry point used by generated apps. Prints load errors and exits with code 1.
pub fn run_project(project_dir: impl AsRef<Path>, registry: ActionRegistry) {
    if let Err(error) = try_run_project(project_dir, registry, RunOptions::from_env()) {
        eprintln!("railui: {error:#}");
        std::process::exit(1);
    }
}

/// Testable startup path. Loads the project, applies migrations, and runs the
/// GPUI event loop on the main thread until the window closes.
pub fn try_run_project(
    project_dir: impl AsRef<Path>,
    registry: ActionRegistry,
    options: RunOptions,
) -> anyhow::Result<()> {
    let project_dir = project_dir.as_ref().to_path_buf();
    let schema = load_schema(&project_dir)
        .map_err(|errors| anyhow!("{}\n{}", project_dir.display(), format_validation(&errors)))?;
    let screens = load_all_screens(&project_dir, &schema)
        .map_err(|errors| anyhow!("{}\n{}", project_dir.display(), format_validation(&errors)))?;
    let store = RuntimeStore::open(&project_dir, schema.clone())
        .map_err(|error| anyhow!("{}", map_data_error(error).message))?;

    let started = Instant::now();
    let smoke = flag_enabled("RAILUI_SMOKE");

    railui_ui::gpui_platform::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx| {
            railui_ui::init(cx);
            let project_dir = project_dir.clone();
            let schema = schema.clone();
            railui_ui::open_window(cx, "railui", 1240.0, 800.0, move |window, cx| {
                let app = RuntimeApp::new(
                    project_dir,
                    schema,
                    screens,
                    store,
                    registry,
                    options,
                    started,
                    window,
                    cx,
                );
                if smoke {
                    eprintln!("railui: window opened");
                }
                app
            });
        });
    Ok(())
}
