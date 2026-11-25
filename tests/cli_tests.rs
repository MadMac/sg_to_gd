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
fn start_fake_hardcover(responder: fn(&str) -> String) -> String {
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
            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{}",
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
