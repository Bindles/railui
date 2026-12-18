use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};

use railui_codegen::{
    CodegenError, GenerateReport, NewProjectOptions, alter_resource_with_weights, generate_models,
    generate_resource, resource_from_specs_for_alter_with_weights,
    resource_from_specs_with_weights, scaffold_project,
};
use railui_core::{ValidationError, load_all_screens, load_schema};
use railui_data::{DataError, Repository, run_bench};

const EXIT_OK: i32 = 0;
const EXIT_USER: i32 = 1;
const EXIT_USAGE: i32 = 2;
const EXIT_IO: i32 = 3;

#[derive(Debug)]
enum CliError {
    Usage(String),
    User(String),
    Io(String),
}

impl CliError {
    fn code(&self) -> i32 {
        match self {
            CliError::Usage(_) => EXIT_USAGE,
            CliError::User(_) => EXIT_USER,
            CliError::Io(_) => EXIT_IO,
        }
    }

    fn message(&self) -> Option<&str> {
        match self {
            CliError::Usage(msg) | CliError::User(msg) | CliError::Io(msg) => Some(msg),
        }
    }
}

fn main() {
    let code = match run() {
        Ok(code) => code,
        Err(err) => {
            if let Some(message) = err.message() {
                for line in message.lines() {
                    eprintln!("{line}");
                }
            }
            err.code()
        }
    };
    std::process::exit(code);
}

fn run() -> Result<i32, CliError> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(command) = args.first() else {
        print_help(&mut std::io::stderr());
        return Err(CliError::Usage("missing command".to_string()));
    };
    let rest = &args[1..];
    match command.as_str() {
        "--help" | "-h" | "help" => {
            if rest.iter().any(|a| !a.starts_with('-')) {
                return Err(CliError::Usage(format!(
                    "`railui help` does not take arguments; got `{}`",
                    rest[0]
                )));
            }
            print_help(&mut std::io::stdout());
            Ok(EXIT_OK)
        }
        "--version" | "-V" | "-v" => {
            if !rest.is_empty() {
                return Err(CliError::Usage(
                    "`railui --version` does not take arguments".to_string(),
                ));
            }
            println!("railui {}", env!("CARGO_PKG_VERSION"));
            Ok(EXIT_OK)
        }
        "new" => cmd_new(rest),
        "generate" => cmd_generate(rest),
        "dev" => cmd_dev(rest),
        "studio" => cmd_studio(rest),
        "migrate" => cmd_migrate(rest),
        "build" => cmd_build(rest),
        "doctor" => cmd_doctor(rest),
        "bench" => cmd_bench(rest),
        other => Err(CliError::Usage(format!("unknown command `{other}`"))),
    }
}

fn print_help(out: &mut dyn std::io::Write) {
    let _ = write!(
        out,
        "railui {} - Rails-like native CRUD framework for Linux

USAGE:
  railui <command> [options]

COMMANDS:
  new <PATH> [--name <package>] [--framework-path <dir>] [--vendor]
      Create a new project. --vendor copies framework crates into the project.
  generate resource <Name> <field>... [--table <table>] [--alter] [--soft-delete] [--project <dir>]
      Add a resource, migration, screens, and Rust models. --alter adds fields to an existing resource.
      --soft-delete enables trash and restore for the resource.
  generate [--project <dir>]
      Regenerate Rust models from schema.json.
  dev [--project <dir>] [--release]
      Regenerate models and run the project app with cargo run.
  studio [--project <dir>] [--screen <id>]
      Open the visual screen builder.
  migrate [--project <dir>]
      Apply pending SQL migrations to railui.db.
  build [--project <dir>] [--release]
      Build the project app with cargo build.
  doctor [--project <dir>]
      Check schema, screens, migrations, and database health.
  bench [--project <dir>] [--rows <n>] [--queries <n>]
      Run the SQLite benchmark and print JSON timings.

Field spec:
  <name>:<type>[:required][:unique][:searchable][:in_list|:no_list][:weight=<n>][:references=<Resource>][:display=<field>][:default=<json>]

Exit codes:
  0 success | 1 validation/user error | 2 usage error | 3 environment or I/O error

Project commands use the current directory when --project is omitted.
",
        env!("CARGO_PKG_VERSION")
    );
}

