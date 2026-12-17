mod common;

use common::*;
use railui_data::{DataError, ListQuery, Page, Sort, SortDir};
use serde_json::json;

fn seed_posts() -> railui_data::Repository {
    let mut repo = posts_repo();
    insert_post(&mut repo, "Hello world", Some("alpha beta gamma"));
    insert_post(&mut repo, "Hello brave world", Some("alpha delta"));
    insert_post(&mut repo, "Goodbye world", Some("alpha beta"));
    insert_post(&mut repo, "Hello", Some("omega beta"));
    repo
}

fn search(query: &str) -> ListQuery {
    ListQuery {
        search: Some(query.to_string()),
        sort: None,
        page: Page::new(0, 50),
    }
}

fn titles(result: &railui_data::ListResult) -> Vec<String> {
    result
        .rows
        .iter()
        .map(|r| r["title"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn empty_database_and_empty_search() {
    let repo = posts_repo();
    let result = repo.list("Post", &search("hello")).unwrap();
    assert_eq!(result.total, 0);
    assert!(result.rows.is_empty());
    assert_eq!(repo.count("Post", Some("hello")).unwrap(), 0);

    let all = repo.list("Post", &ListQuery::default()).unwrap();
    assert_eq!(all.total, 0);
    assert!(all.rows.is_empty());
}

#[test]
fn prefix_multi_term_phrase_and_punctuation() {
    let repo = seed_posts();
    assert_eq!(repo.count("Post", None).unwrap(), 4);

    let hel = repo.list("Post", &search("hel")).unwrap();
    assert_eq!(hel.total, 3);
    assert_eq!(repo.count("Post", Some("hel")).unwrap(), 3);
    let mut hel_titles = titles(&hel);
    hel_titles.sort();
    assert_eq!(hel_titles, ["Hello", "Hello brave world", "Hello world"]);

    let hello_world = repo.list("Post", &search("hello wor")).unwrap();
    assert_eq!(hello_world.total, 2);
    let mut hw_titles = titles(&hello_world);
    hw_titles.sort();
    assert_eq!(hw_titles, ["Hello brave world", "Hello world"]);

    let alpha_beta = repo.list("Post", &search("alpha beta")).unwrap();
    assert_eq!(alpha_beta.total, 2);
    let mut ab_titles = titles(&alpha_beta);
    ab_titles.sort();
    assert_eq!(ab_titles, ["Goodbye world", "Hello world"]);

    // Phrase search keeps words adjacent.
    let phrase = repo.list("Post", &search("\"hello world\"")).unwrap();
    assert_eq!(phrase.total, 1);
    assert_eq!(titles(&phrase), ["Hello world"]);

    // Punctuation-only input is a valid empty result, not a SQL error.
    let punct = repo.list("Post", &search("!!! ***")).unwrap();
    assert_eq!(punct.total, 0);
    assert!(punct.rows.is_empty());
    assert_eq!(repo.count("Post", Some("!!! ***")).unwrap(), 0);

    // Empty or whitespace search behaves like no search.
    let all = repo.list("Post", &search("   ")).unwrap();
    assert_eq!(all.total, 4);
    assert_eq!(repo.count("Post", Some("   ")).unwrap(), 4);
}

#[test]
fn explicit_sort_with_search_and_count_agree() {
    let repo = seed_posts();
    let sorted = repo
        .list(
            "Post",
            &ListQuery {
                search: Some("alpha".into()),
                sort: Some(Sort {
                    field: "title".into(),
                    dir: SortDir::Desc,
                }),
                page: Page::new(0, 50),
            },
        )
        .unwrap();
    assert_eq!(sorted.total, 3);
    assert_eq!(
        titles(&sorted),
        ["Hello world", "Hello brave world", "Goodbye world"]
    );

    let paged = repo
        .list(
            "Post",
            &ListQuery {
                search: Some("alpha".into()),
                sort: Some(Sort {
                    field: "title".into(),
                    dir: SortDir::Asc,
                }),
                page: Page::new(1, 1),
            },
        )
        .unwrap();
    assert_eq!(paged.total, 3);
    assert_eq!(paged.rows.len(), 1);
    assert_eq!(titles(&paged), ["Hello brave world"]);
}

#[test]
fn triggers_keep_index_in_sync_on_update_and_delete() {
    let mut repo = seed_posts();
    let first_id = repo
        .list(
            "Post",
            &ListQuery {
                search: Some("\"hello world\"".into()),
                ..Default::default()
            },
        )
        .unwrap()
        .rows[0]["id"]
        .as_i64()
        .unwrap();

    repo.update(
        "Post",
        first_id,
        &rec([
            ("title", json!("Changed title")),
            ("body", json!("nothing relevant")),
            ("published", json!(true)),
        ]),
    )
    .unwrap();

    assert_eq!(repo.list("Post", &search("hello")).unwrap().total, 2);
    assert_eq!(repo.list("Post", &search("world")).unwrap().total, 2);
    assert_eq!(repo.list("Post", &search("changed")).unwrap().total, 1);

    let hello_brave = repo
        .list(
            "Post",
            &ListQuery {
                search: Some("\"hello brave\"".into()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(hello_brave.total, 1);
    let id = hello_brave.rows[0]["id"].as_i64().unwrap();
    assert!(repo.delete("Post", id).unwrap());

    assert_eq!(repo.list("Post", &search("hello")).unwrap().total, 1);
    assert_eq!(repo.list("Post", &search("world")).unwrap().total, 1);
    assert_eq!(repo.list("Post", &search("changed")).unwrap().total, 1);
}

#[test]
fn search_on_resource_without_searchable_fields_is_rejected() {
    let mut repo = items_repo();
    insert_item(&mut repo, "One", &[]);
    let err = repo.list("Item", &search("one")).unwrap_err();
    assert!(matches!(err, DataError::SearchUnsupported(name) if name == "Item"));
    let err = repo.count("Item", Some("one")).unwrap_err();
    assert!(matches!(err, DataError::SearchUnsupported(name) if name == "Item"));

    // A whitespace search is not a search and should list normally.
    let all = repo.list("Item", &search("  ")).unwrap();
    assert_eq!(all.total, 1);
    assert!(repo.count("Item", Some("  ")).unwrap() >= 1);
}

#[test]
fn hostile_search_syntax_is_treated_as_text() {
    let repo = seed_posts();
    for query in [
        "hello\" OR \"1\"=\"1",
        "*",
        "\"",
        "alpha -beta",
        "NEAR(hello world)",
        "hello ) OR ( 1",
    ] {
        let result = repo.list("Post", &search(query));
        assert!(
            result.is_ok(),
            "query {query:?} should not error: {result:?}"
        );
    }
    let star = repo.list("Post", &search("*")).unwrap();
    assert_eq!(star.total, 0);
}
