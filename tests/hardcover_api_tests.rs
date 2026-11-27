use sg_to_gd::hardcover_api::*;
use serde_json::json;

mod common;

// ============================================================================
// Pure parser tests (fixture JSON, no network)
// ============================================================================

#[test]
fn test_parse_editions() {
    let data = json!({
        "editions": [
            {
                "id": 100, "book_id": 42, "title": "The Book",
                "isbn_10": "0306406152", "isbn_13": "9780306406157",
                "edition_format": "Hardcover", "state": "linked",
                "book": { "id": 42, "slug": "the-book" }
            },
            {
                "id": 101, "book_id": 43, "title": "Other",
                "isbn_10": "", "isbn_13": "9781111111111",
                "edition_format": "Paperback", "state": "duplicate",
                "book": { "id": 43, "slug": "other" }
            }
        ]
    });
    let editions = parse_editions(&data);
    assert_eq!(editions.len(), 2);
    assert_eq!(editions[0].id, 100);
    assert_eq!(editions[0].book_slug.as_deref(), Some("the-book"));
    assert!(editions[0].is_usable());
    assert!(!editions[1].is_usable(), "duplicate-state editions are not usable");
    assert!(editions[0].matches_isbn("0306406152"));
    assert!(editions[0].matches_isbn("9780306406157"));
    assert!(!editions[0].matches_isbn("9781111111111"));
}

#[test]
fn test_parse_search_hits_document_nested_and_flat() {
    let data = json!({
        "search": {
            "results": [
                { "document": { "id": 42, "title": "The Book", "author_names": ["A. Author"],
                                "alternative_titles": ["Alt Title"], "isbns": ["9780306406157"], "slug": "the-book" } },
                { "id": 43, "title": "Flat Hit", "author_names": [], "alternative_titles": [], "isbns": [], "slug": "flat" }
            ]
        }
    });
    let hits = parse_search_hits(&data);
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0].book_id, 42);
    assert_eq!(hits[0].slug, "the-book");
    assert!(hits[0].carries_isbn("0306406152"), "ISBN-10 form must match via variants");
    assert_eq!(hits[1].book_id, 43);
}

#[test]
fn test_parse_book_details_with_editions() {
    let data = json!({
        "books": [{
            "id": 42, "title": "The Book", "slug": "the-book", "cached_default_edition_id": 100,
            "contributions": [{ "author": { "name": "A. Author" } }],
            "editions": [
                { "id": 100, "book_id": 42, "title": "The Book", "isbn_10": "0306406152",
                  "isbn_13": "9780306406157", "edition_format": "Hardcover", "state": "linked" }
            ]
        }]
    });
    let d = parse_book_details(&data).expect("should parse");
    assert_eq!(d.id, 42);
    assert_eq!(d.author_names, vec!["A. Author".to_string()]);
    assert_eq!(d.edition_for_isbn("9780306406157").map(|e| e.id), Some(100));
    assert_eq!(d.edition_for_isbn("9999999999999").map(|e| e.id), Some(100), "falls back to default edition");
}

#[test]
fn test_parse_user_books() {
    let data = json!({
        "me": [{
            "user_books": [{
                "id": 7, "book_id": 42, "edition_id": 100, "status_id": 3,
                "book": { "title": "The Book", "slug": "the-book" },
                "edition": { "id": 100, "isbn_10": "0306406152", "isbn_13": "9780306406157" }
            }]
        }]
    });
    let ubs = parse_user_books(&data);
    assert_eq!(ubs.len(), 1);
    assert_eq!(ubs[0].status_name(), "Read");
    assert!(ubs[0].matches_isbn("0306406152"));
    assert!(!ubs[0].has_review, "missing fields default safely");
    assert_eq!(ubs[0].rating, None);
    assert_eq!(ubs[0].updated_at, None);
    assert_eq!(parse_user_books(&json!({"me": []})), Vec::new());
}