fn framework_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf()
}

fn take_value(args: &[String], index: &mut usize, flag: &str) -> Result<String, CliError> {
    *index += 1;
    if *index >= args.len() {
        return Err(CliError::Usage(format!("option `{flag}` requires a value")));
    }
    Ok(args[*index].clone())
}

fn io_error(message: impl Into<String>) -> CliError {
    CliError::Io(message.into())
}

fn format_validation_errors(errors: &[ValidationError]) -> String {
    errors
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n")
}

fn errors_are_io(errors: &[ValidationError]) -> bool {
    errors.iter().all(|e| e.code.ends_with("_IO"))
}

fn core_errors(context: &str, errors: Vec<ValidationError>) -> CliError {
    let text = format_validation_errors(&errors);
    if errors_are_io(&errors) {
        CliError::Io(text)
    } else {
        CliError::User(format!("{context}\n{text}"))
    }
}

fn codegen_error(err: CodegenError) -> CliError {
    match err {
        CodegenError::Validation(errors) => {
            if errors_are_io(&errors) {
                CliError::Io(format_validation_errors(&errors))
            } else {
                CliError::User(format_validation_errors(&errors))
            }
        }
        CodegenError::Io { path, message } => {
            CliError::Io(format!("I/O error at {}: {message}", path.display()))
        }
        CodegenError::TargetNotEmpty(path) => CliError::User(format!(
            "target `{}` already exists and is not empty",
            path.display()
        )),
        CodegenError::Conflict(message) => CliError::User(message),
    }
}

fn data_error(context: &str, err: DataError) -> CliError {
    match err {
        DataError::Io(e) => CliError::Io(format!("{context}: {e}")),
        other => CliError::User(format!("{context}: {other}")),
    }
}

fn print_report(report: &GenerateReport) {
    for path in &report.created {
        println!("created {}", path.display());
    }
    for path in &report.updated {
        println!("updated {}", path.display());
    }
    for path in &report.skipped {
        println!("skipped {}", path.display());
    }
}

fn sanitize_package_name(path: &Path) -> String {
    let raw = path
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("railui-app");
    let mut name = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            name.push(ch.to_ascii_lowercase());
        } else if (ch == '-' || ch == '_' || ch.is_whitespace()) && !name.ends_with('-') {
            name.push('-');
        }
    }
    while name.ends_with('-') {
        name.pop();
    }
    if name.is_empty() {
        name.push_str("railui-app");
    } else if !name.as_bytes()[0].is_ascii_alphabetic() {
        name = format!("app-{name}");
    }
    name
}

fn project_from_flag(args: &[String]) -> Result<(PathBuf, bool), CliError> {
    // Shared parser for commands with only flags (dev, migrate, build, doctor).
    let mut project = PathBuf::from(".");
    let mut release = false;
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        match arg.as_str() {
            "--project" => {
                project = PathBuf::from(take_value(args, &mut index, "--project")?);
            }
            "--release" => release = true,
            "--help" | "-h" => {
                return Err(CliError::Usage(format!(
                    "use `railui --help` for usage (unexpected `{arg}`)"
                )));
            }
            other if other.starts_with('-') => {
                return Err(CliError::Usage(format!("unknown option `{other}`")));
            }
            other => {
                return Err(CliError::Usage(format!(
                    "unexpected argument `{other}` (use `--project <dir>` to choose a project)"
                )));
            }
        }
        index += 1;
    }
    Ok((project, release))
}

