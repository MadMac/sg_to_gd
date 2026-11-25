use assert_cmd::Command;
use std::fs;
use tempfile::TempDir;

mod common;

fn get_binary() -> Command {
    Command::cargo_bin("sg_to_gd").expect("Failed to build binary")
}

// ============================================================================
// CLI Mode Tests
// ============================================================================

#[test]
fn test_cli_mode_file_not_found() {
    let mut cmd = get_binary();
    cmd.arg("nonexistent_goodreads.csv")
       .arg("nonexistent_storygraph.csv");
    
    let output = cmd.output().expect("Failed to execute command");
    assert!(!output.status.success());
}

#[test]
fn test_cli_mode_missing_args() {
    // When run with no arguments, should fall back to TUI mode
    // We just check that it doesn't panic immediately
    let mut cmd = get_binary();
    let _ = cmd.timeout(std::time::Duration::from_millis(100));
}

// ============================================================================
// Subcommand Tests
// ============================================================================

const SG_FIXTURE: &str = "ISBN/UID,Title,Author,Read Status\n\
                         9781234567890,Book One,Author One,read\n\
                         0987654321,Book Two,Author Two,to-read\n\
                         9781122334455,Book Three,Author Three,to-read\n";
const HC_FIXTURE: &str = "Title,Author,ISBN 10,ISBN 13\n\
                         Book Three,Author Three,,9781122334455\n";
const GD_FIXTURE: &str = "Title,Author,ISBN,ISBN13\n\
                         Book Three,Author Three,,9781122334455\n";

fn setup_files() -> (TempDir, std::path::PathBuf, std::path::PathBuf, std::path::PathBuf) {
    let temp_dir = TempDir::new().expect("Failed to create temp dir");
    let sg_file = temp_dir.path().join("storygraph.csv");
    let hc_file = temp_dir.path().join("hardcover.csv");
    let gd_file = temp_dir.path().join("goodreads.csv");
    fs::write(&sg_file, SG_FIXTURE).expect("Failed to write Storygraph fixture");
    fs::write(&hc_file, HC_FIXTURE).expect("Failed to write Hardcover fixture");
    fs::write(&gd_file, GD_FIXTURE).expect("Failed to write Goodreads fixture");
    (temp_dir, sg_file, hc_file, gd_file)
}

fn find_output_file(dir: &std::path::Path, prefix: &str) -> Option<std::path::PathBuf> {
    fs::read_dir(dir).ok()?.into_iter()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.starts_with(prefix) && n.ends_with(".csv"))
                .unwrap_or(false)
        })
}

#[test]
fn test_cli_hardcover_subcommand_writes_storygraph_format() {
    let (temp_dir, sg_file, hc_file, _) = setup_files();
    
    let mut cmd = get_binary();
    cmd.current_dir(temp_dir.path())
       .arg("hardcover")
       .arg(&hc_file)
       .arg(&sg_file);
    
    let output = cmd.output().expect("Failed to execute command");
    assert!(output.status.success(), "stderr: {}", String::from_utf8_lossy(&output.stderr));
    
    let out_file = find_output_file(temp_dir.path(), "export_hardcover_")
        .expect("hardcover export file created");
    
    let contents = fs::read_to_string(&out_file).expect("Failed to read export");
    let mut reader = csv::Reader::from_reader(contents.as_bytes());
    let headers: Vec<String> = reader.headers().unwrap().iter().map(|h| h.to_string()).collect();
    assert_eq!(headers, vec!["ISBN/UID", "Title", "Author", "Read Status"]);
    
    // Book Three exists in Hardcover; Book Two (raw record 1) is the only export
    let records: Vec<csv::StringRecord> = reader.records().map(|r| r.unwrap()).collect();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].get(1), Some("Book Two"));
}

