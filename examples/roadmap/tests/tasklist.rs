//! Integration tests for the tasklist/roadmap example app: validated schema
//! and screens, seeded roadmap data with search and sort, and the Mark Done /
//! Reopen custom actions against a temporary copy of the migrations.

use std::collections::BTreeMap;
use std::fs;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::task::{Context, Poll, Wake, Waker};
use std::time::{SystemTime, UNIX_EPOCH};

use railui_core::{FieldType, NodeBody, Schema, ScreenDoc, load_all_screens, load_schema};
use railui_data::{ListQuery, Page, Repository, Sort, SortDir};
use railui_runtime::{ActionOutcome, ActionRegistry, ActionTask, blank_form};
use serde_json::{Value, json};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

fn block_on<F: Future>(future: F) -> F::Output {
    struct ThreadWaker(std::thread::Thread);
    impl Wake for ThreadWaker {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }

    let waker = Waker::from(Arc::new(ThreadWaker(std::thread::current())));
    let mut cx = Context::from_waker(&waker);
    let mut future = std::pin::pin!(future);
    loop {
        match future.as_mut().poll(&mut cx) {
            Poll::Ready(output) => return output,
            Poll::Pending => std::thread::park(),
        }
    }
}

fn project_dir() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn unique_temp_dir() -> PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock is after unix epoch")
        .as_nanos();
    let counter = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "railui-roadmap-test-{}-{nonce}-{counter}",
        std::process::id()
    ))
}

struct TempProject {
    dir: PathBuf,
}

impl TempProject {
    fn new() -> Self {
        let dir = unique_temp_dir();
        let migrations = dir.join("migrations");
        fs::create_dir_all(&migrations).expect("create temp migrations dir");
        for entry in fs::read_dir(project_dir().join("migrations")).expect("read migrations") {
            let entry = entry.expect("migration entry");
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) == Some("sql") {
                fs::copy(&path, migrations.join(entry.file_name())).expect("copy migration");
            }
        }
        Self { dir }
    }

    fn dir(&self) -> &Path {
        &self.dir
    }

    fn schema(&self) -> Schema {
        load_schema(project_dir()).expect("schema loads")
    }

    fn migrations_dir(&self) -> PathBuf {
        self.dir.join("migrations")
    }
}

impl Drop for TempProject {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn screen<'a>(screens: &'a [ScreenDoc], id: &str) -> &'a ScreenDoc {
    screens
        .iter()
        .find(|screen| screen.id == id)
        .unwrap_or_else(|| panic!("missing screen `{id}`"))
}

fn field_bindings(screen: &ScreenDoc) -> Vec<String> {
    screen
        .nodes
        .iter()
        .filter_map(|node| match &node.body {
            NodeBody::Field { field, .. } => Some(field.clone()),
            _ => None,
        })
        .collect()
}

fn buttons(screen: &ScreenDoc) -> Vec<(String, String)> {
    screen
        .nodes
        .iter()
        .filter_map(|node| match &node.body {
            NodeBody::Button { label, action } => Some((label.clone(), action.clone())),
            _ => None,
        })
        .collect()
}

fn search(repo: &Repository, term: &str) -> railui_data::ListResult {
    repo.list(
        "Task",
        &ListQuery {
            search: Some(term.to_string()),
            sort: None,
            page: Page::new(0, 50),
        },
    )
    .expect("search succeeds")
}

