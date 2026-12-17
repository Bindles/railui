use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::ValidationError;
use crate::schema::{Schema, validate_schema};
use crate::screen::{ScreenDoc, validate_screen};

pub fn pretty_json<T: Serialize>(value: &T) -> Result<String, serde_json::Error> {
    let mut out = serde_json::to_string_pretty(value)?;
    out.push('\n');
    Ok(out)
}

/// Write bytes through a sibling temporary file and rename it into place.
pub fn write_atomic(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("railui-file");
    let tmp = parent.join(format!(".{file_name}.tmp-{}", std::process::id()));
    {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(contents)?;
        file.sync_all()?;
    }
    match fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(err) => {
            let _ = fs::remove_file(&tmp);
            Err(err)
        }
    }
}

fn io_error(code: &str, path: &Path, err: std::io::Error) -> ValidationError {
    ValidationError::new(code, path.display().to_string(), err.to_string())
}

pub fn load_schema(project_dir: &Path) -> Result<Schema, Vec<ValidationError>> {
    let path = project_dir.join("schema.json");
    let text =
        fs::read_to_string(&path).map_err(|err| vec![io_error("RAILUI_SCHEMA_IO", &path, err)])?;
    Schema::from_json_str(&text).map_err(|errors| {
        errors
            .into_iter()
            .map(|mut e| {
                if e.path == "schema.json" || !e.path.contains('/') {
                    e.path = format!("schema.json:{}", e.path);
                }
                e
            })
            .collect()
    })
}

pub fn load_screen(
    project_dir: &Path,
    schema: &Schema,
    path: &Path,
) -> Result<ScreenDoc, Vec<ValidationError>> {
    let text =
        fs::read_to_string(path).map_err(|err| vec![io_error("RAILUI_SCREEN_IO", path, err)])?;
    let screen = ScreenDoc::from_json_str(&text).map_err(|errors| {
        errors
            .into_iter()
            .map(|mut e| {
                e.path = format!("{}:{}", path.display(), e.path);
                e
            })
            .collect::<Vec<_>>()
    })?;
    if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
        if stem != screen.id {
            return Err(vec![ValidationError::new(
                "RAILUI_SCREEN_ID",
                path.display().to_string(),
                format!(
                    "file name `{stem}.json` does not match screen id `{}`",
                    screen.id
                ),
            )]);
        }
    }
    match validate_screen(schema, &screen) {
        Ok(()) => {
            let _ = project_dir;
            Ok(screen)
        }
        Err(errors) => Err(errors
            .into_iter()
            .map(|mut e| {
                e.path = format!("{}:{}", path.display(), e.path);
                e
            })
            .collect()),
    }
}

pub fn load_all_screens(
    project_dir: &Path,
    schema: &Schema,
) -> Result<Vec<ScreenDoc>, Vec<ValidationError>> {
    let dir = project_dir.join("screens");
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let entries =
        fs::read_dir(&dir).map_err(|err| vec![io_error("RAILUI_SCREENS_IO", &dir, err)])?;
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| path.extension().and_then(|e| e.to_str()) == Some("json"))
        .collect();
    paths.sort();
    let mut screens = Vec::new();
    let mut errors = Vec::new();
    for path in paths {
        match load_screen(project_dir, schema, &path) {
            Ok(screen) => screens.push(screen),
            Err(mut errs) => errors.append(&mut errs),
        }
    }
    if errors.is_empty() {
        screens.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(screens)
    } else {
        Err(errors)
    }
}

/// Validate and save a schema as pretty JSON.
pub fn save_schema(project_dir: &Path, schema: &Schema) -> Result<(), Vec<ValidationError>> {
    validate_schema(schema)?;
    let text = schema.to_json_pretty().map_err(|err| {
        vec![ValidationError::new(
            "RAILUI_SCHEMA_JSON",
            "schema.json",
            err.to_string(),
        )]
    })?;
    let path = project_dir.join("schema.json");
    write_atomic(&path, text.as_bytes())
        .map_err(|err| vec![io_error("RAILUI_SCHEMA_IO", &path, err)])
}
