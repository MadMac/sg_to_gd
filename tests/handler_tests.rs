use sg_to_gd::app::*;
use sg_to_gd::handler::*;
use crossterm::event::KeyCode;
use sg_to_gd::plan::*;
use sg_to_gd::utils::*;

mod common;

// ============================================================================
// Helper function to create a fresh app for each test
// ============================================================================

fn create_test_app() -> App {
    App::new()
}

// ============================================================================
// ESC Key Tests
// ============================================================================

#[test]
fn test_handle_key_esc_quits_from_file_selection() {
    let mut app = create_test_app();
    handle_key(&mut app, KeyCode::Esc);
    assert!(!app.running);
}

#[test]
fn test_handle_key_esc_goes_back_from_results() {
    let mut app = create_test_app();
    app.screen = Screen::Results;
    handle_key(&mut app, KeyCode::Esc);
    assert!(app.running);
    assert_eq!(app.screen, Screen::FileSelection);
}

#[test]
fn test_handle_key_esc_clears_error() {
    let mut app = create_test_app();
    app.set_error("Test error".to_string());
    assert_eq!(app.screen, Screen::Error);
    
    handle_key(&mut app, KeyCode::Esc);
    assert_eq!(app.screen, Screen::FileSelection);
    assert_eq!(app.status, AppStatus::Idle);
}

// ============================================================================
// Q Key Tests
// ============================================================================

#[test]
fn test_handle_key_q_quits() {
    let mut app = create_test_app();
    handle_key(&mut app, KeyCode::Char('q'));
    assert!(!app.running);
}

#[test]
fn test_handle_key_q_quits_from_results() {
    let mut app = create_test_app();
    app.screen = Screen::Results;
    handle_key(&mut app, KeyCode::Char('q'));
    assert!(!app.running);
}

// ============================================================================
// P Key Tests (Process Files)
// ============================================================================

#[test]
fn test_handle_key_p_processes_files() {
    let mut app = create_test_app();
    app.csv_files = vec!["goodreads.csv".to_string(), "storygraph.csv".to_string()];
    app.target_file = Some("goodreads.csv".to_string());
    app.storygraph_file = Some("storygraph.csv".to_string());
    app.screen = Screen::FileSelection;
    
    // Create temp files for testing
    let _ = std::fs::write("goodreads.csv", "Title,Author,ISBN,ISBN13\nBook,Author,123,");
    let _ = std::fs::write("storygraph.csv", "ISBN/UID,Title,Author,Read Status\n456,New Book,New Author,to-read");
    
    handle_key(&mut app, KeyCode::Char('p'));
    
    // Clean up
    let _ = std::fs::remove_file("goodreads.csv");
    let _ = std::fs::remove_file("storygraph.csv");
    
    // Should have processed files
    // Either went to Results or DuplicateReview screen
    assert!(app.screen == Screen::Results || app.screen == Screen::DuplicateReview);
}

// ============================================================================
// B Key Tests (Go Back)
// ============================================================================

#[test]
fn test_handle_key_b_goes_back_from_results() {
    let mut app = create_test_app();
    app.screen = Screen::Results;
    handle_key(&mut app, KeyCode::Char('b'));
    assert_eq!(app.screen, Screen::FileSelection);
}

#[test]
fn test_handle_key_b_goes_back_from_file_selection() {
    let mut app = create_test_app();
    app.screen = Screen::FileSelection;
    handle_key(&mut app, KeyCode::Char('b'));
    // 'b' is advertised in the status bar; it returns to mode selection
    assert_eq!(app.screen, Screen::ModeSelection);
    // Selections are cleared when going back
    assert!(app.target_file.is_none());
    assert!(app.storygraph_file.is_none());
}

// ============================================================================
// Enter Key Tests
// ============================================================================

#[test]
fn test_handle_key_enter_selects_file() {
    let mut app = create_test_app();
    app.csv_files = vec!["file1.csv".to_string(), "file2.csv".to_string()];
    app.file_list_state.select(Some(0));
    app.active_selection = ActiveSelection::TargetFile;
    app.screen = Screen::FileSelection;
    
    handle_key(&mut app, KeyCode::Enter);
    assert_eq!(app.target_file, Some("file1.csv".to_string()));
}