#[test]
fn schema_screens_and_defaults_match_contract() {
    let project = project_dir();
    let schema = load_schema(project).expect("schema loads");
    assert_eq!(schema.resources.len(), 1);
    let resource = schema.resource("Task").expect("Task resource");
    assert_eq!(resource.table, "tasks");
    assert_eq!(resource.fields.len(), 5);

    let title = resource.field("title").expect("title field");
    assert_eq!(title.ty, FieldType::Text);
    assert!(title.required);
    assert!(title.searchable);
    assert!(title.in_list);
    assert_eq!(title.search_weight, 4.0);
    assert!(title.default.is_none());

    let phase = resource.field("phase").expect("phase field");
    assert_eq!(phase.ty, FieldType::Text);
    assert!(phase.required);
    assert!(phase.searchable);
    assert!(phase.in_list);
    assert_eq!(phase.search_weight, 2.0);
    assert!(phase.default.is_none());

    let status = resource.field("status").expect("status field");
    assert_eq!(status.ty, FieldType::Text);
    assert!(status.required);
    assert!(status.searchable);
    assert!(status.in_list);
    assert_eq!(status.default, Some(json!("planned")));

    let priority = resource.field("priority").expect("priority field");
    assert_eq!(priority.ty, FieldType::Integer);
    assert!(priority.required);
    assert!(!priority.searchable);
    assert!(priority.in_list);
    assert_eq!(priority.default, Some(json!(2)));

    let details = resource.field("details").expect("details field");
    assert_eq!(details.ty, FieldType::LongText);
    assert!(!details.required);
    assert!(details.searchable);
    assert!(!details.in_list);
    assert!(details.default.is_none());

    let screens = load_all_screens(project, &schema).expect("screens load and validate");
    let ids: Vec<&str> = screens.iter().map(|screen| screen.id.as_str()).collect();
    assert_eq!(ids, vec!["tasks.edit", "tasks.list", "tasks.new"]);

    let list = screen(&screens, "tasks.list");
    assert_eq!(list.title, "Tasklist / Roadmap");
    let columns = list
        .nodes
        .iter()
        .find_map(|node| match &node.body {
            NodeBody::Table { columns } => Some(columns.clone()),
            _ => None,
        })
        .expect("list has a table");
    assert_eq!(
        columns,
        Some(vec![
            "title".to_string(),
            "phase".to_string(),
            "status".to_string(),
            "priority".to_string(),
        ])
    );
    let placeholder = list
        .nodes
        .iter()
        .find_map(|node| match &node.body {
            NodeBody::Search { placeholder } => Some(placeholder.clone()),
            _ => None,
        })
        .expect("list has a search node");
    assert_eq!(
        placeholder.as_deref(),
        Some("Search tasks, phases, details")
    );
    assert!(buttons(list).contains(&("New Task".to_string(), "new_record".to_string())));

    let new_screen = screen(&screens, "tasks.new");
    assert_eq!(new_screen.title, "New Task");
    assert_eq!(
        field_bindings(new_screen),
        vec!["title", "phase", "status", "priority", "details"]
    );
    assert_eq!(
        buttons(new_screen),
        vec![
            ("Save".to_string(), "save_record".to_string()),
            ("Back".to_string(), "back".to_string()),
        ]
    );

    let edit_screen = screen(&screens, "tasks.edit");
    assert_eq!(edit_screen.title, "Edit Task");
    assert_eq!(
        field_bindings(edit_screen),
        vec!["title", "phase", "status", "priority", "details"]
    );
    assert_eq!(
        buttons(edit_screen),
        vec![
            ("Save".to_string(), "save_record".to_string()),
            ("Mark Done".to_string(), "tasks.mark_done".to_string()),
            ("Reopen".to_string(), "tasks.reopen".to_string()),
            ("Delete".to_string(), "delete_record".to_string()),
            ("Back".to_string(), "back".to_string()),
        ]
    );

    let defaults = blank_form(resource);
    assert_eq!(defaults.text.get("title").map(String::as_str), Some(""));
    assert_eq!(defaults.text.get("phase").map(String::as_str), Some(""));
    assert_eq!(
        defaults.text.get("status").map(String::as_str),
        Some("planned")
    );
    assert_eq!(defaults.text.get("priority").map(String::as_str), Some("2"));
    assert_eq!(defaults.text.get("details").map(String::as_str), Some(""));
    assert!(defaults.bools.is_empty());
}

