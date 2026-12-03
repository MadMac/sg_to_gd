use sg_to_gd::app::*;
use sg_to_gd::plan::*;
use sg_to_gd::resolve::*;
use sg_to_gd::utils::*;
use std::fs;

mod common;

// ============================================================================
// App Initialization Tests
// ============================================================================

#[test]
fn test_app_new_initial_state() {
    let app = App::new();
    assert!(app.running);
    assert_eq!(app.screen, Screen::ModeSelection);
    assert_eq!(app.status, AppStatus::Idle);
    assert_eq!(app.progress, 0);
    assert!(app.message.is_empty());
    assert!(app.target_file.is_none());
    assert!(app.storygraph_file.is_none());
    assert!(app.run.export_rows().is_empty());
}

// ============================================================================
// File Loading Tests
// ============================================================================

#[test]
fn test_app_load_csv_files() {
    // Create temporary CSV files in current directory
    let _ = fs::write("temp_test_goodreads.csv", "Title,Author,ISBN,ISBN13\nBook,Author,123");
    let _ = fs::write("temp_test_storygraph.csv", "ISBN/UID,Title,Author,Read Status\n456,Book,Author,to-read");
    
    let mut app = App::default();
    app.load_csv_files();
    
    // Clean up temp files
    let _ = fs::remove_file("temp_test_goodreads.csv");
    let _ = fs::remove_file("temp_test_storygraph.csv");
    
    // The fixtures directory should have CSV files
    assert!(app.csv_files.len() > 0 || app.csv_files.iter().any(|f| f.ends_with(".csv")));
}

// ============================================================================
// File Selection Tests
// ============================================================================

#[test]
fn test_app_select_file_goodreads() {
    let mut app = App::new();
    app.csv_files = vec!["file1.csv".to_string(), "file2.csv".to_string()];
    app.file_list_state.select(Some(0));
    app.active_selection = ActiveSelection::TargetFile;
    
    app.select_file();
    
    assert_eq!(app.target_file, Some("file1.csv".to_string()));
}

#[test]
fn test_app_select_file_storygraph() {
    let mut app = App::new();
    app.csv_files = vec!["file1.csv".to_string(), "file2.csv".to_string()];
    app.file_list_state.select(Some(1));
    app.active_selection = ActiveSelection::StorygraphFile;
    
    app.select_file();
    
    assert_eq!(app.storygraph_file, Some("file2.csv".to_string()));
}

#[test]
fn test_app_switch_active_selection() {
    let mut app = App::new();
    assert_eq!(app.active_selection, ActiveSelection::StorygraphFile);
    
    app.switch_active_selection();
    assert_eq!(app.active_selection, ActiveSelection::TargetFile);
    
    app.switch_active_selection();
    assert_eq!(app.active_selection, ActiveSelection::StorygraphFile);
}

// ============================================================================
// Navigation Tests
// ============================================================================

#[test]
fn test_app_move_selection_down_file_selection() {
    let mut app = App::new();
    app.csv_files = vec!["file1.csv".to_string(), "file2.csv".to_string(), "file3.csv".to_string()];
    app.file_list_state.select(Some(0));
    app.screen = Screen::FileSelection;
    
    app.move_selection_down();
    assert_eq!(app.file_list_state.selected(), Some(1));
    
    app.move_selection_down();
    assert_eq!(app.file_list_state.selected(), Some(2));
    
    // Should not go past the end
    app.move_selection_down();
    assert_eq!(app.file_list_state.selected(), Some(2));
}

#[test]
fn test_app_move_selection_up_file_selection() {
    let mut app = App::new();
    app.csv_files = vec!["file1.csv".to_string(), "file2.csv".to_string(), "file3.csv".to_string()];
    app.file_list_state.select(Some(2));
    app.screen = Screen::FileSelection;
    
    app.move_selection_up();
    assert_eq!(app.file_list_state.selected(), Some(1));
    
    app.move_selection_up();
    assert_eq!(app.file_list_state.selected(), Some(0));
    
    // Should not go below 0
    app.move_selection_up();
    assert_eq!(app.file_list_state.selected(), Some(0));
}

#[test]
fn test_app_move_selection_down_results() {
    let mut app = App::new();
    *app.run.export_rows_mut() = vec![
        ExportRow::new("1".to_string(), "to-read".to_string(), Some("Book 1".to_string()), Some("Author 1".to_string()), 0),
        ExportRow::new("2".to_string(), "to-read".to_string(), Some("Book 2".to_string()), Some("Author 2".to_string()), 0),
        ExportRow::new("3".to_string(), "to-read".to_string(), Some("Book 3".to_string()), Some("Author 3".to_string()), 0),
    ];
    app.results_list_state.select(Some(0));
    app.screen = Screen::Results;
    
    app.move_selection_down();
    assert_eq!(app.results_list_state.selected(), Some(1));
}

#[test]
fn test_app_move_selection_up_results() {
    let mut app = App::new();
    *app.run.export_rows_mut() = vec![
        ExportRow::new("1".to_string(), "to-read".to_string(), Some("Book 1".to_string()), Some("Author 1".to_string()), 0),
        ExportRow::new("2".to_string(), "to-read".to_string(), Some("Book 2".to_string()), Some("Author 2".to_string()), 0),
        ExportRow::new("3".to_string(), "to-read".to_string(), Some("Book 3".to_string()), Some("Author 3".to_string()), 0),
    ];
    app.results_list_state.select(Some(2));
    app.screen = Screen::Results;
    
    app.move_selection_up();
    assert_eq!(app.results_list_state.selected(), Some(1));
}

// ============================================================================
// Book Selection Tests
// ============================================================================

#[test]
fn test_app_toggle_book_selection() {
    let mut app = App::new();
    *app.run.export_rows_mut() = vec![
        ExportRow::new("1".to_string(), "to-read".to_string(), Some("Book 1".to_string()), Some("Author 1".to_string()), 0),
        ExportRow::new("2".to_string(), "to-read".to_string(), Some("Book 2".to_string()), Some("Author 2".to_string()), 0),
    ];
    app.results_list_state.select(Some(0));
    app.screen = Screen::Results;
    
    // Initially all books are selected (default in ExportRow)
    assert!(app.run.export_rows()[0].selected);
    
    app.toggle_book_selection();
    assert!(!app.run.export_rows()[0].selected);
    
    app.toggle_book_selection();
    assert!(app.run.export_rows()[0].selected);
}