#[test]
fn test_parse_user_books_survivor_fields() {
    let data = json!({
        "me": [{
            "user_books": [{
                "id": 7, "book_id": 42, "edition_id": 100, "status_id": 3,
                "has_review": true, "rating": 4.5, "updated_at": "2026-11-20T10:00:00Z",
                "book": { "title": "The Book", "slug": "the-book" },
                "edition": { "id": 100, "isbn_10": "0306406152", "isbn_13": "9780306406157" }
            }]
        }]
    });
    let ubs = parse_user_books(&data);
    assert!(ubs[0].has_review);
    assert_eq!(ubs[0].rating, Some(4.5));
    assert_eq!(ubs[0].updated_at.as_deref(), Some("2026-11-20T10:00:00Z"));
}

#[test]
fn test_is_missing_scope() {
    let e403 = ApiError::new("forbidden (missing scope: write:library)", Some(403));
    assert!(is_missing_scope(&e403, WRITE_SCOPE));
    assert!(!is_missing_scope(&e403, "read:me"));
    let e401 = ApiError::new("unauthorized", Some(401));
    assert!(!is_missing_scope(&e401, WRITE_SCOPE), "401 is not a scope rejection");
    let e500 = ApiError::new("boom (missing scope: write:library)", Some(500));
    assert!(!is_missing_scope(&e500, WRITE_SCOPE), "only 403 counts");
}

#[test]
fn test_env_file_parsing() {
    assert_eq!(parse_env_file("# comment\nHARDCOVER_API_TOKEN=hc_pat_123\n"), Some("hc_pat_123".to_string()));
    assert_eq!(parse_env_file("HARDCOVER_API_TOKEN=\"quoted\"\n"), Some("quoted".to_string()));
    assert_eq!(parse_env_file("export HARDCOVER_API_TOKEN='single'\n"), Some("single".to_string()));
    assert_eq!(parse_env_file("OTHER=1\n"), None);
    assert_eq!(parse_env_file("HARDCOVER_API_TOKEN=\n"), None);
}

#[test]
fn test_retry_helpers() {
    assert!(should_retry_429(0));
    assert!(should_retry_429(3));
    assert!(!should_retry_429(4));
    assert_eq!(retry_after_secs(Some("0")), 0);
    assert_eq!(retry_after_secs(Some("12")), 12);
    assert_eq!(retry_after_secs(None), DEFAULT_RETRY_AFTER_SECS);
    assert_eq!(retry_after_secs(Some("bogus")), DEFAULT_RETRY_AFTER_SECS);
}

#[test]
fn test_permanent_links() {
    assert_eq!(book_link(42), "https://hardcover.app/id/book/42");
    assert_eq!(edition_link(100), "https://hardcover.app/id/edition/100");
}

// ============================================================================
// HTTP-level tests against a local fake server (real ureq client)
// ============================================================================

/// Serve `responses` in order; each is (status_line, extra_headers, body).
fn serve(listener: std::net::TcpListener, responses: Vec<(&'static str, &'static str, String)>) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        use std::io::Write;
        for (status_line, extra, body) in responses {
            let (mut stream, _) = match listener.accept() {
                Ok(s) => s,
                Err(_) => break,
            };
            let _ = common::read_request(&mut stream);
            let resp = format!(
                "{}\r\ncontent-type: application/json\r\nconnection: close\r\n{}content-length: {}\r\n\r\n{}",
                status_line,
                extra,
                body.len(),
                body
            );
            if stream.write_all(resp.as_bytes()).is_err() {
                break;
            }
        }
    })
}