#[test]
fn test_cli_goodreads_subcommand_writes_minimal_format() {
    let (temp_dir, sg_file, _, gd_file) = setup_files();
    
    let mut cmd = get_binary();
    cmd.current_dir(temp_dir.path())
       .arg("goodreads")
       .arg(&gd_file)
       .arg(&sg_file);
    
    let output = cmd.output().expect("Failed to execute command");
    assert!(output.status.success(), "stderr: {}", String::from_utf8_lossy(&output.stderr));
    
    let out_file = find_output_file(temp_dir.path(), "export_goodreads_")
        .expect("goodreads export file created");
    
    let contents = fs::read_to_string(&out_file).expect("Failed to read export");
    let mut reader = csv::Reader::from_reader(contents.as_bytes());
    let headers: Vec<String> = reader.headers().unwrap().iter().map(|h| h.to_string()).collect();
    assert_eq!(headers, vec!["ISBN", "Shelves"]);
    
    let records: Vec<csv::StringRecord> = reader.records().map(|r| r.unwrap()).collect();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].get(0), Some("0987654321"));
}

#[test]
fn test_cli_bare_two_files_defaults_to_goodreads() {
    let (temp_dir, sg_file, _, gd_file) = setup_files();
    
    let mut cmd = get_binary();
    cmd.current_dir(temp_dir.path())
       .arg(&gd_file)
       .arg(&sg_file);
    
    let output = cmd.output().expect("Failed to execute command");
    assert!(output.status.success(), "stderr: {}", String::from_utf8_lossy(&output.stderr));
    
    let out_file = find_output_file(temp_dir.path(), "export_goodreads_")
        .expect("goodreads export file created");
    
    let contents = fs::read_to_string(&out_file).expect("Failed to read export");
    assert!(contents.starts_with("ISBN,Shelves"));
}

#[test]
fn test_cli_subcommand_with_one_file_shows_usage() {
    let (temp_dir, _, hc_file, _) = setup_files();
    
    let mut cmd = get_binary();
    cmd.current_dir(temp_dir.path())
       .arg("hardcover")
       .arg(&hc_file);
    
    let output = cmd.output().expect("Failed to execute command");
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Usage:"), "stderr: {}", stderr);
}

#[test]
fn test_cli_four_bare_args_shows_usage() {
    let (temp_dir, sg_file, hc_file, gd_file) = setup_files();
    
    let mut cmd = get_binary();
    cmd.current_dir(temp_dir.path())
       .arg(&gd_file)
       .arg(&sg_file)
       .arg(&hc_file)
       .arg("extra.csv");
    
    let output = cmd.output().expect("Failed to execute command");
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Usage:"), "stderr: {}", stderr);
}

#[test]
fn test_cli_unknown_subcommand_shows_usage() {
    let (temp_dir, sg_file, _, gd_file) = setup_files();

    let mut cmd = get_binary();
    cmd.current_dir(temp_dir.path())
       .arg("bogus")
       .arg(&gd_file)
       .arg(&sg_file);

    let output = cmd.output().expect("Failed to execute command");
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Usage:"), "stderr: {}", stderr);
}

// ============================================================================
// API fallback CLI tests (fake Hardcover endpoint via HARDCOVER_API_ENDPOINT)
// ============================================================================

/// Minimal fake Hardcover GraphQL server: routes by request content.
fn start_fake_hardcover<F: Fn(&str) -> String + Send + 'static>(responder: F) -> String {
    use std::io::Write;
    use std::net::TcpListener;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || loop {
        let (mut stream, _) = match listener.accept() {
            Ok(s) => s,
            Err(_) => break,
        };
        let req = String::from_utf8_lossy(&common::read_request(&mut stream)).to_string();
        let body = responder(&req);
        let resp = format!(
            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{}",
            body.len(),
            body
        );
        if stream.write_all(resp.as_bytes()).is_err() {
            break;
        }
    });
    format!("http://{}/v1/graphql", addr)
}

fn fake_hardcover_router(req: &str) -> String {
    if req.contains("editions(") {
        r#"{"data":{"editions":[{"id":100,"book_id":42,"title":"Book Two","isbn_10":"0987654321","isbn_13":"","edition_format":"Paperback","state":"linked","book":{"id":42,"slug":"book-two"}}]}}"#.to_string()
    } else if req.contains("user_books") {
        r#"{"data":{"me":[{"user_books":[{"id":7,"book_id":42,"edition_id":100,"status_id":3,"book":{"title":"Book Two","slug":"book-two"},"edition":{"id":100,"isbn_10":"0987654321","isbn_13":""}}]}]}}"#.to_string()
    } else if req.contains("books(") {
        r#"{"data":{"books":[{"id":42,"title":"Book Two","slug":"book-two","cached_default_edition_id":100,"contributions":[],"editions":[{"id":100,"book_id":42,"title":"Book Two","isbn_10":"0987654321","isbn_13":"","edition_format":"Paperback","state":"linked"}]}]}}"#.to_string()
    } else if req.contains("search(") {
        r#"{"data":{"search":{"results":[]}}}"#.to_string()
    } else {
        r#"{"data":{}}"#.to_string()
    }
}