#[test]
fn test_handle_key_enter_toggles_book() {
    let mut app = create_test_app();
    *app.run.export_rows_mut() = vec![
        ExportRow::new("1".to_string(), "to-read".to_string(), Some("Book 1".to_string()), Some("Author 1".to_string()), 0),
    ];
    app.results_list_state.select(Some(0));
    app.screen = Screen::Results;
    
    assert!(app.run.export_rows()[0].selected);
    handle_key(&mut app, KeyCode::Enter);
    assert!(!app.run.export_rows()[0].selected);
}

#[test]
fn test_handle_key_enter_accepts_match() {
    let mut app = create_test_app();
    *app.run.fuzzy_matches_mut() = vec![
        FuzzyMatch { storygraph_index: 0, target_index: 0, similarity_score: 0.95 },
        FuzzyMatch { storygraph_index: 1, target_index: 1, similarity_score: 0.90 },
    ];
    app.current_match_index = 0;
    app.screen = Screen::DuplicateReview;
    
    handle_key(&mut app, KeyCode::Enter);
    // accept = accept the recommendation; no API answer -> CSV default Skip
    assert_eq!(app.run.resolutions().get(&0), Some(&DuplicateResolution::SkipStorygraph));
    assert_eq!(app.current_match_index, 1);
}

#[test]
fn test_handle_key_enter_clears_error() {
    let mut app = create_test_app();
    app.set_error("Test error".to_string());
    assert_eq!(app.screen, Screen::Error);
    
    handle_key(&mut app, KeyCode::Enter);
    assert_eq!(app.screen, Screen::FileSelection);
    assert_eq!(app.status, AppStatus::Idle);
}

// ============================================================================
// Down Key Tests
// ============================================================================

#[test]
fn test_handle_key_down_file_selection() {
    let mut app = create_test_app();
    app.csv_files = vec!["file1.csv".to_string(), "file2.csv".to_string()];
    app.file_list_state.select(Some(0));
    app.screen = Screen::FileSelection;
    
    handle_key(&mut app, KeyCode::Down);
    assert_eq!(app.file_list_state.selected(), Some(1));
}

#[test]
fn test_handle_key_down_results() {
    let mut app = create_test_app();
    *app.run.export_rows_mut() = vec![
        ExportRow::new("1".to_string(), "to-read".to_string(), Some("Book 1".to_string()), Some("Author 1".to_string()), 0),
        ExportRow::new("2".to_string(), "to-read".to_string(), Some("Book 2".to_string()), Some("Author 2".to_string()), 0),
    ];
    app.results_list_state.select(Some(0));
    app.screen = Screen::Results;
    
    handle_key(&mut app, KeyCode::Down);
    assert_eq!(app.results_list_state.selected(), Some(1));
}

#[test]
fn test_handle_key_down_duplicate_review() {
    let mut app = create_test_app();
    *app.run.fuzzy_matches_mut() = vec![
        FuzzyMatch { storygraph_index: 0, target_index: 0, similarity_score: 0.95 },
        FuzzyMatch { storygraph_index: 1, target_index: 1, similarity_score: 0.90 },
    ];
    app.current_match_index = 0;
    app.screen = Screen::DuplicateReview;
    
    handle_key(&mut app, KeyCode::Down);
    assert_eq!(app.current_match_index, 1);
}

// ============================================================================
// Up Key Tests
// ============================================================================

#[test]
fn test_handle_key_up_file_selection() {
    let mut app = create_test_app();
    app.csv_files = vec!["file1.csv".to_string(), "file2.csv".to_string()];
    app.file_list_state.select(Some(1));
    app.screen = Screen::FileSelection;
    
    handle_key(&mut app, KeyCode::Up);
    assert_eq!(app.file_list_state.selected(), Some(0));
}