#[test]
fn seed_migrations_cover_full_roadmap_and_search() {
    let temp = TempProject::new();
    let schema = temp.schema();
    let apply_report;
    let all;
    let done_count;
    let planned_count;
    let phase_counts;
    let done_by_phase;

    {
        let mut repo =
            Repository::open(temp.dir().join("railui.db"), schema.clone()).expect("open db");
        apply_report = repo
            .apply_migrations(&temp.migrations_dir())
            .expect("apply migrations");
        all = repo
            .list(
                "Task",
                &ListQuery {
                    search: None,
                    sort: None,
                    page: Page::new(0, 100),
                },
            )
            .expect("list all tasks");

        let mut status_counts: BTreeMap<String, usize> = BTreeMap::new();
        let mut phases: BTreeMap<String, usize> = BTreeMap::new();
        let mut done_phases: BTreeMap<String, usize> = BTreeMap::new();
        for row in &all.rows {
            let title = row
                .get("title")
                .and_then(Value::as_str)
                .expect("title is a string");
            let phase = row
                .get("phase")
                .and_then(Value::as_str)
                .expect("phase is a string");
            let status = row
                .get("status")
                .and_then(Value::as_str)
                .expect("status is a string");
            let details = row
                .get("details")
                .and_then(Value::as_str)
                .expect("details is a string");
            let priority = row
                .get("priority")
                .and_then(Value::as_i64)
                .expect("priority is an integer");
            assert!(!title.trim().is_empty());
            assert!(!phase.trim().is_empty());
            assert!(!status.trim().is_empty());
            assert!(!details.trim().is_empty());
            assert!((1..=3).contains(&priority), "priority in 1..=3");
            if phase == "Shipped 1.0" {
                assert_eq!(status, "done");
            } else {
                assert!(
                    status == "done" || status == "planned",
                    "unexpected status {status}"
                );
            }
            if status == "done" {
                *done_phases.entry(phase.to_string()).or_insert(0) += 1;
            }
            *status_counts.entry(status.to_string()).or_insert(0) += 1;
            *phases.entry(phase.to_string()).or_insert(0) += 1;
        }
        done_count = status_counts.get("done").copied().unwrap_or(0);
        planned_count = status_counts.get("planned").copied().unwrap_or(0);
        for phase in phases.keys() {
            done_phases.entry(phase.clone()).or_insert(0);
        }
        phase_counts = phases;
        done_by_phase = done_phases;
        assert_eq!(status_counts.len(), 2, "only done and planned statuses");

        let cdylib = search(&repo, "cdylib");
        assert_eq!(cdylib.total, 1);
        assert_eq!(
            cdylib.rows[0].get("title"),
            Some(&json!("Rust action hot swap"))
        );

        let x11 = search(&repo, "X11");
        assert!(x11.total >= 1);
        assert!(x11.rows.iter().any(|row| {
            row.get("title")
                .and_then(Value::as_str)
                .is_some_and(|title| title.contains("X11"))
        }));

        let cjk = search(&repo, "CJK");
        assert!(cjk.total >= 1);
        assert!(cjk.rows.iter().any(|row| {
            row.get("title")
                .and_then(Value::as_str)
                .is_some_and(|title| title.contains("CJK"))
        }));

        let manifest = search(&repo, "CARGO_MANIFEST_DIR");
        assert!(manifest.total >= 1);
        assert!(
            manifest.rows.iter().any(|row| {
                row.get("title").and_then(Value::as_str) == Some("Portable binaries")
            })
        );

        for title in [
            "Timing harness",
            "Field edit migrations",
            "Async custom actions",
            "Relations and joins",
            "True cold start",
            "Search tail spikes",
            "Search ranking and CJK",
            "Soft delete and audit",
            "Studio screen editing",
        ] {
            let row = all
                .rows
                .iter()
                .find(|row| row.get("title").and_then(Value::as_str) == Some(title))
                .unwrap_or_else(|| panic!("missing task `{title}`"));
            assert_eq!(row.get("status"), Some(&json!("done")), "{title}");
            let details = row
                .get("details")
                .and_then(Value::as_str)
                .unwrap_or_default();
            assert!(
                details.contains("Done 2026-12-17:") || details.contains("Done 2026-12-18:"),
                "{title} should carry a done note"
            );
        }

        let sorted = repo
            .list(
                "Task",
                &ListQuery {
                    search: None,
                    sort: Some(Sort {
                        field: "priority".to_string(),
                        dir: SortDir::Asc,
                    }),
                    page: Page::new(0, 100),
                },
            )
            .expect("sort by priority");
        assert_eq!(sorted.total, 36);
        assert_eq!(sorted.rows.len(), 36);
        let priorities: Vec<i64> = sorted
            .rows
            .iter()
            .map(|row| row["priority"].as_i64().expect("priority integer"))
            .collect();
        assert_eq!(priorities[0], 1);
        assert!(priorities.windows(2).all(|pair| pair[0] <= pair[1]));
    }

    assert_eq!(
        apply_report.applied,
        vec![
            "0001_create_tasks.sql".to_string(),
            "0002_seed_tasks.sql".to_string(),
        ]
    );
    assert!(apply_report.missing_files.is_empty());
    assert_eq!(all.total, 36);
    assert_eq!(all.rows.len(), 36);
    assert_eq!(done_count, 28);
    assert_eq!(planned_count, 8);
    let expected_phases = BTreeMap::from([
        ("Shipped 1.0".to_string(), 9),
        ("Verification".to_string(), 6),
        ("Hot reload".to_string(), 4),
        ("Performance".to_string(), 4),
        ("Data and modeling".to_string(), 5),
        ("Builder UX".to_string(), 5),
        ("Distribution".to_string(), 3),
    ]);
    assert_eq!(phase_counts, expected_phases);
    let expected_done_by_phase = BTreeMap::from([
        ("Shipped 1.0".to_string(), 9),
        ("Verification".to_string(), 5),
        ("Hot reload".to_string(), 2),
        ("Performance".to_string(), 2),
        ("Data and modeling".to_string(), 5),
        ("Builder UX".to_string(), 2),
        ("Distribution".to_string(), 3),
    ]);
    assert_eq!(done_by_phase, expected_done_by_phase);
}