#[test]
fn test_cli_hardcover_api_fallback_excludes_shelf_hit_and_writes_audit() {
    let (temp_dir, sg_file, hc_file, _gd) = setup_files();
    let endpoint = start_fake_hardcover(fake_hardcover_router);
    let audit = temp_dir.path().join("audit.csv");

    let mut cmd = get_binary();
    cmd.arg("hardcover")
        .arg(&hc_file)
        .arg(&sg_file)
        .arg("--audit-log")
        .arg(&audit)
        .env("HARDCOVER_API_TOKEN", "test-token")
        .env("HARDCOVER_API_ENDPOINT", &endpoint)
        .current_dir(temp_dir.path());
    let output = cmd.output().expect("run");
    assert!(output.status.success(), "stderr: {}", String::from_utf8_lossy(&output.stderr));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("API fallback:"), "stdout: {}", stdout);
    assert!(stdout.contains("already on your shelf (excluded)"), "stdout: {}", stdout);

    // Book Two (ISBN 0987654321) is on the live shelf via API -> excluded.
    // Book Three is in the CSV by ISBN-13 -> excluded. Export must be empty.
    let export = find_output_file(temp_dir.path(), "export_hardcover_").expect("export written");
    let contents = fs::read_to_string(export).unwrap();
    assert!(!contents.contains("Book Two"), "shelf hit must be excluded: {}", contents);
    assert!(!contents.contains("Book Three"), "CSV match must be excluded: {}", contents);

    // Audit log written with the resolution
    let audit_contents = fs::read_to_string(&audit).expect("audit log written");
    assert!(audit_contents.contains("shelf hit"), "audit: {}", audit_contents);
    assert!(audit_contents.contains("0987654321"), "audit: {}", audit_contents);
    assert!(audit_contents.contains("hardcover.app/id/"), "audit: {}", audit_contents);
}

#[test]
fn test_cli_hardcover_no_api_flag_ignores_token() {
    let (temp_dir, sg_file, hc_file, _gd) = setup_files();
    // Any HTTP call to the fake endpoint fails the process; --no-api must prevent calls.
    let endpoint = start_fake_hardcover(|_req| r#"{"errors":[{"message":"must not be called"}]}"#.to_string());

    let mut cmd = get_binary();
    cmd.arg("hardcover")
        .arg(&hc_file)
        .arg(&sg_file)
        .arg("--no-api")
        .env("HARDCOVER_API_TOKEN", "test-token")
        .env("HARDCOVER_API_ENDPOINT", &endpoint)
        .current_dir(temp_dir.path());
    let output = cmd.output().expect("run");
    assert!(output.status.success(), "stderr: {}", String::from_utf8_lossy(&output.stderr));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(!stdout.contains("API fallback"), "stdout: {}", stdout);
    // CSV-only: Book Two (not in CSV) is exported
    let export = find_output_file(temp_dir.path(), "export_hardcover_").expect("export written");
    let contents = fs::read_to_string(export).unwrap();
    assert!(contents.contains("Book Two"), "CSV-only export keeps the miss: {}", contents);
}

#[test]
fn test_cli_hardcover_no_token_is_csv_only() {
    let (temp_dir, sg_file, hc_file, _gd) = setup_files();
    let mut cmd = get_binary();
    cmd.arg("hardcover")
        .arg(&hc_file)
        .arg(&sg_file)
        .env_remove("HARDCOVER_API_TOKEN")
        .env_remove("HARDCOVER_API_ENDPOINT")
        .current_dir(temp_dir.path()); // no .env here
    let output = cmd.output().expect("run");
    assert!(output.status.success(), "stderr: {}", String::from_utf8_lossy(&output.stderr));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("CSV-only"), "stderr: {}", stderr);
    let export = find_output_file(temp_dir.path(), "export_hardcover_").expect("export written");
    let contents = fs::read_to_string(export).unwrap();
    assert!(contents.contains("Book Two"));
}

