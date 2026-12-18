mod common;

use common::*;
use railui_core::{Field, FieldType, Resource, Schema};
use railui_data::{DataError, FieldErrorCode, ListQuery, Page, Repository, Sort, SortDir, sql};
use serde_json::json;

#[test]
fn crud_roundtrip_defaults_and_timestamps() {
    let mut repo = posts_repo();
    let created = insert_post(&mut repo, "Hello", None);
    assert_eq!(created["id"], json!(1));
    assert_eq!(created["title"], json!("Hello"));
    assert!(created["body"].is_null());
    assert_eq!(created["published"], json!(false));
    let created_at = created["created_at"].as_str().unwrap().to_string();
    let updated_at = created["updated_at"].as_str().unwrap().to_string();
    assert!(created_at.ends_with('Z') && created_at.contains('T'));
    assert!(updated_at.ends_with('Z') && updated_at.contains('T'));

    assert_eq!(repo.get("Post", 1).unwrap().unwrap(), created);
    assert!(repo.get("Post", 99).unwrap().is_none());

    std::thread::sleep(std::time::Duration::from_millis(3));
    let updated = repo
        .update(
            "Post",
            1,
            &rec([
                ("title", json!("Hello edited")),
                ("body", json!("Body")),
                ("published", json!(true)),
            ]),
        )
        .unwrap();
    assert_eq!(updated["title"], json!("Hello edited"));
    assert_eq!(updated["body"], json!("Body"));
    assert_eq!(updated["published"], json!(true));
    assert_eq!(updated["created_at"], json!(created_at));
    assert_ne!(updated["updated_at"], json!(updated_at));
    assert_eq!(updated["id"], json!(1));

    assert!(repo.delete("Post", 1).unwrap());
    assert!(repo.get("Post", 1).unwrap().is_none());
    assert!(!repo.delete("Post", 1).unwrap());
}

#[test]
fn update_is_full_replacement_and_validates_ids() {
    let mut repo = posts_repo();
    insert_post(&mut repo, "First", Some("body"));
    let updated = repo
        .update(
            "Post",
            1,
            &rec([("title", json!("Second")), ("published", json!(true))]),
        )
        .unwrap();
    assert!(updated["body"].is_null());
    assert_eq!(updated["published"], json!(true));

    let err = repo
        .update("Post", 99, &rec([("title", json!("Nope"))]))
        .unwrap_err();
    assert!(matches!(err, DataError::NotFound { id: 99, .. }));

    let err = repo
        .update("Post", 1, &rec([("id", json!(5)), ("title", json!("X"))]))
        .unwrap_err();
    assert!(matches!(err, DataError::ReadOnlyField(field) if field == "id"));
    let err = repo
        .update(
            "Post",
            1,
            &rec([("created_at", json!("x")), ("title", json!("X"))]),
        )
        .unwrap_err();
    assert!(matches!(err, DataError::ReadOnlyField(field) if field == "created_at"));
}

#[test]
fn insert_rejects_bad_values_and_unknown_fields() {
    let mut repo = posts_repo();
    let err = repo
        .insert("Post", &rec([("title", json!("   "))]))
        .unwrap_err();
    match err {
        DataError::Validation(errors) => {
            assert_eq!(errors.len(), 1);
            assert_eq!(errors[0].field, "title");
            assert_eq!(errors[0].code, FieldErrorCode::Required);
        }
        other => panic!("unexpected error: {other:?}"),
    }

    let err = repo
        .insert("Post", &rec([("body", json!("no title"))]))
        .unwrap_err();
    assert!(matches!(
        err,
        DataError::Validation(errors) if errors.iter().any(|e| e.field == "title" && e.code == FieldErrorCode::Required)
    ));

    let err = repo
        .insert("Post", &rec([("title", json!("ok")), ("nope", json!(1))]))
        .unwrap_err();
    assert!(matches!(err, DataError::UnknownField { field, .. } if field == "nope"));
    let err = repo
        .insert("Post", &rec([("title", json!("ok")), ("id", json!(1))]))
        .unwrap_err();
    assert!(matches!(err, DataError::ReadOnlyField(field) if field == "id"));
    let err = repo
        .insert("Post", &rec([("title", json!(123))]))
        .unwrap_err();
    assert!(matches!(
        err,
        DataError::Validation(errors) if errors.iter().any(|e| e.field == "title" && e.code == FieldErrorCode::WrongType)
    ));
}