#[test]
fn mark_done_and_reopen_actions_update_only_status() {
    let temp = TempProject::new();
    let schema = load_schema(project_dir()).expect("schema loads");

    let task_id;
    let before_title;
    let before_phase;
    let before_priority;
    let before_details;
    {
        let mut repo =
            Repository::open(temp.dir().join("railui.db"), schema.clone()).expect("open db");
        repo.apply_migrations(&temp.migrations_dir())
            .expect("apply migrations");
        let listed = repo
            .list(
                "Task",
                &ListQuery {
                    search: None,
                    sort: None,
                    page: Page::new(0, 100),
                },
            )
            .expect("list tasks");
        let row = listed
            .rows
            .iter()
            .find(|row| row.get("title").and_then(Value::as_str) == Some("Rust action hot swap"))
            .expect("seeded planned task");
        assert_eq!(row.get("status"), Some(&json!("planned")));
        task_id = row
            .get("id")
            .and_then(Value::as_i64)
            .expect("task id is an integer");
        before_title = row["title"].clone();
        before_phase = row["phase"].clone();
        before_priority = row["priority"].clone();
        before_details = row["details"].clone();
    }

    let mut registry = ActionRegistry::new();
    roadmap::actions::register(&mut registry);
    assert!(registry.contains("tasks.mark_done"));
    assert!(registry.contains("tasks.reopen"));
    assert!(registry.get("tasks.mark_done").is_none());
    assert!(registry.get("tasks.reopen").is_none());
    let mark_done = registry
        .get_async("tasks.mark_done")
        .expect("mark_done handler");
    let reopen = registry.get_async("tasks.reopen").expect("reopen handler");
    let make_task = |record_id| ActionTask {
        project_dir: temp.dir().to_path_buf(),
        schema: schema.clone(),
        resource_name: Some("Task".to_string()),
        record_id,
    };

    assert_eq!(
        block_on(mark_done(make_task(Some(task_id)))).expect("mark done succeeds"),
        ActionOutcome::Refresh
    );
    {
        let repo =
            Repository::open(temp.dir().join("railui.db"), schema.clone()).expect("reopen db");
        let row = repo
            .get("Task", task_id)
            .expect("get after mark done")
            .expect("task still exists");
        assert_eq!(row.get("status"), Some(&json!("done")));
        assert_eq!(row.get("title"), Some(&before_title));
        assert_eq!(row.get("phase"), Some(&before_phase));
        assert_eq!(row.get("priority"), Some(&before_priority));
        assert_eq!(row.get("details"), Some(&before_details));
        let listed = repo
            .list(
                "Task",
                &ListQuery {
                    search: None,
                    sort: None,
                    page: Page::new(0, 100),
                },
            )
            .expect("list after mark done");
        assert_eq!(listed.total, 36);
    }

    assert_eq!(
        block_on(reopen(make_task(Some(task_id)))).expect("reopen succeeds"),
        ActionOutcome::Refresh
    );
    {
        let repo =
            Repository::open(temp.dir().join("railui.db"), schema.clone()).expect("reopen db");
        let row = repo
            .get("Task", task_id)
            .expect("get after reopen")
            .expect("task still exists");
        assert_eq!(row.get("status"), Some(&json!("planned")));
        assert_eq!(row.get("title"), Some(&before_title));
        assert_eq!(row.get("phase"), Some(&before_phase));
        assert_eq!(row.get("priority"), Some(&before_priority));
        assert_eq!(row.get("details"), Some(&before_details));
        let listed = repo
            .list(
                "Task",
                &ListQuery {
                    search: None,
                    sort: None,
                    page: Page::new(0, 100),
                },
            )
            .expect("list after reopen");
        assert_eq!(listed.total, 36);
    }

    assert_eq!(
        block_on(mark_done(make_task(None))).unwrap_err(),
        "Open a task before changing its status."
    );

    let missing_error =
        block_on(mark_done(make_task(Some(999_999)))).expect_err("missing task fails");
    assert!(
        missing_error.contains("was not found"),
        "unexpected error: {missing_error}"
    );
    let repo = Repository::open(temp.dir().join("railui.db"), schema.clone()).expect("reopen db");
    assert!(repo.get("Task", 999_999).expect("get missing").is_none());
    let listed = repo
        .list(
            "Task",
            &ListQuery {
                search: None,
                sort: None,
                page: Page::new(0, 100),
            },
        )
        .expect("list after missing action");
    assert_eq!(listed.total, 36);
}