// ============================================================================
// Error State Tests
// ============================================================================

#[test]
fn test_app_set_and_clear_error() {
    let mut app = App::new();
    
    app.set_error("Test error".to_string());
    assert_eq!(app.status, AppStatus::Error("Test error".to_string()));
    assert_eq!(app.message, "Test error");
    assert_eq!(app.screen, Screen::Error);
    
    app.clear_error();
    assert_eq!(app.status, AppStatus::Idle);
    assert!(app.message.is_empty());
    assert_eq!(app.screen, Screen::FileSelection);
}

// ============================================================================
// Navigation and Back Tests
// ============================================================================

#[test]
fn test_app_go_back() {
    let mut app = App::new();
    app.screen = Screen::Results;
    app.progress = 50;
    
    app.go_back();
    assert_eq!(app.screen, Screen::FileSelection);
    assert_eq!(app.status, AppStatus::Idle);
    assert_eq!(app.progress, 0);
}

// ============================================================================
// Duplicate Review Navigation Tests
// ============================================================================

#[test]
fn test_app_duplicate_navigation_next() {
    let mut app = App::new();
    *app.run.fuzzy_matches_mut() = vec![
        FuzzyMatch { storygraph_index: 0, target_index: 0, similarity_score: 0.95 },
        FuzzyMatch { storygraph_index: 1, target_index: 1, similarity_score: 0.90 },
        FuzzyMatch { storygraph_index: 2, target_index: 2, similarity_score: 0.85 },
    ];
    app.current_match_index = 0;
    
    app.next_match();
    assert_eq!(app.current_match_index, 1);
    
    app.next_match();
    assert_eq!(app.current_match_index, 2);
    
    // Should not go past the end
    app.next_match();
    assert_eq!(app.current_match_index, 2);
}

#[test]
fn test_app_duplicate_navigation_previous() {
    let mut app = App::new();
    *app.run.fuzzy_matches_mut() = vec![
        FuzzyMatch { storygraph_index: 0, target_index: 0, similarity_score: 0.95 },
        FuzzyMatch { storygraph_index: 1, target_index: 1, similarity_score: 0.90 },
        FuzzyMatch { storygraph_index: 2, target_index: 2, similarity_score: 0.85 },
    ];
    app.current_match_index = 2;
    
    app.previous_match();
    assert_eq!(app.current_match_index, 1);
    
    app.previous_match();
    assert_eq!(app.current_match_index, 0);
    
    // Should not go below 0
    app.previous_match();
    assert_eq!(app.current_match_index, 0);
}

// ============================================================================
// Duplicate Resolution Tests
// ============================================================================

#[test]
fn test_app_accept_current() {
    let mut app = App::new();
    *app.run.fuzzy_matches_mut() = vec![
        FuzzyMatch { storygraph_index: 0, target_index: 0, similarity_score: 0.95 },
        FuzzyMatch { storygraph_index: 1, target_index: 1, similarity_score: 0.90 },
    ];
    app.current_match_index = 0;
    
    app.accept_current();
    // No API answer for these fuzzy rows: the recommendation is the CSV default Skip
    assert_eq!(app.run.resolutions().get(&0), Some(&DuplicateResolution::SkipStorygraph));
    assert_eq!(app.current_match_index, 1);
}

#[test]
fn test_app_skip_current() {
    let mut app = App::new();
    *app.run.fuzzy_matches_mut() = vec![
        FuzzyMatch { storygraph_index: 0, target_index: 0, similarity_score: 0.95 },
        FuzzyMatch { storygraph_index: 1, target_index: 1, similarity_score: 0.90 },
    ];
    app.current_match_index = 0;
    
    app.skip_current();
    assert_eq!(app.run.resolutions().get(&0), Some(&DuplicateResolution::SkipStorygraph));
    assert_eq!(app.current_match_index, 1);
}

#[test]
fn test_app_skip_current_last_match_auto_continues() {
    let mut app = App::new();
    *app.run.fuzzy_matches_mut() = vec![
        FuzzyMatch { storygraph_index: 0, target_index: 0, similarity_score: 0.95 },
    ];
    app.current_match_index = 0;
    app.run.set_goodreads_rows_for_test(vec![
        GoodreadsRow {
            title: Some("Book One".to_string()),
            author: Some("Author One".to_string()),
            isbn: "1111111111".to_string(),
            isbn13: "".to_string(),
        }
    ]);
    app.run.set_storygraph_rows_for_test(vec![
        StorygraphRow {
            isbn: "9999999999".to_string(),
            read_status: "to-read".to_string(),
            title: Some("Book Two".to_string()),
            author: Some("Author Two".to_string()),
        }
    ]);
    
    // When skipping the last match, should automatically continue
    app.skip_current();
    // Should have automatically continued to Results screen
    assert_eq!(app.screen, Screen::Results);
    assert!(app.run.export_rows().is_empty()); // No books to export since we skipped the only one
}

#[test]
fn test_app_accept_current_last_match_auto_continues() {
    let mut app = App::new();
    *app.run.fuzzy_matches_mut() = vec![
        FuzzyMatch { storygraph_index: 0, target_index: 0, similarity_score: 0.95 },
    ];
    app.current_match_index = 0;
    app.run.set_goodreads_rows_for_test(vec![
        GoodreadsRow {
            title: Some("Book One".to_string()),
            author: Some("Author One".to_string()),
            isbn: "1111111111".to_string(),
            isbn13: "".to_string(),
        }
    ]);
    app.run.set_storygraph_rows_for_test(vec![
        StorygraphRow {
            isbn: "9999999999".to_string(),
            read_status: "to-read".to_string(),
            title: Some("Book Two".to_string()),
            author: Some("Author Two".to_string()),
        }
    ]);
    
    // When accepting the last match, should automatically continue
    app.accept_current();
    // Should have automatically continued to Results screen
    assert_eq!(app.screen, Screen::Results);
    // Accepting = accepting the recommendation; with no API answer that is Skip
    assert!(app.run.export_rows().is_empty());
}