#[test]
fn all_six_field_types_roundtrip_and_normalize_datetime() {
    let mut repo = items_repo();
    let item = insert_item(
        &mut repo,
        "Widget",
        &[
            ("notes", json!("Long notes")),
            ("qty", json!(42)),
            ("price", json!(19.5)),
            ("active", json!(false)),
            ("due", json!("2026-12-16T10:00:00+02:00")),
            ("code", json!("A-1")),
        ],
    );
    assert_eq!(item["name"], json!("Widget"));
    assert_eq!(item["notes"], json!("Long notes"));
    assert_eq!(item["qty"], json!(42));
    assert_eq!(item["price"], json!(19.5));
    assert_eq!(item["active"], json!(false));
    assert_eq!(item["due"], json!("2026-12-16T08:00:00.000Z"));
    assert_eq!(item["code"], json!("A-1"));

    let defaulted = insert_item(&mut repo, "Defaults", &[]);
    assert!(defaulted["notes"].is_null());
    assert!(defaulted["qty"].is_null());
    assert!(defaulted["price"].is_null());
    assert_eq!(defaulted["active"], json!(true));
    assert!(defaulted["due"].is_null());
    assert!(defaulted["code"].is_null());
}

#[test]
fn type_validation_reports_each_bad_field() {
    let mut repo = items_repo();
    let err = repo
        .insert(
            "Item",
            &rec([
                ("name", json!("Bad")),
                ("qty", json!(1.5)),
                ("price", json!("cheap")),
                ("active", json!("yes")),
                ("due", json!("not-a-date")),
            ]),
        )
        .unwrap_err();
    match err {
        DataError::Validation(errors) => {
            assert_eq!(errors.len(), 4);
            assert!(
                errors
                    .iter()
                    .any(|e| e.field == "qty" && e.code == FieldErrorCode::WrongType)
            );
            assert!(
                errors
                    .iter()
                    .any(|e| e.field == "price" && e.code == FieldErrorCode::WrongType)
            );
            assert!(
                errors
                    .iter()
                    .any(|e| e.field == "active" && e.code == FieldErrorCode::WrongType)
            );
            assert!(
                errors
                    .iter()
                    .any(|e| e.field == "due" && e.code == FieldErrorCode::InvalidDateTime)
            );
        }
        other => panic!("unexpected error: {other:?}"),
    }

    let err = repo
        .insert(
            "Item",
            &rec([("name", json!("Huge")), ("qty", json!(u64::MAX))]),
        )
        .unwrap_err();
    assert!(matches!(
        err,
        DataError::Validation(errors) if errors.iter().any(|e| e.field == "qty" && e.code == FieldErrorCode::WrongType)
    ));

    let err = repo
        .insert(
            "Item",
            &rec([("name", json!("NumBool")), ("active", json!(1))]),
        )
        .unwrap_err();
    assert!(matches!(
        err,
        DataError::Validation(errors) if errors.iter().any(|e| e.field == "active" && e.code == FieldErrorCode::WrongType)
    ));
}