#[test]
fn test_http_client_retries_429_then_succeeds() {
    use std::net::TcpListener;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server = serve(
        listener,
        vec![
            ("HTTP/1.1 429 Too Many Requests", "retry-after: 0\r\n", "{}".to_string()),
            ("HTTP/1.1 200 OK", "", r#"{"data":{"editions":[]}}"#.to_string()),
        ],
    );
    let api = HttpHardcoverApi::with_endpoint("t".to_string(), &format!("http://{}/v1/graphql", addr));
    let editions = api.editions_by_isbns(&["9780306406157".to_string()]).expect("should succeed after one 429 retry");
    assert!(editions.is_empty());
    assert_eq!(api.request_count(), 2);
    server.join().unwrap();
}

#[test]
fn test_http_client_gives_up_after_max_429_retries() {
    use std::net::TcpListener;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        use std::io::Write;
        loop {
            let (mut stream, _) = match listener.accept() {
                Ok(s) => s,
                Err(_) => break,
            };
            let _ = common::read_request(&mut stream);
            let body = "{}";
            let resp = format!(
                "HTTP/1.1 429 Too Many Requests\r\nretry-after: 0\r\ncontent-length: {}\r\n\r\n{}",
                body.len(),
                body
            );
            if stream.write_all(resp.as_bytes()).is_err() {
                break;
            }
        }
    });
    let api = HttpHardcoverApi::with_endpoint("t".to_string(), &format!("http://{}/v1/graphql", addr));
    let err = api
        .editions_by_isbns(&["9780306406157".to_string()])
        .expect_err("should fail after exhausting retries");
    assert_eq!(err.status, Some(429));
    assert_eq!(api.request_count(), MAX_RETRIES_429 as u64);
    drop(api);
    drop(server); // server loops on accept(); just drop the handle
}

#[test]
fn test_http_client_403_names_missing_scope_top_level() {
    use std::net::TcpListener;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server = serve(
        listener,
        vec![(
            "HTTP/1.1 403 Forbidden",
            "",
            r#"{"error":"insufficient_scope","error_description":"missing scope","scope":"read:library"}"#.to_string(),
        )],
    );
    let api = HttpHardcoverApi::with_endpoint("t".to_string(), &format!("http://{}/v1/graphql", addr));
    let err = api.my_user_books().expect_err("403 should error");
    assert_eq!(err.status, Some(403));
    assert!(err.message.contains("read:library"), "should surface the missing scope: {}", err.message);
    server.join().unwrap();
}

#[test]
fn test_http_client_403_names_missing_scope_nested_extensions() {
    use std::net::TcpListener;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server = serve(
        listener,
        vec![(
            "HTTP/1.1 403 Forbidden",
            "",
            r#"{"errors":[{"message":"insufficient_scope","extensions":{"code":"insufficient_scope","scope":"read:catalog"}}]}"#.to_string(),
        )],
    );
    let api = HttpHardcoverApi::with_endpoint("t".to_string(), &format!("http://{}/v1/graphql", addr));
    let err = api.editions_by_isbns(&["9780306406157".to_string()]).expect_err("403 should error");
    assert_eq!(err.status, Some(403));
    assert!(err.message.contains("read:catalog"), "nested extensions.scope should surface: {}", err.message);
    server.join().unwrap();
}

#[test]
fn test_http_client_graphql_errors_become_api_error() {
    use std::net::TcpListener;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server = serve(
        listener,
        vec![(
            "HTTP/1.1 200 OK",
            "",
            r#"{"errors":[{"message":"field xyz not found"}]}"#.to_string(),
        )],
    );
    let api = HttpHardcoverApi::with_endpoint("t".to_string(), &format!("http://{}/v1/graphql", addr));
    let err = api.book_details(1).expect_err("GraphQL errors must error");
    assert!(err.message.contains("GraphQL errors"));
    server.join().unwrap();
}

#[test]
fn test_search_books_paginates_up_to_max_pages() {
    use std::net::TcpListener;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    // Two full pages of 10 hits, then resolution stops at max_pages=2
    let page = |n: i64| {
        let results: Vec<serde_json::Value> = (0..10)
            .map(|i| json!({"document": {"id": n * 100 + i, "title": "T", "isbns": [], "slug": "s"}}))
            .collect();
        json!({"data": {"search": {"results": results}}}).to_string()
    };
    let server = serve(
        listener,
        vec![
            ("HTTP/1.1 200 OK", "", page(1)),
            ("HTTP/1.1 200 OK", "", page(2)),
        ],
    );
    let api = HttpHardcoverApi::with_endpoint("t".to_string(), &format!("http://{}/v1/graphql", addr));
    let opts = SearchOptions { per_page: 10, max_pages: 2, fields: None, weights: None, typos: None };
    let hits = api.search_books("anything", &opts).expect("ok");
    assert_eq!(hits.len(), 20, "two full pages at max_pages=2");
    assert_eq!(api.request_count(), 2);
    server.join().unwrap();
}

