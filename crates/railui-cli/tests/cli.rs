use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use tempfile::tempdir;

fn railui() -> Command {
    Command::new(env!("CARGO_BIN_EXE_railui"))
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("workspace root")
        .to_path_buf()
}

fn run(cwd: &Path, args: &[&str]) -> Output {
    railui()
        .current_dir(cwd)
        .args(args)
        .output()
        .expect("railui should run")
}

fn s(path: &Path) -> &str {
    path.to_str().expect("utf-8 path")
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn new_shop(base: &Path) -> PathBuf {
    let shop = base.join("shop");
    let root = workspace_root();
    let out = run(base, &["new", s(&shop), "--framework-path", s(&root)]);
    assert!(
        out.status.success(),
        "new failed: stdout={} stderr={}",
        stdout(&out),
        stderr(&out)
    );
    shop
}

#[test]
fn version_and_help_exit_zero() {
    let dir = tempdir().unwrap();
    let version = run(dir.path(), &["--version"]);
    assert_eq!(version.status.code(), Some(0));
    assert!(
        stdout(&version).contains("railui 1.0.0"),
        "{}",
        stdout(&version)
    );

    let help = run(dir.path(), &["--help"]);
    assert_eq!(help.status.code(), Some(0));
    let text = stdout(&help);
    for expected in [
        "new <PATH>",
        "generate resource",
        "dev [--project",
        "studio",
        "migrate",
        "doctor",
        "bench",
        "Exit codes",
    ] {
        assert!(
            text.contains(expected),
            "help missing `{expected}`:\n{text}"
        );
    }
    assert!(stderr(&help).is_empty());
}

#[test]
fn usage_errors_exit_two() {
    let dir = tempdir().unwrap();
    for args in [
        &[][..],
        &["bogus"][..],
        &["new"][..],
        &["generate", "--bogus"][..],
        &["generate", "resource", "Post"][..],
        &["migrate", "--release"][..],
        &["bench", "--rows", "nope"][..],
    ] {
        let out = run(dir.path(), args);
        assert_eq!(
            out.status.code(),
            Some(2),
            "args={args:?} stdout={} stderr={}",
            stdout(&out),
            stderr(&out)
        );
        assert!(
            !stderr(&out).is_empty(),
            "args={args:?} should explain the error"
        );
    }
}

#[test]
fn new_creates_project_and_refuses_non_empty_target() {
    let dir = tempdir().unwrap();
    let root = workspace_root();
    let shop = dir.path().join("My Shop");
    let out = run(dir.path(), &["new", s(&shop), "--framework-path", s(&root)]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert!(stdout(&out).contains(&format!("Created {}", s(&shop))));

    for rel in [
        ".gitignore",
        "Cargo.toml",
        "README.md",
        "schema.json",
        "migrations/.gitkeep",
        "screens/.gitkeep",
        "src/main.rs",
        "src/actions.rs",
        "src/generated/mod.rs",
        "src/generated/models.rs",
    ] {
        assert!(shop.join(rel).is_file(), "missing {rel}");
    }
    let cargo = fs::read_to_string(shop.join("Cargo.toml")).unwrap();
    assert!(cargo.contains("name = \"my-shop\""), "{cargo}");
    assert!(cargo.contains("edition = \"2024\""), "{cargo}");
    let runtime = root.join("crates").join("railui-runtime");
    assert!(
        cargo.contains(&format!("path = \"{}\"", runtime.display())),
        "{cargo}"
    );
    let schema = fs::read_to_string(shop.join("schema.json")).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&schema).unwrap();
    assert_eq!(parsed["version"], 1);
    assert_eq!(parsed["resources"].as_array().unwrap().len(), 0);

    let again = run(dir.path(), &["new", s(&shop), "--framework-path", s(&root)]);
    assert_eq!(again.status.code(), Some(1));
    assert!(
        stderr(&again).contains("already exists"),
        "{}",
        stderr(&again)
    );

    let named = dir.path().join("whatever");
    let out = run(
        dir.path(),
        &[
            "new",
            s(&named),
            "--name",
            "custom-name",
            "--framework-path",
            s(&root),
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let cargo = fs::read_to_string(named.join("Cargo.toml")).unwrap();
    assert!(cargo.contains("name = \"custom-name\""));
}

#[test]
fn walkthrough_generate_migrate_doctor_bench() {
    let dir = tempdir().unwrap();
    let shop = new_shop(dir.path());
    let root = workspace_root();

    let generated = run(
        dir.path(),
        &[
            "generate",
            "resource",
            "Post",
            "title:text:required:searchable",
            "body:long_text:searchable",
            "published:boolean:default=false",
            "--project",
            s(&shop),
        ],
    );
    assert_eq!(
        generated.status.code(),
        Some(0),
        "stderr={}",
        stderr(&generated)
    );
    let gen_out = stdout(&generated);
    assert!(gen_out.contains("0001_create_posts.sql"), "{gen_out}");
    assert!(gen_out.contains("posts.list.json"), "{gen_out}");

    assert!(shop.join("migrations/0001_create_posts.sql").is_file());
    for screen in ["posts.list.json", "posts.new.json", "posts.edit.json"] {
        assert!(
            shop.join("screens").join(screen).is_file(),
            "missing {screen}"
        );
    }
    let schema_text = fs::read_to_string(shop.join("schema.json")).unwrap();
    let schema: serde_json::Value = serde_json::from_str(&schema_text).unwrap();
    let resources = schema["resources"].as_array().unwrap();
    assert_eq!(resources.len(), 1);
    assert_eq!(resources[0]["name"], "Post");
    assert_eq!(resources[0]["table"], "posts");
    assert_eq!(resources[0]["fields"].as_array().unwrap().len(), 3);
    let models = fs::read_to_string(shop.join("src/generated/models.rs")).unwrap();
    for expected in [
        "pub struct Post",
        "pub id: i64",
        "pub title: String",
        "pub body: Option<String>",
        "pub published: Option<bool>",
    ] {
        assert!(
            models.contains(expected),
            "models missing `{expected}`:\n{models}"
        );
    }
    let migration = fs::read_to_string(shop.join("migrations/0001_create_posts.sql")).unwrap();
    assert!(migration.contains("CREATE TABLE \"posts\""));
    assert!(migration.contains("railui_fts_posts"));
    assert!(migration.contains("CREATE TRIGGER"));

    let regenerate = run(dir.path(), &["generate", "--project", s(&shop)]);
    assert_eq!(regenerate.status.code(), Some(0), "{}", stderr(&regenerate));
    assert!(
        stdout(&regenerate).contains("skipped"),
        "{}",
        stdout(&regenerate)
    );

    let migrate = run(dir.path(), &["migrate", "--project", s(&shop)]);
    assert_eq!(migrate.status.code(), Some(0), "{}", stderr(&migrate));
    assert!(
        stdout(&migrate).contains("Applied 1 migration(s)"),
        "{}",
        stdout(&migrate)
    );
    assert!(shop.join("railui.db").is_file());
    let second_migrate = run(dir.path(), &["migrate", "--project", s(&shop)]);
    assert_eq!(second_migrate.status.code(), Some(0));
    assert!(stdout(&second_migrate).contains("No pending migrations"));

    let doctor = run(dir.path(), &["doctor", "--project", s(&shop)]);
    assert_eq!(doctor.status.code(), Some(0), "stderr={}", stderr(&doctor));
    let doctor_out = stdout(&doctor);
    for expected in [
        "[ok] schema.json: 1 resource(s) validated",
        "[ok] screens: 3 screen(s) validated",
        "[ok] migrations:",
        "[ok] database: Post = 0 row(s)",
        "All checks passed.",
    ] {
        assert!(
            doctor_out.contains(expected),
            "doctor missing `{expected}`:\n{doctor_out}"
        );
    }

    let bench = run(
        dir.path(),
        &[
            "bench",
            "--rows",
            "200",
            "--queries",
            "5",
            "--project",
            s(&shop),
        ],
    );
    assert_eq!(bench.status.code(), Some(0), "stderr={}", stderr(&bench));
    let report: serde_json::Value = serde_json::from_str(&stdout(&bench)).unwrap();
    assert_eq!(report["rows"], 200);
    assert_eq!(report["queries"], 5);
    assert_eq!(report["samples_ms"].as_array().unwrap().len(), 5);
    for key in ["median_ms", "p95_ms", "min_ms", "max_ms"] {
        assert!(
            report[key].is_number(),
            "bench missing numeric `{key}`: {report}"
        );
    }

    // Duplicate resource must fail with code 1 and leave schema bytes untouched.
    let before = fs::read(shop.join("schema.json")).unwrap();
    let duplicate = run(
        dir.path(),
        &[
            "generate",
            "resource",
            "Post",
            "title:text:required",
            "--project",
            s(&shop),
        ],
    );
    assert_eq!(duplicate.status.code(), Some(1));
    assert!(
        stderr(&duplicate).contains("RAILUI_RESOURCE_EXISTS"),
        "{}",
        stderr(&duplicate)
    );
    assert_eq!(before, fs::read(shop.join("schema.json")).unwrap());

    // The generated app's Cargo manifest should point at the checkout root we passed.
    let cargo = fs::read_to_string(shop.join("Cargo.toml")).unwrap();
    assert!(
        cargo.contains(
            &root
                .join("crates")
                .join("railui-runtime")
                .display()
                .to_string()
        )
    );
}

#[test]
fn table_override_and_field_spec_error() {
    let dir = tempdir().unwrap();
    let shop = new_shop(dir.path());

    let out = run(
        dir.path(),
        &[
            "generate",
            "resource",
            "Category",
            "name:text:required",
            "--table",
            "categories",
            "--project",
            s(&shop),
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert!(shop.join("migrations/0001_create_categories.sql").is_file());
    for screen in [
        "categories.list.json",
        "categories.new.json",
        "categories.edit.json",
    ] {
        assert!(
            shop.join("screens").join(screen).is_file(),
            "missing {screen}"
        );
    }
    let models = fs::read_to_string(shop.join("src/generated/models.rs")).unwrap();
    assert!(models.contains("pub struct Category"));

    let bad = run(
        dir.path(),
        &[
            "generate",
            "resource",
            "Thing",
            "count:number",
            "--project",
            s(&shop),
        ],
    );
    assert_eq!(bad.status.code(), Some(1));
    assert!(
        stderr(&bad).contains("RAILUI_FIELD_SPEC"),
        "{}",
        stderr(&bad)
    );
    assert!(!shop.join("migrations/0002_create_things.sql").exists());
}

#[test]
fn doctor_is_read_only_and_reports_pending_migrations() {
    let dir = tempdir().unwrap();
    let shop = new_shop(dir.path());
    let generated = run(
        dir.path(),
        &[
            "generate",
            "resource",
            "Post",
            "title:text:required",
            "--project",
            s(&shop),
        ],
    );
    assert_eq!(generated.status.code(), Some(0), "{}", stderr(&generated));
    assert!(!shop.join("railui.db").exists());

    let doctor = run(dir.path(), &["doctor", "--project", s(&shop)]);
    assert_eq!(
        doctor.status.code(),
        Some(0),
        "stdout={} stderr={}",
        stdout(&doctor),
        stderr(&doctor)
    );
    assert!(
        stdout(&doctor).contains("not created yet"),
        "{}",
        stdout(&doctor)
    );
    assert!(
        !shop.join("railui.db").exists(),
        "doctor must not create railui.db"
    );

    let migrate = run(dir.path(), &["migrate", "--project", s(&shop)]);
    assert_eq!(migrate.status.code(), Some(0), "{}", stderr(&migrate));
    assert!(shop.join("railui.db").is_file());

    fs::write(
        shop.join("migrations/0002_add_note.sql"),
        "ALTER TABLE \"posts\" ADD COLUMN \"note\" TEXT;\n",
    )
    .unwrap();
    let pending = run(dir.path(), &["doctor", "--project", s(&shop)]);
    assert_eq!(
        pending.status.code(),
        Some(1),
        "stdout={} stderr={}",
        stdout(&pending),
        stderr(&pending)
    );
    assert!(
        stdout(&pending).contains("1 pending"),
        "{}",
        stdout(&pending)
    );

    let pending_again = run(dir.path(), &["doctor", "--project", s(&shop)]);
    assert_eq!(
        pending_again.status.code(),
        Some(1),
        "doctor must not apply pending migrations"
    );
    assert!(
        stdout(&pending_again).contains("1 pending"),
        "{}",
        stdout(&pending_again)
    );

    let migrate2 = run(dir.path(), &["migrate", "--project", s(&shop)]);
    assert_eq!(migrate2.status.code(), Some(0), "{}", stderr(&migrate2));
    let clean = run(dir.path(), &["doctor", "--project", s(&shop)]);
    assert_eq!(
        clean.status.code(),
        Some(0),
        "stdout={} stderr={}",
        stdout(&clean),
        stderr(&clean)
    );
    assert!(
        stdout(&clean).contains("2 applied, 0 pending"),
        "{}",
        stdout(&clean)
    );
}

#[test]
fn missing_project_and_invalid_screen_exit_codes() {
    let dir = tempdir().unwrap();
    let missing = dir.path().join("nope");
    let out = run(dir.path(), &["migrate", "--project", s(&missing)]);
    assert_eq!(out.status.code(), Some(3), "stderr={}", stderr(&out));

    let out = run(dir.path(), &["doctor", "--project", s(&missing)]);
    assert_eq!(out.status.code(), Some(3), "stderr={}", stderr(&out));

    let shop = new_shop(dir.path());
    let generated = run(
        dir.path(),
        &[
            "generate",
            "resource",
            "Post",
            "title:text:required",
            "--project",
            s(&shop),
        ],
    );
    assert_eq!(generated.status.code(), Some(0), "{}", stderr(&generated));

    fs::write(shop.join("screens/broken.list.json"), "{ not json").unwrap();
    let doctor = run(dir.path(), &["doctor", "--project", s(&shop)]);
    assert_eq!(
        doctor.status.code(),
        Some(1),
        "stdout={} stderr={}",
        stdout(&doctor),
        stderr(&doctor)
    );
    assert!(!stderr(&doctor).is_empty());
}