fn cmd_new(args: &[String]) -> Result<i32, CliError> {
    let mut name: Option<String> = None;
    let mut framework_path: Option<PathBuf> = None;
    let mut self_contained = false;
    let mut positionals: Vec<String> = Vec::new();
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        match arg.as_str() {
            "--name" => name = Some(take_value(args, &mut index, "--name")?),
            "--framework-path" => {
                framework_path = Some(PathBuf::from(take_value(
                    args,
                    &mut index,
                    "--framework-path",
                )?));
            }
            "--vendor" => self_contained = true,
            other if other.starts_with('-') => {
                return Err(CliError::Usage(format!(
                    "unknown option `{other}` for `railui new`"
                )));
            }
            other => positionals.push(other.to_string()),
        }
        index += 1;
    }
    if positionals.len() != 1 {
        return Err(CliError::Usage(
            "usage: railui new <PATH> [--name <package>] [--framework-path <dir>] [--vendor]"
                .to_string(),
        ));
    }
    let raw_path = &positionals[0];
    let target = PathBuf::from(raw_path);
    let package = name.unwrap_or_else(|| sanitize_package_name(&target));
    let framework = framework_path.unwrap_or_else(framework_root);
    let report = scaffold_project(&NewProjectOptions {
        name: package,
        dir: target.clone(),
        framework_root: framework,
        self_contained,
    })
    .map_err(codegen_error)?;
    print_report(&report);
    println!("Created {raw_path}");
    Ok(EXIT_OK)
}

fn cmd_generate(args: &[String]) -> Result<i32, CliError> {
    let mut project = PathBuf::from(".");
    let mut table: Option<String> = None;
    let mut alter = false;
    let mut soft_delete = false;
    let mut positionals: Vec<String> = Vec::new();
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        match arg.as_str() {
            "--project" => project = PathBuf::from(take_value(args, &mut index, "--project")?),
            "--table" => table = Some(take_value(args, &mut index, "--table")?),
            "--alter" => alter = true,
            "--soft-delete" => soft_delete = true,
            other if other.starts_with('-') => {
                return Err(CliError::Usage(format!(
                    "unknown option `{other}` for `railui generate`"
                )));
            }
            other => positionals.push(other.to_string()),
        }
        index += 1;
    }

    if positionals.is_empty() {
        if table.is_some() {
            return Err(CliError::Usage(
                "option `--table` is only valid with `generate resource`".to_string(),
            ));
        }
        if alter {
            return Err(CliError::Usage(
                "option `--alter` is only valid with `generate resource`".to_string(),
            ));
        }
        if soft_delete {
            return Err(CliError::Usage(
                "option `--soft-delete` is only valid with `generate resource`".to_string(),
            ));
        }
        let schema =
            load_schema(&project).map_err(|e| core_errors("could not load schema.json", e))?;
        let report = generate_models(&project, &schema).map_err(codegen_error)?;
        print_report(&report);
        return Ok(EXIT_OK);
    }
    if positionals[0] != "resource" {
        return Err(CliError::Usage(format!(
            "unknown generate target `{}`; use `railui generate resource <Name> <field>...` or `railui generate`",
            positionals[0]
        )));
    }
    if positionals.len() < 2 {
        return Err(CliError::Usage(
            "usage: railui generate resource <Name> <field>... [--table <table>] [--alter] [--soft-delete]"
                .to_string(),
        ));
    }
    if positionals.len() < 3 {
        return Err(CliError::Usage(
            "at least one field spec is required, for example title:text:required".to_string(),
        ));
    }
    let name = &positionals[1];
    let specs = &positionals[2..];
    let (mut resource, explicit_weights) = if alter {
        resource_from_specs_for_alter_with_weights(name, table.as_deref(), specs)
    } else {
        resource_from_specs_with_weights(name, table.as_deref(), specs)
    }
    .map_err(codegen_error)?;
    resource.soft_delete = soft_delete;
    let report = if alter {
        alter_resource_with_weights(&project, resource, &explicit_weights).map_err(codegen_error)?
    } else {
        generate_resource(&project, resource).map_err(codegen_error)?
    };
    print_report(&report);
    Ok(EXIT_OK)
}