#[test]
fn unique_fields_are_checked_for_insert_and_update() {
    let mut repo = items_repo();
    let first = insert_item(&mut repo, "First", &[("code", json!("DUP"))]);
    let _second = insert_item(&mut repo, "Null one", &[]);
    let _third = insert_item(&mut repo, "Null two", &[]);

    let err = repo
        .insert(
            "Item",
            &rec([("name", json!("Dup")), ("code", json!("DUP"))]),
        )
        .unwrap_err();
    assert!(
        matches!(err, DataError::Unique { ref resource, ref field } if resource == "Item" && field == "code")
    );

    let _ok = repo
        .update(
            "Item",
            first["id"].as_i64().unwrap(),
            &rec([("name", json!("First")), ("code", json!("DUP"))]),
        )
        .unwrap();
    let other_id = _second["id"].as_i64().unwrap();
    let err = repo
        .update(
            "Item",
            other_id,
            &rec([("name", json!("Other")), ("code", json!("DUP"))]),
        )
        .unwrap_err();
    assert!(matches!(err, DataError::Unique { field, .. } if field == "code"));

    // Unique NULLs are allowed.
    let _ = repo
        .update(
            "Item",
            other_id,
            &rec([("name", json!("Null one")), ("code", json!(null))]),
        )
        .unwrap();
}

#[test]
fn paging_limits_and_sorting_are_deterministic() {
    let mut repo = posts_repo();
    for title in ["d", "a", "f", "b", "g", "c", "e"] {
        insert_post(&mut repo, title, None);
    }

    let page = |offset, limit| ListQuery {
        search: None,
        sort: None,
        page: Page::new(offset, limit),
    };
    let first = repo.list("Post", &page(0, 3)).unwrap();
    assert_eq!(first.total, 7);
    assert_eq!(first.rows.len(), 3);
    assert_eq!(first.rows[0]["id"], json!(7));
    assert_eq!(first.rows[1]["id"], json!(6));

    let last = repo.list("Post", &page(6, 3)).unwrap();
    assert_eq!(last.rows.len(), 1);
    assert_eq!(last.rows[0]["id"], json!(1));

    let beyond = repo.list("Post", &page(50, 3)).unwrap();
    assert!(beyond.rows.is_empty());
    assert_eq!(beyond.total, 7);

    let default_page = repo.list("Post", &ListQuery::default()).unwrap();
    assert_eq!(default_page.rows.len(), 7);
    assert_eq!(repo.list("Post", &page(0, 0)).unwrap().rows.len(), 7);
    let clamped = repo.list("Post", &page(0, 999)).unwrap();
    assert_eq!(clamped.rows.len(), 7);
    assert_eq!(sql::page_limit(0), 50);
    assert_eq!(sql::page_limit(999), 500);

    let asc = repo
        .list(
            "Post",
            &ListQuery {
                search: None,
                sort: Some(Sort {
                    field: "title".into(),
                    dir: SortDir::Asc,
                }),
                page: Page::new(0, 50),
            },
        )
        .unwrap();
    let titles: Vec<_> = asc
        .rows
        .iter()
        .map(|r| r["title"].as_str().unwrap())
        .collect();
    assert_eq!(titles, ["a", "b", "c", "d", "e", "f", "g"]);

    let desc = repo
        .list(
            "Post",
            &ListQuery {
                search: None,
                sort: Some(Sort {
                    field: "title".into(),
                    dir: SortDir::Desc,
                }),
                page: Page::new(0, 50),
            },
        )
        .unwrap();
    let titles: Vec<_> = desc
        .rows
        .iter()
        .map(|r| r["title"].as_str().unwrap())
        .collect();
    assert_eq!(titles, ["g", "f", "e", "d", "c", "b", "a"]);

    let by_id = repo
        .list(
            "Post",
            &ListQuery {
                search: None,
                sort: Some(Sort {
                    field: "id".into(),
                    dir: SortDir::Asc,
                }),
                page: Page::new(0, 50),
            },
        )
        .unwrap();
    let ids: Vec<_> = by_id
        .rows
        .iter()
        .map(|r| r["id"].as_i64().unwrap())
        .collect();
    assert_eq!(ids, [1, 2, 3, 4, 5, 6, 7]);

    // Equal sort keys use id as deterministic tiebreaker.
    insert_post(&mut repo, "a", Some("newer a"));
    let asc_tie = repo
        .list(
            "Post",
            &ListQuery {
                search: None,
                sort: Some(Sort {
                    field: "title".into(),
                    dir: SortDir::Asc,
                }),
                page: Page::new(0, 50),
            },
        )
        .unwrap();
    let a_ids: Vec<i64> = asc_tie
        .rows
        .iter()
        .filter(|r| r["title"] == json!("a"))
        .map(|r| r["id"].as_i64().unwrap())
        .collect();
    assert_eq!(a_ids, [2, 8]);

    let err = repo
        .list(
            "Post",
            &ListQuery {
                search: None,
                sort: Some(Sort {
                    field: "nope".into(),
                    dir: SortDir::Asc,
                }),
                page: Page::new(0, 50),
            },
        )
        .unwrap_err();
    assert!(matches!(err, DataError::UnknownField { field, .. } if field == "nope"));
}

