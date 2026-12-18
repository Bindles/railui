//! railui-runtime: native desktop runtime for railui projects.

pub mod actions;
mod app;
pub mod model;
pub mod store;
pub mod watch;

pub use actions::{
    ActionContext, ActionHandler, ActionOutcome, ActionRegistry, ActionTask, AsyncActionHandler,
};
pub use model::{
    DeleteArm, FormValues, blank_form, display_record_value, display_value, form_to_record,
    record_is_trashed, record_to_form,
};
pub use railui_data::{
    DataError, FieldError, FieldErrorCode, ListQuery, ListResult, MigrationReport, MigrationStatus,
    Page, Record, Repository, Sort, SortDir,
};
pub use store::{RuntimeStore, UiError, map_data_error};
pub use watch::{SchemaWatcher, ScreenWatcher};

use std::path::{Path, PathBuf};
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

/// Return the first directory in `start` and up to `max_ancestors` parent
/// steps that contains a `schema.json` file.
pub fn find_project_dir(start: &Path, max_ancestors: usize) -> Option<PathBuf> {
    let mut current = Some(start);
    for _ in 0..=max_ancestors {
        let dir = current?;
        if dir.join("schema.json").is_file() {
            return Some(dir.to_path_buf());
        }
        current = dir.parent();
    }
    None
}

/// Resolve a project folder at runtime. An explicit `RAILUI_PROJECT_DIR` wins;
/// otherwise the current directory and then the executable directory are
/// searched upward for `schema.json`, checking each directory plus up to 8
/// ancestor levels.
pub fn resolve_project_dir(
    env_override: Option<&Path>,
    cwd: &Path,
    exe_dir: Option<&Path>,
) -> Result<PathBuf, String> {
    if let Some(dir) = env_override.filter(|path| !path.as_os_str().is_empty()) {
        let schema = dir.join("schema.json");
        if schema.is_file() {
            return Ok(dir.to_path_buf());
        }
        return Err(format!(
            "RAILUI_PROJECT_DIR points to `{}` but `{}` was not found. Set RAILUI_PROJECT_DIR to a project folder containing schema.json.",
            dir.display(),
            schema.display()
        ));
    }
    if let Some(dir) = find_project_dir(cwd, 8) {
        return Ok(dir);
    }
    if let Some(dir) = exe_dir.and_then(|dir| find_project_dir(dir, 8)) {
        return Ok(dir);
    }
    Err(
        "no railui project found. Run the app from a project folder containing schema.json, put schema.json next to the binary, or set RAILUI_PROJECT_DIR=<dir>."
            .to_string(),
    )
}

/// Entry point used by generated apps. Resolves the project folder at runtime
/// and calls `run_project`. Prints load errors and exits with code 1.
pub fn run_project_default(registry: ActionRegistry) {
    let env_override = std::env::var_os("RAILUI_PROJECT_DIR").map(PathBuf::from);
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    match resolve_project_dir(env_override.as_deref(), &cwd, exe_dir.as_deref()) {
        Ok(project_dir) => run_project(project_dir, registry),
        Err(message) => {
            eprintln!("railui: {message}");
            std::process::exit(1);
        }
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
    let project_load_started = Instant::now();
    let schema = load_schema(&project_dir)
        .map_err(|errors| anyhow!("{}\n{}", project_dir.display(), format_validation(&errors)))?;
    let screens = load_all_screens(&project_dir, &schema)
        .map_err(|errors| anyhow!("{}\n{}", project_dir.display(), format_validation(&errors)))?;
    let store = RuntimeStore::open(&project_dir, schema.clone())
        .map_err(|error| anyhow!("{}", map_data_error(error).message))?;
    store
        .verify_schema_matches_database()
        .map_err(|message| anyhow!("schema/database mismatch: {message}"))?;
    let project_load_ms = project_load_started.elapsed().as_millis();
    if flag_enabled("RAILUI_TRACE") {
        eprintln!("railui: project load took {project_load_ms} ms");
    }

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
