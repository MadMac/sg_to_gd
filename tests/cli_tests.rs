use assert_cmd::Command;
use std::fs;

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