#[test]
fn test_app_accept_all_recommendations() {
    let mut app = hardcover_app_with_shelf_hit();
    *app.run.fuzzy_matches_mut() = vec![FuzzyMatch { storygraph_index: 0, target_index: 0, similarity_score: 95.0 }];
    // Bulk-accept sets every review item to its recommendation: the API's Skip
    // for the shelf hit, the CSV default Skip for the fuzzy row (no API answer).
    app.accept_all_recommendations();
    assert_eq!(app.screen, Screen::Results, "no planned writes -> straight to results");
    assert!(app.run.export_rows().is_empty(), "both rows follow the Skip recommendation");
    assert!(app.run.fuzzy_matches().is_empty());
    assert!(app.run.resolutions().is_empty());
}

#[test]
fn test_app_accept_current_uses_recommendation() {
    let mut app = hardcover_app_with_shelf_hit();
    // two review items so accept_current advances instead of auto-continuing
    app.run.api_resolutions_mut().push(shelf_hit_resolution(0, "1111111111"));
    app.screen = Screen::DuplicateReview;
    app.current_match_index = 0; // the shelf-hit API item
    app.accept_current();
    assert_eq!(app.current_match_index, 1);
    assert_eq!(
        app.run.api_verdicts().get(&0),
        Some(&DuplicateResolution::SkipStorygraph),
        "accept = accept the recommendation (Skip here), not unconditionally Keep"
    );
}

#[test]
fn test_app_skip_all() {
    let mut app = App::new();
    app.run.set_goodreads_rows_for_test(vec![
        GoodreadsRow {
            title: Some("Book One".to_string()),
            author: Some("Author One".to_string()),
            isbn: "1111111111".to_string(),
            isbn13: "".to_string(),
        }
    ]);
    app.run.set_storygraph_rows_for_test(vec![
        StorygraphRow {
            isbn: "2222222222".to_string(),
            read_status: "to-read".to_string(),
            title: Some("Book Two".to_string()),
            author: Some("Author Two".to_string()),
        },
        StorygraphRow {
            isbn: "3333333333".to_string(),
            read_status: "to-read".to_string(),
            title: Some("Book Three".to_string()),
            author: Some("Author Three".to_string()),
        }
    ]);
    *app.run.fuzzy_matches_mut() = vec![
        FuzzyMatch { storygraph_index: 0, target_index: 0, similarity_score: 95.0 },
        FuzzyMatch { storygraph_index: 1, target_index: 0, similarity_score: 90.0 },
    ];
    
    app.skip_all();
    // Skipping all matches should continue straight to Results with no books
    assert_eq!(app.screen, Screen::Results);
    assert!(app.run.export_rows().is_empty());
    assert!(app.run.fuzzy_matches().is_empty());
    assert!(app.run.resolutions().is_empty());
}

// ============================================================================
// Apply Resolutions Tests
// ============================================================================

#[test]
fn test_app_apply_resolutions_and_continue() {
    let mut app = App::new();
    
    // Set up Goodreads rows
    app.run.set_goodreads_rows_for_test(vec![
        GoodreadsRow {
            title: Some("Book One".to_string()),
            author: Some("Author One".to_string()),
            isbn: "1111111111".to_string(),
            isbn13: "".to_string(),
        }
    ]);
    
    // Set up Storygraph rows
    app.run.set_storygraph_rows_for_test(vec![
        StorygraphRow {
            isbn: "2222222222".to_string(),
            read_status: "to-read".to_string(),
            title: Some("Book Two".to_string()),
            author: Some("Author Two".to_string()),
        },
        StorygraphRow {
            isbn: "3333333333".to_string(),
            read_status: "to-read".to_string(),
            title: Some("Book Three".to_string()),
            author: Some("Author Three".to_string()),
        }
    ]);
    
    // Set up fuzzy matches - both SG books fuzzy match with GR book
    *app.run.fuzzy_matches_mut() = vec![
        FuzzyMatch { storygraph_index: 0, target_index: 0, similarity_score: 0.95 },
        FuzzyMatch { storygraph_index: 1, target_index: 0, similarity_score: 0.90 },
    ];
    
    // Accept first, skip second
    app.run.resolutions_mut().insert(0, DuplicateResolution::KeepBoth);
    app.run.resolutions_mut().insert(1, DuplicateResolution::SkipStorygraph);
    
    app.apply_resolutions_and_continue();
    
    // Should be on Results screen
    assert_eq!(app.screen, Screen::Results);
    
    // Should have filtered out the skipped book
    assert_eq!(app.run.export_rows().len(), 1);
    assert_eq!(app.run.export_rows()[0].title, Some("Book Two".to_string()));
    
    // Fuzzy matches and resolutions should be cleared
    assert!(app.run.fuzzy_matches().is_empty());
    assert!(app.run.resolutions().is_empty());
    assert_eq!(app.current_match_index, 0);
}

#[test]
fn test_app_apply_resolutions_hardcover_mode() {
    let mut app = App::new();
    app.target = Target::Hardcover;
    
    // Book One already exists in Hardcover by ISBN
    app.run.set_hardcover_rows_for_test(vec![
        HardcoverRow {
            title: Some("Book One".to_string()),
            author: Some("Author One".to_string()),
            isbn: "1111111111".to_string(),
            isbn13: String::new(),
        }
    ]);
    
    // Cleaned Storygraph rows with raw record positions 4 and 7
    app.run.set_storygraph_rows_for_test(vec![
        StorygraphRow {
            isbn: "1111111111".to_string(),
            read_status: "to-read".to_string(),
            title: Some("Book One".to_string()),
            author: Some("Author One".to_string()),
        },
        StorygraphRow {
            isbn: "2222222222".to_string(),
            read_status: "to-read".to_string(),
            title: Some("Book Two".to_string()),
            author: Some("Author Two".to_string()),
        }
    ]);
    app.run.set_storygraph_raw_indices_for_test(vec![4, 7]);
    
    // A fuzzy match on the Storygraph copy of Book One, resolved as KeepBoth
    *app.run.fuzzy_matches_mut() = vec![
        FuzzyMatch { storygraph_index: 0, target_index: 0, similarity_score: 0.95 }
    ];
    app.run.resolutions_mut().insert(0, DuplicateResolution::KeepBoth);
    
    app.apply_resolutions_and_continue();
    
    assert_eq!(app.screen, Screen::Results);
    
    // The match is kept, but Book One is still excluded because it exists in
    // Hardcover by ISBN. If the mode were ignored, empty goodreads_rows would
    // have let both books through.
    assert_eq!(app.run.export_rows().len(), 1);
    assert_eq!(app.run.export_rows()[0].title, Some("Book Two".to_string()));
    // source_index must be the raw record position, not the cleaned-list position
    assert_eq!(app.run.export_rows()[0].source_index, 7);
    
    // Filename must include the mode
    let output_file = app.run.output_file().expect("output file set");
    assert!(output_file.starts_with("export_hardcover_"));
    assert!(output_file.ends_with(".csv"));
    
    assert!(app.run.fuzzy_matches().is_empty());
    assert!(app.run.resolutions().is_empty());
}