#[test]
fn test_handle_key_up_results() {
    let mut app = create_test_app();
    *app.run.export_rows_mut() = vec![
        ExportRow::new("1".to_string(), "to-read".to_string(), Some("Book 1".to_string()), Some("Author 1".to_string()), 0),
        ExportRow::new("2".to_string(), "to-read".to_string(), Some("Book 2".to_string()), Some("Author 2".to_string()), 0),
    ];
    app.results_list_state.select(Some(1));
    app.screen = Screen::Results;
    
    handle_key(&mut app, KeyCode::Up);
    assert_eq!(app.results_list_state.selected(), Some(0));
}

#[test]
fn test_handle_key_up_duplicate_review() {
    let mut app = create_test_app();
    *app.run.fuzzy_matches_mut() = vec![
        FuzzyMatch { storygraph_index: 0, target_index: 0, similarity_score: 0.95 },
        FuzzyMatch { storygraph_index: 1, target_index: 1, similarity_score: 0.90 },
    ];
    app.current_match_index = 1;
    app.screen = Screen::DuplicateReview;
    
    handle_key(&mut app, KeyCode::Up);
    assert_eq!(app.current_match_index, 0);
}

// ============================================================================
// Tab Key Tests
// ============================================================================

#[test]
fn test_handle_key_tab_switches_selection() {
    let mut app = create_test_app();
    app.active_selection = ActiveSelection::TargetFile;
    app.screen = Screen::FileSelection;
    
    handle_key(&mut app, KeyCode::Tab);
    assert_eq!(app.active_selection, ActiveSelection::StorygraphFile);
    
    handle_key(&mut app, KeyCode::Tab);
    assert_eq!(app.active_selection, ActiveSelection::TargetFile);
}

// ============================================================================
// Space Key Tests
// ============================================================================

#[test]
fn test_handle_key_space_toggles_book() {
    let mut app = create_test_app();
    *app.run.export_rows_mut() = vec![
        ExportRow::new("1".to_string(), "to-read".to_string(), Some("Book 1".to_string()), Some("Author 1".to_string()), 0),
    ];
    app.results_list_state.select(Some(0));
    app.screen = Screen::Results;
    
    assert!(app.run.export_rows()[0].selected);
    handle_key(&mut app, KeyCode::Char(' '));
    assert!(!app.run.export_rows()[0].selected);
}

#[test]
fn test_handle_key_space_no_effect_outside_results() {
    let mut app = create_test_app();
    app.screen = Screen::FileSelection;
    handle_key(&mut app, KeyCode::Char(' '));
    // No change should occur
    assert_eq!(app.screen, Screen::FileSelection);
}

// ============================================================================
// Y Key Tests (Accept Match)
// ============================================================================

#[test]
fn test_handle_key_y_accepts_match() {
    let mut app = create_test_app();
    *app.run.fuzzy_matches_mut() = vec![
        FuzzyMatch { storygraph_index: 0, target_index: 0, similarity_score: 0.95 },
        FuzzyMatch { storygraph_index: 1, target_index: 1, similarity_score: 0.90 },
    ];
    app.current_match_index = 0;
    app.screen = Screen::DuplicateReview;
    
    handle_key(&mut app, KeyCode::Char('y'));
    // accept = accept the recommendation; no API answer -> CSV default Skip
    assert_eq!(app.run.resolutions().get(&0), Some(&DuplicateResolution::SkipStorygraph));
    assert_eq!(app.current_match_index, 1); // Moves to next
}

// ============================================================================
// N Key Tests (Skip Match)
// ============================================================================

#[test]
fn test_handle_key_n_skips_match() {
    let mut app = create_test_app();
    *app.run.fuzzy_matches_mut() = vec![
        FuzzyMatch { storygraph_index: 0, target_index: 0, similarity_score: 0.95 },
        FuzzyMatch { storygraph_index: 1, target_index: 1, similarity_score: 0.90 },
    ];
    app.current_match_index = 0;
    app.screen = Screen::DuplicateReview;
    
    handle_key(&mut app, KeyCode::Char('n'));
    assert_eq!(app.run.resolutions().get(&0), Some(&DuplicateResolution::SkipStorygraph));
    assert_eq!(app.current_match_index, 1); // Moves to next
}

