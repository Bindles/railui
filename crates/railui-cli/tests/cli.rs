use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use railui_core::load_schema;
use railui_data::{ListQuery, Page, Repository};
use serde_json::json;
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
        "--vendor",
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
fn new_vendor_copies_framework_crates() {
    let dir = tempdir().unwrap();
    let root = workspace_root();
    let shop = dir.path().join("vendored");
    let out = run(
        dir.path(),
        &[
            "new",
            "--vendor",
            s(&shop),
            "--name",
            "vendored-app",
            "--framework-path",
            s(&root),
        ],
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "stdout={} stderr={}",
        stdout(&out),
        stderr(&out)
    );
    assert!(stdout(&out).contains(&format!("Created {}", s(&shop))));
    for crate_name in ["railui-core", "railui-data", "railui-ui", "railui-runtime"] {
        let crate_root = shop.join("vendor/railui/crates").join(crate_name);
        assert!(
            crate_root.join("Cargo.toml").is_file(),
            "missing vendored Cargo.toml for {crate_name}"
        );
        assert!(
            crate_root.join("src/lib.rs").is_file(),
            "missing vendored src/lib.rs for {crate_name}"
        );
    }
    let cargo = fs::read_to_string(shop.join("Cargo.toml")).unwrap();
    assert!(cargo.contains("name = \"vendored-app\""), "{cargo}");
    assert!(
        cargo.contains("railui-runtime = { path = \"vendor/railui/crates/railui-runtime\" }"),
        "{cargo}"
    );
    assert!(!cargo.contains(&root.display().to_string()), "{cargo}");
    let readme = fs::read_to_string(shop.join("README.md")).unwrap();
    assert!(readme.contains("vendor/railui/crates"));
    assert!(readme.contains("outside the railui source checkout"));
    let main = fs::read_to_string(shop.join("src/main.rs")).unwrap();
    assert!(main.contains("run_project_default(registry)"));
    assert!(!main.contains("CARGO_MANIFEST_DIR"));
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
            "title:text:required:searchable:weight=4",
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
    assert_eq!(resources[0]["fields"][0]["search_weight"], 4.0);
    assert!(resources[0]["fields"][1].get("search_weight").is_none());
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
    assert!(migration.contains("railui_fts_posts_cjk"));
    assert!(migration.contains("tokenize='trigram remove_diacritics 2'"));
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

    // The generated migration creates both FTS indexes and triggers; CJK
    // substring search works through the generated database.
    {
        let schema = load_schema(&shop).unwrap();
        let mut repo = Repository::open(shop.join("railui.db"), schema).unwrap();
        repo.insert(
            "Post",
            json!({"title": "东京塔的早晨", "body": "散步", "published": false})
                .as_object()
                .unwrap(),
        )
        .unwrap();
        repo.insert(
            "Post",
            json!({"title": "Tokyo notes", "body": "东京塔", "published": false})
                .as_object()
                .unwrap(),
        )
        .unwrap();
        let long = repo
            .list(
                "Post",
                &ListQuery {
                    search: Some("东京塔".into()),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(long.total, 2);
        let short = repo
            .list(
                "Post",
                &ListQuery {
                    search: Some("早晨".into()),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(short.total, 1);
        assert_eq!(short.rows[0]["title"], json!("东京塔的早晨"));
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
    assert_eq!(report["terms"].as_array().unwrap().len(), 5);
    assert_eq!(report["broad_prefix"].as_array().unwrap().len(), 5);
    for key in ["median_ms", "p95_ms", "min_ms", "max_ms"] {
        assert!(
            report[key].is_number(),
            "bench missing numeric `{key}`: {report}"
        );
    }

    // An explicit :weight=1 with --alter resets the stored weight without a migration.
    let reset = run(
        dir.path(),
        &[
            "generate",
            "resource",
            "Post",
            "title:text:required:searchable:weight=1",
            "body:long_text:searchable",
            "published:boolean:default=false",
            "--alter",
            "--project",
            s(&shop),
        ],
    );
    assert_eq!(reset.status.code(), Some(0), "stderr={}", stderr(&reset));
    assert!(!stdout(&reset).contains("created"), "{}", stdout(&reset));
    let schema = load_schema(&shop).unwrap();
    assert_eq!(
        schema
            .resource("Post")
            .unwrap()
            .field("title")
            .unwrap()
            .search_weight,
        1.0
    );
    assert!(!schema.to_json_pretty().unwrap().contains("search_weight"));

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

    let bad_weight = run(
        dir.path(),
        &[
            "generate",
            "resource",
            "Thing",
            "name:text:searchable:weight=0",
            "--project",
            s(&shop),
        ],
    );
    assert_eq!(bad_weight.status.code(), Some(1));
    assert!(
        stderr(&bad_weight).contains("RAILUI_FIELD_SPEC"),
        "{}",
        stderr(&bad_weight)
    );
    assert!(!shop.join("migrations/0002_create_things.sql").exists());
}

#[test]
fn generate_resource_alter_adds_field_and_migrates_existing_rows() {
    let dir = tempdir().unwrap();
    let shop = new_shop(dir.path());
    let base_specs = [
        "title:text:required:searchable",
        "body:long_text:searchable",
        "published:boolean:default=false",
    ];
    let mut args = vec![
        "generate",
        "resource",
        "Post",
        base_specs[0],
        base_specs[1],
        base_specs[2],
        "--project",
        s(&shop),
    ];
    let out = run(dir.path(), &args);
    assert_eq!(out.status.code(), Some(0), "stderr={}", stderr(&out));
    let migrate = run(dir.path(), &["migrate", "--project", s(&shop)]);
    assert_eq!(
        migrate.status.code(),
        Some(0),
        "stderr={}",
        stderr(&migrate)
    );

    // Seed a row with the original schema.
    {
        let schema = load_schema(&shop).unwrap();
        let mut repo = Repository::open(shop.join("railui.db"), schema).unwrap();
        repo.insert(
            "Post",
            json!({"title": "Before alter", "body": "old body", "published": false})
                .as_object()
                .unwrap(),
        )
        .unwrap();
    }
    let screen_before = fs::read_to_string(shop.join("screens/posts.list.json")).unwrap();

    // Editing a resource without --alter still reports the duplicate error.
    let duplicate = run(dir.path(), &args);
    assert_eq!(duplicate.status.code(), Some(1));
    assert!(stderr(&duplicate).contains("RAILUI_RESOURCE_EXISTS"));
    assert!(
        stderr(&duplicate).contains("--alter"),
        "{}",
        stderr(&duplicate)
    );

    args = vec![
        "generate",
        "resource",
        "Post",
        base_specs[0],
        base_specs[1],
        base_specs[2],
        "summary:text:searchable",
        "rank:integer:default=3",
        "slug:text:unique",
        "--alter",
        "--project",
        s(&shop),
    ];
    let altered = run(dir.path(), &args);
    assert_eq!(
        altered.status.code(),
        Some(0),
        "stdout={} stderr={}",
        stdout(&altered),
        stderr(&altered)
    );
    let altered_out = stdout(&altered);
    assert!(
        altered_out.contains("0002_alter_posts.sql"),
        "{altered_out}"
    );
    assert!(altered_out.contains("updated"), "{altered_out}");
    let migration = fs::read_to_string(shop.join("migrations/0002_alter_posts.sql")).unwrap();
    assert!(migration.contains("ALTER TABLE \"posts\" ADD COLUMN \"summary\" TEXT;"));
    assert!(migration.contains("ALTER TABLE \"posts\" ADD COLUMN \"rank\" INTEGER DEFAULT 3;"));
    assert!(migration.contains("railui_fts_posts"));
    assert_eq!(
        fs::read_to_string(shop.join("screens/posts.list.json")).unwrap(),
        screen_before,
        "alter must not overwrite existing screens"
    );
    let schema = load_schema(&shop).unwrap();
    assert_eq!(schema.resource("Post").unwrap().fields.len(), 6);
    let models = fs::read_to_string(shop.join("src/generated/models.rs")).unwrap();
    assert!(models.contains("    pub summary: Option<String>,"));
    assert!(models.contains("    pub rank: Option<i64>,"));
    assert!(models.contains("    pub slug: Option<String>,"));

    // Apply the generated alter migration and verify old and new rows.
    let migrate = run(dir.path(), &["migrate", "--project", s(&shop)]);
    assert_eq!(
        migrate.status.code(),
        Some(0),
        "stderr={}",
        stderr(&migrate)
    );
    assert!(stdout(&migrate).contains("0002_alter_posts.sql"));
    let doctor = run(dir.path(), &["doctor", "--project", s(&shop)]);
    assert_eq!(
        doctor.status.code(),
        Some(0),
        "stdout={} stderr={}",
        stdout(&doctor),
        stderr(&doctor)
    );
    assert!(stdout(&doctor).contains("2 applied, 0 pending"));

    let schema = load_schema(&shop).unwrap();
    let mut repo = Repository::open(shop.join("railui.db"), schema).unwrap();
    let old_rows = repo
        .list(
            "Post",
            &ListQuery {
                search: Some("Before".into()),
                page: Page::new(0, 10),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(old_rows.total, 1, "rebuilt index keeps old rows searchable");
    let id = old_rows.rows[0]["id"].as_i64().unwrap();
    assert_eq!(old_rows.rows[0]["rank"], json!(3));
    assert_eq!(old_rows.rows[0]["summary"], json!(null));

    let updated = repo
        .update(
            "Post",
            id,
            json!({
                "title": "Before alter",
                "body": "old body",
                "published": false,
                "summary": "search needle",
                "rank": 5,
                "slug": "before"
            })
            .as_object()
            .unwrap(),
        )
        .unwrap();
    assert_eq!(updated["summary"], json!("search needle"));
    let found = repo
        .list(
            "Post",
            &ListQuery {
                search: Some("needle".into()),
                page: Page::new(0, 10),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(found.total, 1);
    assert_eq!(found.rows[0]["title"], json!("Before alter"));

    // Repeating the same alter is a no-op and a bad alter exits 1 without writes.
    let repeat = run(dir.path(), &args);
    assert_eq!(repeat.status.code(), Some(0), "{}", stderr(&repeat));
    assert!(!stdout(&repeat).contains("created"), "{}", stdout(&repeat));
    let schema_before = fs::read(shop.join("schema.json")).unwrap();
    let bad = run(
        dir.path(),
        &[
            "generate",
            "resource",
            "Post",
            "title:text:required",
            "--alter",
            "--project",
            s(&shop),
        ],
    );
    assert_eq!(bad.status.code(), Some(1));
    assert!(
        stderr(&bad).contains("RAILUI_ALTER_DROP_FIELD"),
        "{}",
        stderr(&bad)
    );
    assert_eq!(fs::read(shop.join("schema.json")).unwrap(), schema_before);

    let unique_default = run(
        dir.path(),
        &[
            "generate",
            "resource",
            "Post",
            base_specs[0],
            base_specs[1],
            base_specs[2],
            "summary:text:searchable",
            "rank:integer:default=3",
            "slug:text:unique",
            "code:text:unique:default=\"x\"",
            "--alter",
            "--project",
            s(&shop),
        ],
    );
    assert_eq!(unique_default.status.code(), Some(1));
    assert!(
        stderr(&unique_default).contains("RAILUI_ALTER_UNIQUE_DEFAULT"),
        "{}",
        stderr(&unique_default)
    );
    assert_eq!(fs::read(shop.join("schema.json")).unwrap(), schema_before);

    let usage = run(dir.path(), &["generate", "--alter", "--project", s(&shop)]);
    assert_eq!(usage.status.code(), Some(2));
}

#[test]
fn generate_resource_alter_executes_drop_and_rebuild_migrations() {
    let dir = tempdir().unwrap();
    let shop = new_shop(dir.path());
    let create = run(
        dir.path(),
        &[
            "generate",
            "resource",
            "Post",
            "title:text:required:searchable",
            "body:long_text:searchable",
            "published:boolean:default=false",
            "slug:text:unique",
            "--project",
            s(&shop),
        ],
    );
    assert_eq!(create.status.code(), Some(0), "{}", stderr(&create));
    let migrate = run(dir.path(), &["migrate", "--project", s(&shop)]);
    assert_eq!(migrate.status.code(), Some(0), "{}", stderr(&migrate));
    {
        let schema = load_schema(&shop).unwrap();
        let mut repo = Repository::open(shop.join("railui.db"), schema).unwrap();
        for (title, body, published, slug) in [
            ("First note", "alpha only", false, "one"),
            ("Second note", "beta only", true, "two"),
        ] {
            repo.insert(
                "Post",
                json!({
                    "title": title,
                    "body": body,
                    "published": published,
                    "slug": slug
                })
                .as_object()
                .unwrap(),
            )
            .unwrap();
        }
    }

    // Alter 1: drop the unique slug index, drop body from search, and add a
    // required boolean with a default to the populated table.
    let alter1 = run(
        dir.path(),
        &[
            "generate",
            "resource",
            "Post",
            "title:text:required:searchable",
            "body:long_text",
            "published:boolean:default=false",
            "slug:text",
            "archived:boolean:required:default=false",
            "--alter",
            "--project",
            s(&shop),
        ],
    );
    assert_eq!(alter1.status.code(), Some(0), "{}", stderr(&alter1));
    let migration1 = fs::read_to_string(shop.join("migrations/0002_alter_posts.sql")).unwrap();
    assert!(migration1.contains("DROP INDEX IF EXISTS \"railui_uq_posts_slug\";"));
    assert!(migration1.contains(
        "ALTER TABLE \"posts\" ADD COLUMN \"archived\" INTEGER NOT NULL DEFAULT 0 CHECK (\"archived\" IS NULL OR \"archived\" IN (0,1));"
    ));
    assert!(migration1.contains("\"title\""));
    assert!(!migration1.contains("\"body\""));
    let migrate1 = run(dir.path(), &["migrate", "--project", s(&shop)]);
    assert_eq!(migrate1.status.code(), Some(0), "{}", stderr(&migrate1));
    let doctor1 = run(dir.path(), &["doctor", "--project", s(&shop)]);
    assert_eq!(doctor1.status.code(), Some(0), "{}", stderr(&doctor1));
    assert!(stdout(&doctor1).contains("2 applied, 0 pending"));

    let schema = load_schema(&shop).unwrap();
    let mut repo = Repository::open(shop.join("railui.db"), schema.clone()).unwrap();
    let all = repo
        .list("Post", &ListQuery::default())
        .expect("list after drop alter");
    assert_eq!(all.total, 2);
    assert!(all.rows.iter().all(|row| row["archived"] == json!(false)));
    let first = all
        .rows
        .iter()
        .find(|row| row["title"] == json!("First note"))
        .expect("first row");
    let first_id = first["id"].as_i64().unwrap();
    let second = all
        .rows
        .iter()
        .find(|row| row["title"] == json!("Second note"))
        .expect("second row");
    let second_id = second["id"].as_i64().unwrap();
    // The unique index is gone, so two rows may now share a slug.
    repo.update(
        "Post",
        second_id,
        json!({
            "title": "Second note",
            "body": "beta only",
            "published": true,
            "slug": "one",
            "archived": false
        })
        .as_object()
        .unwrap(),
    )
    .expect("duplicate slug allowed after index drop");
    let title_search = repo
        .list(
            "Post",
            &ListQuery {
                search: Some("First".into()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(title_search.total, 1);
    let body_search = repo
        .list(
            "Post",
            &ListQuery {
                search: Some("alpha".into()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(body_search.total, 0, "body is no longer searchable");

    // Alter 2: remove searchable fields entirely; FTS objects are dropped.
    let alter2 = run(
        dir.path(),
        &[
            "generate",
            "resource",
            "Post",
            "title:text:required",
            "body:long_text",
            "published:boolean:default=false",
            "slug:text",
            "archived:boolean:required:default=false",
            "--alter",
            "--project",
            s(&shop),
        ],
    );
    assert_eq!(alter2.status.code(), Some(0), "{}", stderr(&alter2));
    let migration2 = fs::read_to_string(shop.join("migrations/0003_alter_posts.sql")).unwrap();
    assert!(migration2.contains("DROP TABLE IF EXISTS \"railui_fts_posts\";"));
    assert!(!migration2.contains("CREATE VIRTUAL TABLE"));
    let migrate2 = run(dir.path(), &["migrate", "--project", s(&shop)]);
    assert_eq!(migrate2.status.code(), Some(0), "{}", stderr(&migrate2));
    let doctor2 = run(dir.path(), &["doctor", "--project", s(&shop)]);
    assert_eq!(doctor2.status.code(), Some(0), "{}", stderr(&doctor2));
    assert!(stdout(&doctor2).contains("3 applied, 0 pending"));
    let repo = Repository::open(shop.join("railui.db"), schema.clone()).unwrap();
    assert!(
        repo.list(
            "Post",
            &ListQuery {
                search: Some("First".into()),
                ..Default::default()
            }
        )
        .is_err(),
        "search must be rejected when no field is searchable"
    );

    // Alter 3: add search back; existing rows are reindexed by the rebuild.
    let alter3 = run(
        dir.path(),
        &[
            "generate",
            "resource",
            "Post",
            "title:text:required:searchable",
            "body:long_text",
            "published:boolean:default=false",
            "slug:text",
            "archived:boolean:required:default=false",
            "--alter",
            "--project",
            s(&shop),
        ],
    );
    assert_eq!(alter3.status.code(), Some(0), "{}", stderr(&alter3));
    let migrate3 = run(dir.path(), &["migrate", "--project", s(&shop)]);
    assert_eq!(migrate3.status.code(), Some(0), "{}", stderr(&migrate3));
    let doctor3 = run(dir.path(), &["doctor", "--project", s(&shop)]);
    assert_eq!(doctor3.status.code(), Some(0), "{}", stderr(&doctor3));
    assert!(stdout(&doctor3).contains("4 applied, 0 pending"));
    let mut repo = Repository::open(shop.join("railui.db"), schema).unwrap();
    let rebuilt = repo
        .list(
            "Post",
            &ListQuery {
                search: Some("First".into()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(rebuilt.total, 1, "rebuild indexes existing rows");
    repo.update(
        "Post",
        first_id,
        json!({
            "title": "Renamed needle",
            "body": "alpha only",
            "published": false,
            "slug": "one",
            "archived": false
        })
        .as_object()
        .unwrap(),
    )
    .unwrap();
    let needle = repo
        .list(
            "Post",
            &ListQuery {
                search: Some("needle".into()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(needle.total, 1, "search triggers index updates");
    assert_eq!(needle.rows[0]["id"], json!(first_id));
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