#[test]
fn test_editions_query_chunks_large_batches() {
    use std::net::TcpListener;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server = serve(
        listener,
        vec![
            ("HTTP/1.1 200 OK", "", r#"{"data":{"editions":[]}}"#.to_string()),
            ("HTTP/1.1 200 OK", "", r#"{"data":{"editions":[]}}"#.to_string()),
        ],
    );
    let api = HttpHardcoverApi::with_endpoint("t".to_string(), &format!("http://{}/v1/graphql", addr));
    let many: Vec<String> = (0..EDITIONS_QUERY_LIMIT as usize + 10).map(|i| format!("isbn{}", i)).collect();
    let _ = api.editions_by_isbns(&many).expect("ok");
    assert_eq!(api.request_count(), 2, "batch must be chunked at the row cap");
    server.join().unwrap();
}

// ============================================================================
// Write mutations against a local fake server (real ureq client, recorded requests)
// ============================================================================

/// Serve one response per request, recording each request body.
fn serve_recording(
    listener: std::net::TcpListener,
    responses: Vec<(&'static str, String)>,
    record: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        use std::io::Write;
        for (status_line, body) in responses {
            let (mut stream, _) = match listener.accept() {
                Ok(s) => s,
                Err(_) => break,
            };
            let req = common::read_request(&mut stream);
            record.lock().unwrap().push(String::from_utf8_lossy(&req).to_string());
            let resp = format!(
                "{}\r\ncontent-type: application/json\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{}",
                status_line,
                body.len(),
                body
            );
            if stream.write_all(resp.as_bytes()).is_err() {
                break;
            }
        }
    })
}

#[test]
fn test_set_user_book_edition_sends_update_mutation() {
    use std::net::TcpListener;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let record = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let server = serve_recording(
        listener,
        vec![("HTTP/1.1 200 OK", r#"{"data":{"update_user_book":{"id":7}}}"#.to_string())],
        record.clone(),
    );
    let api = HttpHardcoverApi::with_endpoint("t".to_string(), &format!("http://{}/v1/graphql", addr));
    api.set_user_book_edition(7, 200).expect("mutation ok");
    server.join().unwrap();
    let reqs = record.lock().unwrap().clone();
    assert_eq!(reqs.len(), 1);
    assert!(reqs[0].contains("update_user_book"), "mutation document: {}", reqs[0]);
    assert!(reqs[0].contains("edition_id"), "only edition_id is set: {}", reqs[0]);
    assert!(reqs[0].contains("200"), "variables carry the target edition: {}", reqs[0]);
    assert!(reqs[0].contains("7"), "variables carry the user_book id: {}", reqs[0]);
}

#[test]
fn test_delete_user_book_sends_delete_mutation() {
    use std::net::TcpListener;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let record = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let server = serve_recording(
        listener,
        vec![("HTTP/1.1 200 OK", r#"{"data":{"delete_user_book":{"id":8}}}"#.to_string())],
        record.clone(),
    );
    let api = HttpHardcoverApi::with_endpoint("t".to_string(), &format!("http://{}/v1/graphql", addr));
    api.delete_user_book(8).expect("mutation ok");
    server.join().unwrap();
    let reqs = record.lock().unwrap().clone();
    assert!(reqs[0].contains("delete_user_book"), "delete mutation document: {}", reqs[0]);
}

#[test]
fn test_mutation_403_insufficient_scope_is_detectable() {
    use std::net::TcpListener;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let record = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let server = serve_recording(
        listener,
        vec![(
            "HTTP/1.1 403 Forbidden",
            r#"{"errors":[{"message":"insufficient_scope","extensions":{"scope":"write:library"}}]}"#.to_string(),
        )],
        record.clone(),
    );
    let api = HttpHardcoverApi::with_endpoint("t".to_string(), &format!("http://{}/v1/graphql", addr));
    let err = api.set_user_book_edition(7, 200).expect_err("403 must error");
    server.join().unwrap();
    assert_eq!(err.status, Some(403));
    assert!(is_missing_scope(&err, WRITE_SCOPE), "the missing write scope is named: {}", err);
}

#[test]
fn test_mutation_empty_result_is_an_error() {
    use std::net::TcpListener;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let record = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let server = serve_recording(
        listener,
        vec![("HTTP/1.1 200 OK", r#"{"data":{"update_user_book":null}}"#.to_string())],
        record.clone(),
    );
    let api = HttpHardcoverApi::with_endpoint("t".to_string(), &format!("http://{}/v1/graphql", addr));
    let err = api.set_user_book_edition(7, 200).expect_err("null row must error");
    assert!(err.message.contains("7"), "error names the row: {}", err);
    server.join().unwrap();
}

#[test]
fn test_add_user_book_sends_insert_mutation_and_returns_id() {
    use std::net::TcpListener;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let record = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let server = serve_recording(
        listener,
        vec![("HTTP/1.1 200 OK", r#"{"data":{"insert_user_book":{"id":9001}}}"#.to_string())],
        record.clone(),
    );
    let api = HttpHardcoverApi::with_endpoint("t".to_string(), &format!("http://{}/v1/graphql", addr));
    let id = api.add_user_book(42, 200, STATUS_WANT_TO_READ).expect("insert ok");
    assert_eq!(id, 9001);
    server.join().unwrap();
    let reqs = record.lock().unwrap().clone();
    assert_eq!(reqs.len(), 1);
    assert!(reqs[0].contains("insert_user_book"), "insert mutation: {}", reqs[0]);
    assert!(reqs[0].contains("42") && reqs[0].contains("200") && reqs[0].contains("1"), "book/edition/status variables: {}", reqs[0]);
}

#[test]
fn test_add_user_book_null_result_is_an_error() {
    use std::net::TcpListener;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let record = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let server = serve_recording(
        listener,
        vec![("HTTP/1.1 200 OK", r#"{"data":{"insert_user_book":null}}"#.to_string())],
        record.clone(),
    );
    let api = HttpHardcoverApi::with_endpoint("t".to_string(), &format!("http://{}/v1/graphql", addr));
    let err = api.add_user_book(42, 200, STATUS_WANT_TO_READ).expect_err("null insert must error");
    assert!(err.message.contains("42"), "error names the book: {}", err);
    server.join().unwrap();
}

#[test]
fn test_is_write_unavailable_covers_both_403_shapes() {
    use sg_to_gd::hardcover_api::{is_write_unavailable, WRITE_SCOPE};
    // insufficient_scope naming the write scope
    assert!(is_write_unavailable(&ApiError::new(
        r#"insufficient_scope (missing scope: write:library)"#,
        Some(403)
    )));
    // unsupported_operation — token cannot write at all
    assert!(is_write_unavailable(&ApiError::new(
        r#"HTTP 403: {"error":"unsupported_operation","error_description":"Not available to API token"}"#,
        Some(403)
    )));
    // negatives: other 403s, other statuses, read-scope rejections
    assert!(!is_write_unavailable(&ApiError::new("HTTP 403: forbidden", Some(403))));
    assert!(!is_write_unavailable(&ApiError::new("unsupported_operation", Some(500))));
    assert!(!is_write_unavailable(&ApiError::new("insufficient_scope read:catalog", Some(403))));
    assert!(!is_write_unavailable(&ApiError::new("HTTP 401: unauthorized", Some(401))));
    let _ = WRITE_SCOPE;
}

#[test]
fn test_mutation_error_field_is_a_failure_not_success() {
    use std::net::TcpListener;
    // The singular mutations report application-level failures in `error` —
    // a 200 with a non-null error must not be read as success.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let record = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let server = serve_recording(
        listener,
        vec![("HTTP/1.1 200 OK", r#"{"data":{"insert_user_book":{"id":null,"error":"book already on shelf"}}}"#.to_string())],
        record.clone(),
    );
    let api = HttpHardcoverApi::with_endpoint("t".to_string(), &format!("http://{}/v1/graphql", addr));
    let err = api.add_user_book(42, 200, STATUS_WANT_TO_READ).expect_err("error field must fail the insert");
    server.join().unwrap();
    assert!(err.message.contains("book already on shelf"), "the API's error message surfaces: {}", err);
}