// ============================================================================
// A Key Tests (Accept All)
// ============================================================================

#[test]
fn test_handle_key_a_accepts_all() {
    let mut app = create_test_app();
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
    app.screen = Screen::DuplicateReview;
    
    handle_key(&mut app, KeyCode::Char('a'));
    // Accept-all = accept all recommendations; no API answers -> CSV default Skip
    assert_eq!(app.screen, Screen::Results);
    assert!(app.run.export_rows().is_empty());
    assert!(app.run.resolutions().is_empty());
}

// ============================================================================
// S Key Tests (Skip All / Save Results)
// ============================================================================

#[test]
fn test_handle_key_s_skips_all_duplicate_review() {
    let mut app = create_test_app();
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
        }
    ]);
    *app.run.fuzzy_matches_mut() = vec![
        FuzzyMatch { storygraph_index: 0, target_index: 0, similarity_score: 95.0 },
        FuzzyMatch { storygraph_index: 1, target_index: 0, similarity_score: 90.0 },
    ];
    app.screen = Screen::DuplicateReview;
    
    handle_key(&mut app, KeyCode::Char('s'));
    // Skipping all continues straight to Results with no books
    assert_eq!(app.screen, Screen::Results);
    assert!(app.run.export_rows().is_empty());
    assert!(app.run.resolutions().is_empty());
}

// ============================================================================
// C Key Tests (Apply Resolutions)
// ============================================================================

#[test]
fn test_handle_key_c_applies_resolutions() {
    let mut app = create_test_app();
    
    // Set up for duplicate review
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
        }
    ]);
    
    *app.run.fuzzy_matches_mut() = vec![
        FuzzyMatch { storygraph_index: 0, target_index: 0, similarity_score: 0.95 },
    ];
    
    app.run.resolutions_mut().insert(0, DuplicateResolution::KeepBoth);
    app.screen = Screen::DuplicateReview;
    
    handle_key(&mut app, KeyCode::Char('c'));
    assert_eq!(app.screen, Screen::Results);
    assert!(app.run.fuzzy_matches().is_empty());
    assert!(app.run.resolutions().is_empty());
}

// ============================================================================
// Write-plan key tests (w: writes toggle, e: switch toggle, d: dedup toggle)
// ============================================================================

#[test]
fn test_handle_key_e_and_d_toggle_plan_actions_on_review() {
    use sg_to_gd::resolve::*;
    let mut app = create_test_app();
    app.target = Target::Hardcover;
    app.screen = Screen::DuplicateReview;
    app.set_api_resolutions(vec![ApiResolution {
        sg_index: 0,
        isbn: "2222222222".to_string(),
        title: Some("Book Two".to_string()),
        author: Some("Author Two".to_string()),
        kind: ResolutionKind::ShelfHit,
        ambiguous: false,
        suggestion: DuplicateResolution::SkipStorygraph,
        evidence: "shelf hit".to_string(),
        book_id: Some(42),
        book_slug: None,
        edition_id: Some(100),
        shelf_status_id: Some(3),
        link: None,
        plan: vec![
            PlanAction::SwitchEdition { user_book_id: 7, from_edition_id: 100, to_edition_id: 200, to_label: "t".to_string() },
            PlanAction::DeleteDuplicate { user_book_id: 8, edition_id: 100 },
        ],
    }]);
    app.current_match_index = 0;
    // defaults: switch and delete both on (dedup is default-on)
    handle_key(&mut app, KeyCode::Char('d'));
    assert!(!app.run.plan().action_selected(0, 1, &app.run.api_resolutions()[0].plan[1]), "d toggles the delete off");
    handle_key(&mut app, KeyCode::Char('e'));
    assert!(!app.run.plan().action_selected(0, 0, &app.run.api_resolutions()[0].plan[0]), "e toggles the switch off");
}