// ============================================================================
// Get Selected Files Tests
// ============================================================================

#[test]
fn test_app_get_selected_target_file() {
    let mut app = App::new();
    assert!(app.get_selected_target_file().is_none());
    
    app.target_file = Some("test.csv".to_string());
    assert_eq!(app.get_selected_target_file(), Some("test.csv"));
}

#[test]
fn test_app_get_selected_storygraph_file() {
    let mut app = App::new();
    assert!(app.get_selected_storygraph_file().is_none());
    
    app.storygraph_file = Some("test.csv".to_string());
    assert_eq!(app.get_selected_storygraph_file(), Some("test.csv"));
}

// ============================================================================
// API fallback (read-only Hardcover API) review-flow tests
// ============================================================================

fn shelf_hit_resolution(sg_index: usize, isbn: &str) -> ApiResolution {
    ApiResolution {
        sg_index,
        isbn: isbn.to_string(),
        title: Some("Book Two".to_string()),
        author: Some("Author Two".to_string()),
        kind: ResolutionKind::ShelfHit,
        ambiguous: false,
        suggestion: DuplicateResolution::SkipStorygraph,
        evidence: "already on your Hardcover shelf (Read), edition 100 — https://hardcover.app/id/edition/100".to_string(),
        book_id: Some(42),
        book_slug: Some("book-two".to_string()),
        edition_id: Some(100),
        shelf_status_id: Some(3),
        link: Some("https://hardcover.app/id/book/42".to_string()),
        plan: Vec::new(),
    }
}

fn shelf_hit_resolution_with_plan(sg_index: usize, isbn: &str) -> ApiResolution {
    let mut r = shelf_hit_resolution(sg_index, isbn);
    r.plan = vec![
        PlanAction::SwitchEdition {
            user_book_id: 7,
            from_edition_id: 100,
            to_edition_id: 200,
            to_label: "Book Two — ISBN-10 2222222222 — Paperback".to_string(),
        },
        PlanAction::DeleteDuplicate { user_book_id: 8, edition_id: 100 },
    ];
    r
}

fn hardcover_app_with_shelf_hit() -> App {
    let mut app = App::new();
    app.target = Target::Hardcover;
    app.run.set_hardcover_rows_for_test(vec![HardcoverRow {
        title: Some("Book One".to_string()),
        author: Some("Author One".to_string()),
        isbn: "1111111111".to_string(),
        isbn13: String::new(),
    }]);
    app.run.set_storygraph_rows_for_test(vec![
        StorygraphRow {
            isbn: "1111111111".to_string(),
            read_status: "to-read".to_string(),
            title: Some("Book One".to_string()),
            author: Some("Author One".to_string()),
        },
        StorygraphRow {
            isbn: "2222222222".to_string(),
            read_status: "to-read".to_string(),
            title: Some("Book Two".to_string()),
            author: Some("Author Two".to_string()),
        },
    ]);
    app.run.set_storygraph_raw_indices_for_test(vec![0, 1]);
    app.set_api_resolutions(vec![shelf_hit_resolution(1, "2222222222")]);
    app.run.api_verdicts_mut().insert(0, DuplicateResolution::SkipStorygraph);
    app
}

#[test]
fn test_toggle_api_fallback() {
    let mut app = App::new();
    assert!(app.run.api_enabled());
    app.toggle_api_fallback();
    assert!(!app.run.api_enabled());
    app.toggle_api_fallback();
    assert!(app.run.api_enabled());
}

#[test]
fn test_review_total_includes_api_shelf_hits() {
    let mut app = hardcover_app_with_shelf_hit();
    *app.run.fuzzy_matches_mut() = vec![FuzzyMatch { storygraph_index: 0, target_index: 0, similarity_score: 90.0 }];
    assert_eq!(app.review_total(), 2);
    app.run.api_resolutions_mut().clear();
    assert_eq!(app.review_total(), 1);
}

#[test]
fn test_set_resolution_at_routes_api_items() {
    let mut app = hardcover_app_with_shelf_hit();
    *app.run.fuzzy_matches_mut() = vec![FuzzyMatch { storygraph_index: 0, target_index: 0, similarity_score: 90.0 }];
    app.run.set_resolution_at(0, DuplicateResolution::KeepBoth);
    app.run.set_resolution_at(1, DuplicateResolution::KeepBoth); // API item index
    assert_eq!(app.run.resolutions().get(&0), Some(&DuplicateResolution::KeepBoth));
    assert_eq!(app.run.api_verdicts().get(&0), Some(&DuplicateResolution::KeepBoth));
}

#[test]
fn test_api_shelf_hit_skip_excluded_from_export() {
    let mut app = hardcover_app_with_shelf_hit();
    app.apply_resolutions_and_continue();
    assert_eq!(app.screen, Screen::Results);
    // Book One: in CSV by ISBN. Book Two: API shelf hit, pre-set Skip. Export empty.
    assert!(app.run.export_rows().is_empty(), "both rows excluded: {:?}", app.run.export_rows().iter().map(|r| r.title.clone()).collect::<Vec<_>>());
}

#[test]
fn test_api_shelf_hit_overridden_to_keep_is_exported() {
    let mut app = hardcover_app_with_shelf_hit();
    // User overrides the API suggestion for the shelf-hit item (virtual index 0)
    app.run.api_verdicts_mut().insert(0, DuplicateResolution::KeepBoth);
    app.apply_resolutions_and_continue();
    assert_eq!(app.run.export_rows().len(), 1);
    assert_eq!(app.run.export_rows()[0].title, Some("Book Two".to_string()));
}

