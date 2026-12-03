//! Tests for the Plan module through its interface only: build from API
//! resolutions, selection/toggling under run options, application through a
//! scripted HardcoverApi adapter, and audit rows. No App, no internals.

use sg_to_gd::hardcover_api::*;
use sg_to_gd::plan::*;
use sg_to_gd::resolve::*;
use sg_to_gd::utils::DuplicateResolution;
use std::cell::RefCell;

struct FakeApi {
    calls: RefCell<Vec<String>>,
    fail_writes: Option<ApiError>,
}

impl FakeApi {
    fn new() -> Self {
        FakeApi {
            calls: RefCell::new(Vec::new()),
            fail_writes: None,
        }
    }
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
        Ok(Vec::new())
    }
    fn set_user_book_edition(&self, user_book_id: i64, edition_id: i64) -> Result<(), ApiError> {
        self.calls.borrow_mut().push(format!("switch {} -> {}", user_book_id, edition_id));
        match &self.fail_writes {
            Some(e) => Err(ApiError::new(e.to_string(), e.status)),
            None => Ok(()),
        }
    }
    fn delete_user_book(&self, user_book_id: i64) -> Result<(), ApiError> {
        self.calls.borrow_mut().push(format!("delete {}", user_book_id));
        match &self.fail_writes {
            Some(e) => Err(ApiError::new(e.to_string(), e.status)),
            None => Ok(()),
        }
    }
    fn add_user_book(&self, book_id: i64, edition_id: i64, _status_id: i64) -> Result<i64, ApiError> {
        self.calls.borrow_mut().push(format!("add {} / {}", book_id, edition_id));
        match &self.fail_writes {
            Some(e) => Err(ApiError::new(e.to_string(), e.status)),
            None => Ok(9000 + book_id),
        }
    }
}

fn resolution(sg_index: usize, plan: Vec<PlanAction>) -> ApiResolution {
    ApiResolution {
        sg_index,
        isbn: format!("isbn-{}", sg_index),
        title: Some(format!("Book {}", sg_index)),
        author: None,
        kind: ResolutionKind::ShelfHit,
        ambiguous: false,
        suggestion: DuplicateResolution::SkipStorygraph,
        evidence: String::new(),
        book_id: Some(42),
        book_slug: None,
        edition_id: Some(100),
        shelf_status_id: Some(3),
        link: None,
        plan,
    }
}

fn sample_resolutions() -> Vec<ApiResolution> {
    vec![
        resolution(
            0,
            vec![
                PlanAction::SwitchEdition {
                    user_book_id: 7,
                    from_edition_id: 100,
                    to_edition_id: 200,
                    to_label: "Hardcover".to_string(),
                },
                PlanAction::DeleteDuplicate {
                    user_book_id: 8,
                    edition_id: 100,
                },
            ],
        ),
        resolution(
            1,
            vec![PlanAction::Add {
                book_id: 42,
                edition_id: 200,
                label: "Paperback".to_string(),
            }],
        ),
        resolution(2, vec![]), // no planned actions: not part of the plan
    ]
}

fn all_on() -> PlanOptions {
    PlanOptions {
        writes_enabled: true,
        allow_deletes: true,
        allow_adds: true,
    }
}

#[test]
fn build_skips_rows_without_actions_and_defaults_all_selected() {
    let plan = Plan::build(&sample_resolutions());
    assert!(!plan.is_empty());
    let actions = plan.selected_actions(&all_on());
    assert_eq!(actions.len(), 3, "switch + delete + add");
    let opts_off = PlanOptions {
        writes_enabled: false,
        ..all_on()
    };
    assert!(plan.selected_actions(&opts_off).is_empty());
    assert!(!plan.has_selected_actions(&opts_off));
    assert!(plan.has_selected_actions(&all_on()));
}

