//! Tests for the Run module through its interface: one pipeline driven the
//! same way by the TUI adapter and the CLI adapter — load, resolve (scripted
//! API), skip list, export. No App, no worker threads.

use sg_to_gd::hardcover_api::*;
use sg_to_gd::plan::*;
use sg_to_gd::run::Run;
use sg_to_gd::utils::*;
use std::cell::RefCell;

struct FakeApi {
    user_books: Vec<UserBook>,
    calls: RefCell<Vec<String>>,
}

impl HardcoverApi for FakeApi {
    fn editions_by_isbns(&self, _isbns: &[String]) -> Result<Vec<Edition>, ApiError> {
        Ok(Vec::new())
    }
    fn search_books(&self, _query: &str, _opts: &SearchOptions) -> Result<Vec<BookSearchHit>, ApiError> {
        Ok(Vec::new())
    }
    fn book_details(&self, _book_id: i64) -> Result<Option<BookDetails>, ApiError> {
        Ok(None)
    }
    fn my_user_books(&self) -> Result<Vec<UserBook>, ApiError> {
        Ok(self.user_books.clone())
    }
    fn set_user_book_edition(&self, user_book_id: i64, edition_id: i64) -> Result<(), ApiError> {
        self.calls.borrow_mut().push(format!("switch {} -> {}", user_book_id, edition_id));
        Ok(())
    }
    fn delete_user_book(&self, user_book_id: i64) -> Result<(), ApiError> {
        self.calls.borrow_mut().push(format!("delete {}", user_book_id));
        Ok(())
    }
    fn add_user_book(&self, book_id: i64, edition_id: i64, _status_id: i64) -> Result<i64, ApiError> {
        self.calls.borrow_mut().push(format!("add {} / {}", book_id, edition_id));
        Ok(9000 + book_id)
    }
}

const TARGET_CSV: &str = "Title,Author,ISBN 10,ISBN 13\nBook One,Author One,1111111111,\n";
const SG_CSV: &str = "Title,Author,ISBN/UID,Read Status\nBook One,Author One,1111111111,to-read\nBook Two,Author Two,2222222222,to-read\n";

fn write_files(dir: &std::path::Path) -> (String, String) {
    let target = dir.join("target.csv");
    let sg = dir.join("sg.csv");
    std::fs::write(&target, TARGET_CSV).unwrap();
    std::fs::write(&sg, SG_CSV).unwrap();
    (
        target.to_str().unwrap().to_string(),
        sg.to_str().unwrap().to_string(),
    )
}

#[test]
fn load_computes_fuzzy_matches_and_export_skips_csv_matches() {
    let dir = tempfile::tempdir().unwrap();
    let (target, sg) = write_files(dir.path());
    let mut run = Run::new(Target::Hardcover, target, sg, None);
    run.load().unwrap();
    assert_eq!(run.hardcover_rows().len(), 1);
    assert_eq!(run.storygraph_rows().len(), 2);
    assert_eq!(run.storygraph_raw_indices(), vec![0, 1]);

    run.build_export();
    assert_eq!(run.export_rows().len(), 1, "Book One is in the CSV by ISBN");
    assert_eq!(run.export_rows()[0].title, Some("Book Two".to_string()));
}

#[test]
fn resolve_now_builds_plan_and_skip_then_export_excludes_shelf_hits() {
    let dir = tempfile::tempdir().unwrap();
    let (target, sg) = write_files(dir.path());
    let mut run = Run::new(Target::Hardcover, target, sg, None);
    run.load().unwrap();

    let api = FakeApi {
        user_books: vec![UserBook {
            id: 7,
            book_id: 42,
            edition_id: 100,
            status_id: 3,
            book_title: Some("Book Two".to_string()),
            edition_isbn_13: "2222222222".to_string(),
            edition_isbn_10: String::new(),
            has_review: false,
            rating: None,
            updated_at: None,
        }],
        calls: RefCell::new(Vec::new()),
    };
    // Book Two resolves as a shelf hit via the live shelf check; Book One's
    // ISBN is in the CSV so it gets no resolution.
    let outcome = run.resolve_now(&api);
    assert!(run.api_ran());
    assert_eq!(outcome.skip_sg_indices, vec![1], "shelf hit skipped from export");
    assert!(!run.api_resolutions().is_empty(), "resolution stored on the run");
    assert!(run.plan().is_empty(), "a plain shelf hit carries no planned writes");

    run.extend_skip(outcome.skip_sg_indices.clone());
    run.build_export();
    assert!(run.export_rows().is_empty(), "both rows excluded: {:?}", run.export_rows().len());
}

#[test]
fn run_interface_and_cli_binary_produce_the_same_export() {
    let dir = tempfile::tempdir().unwrap();
    let (target, sg) = write_files(dir.path());

    // CLI adapter: run the binary on the same files
    let mut cmd = assert_cmd::Command::cargo_bin("sg_to_gd").unwrap();
    let out = cmd
        .args(["hardcover", &target, &sg, "--no-api"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    let cli_count: usize = stdout
        .trim()
        .strip_prefix("Exported ")
        .and_then(|s| s.split_whitespace().next())
        .and_then(|n| n.parse().ok())
        .expect("CLI prints 'Exported N books to ...'");

    // TUI-side adapter: drive the same Run interface
    let mut run = Run::new(Target::Hardcover, target, sg, None);
    run.load().unwrap();
    run.build_export();
    let run_rows: Vec<Option<String>> = run.export_rows().iter().map(|r| r.title.clone()).collect();

    assert_eq!(run_rows.len(), cli_count, "same row count: CLI={} Run={:?}", cli_count, run_rows);
    assert_eq!(run_rows, vec![Some("Book Two".to_string())]);
}

#[test]
fn goodreads_run_exports_missing_books() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("gd.csv");
    let sg = dir.path().join("sg.csv");
    std::fs::write(&target, "Title,ISBN,ISBN13\nBook One,1111111111,\n").unwrap();
    std::fs::write(&sg, "Title,Author,ISBN/UID,Read Status\nBook One,Author One,1111111111,to-read\nBook Two,Author Two,2222222222,to-read\n").unwrap();
    let mut run = Run::new(
        Target::Goodreads,
        target.to_str().unwrap().to_string(),
        sg.to_str().unwrap().to_string(),
        None,
    );
    run.load().unwrap();
    run.build_export();
    assert_eq!(run.export_rows().len(), 1);
    assert_eq!(run.export_rows()[0].title, Some("Book Two".to_string()));
}