#[test]
fn test_handle_key_e_d_ignored_outside_review() {
    let mut app = create_test_app();
    app.screen = Screen::FileSelection;
    handle_key(&mut app, KeyCode::Char('e'));
    handle_key(&mut app, KeyCode::Char('d'));
    assert!(app.run.plan().is_empty());
}

#[test]
fn test_handle_key_x_toggles_add_action_on_review() {
    use sg_to_gd::resolve::*;
    let mut app = create_test_app();
    app.target = Target::Hardcover;
    app.screen = Screen::DuplicateReview;
    app.set_api_resolutions(vec![ApiResolution {
        sg_index: 0,
        isbn: "2222222222".to_string(),
        title: Some("Book Two".to_string()),
        author: Some("Author Two".to_string()),
        kind: ResolutionKind::CatalogHit,
        ambiguous: false,
        suggestion: DuplicateResolution::KeepBoth,
        evidence: "catalog hit".to_string(),
        book_id: Some(42),
        book_slug: None,
        edition_id: Some(200),
        shelf_status_id: None,
        link: None,
        plan: vec![PlanAction::Add { book_id: 42, edition_id: 200, label: "t".to_string() }],
    }]);
    app.current_match_index = 0;
    // adds are pre-selected by default
    let plan = app.run.api_resolutions()[0].plan.clone();
    assert!(app.plan_action_selected(0, 0, &plan[0]));
    handle_key(&mut app, KeyCode::Char('x'));
    assert!(!app.run.plan().action_selected(0, 0, &app.run.api_resolutions()[0].plan[0]), "x toggles the add off");
}

// ============================================================================
// Help overlay (?), run-option toggles (w/d on file selection), preview keys
// ============================================================================

#[test]
fn test_handle_key_question_mark_toggles_help() {
    let mut app = create_test_app();
    assert!(!app.show_help);
    handle_key(&mut app, KeyCode::Char('?'));
    assert!(app.show_help);
    handle_key(&mut app, KeyCode::Char('?'));
    assert!(!app.show_help);
    // Esc closes the overlay instead of navigating
    handle_key(&mut app, KeyCode::Char('?'));
    handle_key(&mut app, KeyCode::Esc);
    assert!(!app.show_help);
}

#[test]
fn test_handle_key_w_and_d_toggle_run_options_on_file_selection() {
    let mut app = create_test_app();
    app.screen = Screen::FileSelection;
    assert!(app.run.writes_enabled() && app.run.dedup_enabled());
    handle_key(&mut app, KeyCode::Char('w'));
    assert!(!app.run.writes_enabled(), "w opts out of all writes");
    assert!(app.run.dedup_enabled());
    handle_key(&mut app, KeyCode::Char('d'));
    assert!(!app.run.dedup_enabled(), "d opts out of dedup deletes");
    assert!(!app.run.writes_enabled());
}