fn cmd_dev(args: &[String]) -> Result<i32, CliError> {
    let (project, release) = project_from_flag(args)?;
    let schema = load_schema(&project).map_err(|e| core_errors("could not load schema.json", e))?;
    let report = generate_models(&project, &schema).map_err(codegen_error)?;
    print_report(&report);
    {
        let mut out = std::io::stdout();
        let _ = writeln!(out, "dev: screens/*.json reload live without restart.");
        let _ = writeln!(
            out,
            "dev: schema.json, migrations, Rust code, and Cargo.toml changes need a restart (stop and rerun `railui dev`)."
        );
        let _ = out.flush();
    }
    let mut command = Command::new("cargo");
    command.arg("run");
    if release {
        command.arg("--release");
    }
    let status = command
        .current_dir(&project)
        .status()
        .map_err(|e| io_error(format!("could not launch cargo: {e}")))?;
    Ok(status_code(status))
}

fn cmd_studio(args: &[String]) -> Result<i32, CliError> {
    let mut project = PathBuf::from(".");
    let mut screen: Option<String> = None;
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        match arg.as_str() {
            "--project" => project = PathBuf::from(take_value(args, &mut index, "--project")?),
            "--screen" => screen = Some(take_value(args, &mut index, "--screen")?),
            other if other.starts_with('-') => {
                return Err(CliError::Usage(format!(
                    "unknown option `{other}` for `railui studio`"
                )));
            }
            other => {
                return Err(CliError::Usage(format!(
                    "unexpected argument `{other}` (use `--project <dir>`)"
                )));
            }
        }
        index += 1;
    }
    if !project.join("schema.json").is_file() {
        return Err(io_error(format!(
            "project schema not found: {}",
            project.join("schema.json").display()
        )));
    }
    let project_abs = std::fs::canonicalize(&project).map_err(|e| {
        io_error(format!(
            "could not resolve project directory `{}`: {e}",
            project.display()
        ))
    })?;

    let mut command = match std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("railui-studio")))
        .filter(|path| path.is_file())
    {
        Some(studio_bin) => Command::new(studio_bin),
        None => {
            let manifest = framework_root().join("Cargo.toml");
            let mut cargo = Command::new("cargo");
            cargo.args([
                "run",
                "-q",
                "-p",
                "railui-studio",
                "--manifest-path",
                manifest.to_string_lossy().as_ref(),
                "--",
            ]);
            cargo
        }
    };
    command.arg(&project_abs);
    if let Some(id) = &screen {
        command.arg("--screen").arg(id);
    }
    let status = command
        .status()
        .map_err(|e| io_error(format!("could not launch railui-studio: {e}")))?;
    Ok(status_code(status))
}

fn cmd_migrate(args: &[String]) -> Result<i32, CliError> {
    let (project, release) = project_from_flag(args)?;
    if release {
        return Err(CliError::Usage(
            "unknown option `--release` for `railui migrate`".to_string(),
        ));
    }
    let schema = load_schema(&project).map_err(|e| core_errors("could not load schema.json", e))?;
    let db_path = project.join("railui.db");
    let mut repo =
        Repository::open(&db_path, schema).map_err(|e| data_error("could not open database", e))?;
    let report = repo
        .apply_migrations(&project.join("migrations"))
        .map_err(|e| data_error("migration failed", e))?;
    for missing in &report.missing_files {
        eprintln!("warning: applied migration file is missing: {missing}");
    }
    if report.applied.is_empty() {
        println!("No pending migrations.");
    } else {
        println!("Applied {} migration(s):", report.applied.len());
        for name in &report.applied {
            println!("  {name}");
        }
    }
    Ok(EXIT_OK)
}

fn cmd_build(args: &[String]) -> Result<i32, CliError> {
    let (project, release) = project_from_flag(args)?;
    if !project.join("schema.json").is_file() {
        return Err(io_error(format!(
            "project schema not found: {}",
            project.join("schema.json").display()
        )));
    }
    let mut command = Command::new("cargo");
    command.arg("build");
    if release {
        command.arg("--release");
    }
    let status = command
        .current_dir(&project)
        .status()
        .map_err(|e| io_error(format!("could not launch cargo: {e}")))?;
    Ok(status_code(status))
}