#[test]
fn test_cli_unknown_flag_rejected() {
    let mut cmd = get_binary();
    cmd.arg("hardcover").arg("a.csv").arg("b.csv").arg("--bogus");
    let output = cmd.output().expect("run");
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("unknown flag"));
}

#[test]
fn test_cli_audit_log_requires_path() {
    let mut cmd = get_binary();
    cmd.arg("hardcover").arg("a.csv").arg("b.csv").arg("--audit-log");
    let output = cmd.output().expect("run");
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("requires a file path"));
}

// ============================================================================
// Edition switch / dedup writes via CLI (fake endpoint, recorded mutations)
// ============================================================================

/// Status-aware fake Hardcover server (for 403/500 scope tests).
fn start_fake_hardcover_status<F: Fn(&str) -> (u16, String) + Send + 'static>(responder: F) -> String {
    use std::io::Write;
    use std::net::TcpListener;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || loop {
        let (mut stream, _) = match listener.accept() {
            Ok(s) => s,
            Err(_) => break,
        };
        let req = String::from_utf8_lossy(&common::read_request(&mut stream)).to_string();
        let (status, body) = responder(&req);
        let status_line = match status {
            200 => "HTTP/1.1 200 OK",
            403 => "HTTP/1.1 403 Forbidden",
            429 => "HTTP/1.1 429 Too Many Requests",
            _ => "HTTP/1.1 500 Internal Server Error",
        };
        let resp = format!(
            "{}\r\ncontent-type: application/json\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{}",
            status_line,
            body.len(),
            body
        );
        if stream.write_all(resp.as_bytes()).is_err() {
            break;
        }
    });
    format!("http://{}/v1/graphql", addr)
}

const EDITIONS_SWITCH: &str = r#"{"data":{"editions":[{"id":200,"book_id":42,"title":"Book Two","isbn_10":"0987654321","isbn_13":"","edition_format":"Paperback","state":"linked","book":{"id":42,"slug":"book-two"}}]}}"#;
const USER_BOOKS_ONE: &str = r#"{"data":{"me":[{"user_books":[{"id":7,"book_id":42,"edition_id":100,"status_id":3,"has_review":false,"rating":null,"updated_at":null,"book":{"title":"Book Two","slug":"book-two"},"edition":{"id":100,"isbn_10":"9781111111111","isbn_13":""}}]}]}}"#;
const USER_BOOKS_TWO: &str = r#"{"data":{"me":[{"user_books":[{"id":7,"book_id":42,"edition_id":100,"status_id":3,"has_review":false,"rating":null,"updated_at":null,"book":{"title":"Book Two","slug":"book-two"},"edition":{"id":100,"isbn_10":"9781111111111","isbn_13":""}},{"id":8,"book_id":42,"edition_id":100,"status_id":1,"has_review":false,"rating":null,"updated_at":null,"book":{"title":"Book Two","slug":"book-two"},"edition":{"id":100,"isbn_10":"9781111111111","isbn_13":""}}]}]}}"#;
const BOOKS_DETAILS: &str = r#"{"data":{"books":[{"id":42,"title":"Book Two","slug":"book-two","cached_default_edition_id":200,"contributions":[],"editions":[{"id":200,"book_id":42,"title":"Book Two","isbn_10":"0987654321","isbn_13":"","edition_format":"Paperback","state":"linked"}]}]}}"#;
const MUTATION_OK: &str = r#"{"data":{"update_user_books_by_pk":{"id":7},"delete_user_books_by_pk":{"id":8},"insert_user_books_one":{"id":9001}}}"#;
const USER_BOOKS_EMPTY: &str = r#"{"data":{"me":[{"user_books":[]}]}}"#;

type Recorder = std::sync::Arc<std::sync::Mutex<Vec<String>>>;