#[test]
fn test_handle_key_preview_confirm_and_back() {
    use sg_to_gd::resolve::*;
    let mut app = create_test_app();
    app.target = Target::Hardcover;
    app.screen = Screen::PlanPreview;
    app.run.set_api_ran(true);
    app.set_api_resolutions(vec![ApiResolution {
        sg_index: 0,
        isbn: "2222222222".to_string(),
        title: Some("Book Two".to_string()),
        author: Some("Author Two".to_string()),
        kind: ResolutionKind::ShelfHit,
        ambiguous: false,
        suggestion: DuplicateResolution::SkipStorygraph,
        evidence: "shelf hit".to_string(),
        book_id: Some(42),
        book_slug: None,
        edition_id: Some(100),
        shelf_status_id: Some(3),
        link: None,
        plan: vec![PlanAction::SwitchEdition { user_book_id: 7, from_edition_id: 100, to_edition_id: 200, to_label: "t".to_string() }],
    }]);
    app.run.set_storygraph_rows_for_test(vec![StorygraphRow {
        isbn: "2222222222".to_string(),
        read_status: "to-read".to_string(),
        title: Some("Book Two".to_string()),
        author: Some("Author Two".to_string()),
    }]);
    app.run.set_storygraph_raw_indices_for_test(vec![0]);
    app.run.set_hardcover_rows_for_test(vec![HardcoverRow {
        title: Some("Book One".to_string()),
        author: Some("Author One".to_string()),
        isbn: "1111111111".to_string(),
        isbn13: String::new(),
    }]);
    // local fake API so no real network call happens (a .env token may exist)
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || loop {
        use std::io::Write;
        let (mut stream, _) = match listener.accept() {
            Ok(s) => s,
            Err(_) => break,
        };
        let _ = common::read_request(&mut stream);
        let body = r#"{"data":{"update_user_book":{"id":7,"error":null}}}"#;
        let resp = format!(
            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{}",
            body.len(),
            body
        );
        if stream.write_all(resp.as_bytes()).is_err() {
            break;
        }
    });
    app.run.set_api_override(Some(("test-token".to_string(), format!("http://{}/v1/graphql", addr))));

    // b goes back to the review without applying
    handle_key(&mut app, KeyCode::Char('b'));
    assert_eq!(app.screen, Screen::DuplicateReview);
    // c on the review moves to the preview (a write is selected)
    handle_key(&mut app, KeyCode::Char('c'));
    assert_eq!(app.screen, Screen::PlanPreview);
    // Enter on the preview starts the background apply (progress screen, no freeze)
    handle_key(&mut app, KeyCode::Enter);
    assert_eq!(app.screen, Screen::ApplyingWrites);
    assert!(app.run.writes_pending());
    // the main loop polls the worker; when done we land on Results
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while app.run.writes_pending() && std::time::Instant::now() < deadline {
        app.poll_writes_result();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(app.screen, Screen::Results);
}

#[test]
fn test_handle_key_esc_cancels_applying_writes_without_quitting() {
    let mut app = create_test_app();
    app.target = Target::Hardcover;
    app.screen = Screen::ApplyingWrites;
    app.run.set_writes_pending_for_test(true);
    app.run.set_writes_cancel_for_test(std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)));
    handle_key(&mut app, KeyCode::Esc);
    assert!(app.running, "Esc cancels the apply instead of quitting mid-run");
    assert!(app.run.writes_cancelled_for_test(), "cancel flag set: in-flight write finishes, rest skipped");
    handle_key(&mut app, KeyCode::Char('q'));
    assert!(app.running, "q also cancels here, not quits");
}

#[test]
fn test_handle_key_up_down_scrolls_plan_preview() {
    use sg_to_gd::resolve::*;
    let mut app = create_test_app();
    app.target = Target::Hardcover;
    app.screen = Screen::PlanPreview;
    app.run.set_api_ran(true);
    let mk = |i: usize| ApiResolution {
        sg_index: i,
        isbn: format!("isbn{}", i),
        title: Some(format!("Book {}", i)),
        author: None,
        kind: ResolutionKind::CatalogHit,
        ambiguous: false,
        suggestion: DuplicateResolution::KeepBoth,
        evidence: "catalog hit".to_string(),
        book_id: Some(100 + i as i64),
        book_slug: None,
        edition_id: Some(200),
        shelf_status_id: None,
        link: None,
        plan: vec![PlanAction::Add { book_id: 100 + i as i64, edition_id: 200, label: "l".to_string() }],
    };
    app.set_api_resolutions(vec![mk(0), mk(1), mk(2)]);
    assert_eq!(app.preview_scroll, 0);
    handle_key(&mut app, KeyCode::Down);
    handle_key(&mut app, KeyCode::Down);
    assert_eq!(app.preview_scroll, 2);
    handle_key(&mut app, KeyCode::Down);
    assert_eq!(app.preview_scroll, 2, "clamped at the item count");
    handle_key(&mut app, KeyCode::Up);
    assert_eq!(app.preview_scroll, 1);
    handle_key(&mut app, KeyCode::Up);
    handle_key(&mut app, KeyCode::Up);
    assert_eq!(app.preview_scroll, 0, "clamped at zero");
}