#[test]
fn options_gate_deletes_and_adds() {
    let plan = Plan::build(&sample_resolutions());
    let no_del = PlanOptions {
        allow_deletes: false,
        ..all_on()
    };
    let kinds: Vec<PlanKind> = plan
        .selected_actions(&no_del)
        .iter()
        .map(|a| a.action.kind())
        .collect();
    assert!(!kinds.contains(&PlanKind::Delete));
    assert!(kinds.contains(&PlanKind::Switch));
    let no_add = PlanOptions {
        allow_adds: false,
        ..all_on()
    };
    let kinds: Vec<PlanKind> = plan
        .selected_actions(&no_add)
        .iter()
        .map(|a| a.action.kind())
        .collect();
    assert!(!kinds.contains(&PlanKind::Add));
}

#[test]
fn toggle_kind_and_toggle_action_drive_selection_and_deselected_count() {
    let mut plan = Plan::build(&sample_resolutions());
    plan.toggle_kind(0, PlanKind::Delete);
    let actions = plan.selected_actions(&all_on());
    assert_eq!(actions.len(), 2, "delete toggled off");
    assert_eq!(plan.deselected_count(&all_on()), 1);
    let switch = plan.action_selected(0, 0, &PlanAction::SwitchEdition {
        user_book_id: 7,
        from_edition_id: 100,
        to_edition_id: 200,
        to_label: "t".to_string(),
    });
    assert!(switch, "switch still selected");
    plan.toggle_action(0, 0, &PlanAction::SwitchEdition {
        user_book_id: 7,
        from_edition_id: 100,
        to_edition_id: 200,
        to_label: "t".to_string(),
    });
    assert!(!plan.action_selected(0, 0, &PlanAction::SwitchEdition {
        user_book_id: 7,
        from_edition_id: 100,
        to_edition_id: 200,
        to_label: "t".to_string(),
    }));
    assert_eq!(plan.deselected_count(&all_on()), 2);
}

#[test]
fn apply_sends_selected_actions_and_reports_outcome() {
    let api = FakeApi::new();
    let plan = Plan::build(&sample_resolutions());
    let wo = plan.apply(&api, &all_on());
    assert_eq!(wo.applied, 3);
    assert_eq!(wo.failed, 0);
    assert_eq!(wo.attempted, 3);
    let calls = api.calls.borrow();
    assert_eq!(calls[0], "switch 7 -> 200");
    assert_eq!(calls[1], "delete 8");
    assert_eq!(calls[2], "add 42 / 200");
    assert_eq!(wo.added_sg_indices(), vec![1]);
}

#[test]
fn apply_respects_options_and_scope_failure_disables_rest() {
    let mut api = FakeApi::new();
    api.fail_writes = Some(ApiError::new(
        "forbidden: insufficient_scope — missing scope write:library",
        Some(403),
    ));
    let plan = Plan::build(&sample_resolutions());
    let wo = plan.apply(&api, &all_on());
    assert_eq!(wo.applied, 0);
    assert_eq!(wo.failed, 1);
    assert_eq!(wo.skipped, 2, "remaining actions skipped after scope rejection");
    assert!(wo.scope_disabled);
}

#[test]
fn audit_rows_cover_resolutions_and_writes() {
    let api = FakeApi::new();
    let outcome = ResolveOutcome {
        resolutions: sample_resolutions(),
        skip_sg_indices: vec![0],
        warnings: Vec::new(),
        api_requests: 5,
    };
    let rows = audit_rows(&outcome);
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].kind, "shelf hit");
    assert_eq!(rows[0].suggestion, "skip");

    let plan = Plan::build(&outcome.resolutions);
    let wo = plan.apply(&api, &all_on());
    let wrows = write_audit_rows(&wo);
    assert_eq!(wrows.len(), 3);
    assert_eq!(wrows[0].kind, "change_edition");
    assert_eq!(wrows[0].result, "applied");
    assert_eq!(wrows[1].kind, "delete_duplicate");
    assert_eq!(wrows[2].kind, "add_user_book");
}