#[test]
fn test_navigation_spans_api_items() {
    let mut app = hardcover_app_with_shelf_hit();
    *app.run.fuzzy_matches_mut() = vec![FuzzyMatch { storygraph_index: 0, target_index: 0, similarity_score: 90.0 }];
    assert_eq!(app.current_match_index, 0);
    app.next_match();
    assert_eq!(app.current_match_index, 1, "moves into the API item");
    app.next_match();
    assert_eq!(app.current_match_index, 1, "clamped at review_total");
    app.previous_match();
    assert_eq!(app.current_match_index, 0);
}

// ============================================================================
// Non-blocking API fallback (regression: process_files must not hang the TUI)
// ============================================================================

/// Fake Hardcover server that sleeps 1s before every response.
fn start_slow_fake_hardcover() -> String {
    use std::io::Write;
    use std::net::TcpListener;
    use std::time::Duration;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || loop {
        let (mut stream, _) = match listener.accept() {
            Ok(s) => s,
            Err(_) => break,
        };
        let req = String::from_utf8_lossy(&common::read_request(&mut stream)).to_string();
        std::thread::sleep(Duration::from_secs(1));
        let body = if req.contains("editions(") {
            r#"{"data":{"editions":[]}}"#
        } else if req.contains("user_books") {
            r#"{"data":{"me":[{"user_books":[]}]}}"#
        } else if req.contains("search(") {
            r#"{"data":{"search":{"results":[]}}}"#
        } else {
            r#"{"data":{"books":[]}}"#
        };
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

#[test]
fn test_process_files_does_not_block_on_slow_api() {
    use std::time::{Duration, Instant};

    let endpoint = start_slow_fake_hardcover();
    let dir = tempfile::tempdir().unwrap();
    let hc = dir.path().join("hc.csv");
    let sg = dir.path().join("sg.csv");
    fs::write(&hc, "Title,Author,ISBN 10,ISBN 13\nExisting,Auth,,1111111111111\n").unwrap();
    fs::write(&sg, "ISBN/UID,Title,Author,Read Status\n2222222222,Miss Book,Auth,to-read\n").unwrap();

    let mut app = App::new();
    app.target = Target::Hardcover;
    app.screen = Screen::FileSelection;
    app.run.set_api_override(Some(("test-token".to_string(), endpoint)));
    app.target_file = Some(hc.to_string_lossy().to_string());
    app.storygraph_file = Some(sg.to_string_lossy().to_string());

    let start = Instant::now();
    app.process_files().unwrap();
    let elapsed = start.elapsed();

    assert!(app.run.api_pending(), "API fallback should be running in the background");
    assert!(
        elapsed < Duration::from_millis(800),
        "process_files blocked the UI thread for {:?} (resolver runs several 1s requests)",
        elapsed
    );
    assert_eq!(app.screen, Screen::FileSelection, "stays on file selection while resolving");

    // Poll until the worker finishes; the screen must then advance
    let deadline = Instant::now() + Duration::from_secs(20);
    while app.run.api_pending() && Instant::now() < deadline {
        app.poll_api_result();
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(!app.run.api_pending(), "worker never finished");
    assert_eq!(app.screen, Screen::Results, "no fuzzy matches -> straight to results");
    assert_eq!(app.run.api_resolutions().len(), 1);
    assert_eq!(app.run.api_resolutions()[0].kind, ResolutionKind::Unresolved);
    // progress counters were reported and reached the total
    let (done, total, reqs) = app.run.api_progress_snapshot();
    assert_eq!((done, total), (1, 1));
    assert!(reqs >= 3, "batch + searches + shelf fetch: {}", reqs);
}

#[test]
fn test_poll_api_result_applies_outcome_and_preseeds_review() {
    let mut app = hardcover_app_with_shelf_hit();
    app.run.api_resolutions_mut().clear();
    app.run.api_verdicts_mut().clear();
    app.screen = Screen::FileSelection;
    app.run.fuzzy_matches_mut().clear();

    let (tx, rx) = std::sync::mpsc::channel();
    app.run.set_api_worker_channel_for_test(rx);
    app.run.set_api_pending_for_test(true);
    tx.send(ResolveOutcome {
        resolutions: vec![shelf_hit_resolution(1, "2222222222")],
        skip_sg_indices: vec![1],
        warnings: Vec::new(),
        api_requests: 3,
    })
    .unwrap();

    app.poll_api_result();
    assert!(!app.run.api_pending());
    assert!(app.run.api_ran());
    assert_eq!(app.run.api_resolutions().len(), 1);
    assert_eq!(app.run.api_verdicts().get(&0), Some(&DuplicateResolution::SkipStorygraph));
    assert_eq!(app.screen, Screen::DuplicateReview, "shelf-hit item forces the review screen");
}

#[test]
fn test_process_files_ignored_while_api_pending() {
    let mut app = App::new();
    app.run.set_api_pending_for_test(true);
    // No files selected: would error if it actually ran
    assert!(app.process_files().is_ok());
}

// ============================================================================
// Edition-switch / dedup write plan: review defaults, toggles, apply-on-continue
// ============================================================================

/// Fake Hardcover server that records mutation requests and answers them OK.
fn start_write_fake_hardcover(record: std::sync::Arc<std::sync::Mutex<Vec<String>>>) -> String {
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
        let body = if req.contains("update_user_book") {
            record.lock().unwrap().push(req.clone());
            r#"{"data":{"update_user_book":{"id":7}}}"#.to_string()
        } else if req.contains("delete_user_book") {
            record.lock().unwrap().push(req.clone());
            r#"{"data":{"delete_user_book":{"id":8}}}"#.to_string()
        } else if req.contains("insert_user_book") {
            record.lock().unwrap().push(req.clone());
            r#"{"data":{"insert_user_book":{"id":9001}}}"#.to_string()
        } else {
            r#"{"data":{}}"#.to_string()
        };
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

/// Drive the write-application worker to completion (the TUI main loop does
/// this via poll_writes_result; tests do it inline).
fn drive_writes(app: &mut App) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while app.run.writes_pending() && std::time::Instant::now() < deadline {
        app.poll_writes_result();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(!app.run.writes_pending(), "write worker never finished");
}

fn app_with_plan() -> (App, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    let mut app = hardcover_app_with_shelf_hit();
    app.set_api_resolutions(vec![shelf_hit_resolution_with_plan(1, "2222222222")]);
    app.run.set_api_ran(true);
    let record = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let endpoint = start_write_fake_hardcover(record.clone());
    app.run.set_api_override(Some(("test-token".to_string(), endpoint)));
    (app, record)
}

#[test]
fn test_plan_action_defaults_all_selected() {
    let (app, _rec) = app_with_plan();
    let r = &app.run.api_resolutions()[0];
    assert!(app.plan_action_selected(1, 0, &r.plan[0]), "switch selected by default");
    assert!(app.plan_action_selected(1, 1, &r.plan[1]), "delete selected by default (dedup is default-on; the preview screen gates it)");
}

#[test]
fn test_toggle_plan_actions_by_kind() {
    let (mut app, _rec) = app_with_plan();
    app.screen = Screen::DuplicateReview;
    app.current_match_index = 0; // the shelf-hit item (no fuzzy matches)
    let plan = app.run.api_resolutions()[0].plan.clone();
    assert!(app.plan_action_selected(1, 1, &plan[1]), "delete selected by default");
    app.toggle_plan_actions(PlanKind::Delete);
    assert!(!app.plan_action_selected(1, 1, &plan[1]), "delete toggled off");
    assert!(app.plan_action_selected(1, 0, &plan[0]), "switch untouched");
    app.toggle_plan_actions(PlanKind::Switch);
    assert!(!app.plan_action_selected(1, 0, &plan[0]), "switch toggled off");
}

#[test]
fn test_apply_resolutions_goes_to_preview_then_applies_writes_on_confirm() {
    let (mut app, rec) = app_with_plan();
    app.apply_resolutions_and_continue();
    assert_eq!(app.screen, Screen::PlanPreview, "selected writes stop at the what-will-happen screen");
    assert!(rec.lock().unwrap().is_empty(), "nothing applied before confirmation");
    assert_eq!(app.selected_planned_actions().len(), 2, "switch + delete selected by default");

    app.confirm_plan_preview();
    assert_eq!(app.screen, Screen::ApplyingWrites, "confirming starts the background apply instead of freezing");
    assert!(app.run.writes_pending());
    drive_writes(&mut app);
    assert_eq!(app.screen, Screen::Results);
    // switch + delete are both default-on now: both applied
    let summary = app.run.write_summary().unwrap_or("");
    assert!(summary.contains("2 applied"), "summary: {}", summary);
    let reqs = rec.lock().unwrap().clone();
    assert_eq!(reqs.len(), 2, "switch + delete mutations sent: {:?}", reqs.len());
    assert!(reqs.iter().any(|r| r.contains("update_user_book")), "switch mutation sent");
    assert!(reqs.iter().any(|r| r.contains("delete_user_book")), "delete mutation sent");
    assert!(reqs.iter().any(|r| r.contains("\"edition\": 200")), "targets the Storygraph-ISBN edition 200");
    // the switched row stays out of the export
    assert!(app.run.export_rows().is_empty(), "shelf-hit row skipped from export: {:?}", app.run.export_rows().iter().map(|r| r.title.clone()).collect::<Vec<_>>());
}

#[test]
fn test_preview_back_returns_to_review_without_applying() {
    let (mut app, rec) = app_with_plan();
    app.screen = Screen::DuplicateReview;
    app.apply_resolutions_and_continue();
    assert_eq!(app.screen, Screen::PlanPreview);
    app.back_from_preview();
    assert_eq!(app.screen, Screen::DuplicateReview, "back keeps the review state for adjusting");
    assert!(!app.run.fuzzy_matches().is_empty() || !app.run.api_resolutions().is_empty(), "review state preserved");
    assert!(rec.lock().unwrap().is_empty(), "no writes applied");
}

#[test]
fn test_apply_resolutions_delete_skipped_when_dedup_opted_out() {
    let (mut app, rec) = app_with_plan();
    app.toggle_dedup(); // global opt-out: destructive deletes off (default on)
    assert!(!app.run.dedup_enabled());
    app.apply_resolutions_and_continue();
    assert_eq!(app.screen, Screen::PlanPreview, "switch still selected");
    assert_eq!(app.selected_planned_actions().len(), 1, "only the switch remains");
    app.confirm_plan_preview();
    drive_writes(&mut app);
    let reqs = rec.lock().unwrap().clone();
    assert_eq!(reqs.len(), 1);
    assert!(reqs[0].contains("update_user_book"), "switch sent, delete not: {:?}", reqs.len());
    assert!(!reqs.iter().any(|r| r.contains("delete_user_book")));
}

#[test]
fn test_apply_resolutions_no_writes_when_writes_opted_out() {
    let (mut app, rec) = app_with_plan();
    app.toggle_writes(); // global opt-out for all API writes
    app.apply_resolutions_and_continue();
    assert_eq!(app.screen, Screen::Results, "no selected writes -> no preview, straight to results");
    assert!(rec.lock().unwrap().is_empty(), "no mutations sent");
    assert!(app.run.write_summary().is_none());
}

#[test]
fn test_apply_resolutions_writes_apply_even_when_verdict_overridden_to_keep() {
    // The verdict gate is gone: recommendation and export verdict are one
    // decision; overriding a row to Keep exports it AND still applies the
    // selected plan (visible on the preview screen).
    let (mut app, rec) = app_with_plan();
    app.run.api_verdicts_mut().insert(0, DuplicateResolution::KeepBoth); // user overrides: export it
    app.apply_resolutions_and_continue();
    assert_eq!(app.screen, Screen::PlanPreview);
    app.confirm_plan_preview();
    drive_writes(&mut app);
    assert_eq!(app.screen, Screen::Results);
    assert!(!rec.lock().unwrap().is_empty(), "selected writes still applied — no silent drop");
    assert_eq!(app.run.export_rows().len(), 1, "row exported when verdict is Keep");
}

#[test]
fn test_apply_resolutions_no_writes_without_api_ran() {
    let (mut app, rec) = app_with_plan();
    app.run.set_api_ran(false); // no API outcome this run -> no writes
    app.apply_resolutions_and_continue();
    assert!(rec.lock().unwrap().is_empty());
    assert!(app.run.write_summary().is_none());
}

// ============================================================================
// Add-via-API plan: review defaults, apply on continue, export exclusion
// ============================================================================

fn catalog_hit_resolution_with_add(sg_index: usize, isbn: &str) -> ApiResolution {
    ApiResolution {
        sg_index,
        isbn: isbn.to_string(),
        title: Some("Book Two".to_string()),
        author: Some("Author Two".to_string()),
        kind: ResolutionKind::CatalogHit,
        ambiguous: false,
        suggestion: DuplicateResolution::KeepBoth,
        evidence: "found in Hardcover catalog as book 42".to_string(),
        book_id: Some(42),
        book_slug: Some("book-two".to_string()),
        edition_id: Some(200),
        shelf_status_id: None,
        link: Some("https://hardcover.app/id/book/42".to_string()),
        plan: vec![PlanAction::Add { book_id: 42, edition_id: 200, label: "Book Two — ISBN-10 2222222222 — Paperback".to_string() }],
    }
}

fn app_with_add_plan() -> (App, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    let mut app = hardcover_app_with_shelf_hit();
    app.set_api_resolutions(vec![catalog_hit_resolution_with_add(1, "2222222222")]);
    app.run.set_api_ran(true);
    let record = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let endpoint = start_write_fake_hardcover(record.clone());
    app.run.set_api_override(Some(("test-token".to_string(), endpoint)));
    (app, record)
}

#[test]
fn test_add_plan_is_a_review_item_and_default_selected() {
    let (app, _rec) = app_with_add_plan();
    assert_eq!(app.review_total(), 1, "catalog hit with a plan gets a review row");
    let r = &app.run.api_resolutions()[0];
    assert!(app.plan_action_selected(1, 0, &r.plan[0]), "adds pre-selected (non-destructive)");
}

#[test]
fn test_apply_resolutions_adds_via_api_and_excludes_from_export() {
    let (mut app, rec) = app_with_add_plan();
    app.apply_resolutions_and_continue();
    assert_eq!(app.screen, Screen::PlanPreview, "the selected add stops at the preview");
    assert!(rec.lock().unwrap().is_empty(), "no insert before confirmation");
    app.confirm_plan_preview();
    drive_writes(&mut app);
    assert_eq!(app.screen, Screen::Results);
    let summary = app.run.write_summary().unwrap_or("");
    assert!(summary.contains("1 applied"), "summary: {}", summary);
    let reqs = rec.lock().unwrap().clone();
    assert_eq!(reqs.len(), 1);
    assert!(reqs[0].contains("insert_user_book"), "insert sent: {}", reqs[0]);
    assert!(!reqs[0].contains("9001"), "request, not response");
    // Book Two was added via API -> excluded from the CSV export (Book One is in the CSV)
    assert!(app.run.export_rows().is_empty(), "added row excluded from export: {:?}", app.run.export_rows().iter().map(|r| r.title.clone()).collect::<Vec<_>>());
}

#[test]
fn test_apply_resolutions_add_toggled_off_keeps_row_in_export() {
    let (mut app, rec) = app_with_add_plan();
    let add_action = app.run.api_resolutions().iter().find(|r| r.sg_index == 1).unwrap().plan[0].clone();
    app.run.plan_mut().toggle_action(1, 0, &add_action); // user opts out
    app.apply_resolutions_and_continue();
    assert!(rec.lock().unwrap().is_empty(), "no insert when the add is deselected");
    assert!(app.run.write_summary().is_none());
    assert_eq!(app.run.export_rows().len(), 1, "row stays in the CSV export");
    assert_eq!(app.run.export_rows()[0].title, Some("Book Two".to_string()));
}

// ============================================================================
// Mixed review rows: planned adds and shelf hits must each read their own
// verdict at their own review-slot position (regression: the continue path
// read shelf-hit verdicts at shelf-hit-only positions while the review UI
// writes them at full review-list positions)
// ============================================================================

fn app_with_add_and_shelf_hit(add_first: bool) -> (App, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    let mut app = App::new();
    app.target = Target::Hardcover;
    app.run.set_hardcover_rows_for_test(vec![HardcoverRow {
        title: Some("Book One".to_string()),
        author: Some("Author One".to_string()),
        isbn: "1111111111".to_string(),
        isbn13: String::new(),
    }]);
    app.run.set_storygraph_rows_for_test(vec![
        StorygraphRow { isbn: "1111111111".to_string(), read_status: "to-read".to_string(), title: Some("Book One".to_string()), author: Some("Author One".to_string()) },
        StorygraphRow { isbn: "2222222222".to_string(), read_status: "to-read".to_string(), title: Some("Book Two".to_string()), author: Some("Author Two".to_string()) },
        StorygraphRow { isbn: "3333333333".to_string(), read_status: "to-read".to_string(), title: Some("Book Three".to_string()), author: Some("Author Three".to_string()) },
    ]);
    app.run.set_storygraph_raw_indices_for_test(vec![0, 1, 2]);
    // Book One is in the Hardcover CSV; Book Two is a shelf hit; Book Three is a
    // catalog hit with a planned add. Review order is chosen by the caller.
    let add = catalog_hit_resolution_with_add(2, "3333333333");
    let shelf = shelf_hit_resolution(1, "2222222222");
    app.set_api_resolutions(if add_first { vec![add, shelf] } else { vec![shelf, add] });
    app.run.set_api_ran(true);
    let record = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let endpoint = start_write_fake_hardcover(record.clone());
    app.run.set_api_override(Some(("test-token".to_string(), endpoint)));
    (app, record)
}

#[test]
fn test_apply_resolutions_add_row_verdict_does_not_leak_into_shelf_hit() {
    // review slot 0 = planned add (verdict Keep), slot 1 = shelf hit (verdict Skip)
    let (mut app, rec) = app_with_add_and_shelf_hit(true);
    app.run.set_resolution_at(0, DuplicateResolution::KeepBoth);
    app.run.set_resolution_at(1, DuplicateResolution::SkipStorygraph);
    app.apply_resolutions_and_continue();
    assert_eq!(app.screen, Screen::PlanPreview, "the add is selected -> preview first");
    app.confirm_plan_preview();
    drive_writes(&mut app);
    assert_eq!(app.screen, Screen::Results);
    let reqs = rec.lock().unwrap().clone();
    assert!(reqs.iter().any(|r| r.contains("insert_user_book")), "the add was applied");
    // Book Three excluded (added via API); Book Two excluded by its OWN Skip verdict
    assert!(
        app.run.export_rows().is_empty(),
        "shelf hit must not leak into the export: {:?}",
        app.run.export_rows().iter().map(|r| r.title.clone()).collect::<Vec<_>>()
    );
}

#[test]
fn test_apply_resolutions_add_skip_verdict_does_not_drop_shelf_hit() {
    // review slot 0 = planned add (verdict Skip), slot 1 = shelf hit (verdict Keep)
    let (mut app, _rec) = app_with_add_and_shelf_hit(true);
    app.run.set_resolution_at(0, DuplicateResolution::SkipStorygraph);
    app.run.set_resolution_at(1, DuplicateResolution::KeepBoth);
    app.apply_resolutions_and_continue();
    app.confirm_plan_preview();
    drive_writes(&mut app);
    // the shelf hit keeps its own Keep verdict -> Book Two is exported;
    // Book Three is still excluded (the add applied — adds are gated by their
    // own toggle, not by the row verdict)
    assert_eq!(app.run.export_rows().len(), 1, "only the shelf hit is exported: {:?}", app.run.export_rows().iter().map(|r| r.title.clone()).collect::<Vec<_>>());
    assert_eq!(app.run.export_rows()[0].title, Some("Book Two".to_string()));
}

#[test]
fn test_apply_resolutions_shelf_hit_first_still_aligned() {
    // review slot 0 = shelf hit (Skip), slot 1 = planned add — the aligned order
    let (mut app, _rec) = app_with_add_and_shelf_hit(false);
    app.run.set_resolution_at(0, DuplicateResolution::SkipStorygraph);
    app.run.set_resolution_at(1, DuplicateResolution::KeepBoth);
    app.apply_resolutions_and_continue();
    app.confirm_plan_preview();
    drive_writes(&mut app);
    assert!(app.run.export_rows().is_empty(), "shelf hit skipped, add applied: {:?}", app.run.export_rows().iter().map(|r| r.title.clone()).collect::<Vec<_>>());
}

#[test]
fn test_apply_resolutions_mixed_fuzzy_adds_shelf_hits_each_row_gets_own_verdict() {
    // Full mix: one fuzzy match, two planned adds, two shelf hits, interleaved.
    let mut app = App::new();
    app.target = Target::Hardcover;
    app.run.set_hardcover_rows_for_test(vec![HardcoverRow {
        title: Some("Book One".to_string()),
        author: Some("Author One".to_string()),
        isbn: "1111111111".to_string(),
        isbn13: String::new(),
    }]);
    let mk = |isbn: &str, title: &str| StorygraphRow {
        isbn: isbn.to_string(),
        read_status: "to-read".to_string(),
        title: Some(title.to_string()),
        author: Some("Auth".to_string()),
    };
    app.run.set_storygraph_rows_for_test(vec![
        mk("1111111111", "Book One"),   // 0: in the Hardcover CSV
        mk("2222222222", "Book Two"),   // 1: shelf hit
        mk("3333333333", "Book Three"), // 2: catalog hit + add
        mk("4444444444", "Book Four"),  // 3: shelf hit
        mk("5555555555", "Book Five"),  // 4: fuzzy match
        mk("6666666666", "Book Six"),   // 5: catalog hit + add
    ]);
    app.run.set_storygraph_raw_indices_for_test(vec![0, 1, 2, 3, 4, 5]);
    *app.run.fuzzy_matches_mut() = vec![FuzzyMatch { storygraph_index: 4, target_index: 0, similarity_score: 95.0 }];
    // interleaved review items: add, shelf hit, add, shelf hit (distinct Books)
    let mut add_six = catalog_hit_resolution_with_add(5, "6666666666");
    if let PlanAction::Add { book_id, .. } = &mut add_six.plan[0] {
        *book_id = 43; // a different Book, so both inserts go through
    }
    app.set_api_resolutions(vec![
        catalog_hit_resolution_with_add(2, "3333333333"),
        shelf_hit_resolution(1, "2222222222"),
        add_six,
        shelf_hit_resolution(3, "4444444444"),
    ]);
    app.run.set_api_ran(true);
    let record = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let endpoint = start_write_fake_hardcover(record.clone());
    app.run.set_api_override(Some(("test-token".to_string(), endpoint)));

    // virtual review order: fuzzy (0), then api items (1..4). Each verdict set
    // through the same entry point the key handler uses.
    app.run.set_resolution_at(0, DuplicateResolution::KeepBoth);       // fuzzy Book Five: keep
    app.run.set_resolution_at(1, DuplicateResolution::KeepBoth);       // add Book Three
    app.run.set_resolution_at(2, DuplicateResolution::SkipStorygraph); // shelf hit Book Two: skip
    app.run.set_resolution_at(3, DuplicateResolution::KeepBoth);       // add Book Six
    app.run.set_resolution_at(4, DuplicateResolution::KeepBoth);       // shelf hit Book Four: keep
    app.apply_resolutions_and_continue();
    app.confirm_plan_preview();
    drive_writes(&mut app);

    let titles: Vec<_> = app.run.export_rows().iter().map(|r| r.title.clone()).collect();
    assert_eq!(
        titles,
        vec![Some("Book Four".to_string()), Some("Book Five".to_string())],
        "shelf hit kept + fuzzy kept exported; skipped shelf hit and both added rows excluded: {:?}",
        titles
    );
    let inserts = record.lock().unwrap().iter().filter(|r| r.contains("insert_user_book")).count();
    assert_eq!(inserts, 2, "both adds applied: {} inserts", inserts);
}

#[test]
fn test_cancel_writes_finishes_current_and_skips_rest() {
    let (mut app, rec) = app_with_plan();
    app.apply_resolutions_and_continue();
    app.confirm_plan_preview();
    assert_eq!(app.screen, Screen::ApplyingWrites);
    // cancel immediately: the worker may have sent the first write already,
    // but no more than one mutation may reach the server
    app.cancel_writes();
    drive_writes(&mut app);
    assert_eq!(app.screen, Screen::Results);
    let reqs = rec.lock().unwrap().clone();
    assert!(reqs.len() <= 1, "at most the in-flight write was sent: {:?}", reqs.len());
    let summary = app.run.write_summary().unwrap_or("");
    assert!(summary.contains("skipped"), "cancelled actions show as skipped: {}", summary);
}