fn cmd_doctor(args: &[String]) -> Result<i32, CliError> {
    let (project, release) = project_from_flag(args)?;
    if release {
        return Err(CliError::Usage(
            "unknown option `--release` for `railui doctor`".to_string(),
        ));
    }
    if !project.is_dir() {
        return Err(io_error(format!(
            "project directory not found: {}",
            project.display()
        )));
    }
    println!("railui {} doctor", env!("CARGO_PKG_VERSION"));
    println!("project: {}", project.display());

    let schema_path = project.join("schema.json");
    if !schema_path.is_file() {
        return Err(io_error(format!(
            "project schema not found: {}",
            schema_path.display()
        )));
    }
    let schema =
        load_schema(&project).map_err(|e| core_errors("[fail] schema.json is invalid", e))?;
    println!(
        "[ok] schema.json: {} resource(s) validated",
        schema.resources.len()
    );

    let screens = load_all_screens(&project, &schema)
        .map_err(|e| core_errors("[fail] screens are invalid", e))?;
    println!("[ok] screens: {} screen(s) validated", screens.len());

    let db_path = project.join("railui.db");
    if !db_path.is_file() {
        println!("[ok] database: not created yet (no railui.db)");
        for resource in &schema.resources {
            println!(
                "[ok] database: {} = 0 row(s) (not created yet)",
                resource.name
            );
        }
        println!("All checks passed.");
        return Ok(EXIT_OK);
    }

    let repo = Repository::open_read_only(&db_path, schema.clone())
        .map_err(|e| data_error("[fail] could not open database", e))?;
    let status = repo
        .migration_status(&project.join("migrations"))
        .map_err(|e| data_error("[fail] could not check migrations", e))?;
    if !status.modified.is_empty() {
        println!(
            "[fail] migrations: applied file(s) changed: {}",
            status.modified.join(", ")
        );
        return Ok(EXIT_USER);
    }
    if !status.pending.is_empty() {
        println!(
            "[fail] migrations: {} pending ({}); run `railui migrate`",
            status.pending.len(),
            status.pending.join(", ")
        );
        return Ok(EXIT_USER);
    }
    for missing in &status.missing_files {
        println!("[warn] applied migration file is missing: {missing}");
    }
    println!(
        "[ok] migrations: {} applied, 0 pending, {} missing file(s)",
        status.applied,
        status.missing_files.len()
    );

    for resource in &schema.resources {
        let count = repo
            .count(&resource.name, None)
            .map_err(|e| data_error(&format!("[fail] could not count {}", resource.name), e))?;
        println!("[ok] database: {} = {} row(s)", resource.name, count);
    }
    println!("All checks passed.");
    Ok(EXIT_OK)
}

fn cmd_bench(args: &[String]) -> Result<i32, CliError> {
    let mut rows: usize = 100_000;
    let mut queries: usize = 30;
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        match arg.as_str() {
            "--project" => {
                let _ = take_value(args, &mut index, "--project")?;
            }
            "--rows" => {
                let value = take_value(args, &mut index, "--rows")?;
                rows = value.parse::<usize>().map_err(|_| {
                    CliError::Usage(format!(
                        "`--rows` must be a non-negative integer, got `{value}`"
                    ))
                })?;
            }
            "--queries" => {
                let value = take_value(args, &mut index, "--queries")?;
                queries = value.parse::<usize>().map_err(|_| {
                    CliError::Usage(format!(
                        "`--queries` must be a non-negative integer, got `{value}`"
                    ))
                })?;
            }
            other if other.starts_with('-') => {
                return Err(CliError::Usage(format!(
                    "unknown option `{other}` for `railui bench`"
                )));
            }
            other => {
                return Err(CliError::Usage(format!(
                    "unexpected argument `{other}` for `railui bench`"
                )));
            }
        }
        index += 1;
    }
    let report = run_bench(rows, queries).map_err(|e| data_error("benchmark failed", e))?;
    let json = serde_json::to_string_pretty(&report)
        .map_err(|e| io_error(format!("could not render benchmark JSON: {e}")))?;
    println!("{json}");
    Ok(EXIT_OK)
}

fn status_code(status: ExitStatus) -> i32 {
    status.code().unwrap_or(1)
}