/// One router for all write tests: records mutations, serves the switch fixtures.
fn make_write_router(record: Recorder, user_books: &'static str) -> impl Fn(&str) -> String + Send + 'static {
    move |req: &str| {
        if req.contains("update_user_books_by_pk")
            || req.contains("delete_user_books_by_pk")
            || req.contains("insert_user_books_one")
        {
            record.lock().unwrap().push(req.to_string());
            return MUTATION_OK.to_string();
        }
        if req.contains("editions(") {
            EDITIONS_SWITCH.to_string()
        } else if req.contains("user_books") {
            user_books.to_string()
        } else if req.contains("books(") {
            BOOKS_DETAILS.to_string()
        } else if req.contains("search(") {
            r#"{"data":{"search":{"results":[]}}}"#.to_string()
        } else {
            r#"{"data":{}}"#.to_string()
        }
    }
}

fn run_hardcover_with_router(
    temp_dir: &std::path::Path,
    hc_file: &std::path::Path,
    sg_file: &std::path::Path,
    endpoint: &str,
    extra_args: &[&str],
) -> std::process::Output {
    let mut cmd = get_binary();
    cmd.arg("hardcover")
        .arg(hc_file)
        .arg(sg_file)
        .args(extra_args)
        .env("HARDCOVER_API_TOKEN", "test-token")
        .env("HARDCOVER_API_ENDPOINT", endpoint)
        .current_dir(temp_dir);
    cmd.output().expect("run")
}

#[test]
fn test_cli_hardcover_edition_switch_applied_and_audited() {
    let (temp_dir, sg_file, hc_file, _gd) = setup_files();
    let record: Recorder = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let endpoint = start_fake_hardcover(make_write_router(record.clone(), USER_BOOKS_ONE));
    let audit = temp_dir.path().join("audit.csv");

    let output = run_hardcover_with_router(
        temp_dir.path(),
        &hc_file,
        &sg_file,
        &endpoint,
        &["--audit-log", audit.to_str().unwrap()],
    );
    assert!(output.status.success(), "stderr: {}", String::from_utf8_lossy(&output.stderr));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("API writes: 1 applied (0 added via API), 0 failed"), "stdout: {}", stdout);

    // the switch mutation was sent, targeting edition 200 (the Storygraph-ISBN edition)
    let reqs = record.lock().unwrap().clone();
    assert_eq!(reqs.len(), 1, "one mutation: {:?}", reqs.len());
    assert!(reqs[0].contains("update_user_books_by_pk"));
    assert!(reqs[0].contains("200"), "variables carry target edition: {}", reqs[0]);

    // the switched row stays out of the export
    let export = find_output_file(temp_dir.path(), "export_hardcover_").expect("export written");
    let contents = fs::read_to_string(export).unwrap();
    assert!(!contents.contains("Book Two"), "switched row excluded: {}", contents);

    // audit log has the write row
    let audit_contents = fs::read_to_string(&audit).unwrap();
    assert!(audit_contents.contains("change_edition"), "audit: {}", audit_contents);
    assert!(audit_contents.contains("applied"), "audit: {}", audit_contents);
    assert!(audit_contents.contains("hardcover.app/id/edition/200"), "audit: {}", audit_contents);
}

#[test]
fn test_cli_hardcover_no_write_sends_no_mutations() {
    let (temp_dir, sg_file, hc_file, _gd) = setup_files();
    let record: Recorder = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let endpoint = start_fake_hardcover(make_write_router(record.clone(), USER_BOOKS_ONE));
    let output = run_hardcover_with_router(temp_dir.path(), &hc_file, &sg_file, &endpoint, &["--no-write"]);
    assert!(output.status.success(), "stderr: {}", String::from_utf8_lossy(&output.stderr));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(!stdout.contains("API writes"), "stdout: {}", stdout);
    assert!(record.lock().unwrap().is_empty(), "no mutations with --no-write");
    // reads still happened: shelf hit still excluded from the export
    let export = find_output_file(temp_dir.path(), "export_hardcover_").expect("export written");
    let contents = fs::read_to_string(export).unwrap();
    assert!(!contents.contains("Book Two"), "shelf-hit skip still applies (read-only): {}", contents);
}