#[test]
fn unknown_resources_and_bad_identifiers_are_rejected() {
    let mut repo = posts_repo();
    assert!(
        matches!(repo.insert("Nope", &rec([])).unwrap_err(), DataError::UnknownResource(name) if name == "Nope")
    );
    assert!(matches!(
        repo.get("Nope", 1).unwrap_err(),
        DataError::UnknownResource(_)
    ));
    assert!(matches!(
        repo.count("Nope", None).unwrap_err(),
        DataError::UnknownResource(_)
    ));

    for bad in [
        "Bad-Name",
        "sqlite_master",
        "railui_fts_posts",
        "",
        "1abc",
        "UPPER",
    ] {
        assert!(
            matches!(
                sql::validate_ident(bad),
                Err(DataError::UnsafeIdentifier(_))
            ),
            "expected reject for {bad:?}"
        );
    }
    for reserved in [
        "id",
        "created_at",
        "updated_at",
        "deleted_at",
        "restored_at",
    ] {
        assert!(matches!(
            sql::validate_field_ident(reserved),
            Err(DataError::UnsafeIdentifier(_))
        ));
    }
    assert!(sql::validate_ident("posts").is_ok());
    assert_eq!(sql::quote_ident("posts").unwrap(), "\"posts\"");

    // Repository::open re-checks identifiers coming from a hand-built Schema.
    let bad_schema = Schema {
        version: 1,
        resources: vec![Resource {
            name: "Bad".into(),
            table: "Bad-Table".into(),
            soft_delete: false,
            fields: vec![Field {
                name: "name".into(),
                ty: FieldType::Text,
                required: false,
                unique: false,
                searchable: false,
                in_list: true,
                search_weight: 1.0,
                references: None,
                display_field: None,
                label: None,
                default: None,
            }],
        }],
    };
    assert!(matches!(
        Repository::open_in_memory(bad_schema),
        Err(DataError::UnsafeIdentifier(_))
    ));
}

#[test]
fn fts_query_builder_is_safe() {
    assert_eq!(
        sql::build_fts_query("hello"),
        Some("\"hello\"*".to_string())
    );
    assert_eq!(
        sql::build_fts_query("hello world"),
        Some("\"hello\"* \"world\"*".to_string())
    );
    assert_eq!(
        sql::build_fts_query("  \"hello world\"  "),
        Some("\"hello world\"".to_string())
    );
    assert_eq!(
        sql::build_fts_query("hel* OR \"x\" -- y"),
        Some("\"hel\"* \"OR\"* \"x\"* \"y\"*".to_string())
    );
    assert_eq!(sql::build_fts_query("!!! ***"), None);
    assert_eq!(sql::build_fts_query(""), None);
    assert_eq!(
        sql::build_fts_query("naïve-café"),
        Some("\"naïve\"* \"café\"*".to_string())
    );
    assert!(sql::contains_cjk("東京"));
    assert!(sql::contains_cjk("한글"));
    assert!(!sql::contains_cjk("naïve-café"));
    let cjk = sql::parse_search("东京塔").unwrap();
    assert_eq!(sql::render_trigram_query(&cjk), "\"东京塔\"");
    assert!(sql::trigram_eligible(&cjk));
    assert!(!sql::trigram_eligible(&sql::parse_search("东京").unwrap()));
}
