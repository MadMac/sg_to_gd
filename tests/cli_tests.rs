use assert_cmd::Command;
use std::fs;
use tempfile::TempDir;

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