#[test]
fn test_cli_hardcover_dedup_requires_flag() {
    let (temp_dir, sg_file, hc_file, _gd) = setup_files();
    let record: Recorder = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let endpoint = start_fake_hardcover(make_write_router(record.clone(), USER_BOOKS_TWO));

    // without --dedup: only the switch is applied, the delete is not attempted
    let output = run_hardcover_with_router(temp_dir.path(), &hc_file, &sg_file, &endpoint, &[]);
    assert!(output.status.success(), "stderr: {}", String::from_utf8_lossy(&output.stderr));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("API writes: 1 applied (0 added via API), 0 failed, 1 not attempted (deletes require --dedup, adds require --add-via-api)"), "stdout: {}", stdout);
    {
        let reqs = record.lock().unwrap().clone();
        assert_eq!(reqs.len(), 1, "no delete without --dedup");
        assert!(reqs[0].contains("update_user_books_by_pk"));
    }

    // with --dedup: switch + delete both applied
    record.lock().unwrap().clear();
    // remove the export from the previous run so it can be written again
    if let Some(f) = find_output_file(temp_dir.path(), "export_hardcover_") {
        fs::remove_file(f).unwrap();
    }
    let output = run_hardcover_with_router(temp_dir.path(), &hc_file, &sg_file, &endpoint, &["--dedup"]);
    assert!(output.status.success(), "stderr: {}", String::from_utf8_lossy(&output.stderr));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("API writes: 2 applied (0 added via API), 0 failed"), "stdout: {}", stdout);
    let reqs = record.lock().unwrap().clone();
    assert_eq!(reqs.len(), 2);
    assert!(reqs.iter().any(|r| r.contains("delete_user_books_by_pk")), "delete sent with --dedup");
}

#[test]
fn test_cli_hardcover_readonly_token_warns_but_exits_zero_and_exports() {
    let (temp_dir, sg_file, hc_file, _gd) = setup_files();
    let record: Recorder = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let base = make_write_router(record.clone(), USER_BOOKS_ONE);
    let endpoint = start_fake_hardcover_status(move |req: &str| {
        if req.contains("update_user_books_by_pk") || req.contains("delete_user_books_by_pk") {
            return (
                403,
                r#"{"errors":[{"message":"insufficient_scope","extensions":{"scope":"write:library"}}]}"#.to_string(),
            );
        }
        (200, base(req))
    });
    let output = run_hardcover_with_router(temp_dir.path(), &hc_file, &sg_file, &endpoint, &[]);
    // read-only token: the run "keeps working" — warning only, export written, exit 0
    assert!(output.status.success(), "stderr: {}", String::from_utf8_lossy(&output.stderr));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("write:library"), "stderr names the missing scope: {}", stderr);
    let export = find_output_file(temp_dir.path(), "export_hardcover_").expect("export written despite scope rejection");
    let contents = fs::read_to_string(export).unwrap();
    assert!(!contents.contains("Book Two"), "shelf hit still excluded (read-only): {}", contents);
}

#[test]
fn test_cli_hardcover_all_writes_fail_exits_nonzero_but_exports() {
    let (temp_dir, sg_file, hc_file, _gd) = setup_files();
    let record: Recorder = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let base = make_write_router(record.clone(), USER_BOOKS_ONE);
    let endpoint = start_fake_hardcover_status(move |req: &str| {
        if req.contains("update_user_books_by_pk") || req.contains("delete_user_books_by_pk") {
            return (500, r#"{"errors":[{"message":"boom"}]}"#.to_string());
        }
        (200, base(req))
    });
    let output = run_hardcover_with_router(temp_dir.path(), &hc_file, &sg_file, &endpoint, &[]);
    assert!(!output.status.success(), "all writes failed for real -> non-zero exit");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("All requested API writes failed"), "stderr: {}", stderr);
    // the CSV export is still written (shelf hit excluded)
    let export = find_output_file(temp_dir.path(), "export_hardcover_").expect("export written despite write failure");
    let contents = fs::read_to_string(export).unwrap();
    assert!(!contents.contains("Book Two"));
}

// ============================================================================
// Add-via-API via CLI: catalog hits inserted with --add-via-api
// ============================================================================

#[test]
fn test_cli_add_via_api_inserts_and_excludes_from_export() {
    let (temp_dir, sg_file, hc_file, _gd) = setup_files();
    let record: Recorder = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    // empty shelf: Book Two resolves as a catalog hit with edition 200
    let endpoint = start_fake_hardcover(make_write_router(record.clone(), USER_BOOKS_EMPTY));
    let audit = temp_dir.path().join("audit.csv");

    let output = run_hardcover_with_router(
        temp_dir.path(),
        &hc_file,
        &sg_file,
        &endpoint,
        &["--add-via-api", "--audit-log", audit.to_str().unwrap()],
    );
    assert!(output.status.success(), "stderr: {}", String::from_utf8_lossy(&output.stderr));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("API writes: 1 applied (1 added via API), 0 failed"), "stdout: {}", stdout);

    let reqs = record.lock().unwrap().clone();
    assert_eq!(reqs.len(), 1, "one insert: {:?}", reqs.len());
    assert!(reqs[0].contains("insert_user_books_one"));
    assert!(reqs[0].contains("42") && reqs[0].contains("200"), "book 42, edition 200: {}", reqs[0]);

    // added row excluded from the CSV export (only Book Three was in the CSV anyway)
    let export = find_output_file(temp_dir.path(), "export_hardcover_").expect("export written");
    let contents = fs::read_to_string(export).unwrap();
    assert!(!contents.contains("Book Two"), "added row excluded from export: {}", contents);

    let audit_contents = fs::read_to_string(&audit).unwrap();
    assert!(audit_contents.contains("add_user_book"), "audit: {}", audit_contents);
    assert!(audit_contents.contains("hardcover.app/id/book/42"), "audit: {}", audit_contents);
}

#[test]
fn test_cli_without_add_via_api_sends_no_insert_and_exports() {
    let (temp_dir, sg_file, hc_file, _gd) = setup_files();
    let record: Recorder = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let endpoint = start_fake_hardcover(make_write_router(record.clone(), USER_BOOKS_EMPTY));
    let output = run_hardcover_with_router(temp_dir.path(), &hc_file, &sg_file, &endpoint, &[]);
    assert!(output.status.success(), "stderr: {}", String::from_utf8_lossy(&output.stderr));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(!stdout.contains("API writes"), "stdout: {}", stdout);
    assert!(record.lock().unwrap().is_empty(), "no mutations without --add-via-api");
    let export = find_output_file(temp_dir.path(), "export_hardcover_").expect("export written");
    let contents = fs::read_to_string(export).unwrap();
    assert!(contents.contains("Book Two"), "catalog hit stays in the CSV export by default: {}", contents);
}

#[test]
fn test_cli_add_via_api_failed_insert_stays_in_export_and_exits_nonzero() {
    let (temp_dir, sg_file, hc_file, _gd) = setup_files();
    let record: Recorder = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let base = make_write_router(record.clone(), USER_BOOKS_EMPTY);
    let endpoint = start_fake_hardcover_status(move |req: &str| {
        if req.contains("insert_user_books_one") {
            return (500, r#"{"errors":[{"message":"boom"}]}"#.to_string());
        }
        (200, base(req))
    });
    let output = run_hardcover_with_router(temp_dir.path(), &hc_file, &sg_file, &endpoint, &["--add-via-api"]);
    assert!(!output.status.success(), "the only requested write failed -> non-zero");
    let export = find_output_file(temp_dir.path(), "export_hardcover_").expect("export still written");
    let contents = fs::read_to_string(export).unwrap();
    assert!(contents.contains("Book Two"), "failed add stays in the CSV export as fallback: {}", contents);
}

#[test]
fn test_cli_no_write_overrides_add_via_api() {
    let (temp_dir, sg_file, hc_file, _gd) = setup_files();
    let record: Recorder = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let endpoint = start_fake_hardcover(make_write_router(record.clone(), USER_BOOKS_EMPTY));
    let output = run_hardcover_with_router(temp_dir.path(), &hc_file, &sg_file, &endpoint, &["--add-via-api", "--no-write"]);
    assert!(output.status.success(), "stderr: {}", String::from_utf8_lossy(&output.stderr));
    assert!(record.lock().unwrap().is_empty(), "--no-write beats --add-via-api");
    let export = find_output_file(temp_dir.path(), "export_hardcover_").expect("export written");
    let contents = fs::read_to_string(export).unwrap();
    assert!(contents.contains("Book Two"));
}
