use sg_to_gd::hardcover_api::*;
use sg_to_gd::plan::*;
use sg_to_gd::resolve::*;
use sg_to_gd::utils::*;
use std::cell::RefCell;

// ============================================================================
// Fake API (the agreed resolver seam)
// ============================================================================

struct FakeApi {
    editions: Vec<Edition>,
    /// (query substring, hits) — first matching substring wins
    search: Vec<(String, Vec<BookSearchHit>)>,
    details: Vec<BookDetails>,
    user_books: Vec<UserBook>,
    fail_editions: bool,
    /// When set, write mutations fail with this error.
    fail_writes: Option<ApiError>,
    calls: RefCell<Vec<String>>,
}

impl FakeApi {
    fn new() -> Self {
        FakeApi {
            editions: Vec::new(),
            search: Vec::new(),
            details: Vec::new(),
            user_books: Vec::new(),
            fail_editions: false,
            fail_writes: None,
            calls: RefCell::new(Vec::new()),
        }
    }

    fn calls(&self) -> Vec<String> {
        self.calls.borrow().clone()
    }
}

impl HardcoverApi for FakeApi {
    fn editions_by_isbns(&self, isbns: &[String]) -> Result<Vec<Edition>, ApiError> {
        self.calls
            .borrow_mut()
            .push(format!("editions_by_isbns({:?})", isbns));
        if self.fail_editions {
            return Err(ApiError::new("boom", Some(500)));
        }
        Ok(self
            .editions
            .iter()
            .filter(|e| isbns.iter().any(|q| e.isbn_10 == *q || e.isbn_13 == *q))
            .cloned()
            .collect())
    }

    fn search_books(&self, query: &str, opts: &SearchOptions) -> Result<Vec<BookSearchHit>, ApiError> {
        self.calls
            .borrow_mut()
            .push(format!("search({:?}, pages={})", query, opts.max_pages));
        Ok(self
            .search
            .iter()
            .find(|(q, _)| query.contains(q.as_str()))
            .map(|(_, h)| h.clone())
            .unwrap_or_default())
    }

    fn book_details(&self, book_id: i64) -> Result<Option<BookDetails>, ApiError> {
        self.calls.borrow_mut().push(format!("book_details({})", book_id));
        Ok(self.details.iter().find(|d| d.id == book_id).cloned())
    }

    fn my_user_books(&self) -> Result<Vec<UserBook>, ApiError> {
        self.calls.borrow_mut().push("my_user_books".to_string());
        Ok(self.user_books.clone())
    }

    fn set_user_book_edition(&self, user_book_id: i64, edition_id: i64) -> Result<(), ApiError> {
        self.calls.borrow_mut().push(format!("set_user_book_edition({}, {})", user_book_id, edition_id));
        match &self.fail_writes {
            Some(e) => Err(ApiError::new(e.message.clone(), e.status)),
            None => Ok(()),
        }
    }

    fn delete_user_book(&self, user_book_id: i64) -> Result<(), ApiError> {
        self.calls.borrow_mut().push(format!("delete_user_book({})", user_book_id));
        match &self.fail_writes {
            Some(e) => Err(ApiError::new(e.message.clone(), e.status)),
            None => Ok(()),
        }
    }

    fn add_user_book(&self, book_id: i64, edition_id: i64, status_id: i64) -> Result<i64, ApiError> {
        self.calls.borrow_mut().push(format!("add_user_book({}, {}, {})", book_id, edition_id, status_id));
        match &self.fail_writes {
            Some(e) => Err(ApiError::new(e.message.clone(), e.status)),
            None => Ok(9000 + book_id),
        }
    }

    fn request_count(&self) -> u64 {
        self.calls.borrow().len() as u64
    }
}

// ============================================================================
// Fixtures
// ============================================================================

fn hc_row(isbn10: &str, isbn13: &str) -> HardcoverRow {
    HardcoverRow {
        title: Some("Existing".to_string()),
        author: Some("Someone".to_string()),
        isbn: isbn10.to_string(),
        isbn13: isbn13.to_string(),
    }
}

fn sg_row(isbn: &str, title: &str, author: &str) -> StorygraphRow {
    StorygraphRow {
        isbn: isbn.to_string(),
        read_status: "to-read".to_string(),
        title: Some(title.to_string()),
        author: Some(author.to_string()),
    }
}

fn edition(id: i64, book_id: i64, isbn13: &str) -> Edition {
    Edition {
        id,
        book_id,
        title: Some("The Book".to_string()),
        isbn_10: String::new(),
        isbn_13: isbn13.to_string(),
        format: Some("Hardcover".to_string()),
        state: Some("linked".to_string()),
        book_slug: Some("the-book".to_string()),
    }
}

fn user_book(id: i64, book_id: i64, edition_id: i64, status_id: i64, isbn13: &str) -> UserBook {
    user_book_full(id, book_id, edition_id, status_id, isbn13, false, None, None)
}

#[allow(clippy::too_many_arguments)]
fn user_book_full(
    id: i64,
    book_id: i64,
    edition_id: i64,
    status_id: i64,
    isbn13: &str,
    has_review: bool,
    rating: Option<f64>,
    updated_at: Option<&str>,
) -> UserBook {
    UserBook {
        id,
        book_id,
        edition_id,
        status_id,
        book_title: Some("The Book".to_string()),
        edition_isbn_10: String::new(),
        edition_isbn_13: isbn13.to_string(),
        has_review,
        rating,
        updated_at: updated_at.map(|s| s.to_string()),
    }
}

fn hit(book_id: i64, title: &str, authors: &[&str], isbns: &[&str]) -> BookSearchHit {
    BookSearchHit {
        book_id,
        title: title.to_string(),
        author_names: authors.iter().map(|s| s.to_string()).collect(),
        alternative_titles: Vec::new(),
        isbns: isbns.iter().map(|s| s.to_string()).collect(),
        slug: format!("book-{}", book_id),
    }
}

// ============================================================================
// Tests
// ============================================================================

#[test]
fn test_matched_isbn_still_checks_live_shelf() {
    // The Storygraph ISBN is in the Hardcover CSV, but every row is resolved:
    // the live shelf is fetched once and the book is checked against it.
    let mut api = FakeApi::new();
    api.editions = vec![edition(100, 42, "9780306406157")];
    api.user_books = vec![user_book(7, 42, 100, STATUS_READ, "9780306406157")];
    let hc = vec![hc_row("", "9780306406157")];
    let sg = vec![sg_row("9780306406157", "The Book", "A. Author")];
    let outcome = resolve(&api, &hc, &sg, &[]);
    assert!(api.calls().iter().any(|c| c == "my_user_books"), "shelf is fetched even with zero ISBN misses: {:?}", api.calls());
    assert_eq!(outcome.resolutions.len(), 1, "the matched row gets a resolution too");
    let r = &outcome.resolutions[0];
    assert_eq!(r.kind, ResolutionKind::ShelfHit);
    assert_eq!(r.suggestion, DuplicateResolution::SkipStorygraph);
    assert_eq!(outcome.skip_sg_indices, vec![0]);
    assert!(r.plan.is_empty(), "already on the right edition, single entry: no write");
    assert!(outcome.warnings.is_empty());
}

#[test]
fn test_matched_isbn_wrong_edition_plans_switch() {
    // ISBN matches the CSV, but the live shelf entry points at a different
    // edition than the one carrying the Storygraph ISBN: plan a switch.
    let mut api = FakeApi::new();
    api.editions = vec![edition(200, 42, "9780306406157")];
    api.user_books = vec![user_book(7, 42, 100, STATUS_READ, "1111111111111")];
    let hc = vec![hc_row("", "9780306406157")];
    let sg = vec![sg_row("9780306406157", "The Book", "A. Author")];
    let outcome = resolve(&api, &hc, &sg, &[]);
    let r = &outcome.resolutions[0];
    assert_eq!(r.kind, ResolutionKind::ShelfHit);
    assert_eq!(r.plan.len(), 1);
    assert!(
        matches!(&r.plan[0], PlanAction::SwitchEdition { user_book_id: 7, from_edition_id: 100, to_edition_id: 200, .. }),
        "switch planned for the CSV-matched row: {:?}", r.plan
    );
}

#[test]
fn test_matched_isbn_duplicate_shelf_entries_plans_delete() {
    // ISBN matches the CSV and the book has two shelf entries: the duplicate is
    // still collapsed even though the row needed no ISBN-miss resolution.
    let mut api = FakeApi::new();
    api.editions = vec![edition(200, 42, "9780306406157")];
    api.user_books = vec![
        user_book(7, 42, 100, STATUS_READ, "1111111111111"),
        user_book(8, 42, 200, STATUS_READ, "9780306406157"),
    ];
    let hc = vec![hc_row("", "9780306406157")];
    let sg = vec![sg_row("9780306406157", "The Book", "A. Author")];
    let outcome = resolve(&api, &hc, &sg, &[]);
    let r = &outcome.resolutions[0];
    assert_eq!(r.kind, ResolutionKind::ShelfHit);
    assert_eq!(
        r.plan,
        vec![PlanAction::DeleteDuplicate { user_book_id: 7, edition_id: 100 }],
        "entry already on the target edition survives; the other is deleted: {:?}", r.plan
    );
}

#[test]
fn test_matched_isbn_not_on_live_shelf_is_catalog_hit_with_add() {
    // Stale CSV: the ISBN is in the export but the book is not on the live
    // shelf — the row is kept (it really is missing) and an add is planned.
    let mut api = FakeApi::new();
    api.editions = vec![edition(100, 42, "9780306406157")];
    let hc = vec![hc_row("", "9780306406157")];
    let sg = vec![sg_row("9780306406157", "The Book", "A. Author")];
    let outcome = resolve(&api, &hc, &sg, &[]);
    let r = &outcome.resolutions[0];
    assert_eq!(r.kind, ResolutionKind::CatalogHit);
    assert_eq!(r.suggestion, DuplicateResolution::KeepBoth);
    assert!(outcome.skip_sg_indices.is_empty());
    assert!(matches!(&r.plan[0], PlanAction::Add { book_id: 42, edition_id: 100, .. }), "add planned: {:?}", r.plan);
}

#[test]
fn test_batch_hit_on_live_shelf_suggests_skip() {
    let mut api = FakeApi::new();
    api.editions = vec![edition(100, 42, "9780306406157")];
    api.user_books = vec![user_book(7, 42, 100, STATUS_READ, "9780306406157")];
    let hc = vec![hc_row("", "1111111111111")];
    let sg = vec![sg_row("9780306406157", "The Book", "A. Author")];
    let outcome = resolve(&api, &hc, &sg, &[]);
    assert_eq!(outcome.resolutions.len(), 1);
    let r = &outcome.resolutions[0];
    assert_eq!(r.kind, ResolutionKind::ShelfHit);
    assert_eq!(r.suggestion, DuplicateResolution::SkipStorygraph);
    assert_eq!(outcome.skip_sg_indices, vec![0]);
    assert!(r.evidence.contains("Read"), "evidence should name the shelf status: {}", r.evidence);
    assert!(r.evidence.contains("edition 100"));
    assert_eq!(r.link.as_deref(), Some("https://hardcover.app/id/book/42"), "audit links must be permanent /id/ links");
    assert_eq!(r.book_slug.as_deref(), Some("the-book"));
    // batch first, shelf fetched once, no per-book details call for a batch hit
    let calls = api.calls();
    assert!(calls[0].starts_with("editions_by_isbns"));
    assert_eq!(calls.iter().filter(|c| *c == "my_user_books").count(), 1);
    assert!(!calls.iter().any(|c| c.starts_with("book_details")), "batch hit already knows the edition: {:?}", calls);
}

#[test]
fn test_batch_hit_not_on_shelf_is_catalog_hit_keep() {
    let mut api = FakeApi::new();
    api.editions = vec![edition(100, 42, "9780306406157")];
    api.details = vec![BookDetails {
        id: 42,
        title: "The Book".to_string(),
        slug: "the-book".to_string(),
        author_names: vec!["A. Author".to_string()],
        editions: vec![edition(100, 42, "9780306406157")],
        default_edition_id: Some(100),
    }];
    let hc = vec![hc_row("", "1111111111111")];
    let sg = vec![sg_row("9780306406157", "The Book", "A. Author")];
    let outcome = resolve(&api, &hc, &sg, &[]);
    let r = &outcome.resolutions[0];
    assert_eq!(r.kind, ResolutionKind::CatalogHit);
    assert_eq!(r.suggestion, DuplicateResolution::KeepBoth);
    assert!(outcome.skip_sg_indices.is_empty());
    assert_eq!(r.edition_id, Some(100));
    assert!(r.evidence.contains("catalog"));
}

#[test]
fn test_isbn10_storygraph_matches_isbn13_edition() {
    let mut api = FakeApi::new();
    api.editions = vec![edition(100, 42, "9780306406157")]; // edition only has ISBN-13
    let hc = vec![hc_row("", "1111111111111")];
    let sg = vec![sg_row("0306406152", "The Book", "A. Author")]; // storygraph has ISBN-10
    let outcome = resolve(&api, &hc, &sg, &[]);
    assert_eq!(outcome.resolutions[0].kind, ResolutionKind::CatalogHit);
    // the batch query must have included the converted ISBN-13 variant
    assert!(api.calls()[0].contains("9780306406157"), "batch should carry both ISBN forms: {}", api.calls()[0]);
    assert!(api.calls()[0].contains("0306406152"));
}

#[test]
fn test_exact_isbn_search_fallback_after_batch_miss() {
    let mut api = FakeApi::new();
    // batch finds nothing; search by raw ISBN finds the book (isbns field, typos 0)
    api.search = vec![("9780306406157".to_string(), vec![hit(42, "The Book", &["A. Author"], &["9780306406157"])])];
    let hc = vec![hc_row("", "1111111111111")];
    let sg = vec![sg_row("9780306406157", "The Book", "A. Author")];
    let outcome = resolve(&api, &hc, &sg, &[]);
    assert_eq!(outcome.resolutions[0].kind, ResolutionKind::CatalogHit);
    let calls = api.calls();
    assert!(calls[0].starts_with("editions_by_isbns"), "batch must come first: {:?}", calls);
    assert!(calls.iter().any(|c| c.contains("search(\"9780306406157\", pages=1)")), "exact ISBN search, 1 page: {:?}", calls);
}

#[test]
fn test_title_author_search_accepted_only_when_verified() {
    let mut api = FakeApi::new();
    // ISBN search finds nothing; title+author search returns one matching and one wrong hit
    api.search = vec![(
        "The Book A. Author".to_string(),
        vec![
            hit(99, "Completely Different", &["Someone Else"], &["9999999999999"]),
            hit(42, "The Book", &["A. Author"], &["9780306406157"]),
        ],
    )];
    let hc = vec![hc_row("", "1111111111111")];
    let sg = vec![sg_row("9780000000002", "The Book", "A. Author")];
    let outcome = resolve(&api, &hc, &sg, &[]);
    let r = &outcome.resolutions[0];
    assert_eq!(r.kind, ResolutionKind::CatalogHit);
    assert_eq!(r.book_id, Some(42), "must pick the verified hit, not the first");
}

#[test]
fn test_unverified_search_hit_is_unresolved() {
    let mut api = FakeApi::new();
    api.search = vec![(
        "The Book A. Author".to_string(),
        vec![hit(99, "Different Title", &["Other Author"], &["9999999999999"])],
    )];
    let hc = vec![hc_row("", "1111111111111")];
    let sg = vec![sg_row("9780000000002", "The Book", "A. Author")];
    let outcome = resolve(&api, &hc, &sg, &[]);
    let r = &outcome.resolutions[0];
    assert_eq!(r.kind, ResolutionKind::Unresolved);
    assert_eq!(r.suggestion, DuplicateResolution::KeepBoth);
    assert!(outcome.skip_sg_indices.is_empty());
    assert!(r.evidence.contains("not found"));
}

#[test]
fn test_shelf_hit_by_edition_isbn_without_catalog_identity() {
    let mut api = FakeApi::new();
    // catalog knows nothing, but the live shelf entry's edition carries the ISBN
    api.user_books = vec![user_book(7, 42, 100, STATUS_WANT_TO_READ, "9780306406157")];
    let hc = vec![hc_row("", "1111111111111")];
    let sg = vec![sg_row("9780306406157", "The Book", "A. Author")];
    let outcome = resolve(&api, &hc, &sg, &[]);
    let r = &outcome.resolutions[0];
    assert_eq!(r.kind, ResolutionKind::ShelfHit);
    assert_eq!(r.suggestion, DuplicateResolution::SkipStorygraph);
    assert_eq!(r.shelf_status_id, Some(STATUS_WANT_TO_READ));
    assert!(r.evidence.contains("Want to Read"));
}

#[test]
fn test_api_error_falls_back_to_csv_only_with_warning() {
    let mut api = FakeApi::new();
    api.fail_editions = true;
    let hc = vec![hc_row("", "1111111111111")];
    let sg = vec![sg_row("9780306406157", "The Book", "A. Author")];
    let outcome = resolve(&api, &hc, &sg, &[]);
    assert!(outcome.resolutions.is_empty());
    assert!(outcome.skip_sg_indices.is_empty());
    assert_eq!(outcome.warnings.len(), 1);
    assert!(outcome.warnings[0].contains("CSV-only"));
}

#[test]
fn test_ambiguous_fuzzy_match_noted_in_evidence() {
    let mut api = FakeApi::new();
    api.editions = vec![edition(100, 42, "9780306406157")];
    api.user_books = vec![user_book(7, 42, 100, STATUS_READ, "9780306406157")];
    let hc = vec![hc_row("", "1111111111111"), hc_row("", "2222222222222")];
    let sg = vec![sg_row("9780306406157", "The Book", "A. Author")];
    let fuzzy = vec![
        FuzzyMatch { storygraph_index: 0, target_index: 0, similarity_score: 90.0 },
        FuzzyMatch { storygraph_index: 0, target_index: 1, similarity_score: 85.0 },
    ];
    let outcome = resolve(&api, &hc, &sg, &fuzzy);
    assert!(outcome.resolutions[0].evidence.contains("ambiguous"), "{}", outcome.resolutions[0].evidence);
    assert!(outcome.resolutions[0].ambiguous);
    assert_eq!(outcome.resolutions[0].suggestion, DuplicateResolution::SkipStorygraph);
    // audit kind marks ambiguity
    let rows = audit_rows(&outcome);
    assert_eq!(rows[0].kind, "ambiguous shelf hit");
}

#[test]
fn test_progress_callback_reports_monotonic_steps_to_total() {
    let mut api = FakeApi::new();
    api.editions = vec![edition(100, 42, "9780306406157")]; // batch hit for sg 0
    let hc = vec![hc_row("", "1111111111111")];
    let sg = vec![
        sg_row("9780306406157", "The Book", "A. Author"), // resolved by batch
        sg_row("9780000000002", "Other Book", "B. Author"), // searches -> unresolved
    ];
    let events = RefCell::new(Vec::new());
    let outcome = resolve_with_progress(&api, &hc, &sg, &[], &|done, total, reqs| {
        events.borrow_mut().push((done, total, reqs));
    });
    let ev = events.borrow();
    assert!(!ev.is_empty());
    assert_eq!(ev[0].0, 0, "starts at 0");
    assert!(ev.iter().all(|&(_, t, _)| t == 2), "total is the miss count");
    let last = *ev.last().unwrap();
    assert_eq!(last.0, 2, "finishes at total");
    let dones: Vec<usize> = ev.iter().map(|e| e.0).collect();
    assert!(dones.windows(2).all(|w| w[0] <= w[1]), "monotonic: {:?}", dones);
    assert!(last.2 >= 1, "request count reported");
    drop(ev);
    assert_eq!(outcome.resolutions.len(), 2);
}

#[test]
fn test_audit_rows_shape() {
    let mut api = FakeApi::new();
    api.editions = vec![edition(100, 42, "9780306406157")];
    api.user_books = vec![user_book(7, 42, 100, STATUS_READ, "9780306406157")];
    let hc = vec![hc_row("", "1111111111111")];
    let sg = vec![sg_row("9780306406157", "The Book", "A. Author")];
    let outcome = resolve(&api, &hc, &sg, &[]);
    let rows = audit_rows(&outcome);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].kind, "shelf hit");
    assert_eq!(rows[0].suggestion, "skip");
    assert_eq!(rows[0].book_slug, "the-book");
    assert_eq!(rows[0].edition_id, "100");
    assert_eq!(rows[0].shelf_status, "Read");
    assert_eq!(rows[0].link, "https://hardcover.app/id/book/42");
}

// ============================================================================
// Edition-switch / dedup plan generation (shelf hits)
// ============================================================================

#[test]
fn test_shelf_hit_different_edition_plans_switch() {
    let mut api = FakeApi::new();
    // catalog edition 200 carries the Storygraph ISBN; the shelf entry uses edition 100
    api.editions = vec![edition(200, 42, "9780306406157")];
    api.user_books = vec![user_book(7, 42, 100, STATUS_READ, "1111111111111")];
    let hc = vec![hc_row("", "1111111111111")];
    let sg = vec![sg_row("9780306406157", "The Book", "A. Author")];
    let outcome = resolve(&api, &hc, &sg, &[]);
    let r = &outcome.resolutions[0];
    assert_eq!(r.kind, ResolutionKind::ShelfHit);
    assert_eq!(r.plan.len(), 1);
    match &r.plan[0] {
        PlanAction::SwitchEdition { user_book_id, from_edition_id, to_edition_id, to_label } => {
            assert_eq!(*user_book_id, 7);
            assert_eq!(*from_edition_id, 100);
            assert_eq!(*to_edition_id, 200);
            assert!(to_label.contains("9780306406157"), "label names the target edition ISBN: {}", to_label);
        }
        other => panic!("expected SwitchEdition, got {:?}", other),
    }
}

#[test]
fn test_shelf_hit_same_edition_plans_nothing() {
    let mut api = FakeApi::new();
    api.editions = vec![edition(100, 42, "9780306406157")];
    api.user_books = vec![user_book(7, 42, 100, STATUS_READ, "9780306406157")];
    let hc = vec![hc_row("", "1111111111111")];
    let sg = vec![sg_row("9780306406157", "The Book", "A. Author")];
    let outcome = resolve(&api, &hc, &sg, &[]);
    assert_eq!(outcome.resolutions[0].kind, ResolutionKind::ShelfHit);
    assert!(outcome.resolutions[0].plan.is_empty(), "already on the right edition: no write");
}

#[test]
fn test_dedup_survivor_on_target_edition_deletes_rest_without_switch() {
    let mut api = FakeApi::new();
    api.editions = vec![edition(200, 42, "9780306406157")];
    // two shelf entries for book 42; entry 8 is already on the target edition 200
    api.user_books = vec![
        user_book(7, 42, 100, STATUS_READ, "1111111111111"),
        user_book(8, 42, 200, STATUS_READ, "9780306406157"),
    ];
    let hc = vec![hc_row("", "1111111111111")];
    let sg = vec![sg_row("9780306406157", "The Book", "A. Author")];
    let outcome = resolve(&api, &hc, &sg, &[]);
    let r = &outcome.resolutions[0];
    assert_eq!(
        r.plan,
        vec![PlanAction::DeleteDuplicate { user_book_id: 7, edition_id: 100 }],
        "survivor is the entry already on the target edition; the other is deleted, no switch needed"
    );
}

#[test]
fn test_dedup_survivor_most_data_when_none_on_target() {
    let mut api = FakeApi::new();
    api.editions = vec![edition(200, 42, "9780306406157")];
    // neither entry is on the target edition; entry 8 has the review/rating/recency
    api.user_books = vec![
        user_book_full(7, 42, 100, STATUS_READ, "1111111111111", false, None, Some("2020-01-01")),
        user_book_full(8, 42, 100, STATUS_READ, "1111111111111", true, Some(4.5), Some("2024-01-01")),
    ];
    let hc = vec![hc_row("", "1111111111111")];
    let sg = vec![sg_row("9780306406157", "The Book", "A. Author")];
    let outcome = resolve(&api, &hc, &sg, &[]);
    let r = &outcome.resolutions[0];
    assert_eq!(r.plan.len(), 2);
    assert!(
        matches!(&r.plan[0], PlanAction::SwitchEdition { user_book_id: 8, from_edition_id: 100, to_edition_id: 200, .. }),
        "survivor (most data) gets the switch: {:?}", r.plan
    );
    assert_eq!(r.plan[1], PlanAction::DeleteDuplicate { user_book_id: 7, edition_id: 100 });
}

#[test]
fn test_dedup_survivor_lowest_id_on_full_tie() {
    let mut api = FakeApi::new();
    api.editions = vec![edition(200, 42, "9780306406157")];
    api.user_books = vec![
        user_book(9, 42, 100, STATUS_READ, "1111111111111"),
        user_book(7, 42, 100, STATUS_READ, "1111111111111"),
    ];
    let hc = vec![hc_row("", "1111111111111")];
    let sg = vec![sg_row("9780306406157", "The Book", "A. Author")];
    let outcome = resolve(&api, &hc, &sg, &[]);
    let r = &outcome.resolutions[0];
    assert!(matches!(&r.plan[0], PlanAction::SwitchEdition { user_book_id: 7, .. }), "lowest id survives: {:?}", r.plan);
    assert_eq!(r.plan[1], PlanAction::DeleteDuplicate { user_book_id: 9, edition_id: 100 });
}

#[test]
fn test_shelf_hit_without_isbn_edition_keeps_current_edition() {
    let mut api = FakeApi::new();
    // resolved via search, but no catalog edition carries the Storygraph ISBN
    api.search = vec![("9780000000002".to_string(), vec![hit(42, "The Book", &["A. Author"], &["9780000000002"])])];
    api.details = vec![BookDetails {
        id: 42,
        title: "The Book".to_string(),
        slug: "the-book".to_string(),
        author_names: vec!["A. Author".to_string()],
        editions: vec![edition(100, 42, "9781111111111")],
        default_edition_id: Some(100),
    }];
    api.user_books = vec![user_book(7, 42, 100, STATUS_READ, "9781111111111")];
    let hc = vec![hc_row("", "1111111111111")];
    let sg = vec![sg_row("9780000000002", "The Book", "A. Author")];
    let outcome = resolve(&api, &hc, &sg, &[]);
    let r = &outcome.resolutions[0];
    assert_eq!(r.kind, ResolutionKind::ShelfHit);
    assert!(r.plan.is_empty(), "no exact-ISBN edition: no switch, no default-edition fallback");
    assert!(r.evidence.contains("keeping current edition"), "evidence explains: {}", r.evidence);
}

#[test]
fn test_catalog_hit_with_isbn_edition_plans_add() {
    let mut api = FakeApi::new();
    api.editions = vec![edition(100, 42, "9780306406157")];
    let hc = vec![hc_row("", "1111111111111")];
    let sg = vec![sg_row("9780306406157", "The Book", "A. Author")];
    let outcome = resolve(&api, &hc, &sg, &[]);
    let r = &outcome.resolutions[0];
    assert_eq!(r.kind, ResolutionKind::CatalogHit);
    assert_eq!(r.plan.len(), 1);
    match &r.plan[0] {
        PlanAction::Add { book_id, edition_id, label } => {
            assert_eq!(*book_id, 42);
            assert_eq!(*edition_id, 100, "adds the exact-ISBN edition");
            assert!(label.contains("9780306406157"));
        }
        other => panic!("expected Add, got {:?}", other),
    }
}

#[test]
fn test_catalog_hit_without_isbn_edition_has_no_add_plan() {
    let mut api = FakeApi::new();
    // resolved via search; no edition carries the ISBN
    api.search = vec![("9780000000002".to_string(), vec![hit(42, "The Book", &["A. Author"], &["9780000000002"])])];
    api.details = vec![BookDetails {
        id: 42,
        title: "The Book".to_string(),
        slug: "the-book".to_string(),
        author_names: vec!["A. Author".to_string()],
        editions: vec![edition(100, 42, "9781111111111")],
        default_edition_id: Some(100),
    }];
    let hc = vec![hc_row("", "1111111111111")];
    let sg = vec![sg_row("9780000000002", "The Book", "A. Author")];
    let outcome = resolve(&api, &hc, &sg, &[]);
    let r = &outcome.resolutions[0];
    assert_eq!(r.kind, ResolutionKind::CatalogHit);
    assert!(r.plan.is_empty(), "no exact-ISBN edition -> no add; row stays in the CSV: {:?}", r.plan);
}

// ============================================================================
// Write application (apply_writes / collect_planned_actions / audit rows)
// ============================================================================

fn outcome_with_plan() -> ResolveOutcome {
    ResolveOutcome {
        resolutions: vec![ApiResolution {
            sg_index: 0,
            isbn: "9780306406157".to_string(),
            title: Some("The Book".to_string()),
            author: Some("A. Author".to_string()),
            kind: ResolutionKind::ShelfHit,
            ambiguous: false,
            suggestion: DuplicateResolution::SkipStorygraph,
            evidence: "shelf hit".to_string(),
            book_id: Some(42),
            book_slug: Some("the-book".to_string()),
            edition_id: Some(100),
            shelf_status_id: Some(3),
            link: Some("https://hardcover.app/id/book/42".to_string()),
            plan: vec![
                PlanAction::SwitchEdition { user_book_id: 7, from_edition_id: 100, to_edition_id: 200, to_label: "The Book — ISBN-13 9780306406157 — Hardcover".to_string() },
                PlanAction::DeleteDuplicate { user_book_id: 8, edition_id: 100 },
                PlanAction::Add { book_id: 42, edition_id: 200, label: "The Book — ISBN-13 9780306406157 — Hardcover".to_string() },
            ],
        }],
        skip_sg_indices: vec![0],
        warnings: Vec::new(),
        api_requests: 3,
    }
}

#[test]
fn test_collect_planned_actions_gating() {
    let outcome = outcome_with_plan();
    assert!(Plan::build(&outcome.resolutions).selected_actions(&PlanOptions { writes_enabled: false, allow_deletes: true, allow_adds: true }).is_empty(), "--no-write: nothing");
    let no_del = Plan::build(&outcome.resolutions).selected_actions(&PlanOptions { writes_enabled: true, allow_deletes: false, allow_adds: false });
    assert_eq!(no_del.len(), 1);
    assert!(matches!(no_del[0].action, PlanAction::SwitchEdition { .. }), "deletes need --dedup, adds need --add-via-api");
    let no_add = Plan::build(&outcome.resolutions).selected_actions(&PlanOptions { writes_enabled: true, allow_deletes: true, allow_adds: false });
    assert_eq!(no_add.len(), 2, "switch + delete, no add");
    assert!(no_add.iter().all(|p| !p.action.is_add()));
    let all = Plan::build(&outcome.resolutions).selected_actions(&PlanOptions { writes_enabled: true, allow_deletes: true, allow_adds: true });
    assert_eq!(all.len(), 3);
}

#[test]
fn test_apply_writes_success_is_sequential_and_audited() {
    let api = FakeApi::new();
    let outcome = outcome_with_plan();
    let planned = Plan::build(&outcome.resolutions).selected_actions(&PlanOptions { writes_enabled: true, allow_deletes: true, allow_adds: true });
    let wo = apply_actions(&api, &planned);
    assert_eq!(wo.attempted, 3);
    assert_eq!(wo.applied, 3);
    assert_eq!(wo.failed, 0);
    assert!(wo.warnings.is_empty());
    let calls = api.calls();
    let switch_pos = calls.iter().position(|c| c == "set_user_book_edition(7, 200)").unwrap();
    let delete_pos = calls.iter().position(|c| c == "delete_user_book(8)").unwrap();
    let add_pos = calls.iter().position(|c| c == "add_user_book(42, 200, 1)").unwrap();
    assert!(switch_pos < delete_pos && delete_pos < add_pos, "switch, delete, add in plan order: {:?}", calls);

    let rows = write_audit_rows(&wo);
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].kind, "change_edition");
    assert_eq!(rows[0].user_book_id, "7");
    assert_eq!(rows[0].from_edition_id, "100");
    assert_eq!(rows[0].to_edition_id, "200");
    assert_eq!(rows[0].result, "applied");
    assert_eq!(rows[0].link, "https://hardcover.app/id/edition/200");
    assert_eq!(rows[1].kind, "delete_duplicate");
    assert_eq!(rows[1].user_book_id, "8");
    assert_eq!(rows[1].result, "applied");
    assert_eq!(rows[2].kind, "add_user_book");
    assert_eq!(rows[2].edition_id, "200");
    assert_eq!(rows[2].link, "https://hardcover.app/id/book/42");
    assert_eq!(rows[2].user_book_id, "9042", "audit records the new shelf entry id returned by the insert");
    assert_eq!(rows[2].result, "applied");
    assert!(rows[2].evidence.contains("Want to Read"), "audit evidence: {}", rows[2].evidence);
}

#[test]
fn test_apply_writes_scope_rejection_disables_rest_of_run() {
    let mut api = FakeApi::new();
    api.fail_writes = Some(ApiError::new("insufficient_scope (missing scope: write:library)", Some(403)));
    let outcome = outcome_with_plan();
    let planned = Plan::build(&outcome.resolutions).selected_actions(&PlanOptions { writes_enabled: true, allow_deletes: true, allow_adds: true });
    let wo = apply_actions(&api, &planned);
    assert_eq!(wo.attempted, 1, "after a scope rejection no further writes are attempted");
    assert_eq!(wo.applied, 0);
    assert_eq!(wo.failed, 1);
    assert_eq!(wo.skipped, 2, "the unattempted actions count as skipped, not failed");
    assert!(wo.scope_disabled);
    assert_eq!(wo.results.len(), 3);
    assert!(wo.results[1].error.as_deref().unwrap_or("").contains("disabled"), "second action skipped: {:?}", wo.results[1]);
    assert!(wo.results[2].error.as_deref().unwrap_or("").contains("disabled"), "third action skipped: {:?}", wo.results[2]);
    assert!(wo.warnings.iter().any(|w| w.contains("write:library")), "warning names the missing scope: {:?}", wo.warnings);
    let rows = write_audit_rows(&wo);
    assert!(rows[0].result.starts_with("failed"), "audit records the failure: {}", rows[0].result);
}

#[test]
fn test_apply_writes_other_failure_continues() {
    let mut api = FakeApi::new();
    // fail only... FakeApi fails all writes; use a one-action plan to test continuation via two actions with first failing:
    // emulate per-action failure by failing everything and checking the second is still attempted (only scope 403 disables)
    api.fail_writes = Some(ApiError::new("HTTP 500: boom", Some(500)));
    let outcome = outcome_with_plan();
    let planned = Plan::build(&outcome.resolutions).selected_actions(&PlanOptions { writes_enabled: true, allow_deletes: true, allow_adds: true });
    let wo = apply_actions(&api, &planned);
    assert_eq!(wo.attempted, 3, "non-scope failures do not disable the run");
    assert_eq!(wo.failed, 3);
    assert!(wo.warnings.iter().all(|w| !w.contains("disabled")));
}

#[test]
fn test_apply_writes_add_dedups_by_book_and_failed_add_stays_exportable() {
    let api = FakeApi::new();
    // two Storygraph rows resolving to the same book both carry an Add plan
    let planned = vec![
        PlannedAction { sg_index: 0, title: "T".to_string(), isbn: "1".to_string(), action: PlanAction::Add { book_id: 42, edition_id: 200, label: "L".to_string() } },
        PlannedAction { sg_index: 1, title: "T".to_string(), isbn: "2".to_string(), action: PlanAction::Add { book_id: 42, edition_id: 200, label: "L".to_string() } },
    ];
    let wo = apply_actions(&api, &planned);
    assert_eq!(wo.attempted, 1, "one insert per book per run");
    assert_eq!(wo.applied, 1);
    assert_eq!(wo.skipped, 1, "the duplicate add is skipped");
    assert!(wo.results[1].ok, "the duplicate row is still handled (excluded from the CSV)");
    assert_eq!(api.calls().iter().filter(|c| c.starts_with("add_user_book")).count(), 1);

    // a failed add must NOT mark the book as added: a second row for the same
    // book is then attempted (and may succeed), and neither row is excluded
    let mut api = FakeApi::new();
    api.fail_writes = Some(ApiError::new("HTTP 500: boom", Some(500)));
    let wo = apply_actions(&api, &planned);
    assert_eq!(wo.attempted, 2, "failed add does not block the duplicate's attempt");
    assert_eq!(wo.applied, 0);
    assert!(wo.results.iter().all(|r| !r.ok), "failed adds stay in the CSV export");
}

#[test]
fn test_apply_writes_duplicate_add_audit_reads_skipped_not_applied() {
    let api = FakeApi::new();
    // two Storygraph rows resolving to the same Book both carry an Add plan
    let planned = vec![
        PlannedAction { sg_index: 0, title: "T".to_string(), isbn: "1".to_string(), action: PlanAction::Add { book_id: 42, edition_id: 200, label: "L".to_string() } },
        PlannedAction { sg_index: 1, title: "T".to_string(), isbn: "2".to_string(), action: PlanAction::Add { book_id: 42, edition_id: 200, label: "L".to_string() } },
    ];
    let wo = apply_actions(&api, &planned);
    assert_eq!(wo.attempted, 1, "one insert per Book per run");
    assert_eq!(wo.applied, 1);
    assert_eq!(wo.skipped, 1);

    let rows = write_audit_rows(&wo);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].kind, "add_user_book");
    assert_eq!(rows[0].result, "applied", "first insert is applied");
    assert_eq!(rows[0].user_book_id, "9042", "audit records the new shelf entry id");
    assert_eq!(rows[1].kind, "add_user_book");
    assert_ne!(rows[1].result, "applied", "deduplicated row must not read as applied: {}", rows[1].result);
    assert!(!rows[1].result.starts_with("failed"), "a dedup skip is not a failure: {}", rows[1].result);
    assert!(rows[1].result.contains("skipped"), "audit reads as skipped: {}", rows[1].result);
    assert_eq!(rows[1].user_book_id, "", "no shelf entry was created for the duplicate");

    // both rows are still excluded from the CSV export
    assert_eq!(wo.added_sg_indices(), vec![0, 1]);
}

#[test]
fn test_dedup_happens_even_without_target_edition() {
    let mut api = FakeApi::new();
    // resolved via search, but no catalog edition carries the Storygraph ISBN
    api.search = vec![("9780000000002".to_string(), vec![hit(42, "The Book", &["A. Author"], &["9780000000002"])])];
    api.details = vec![BookDetails {
        id: 42,
        title: "The Book".to_string(),
        slug: "the-book".to_string(),
        author_names: vec!["A. Author".to_string()],
        editions: vec![edition(100, 42, "9781111111111")],
        default_edition_id: Some(100),
    }];
    // two duplicate shelf entries, neither on a target edition (none exists)
    api.user_books = vec![
        user_book_full(7, 42, 100, STATUS_READ, "9781111111111", true, Some(5.0), Some("2026-01-01")),
        user_book(8, 42, 100, STATUS_WANT_TO_READ, "9781111111111"),
    ];
    let hc = vec![hc_row("", "1111111111111")];
    let sg = vec![sg_row("9780000000002", "The Book", "A. Author")];
    let outcome = resolve(&api, &hc, &sg, &[]);
    let r = &outcome.resolutions[0];
    assert_eq!(r.kind, ResolutionKind::ShelfHit);
    assert!(r.evidence.contains("keeping current edition"), "{}", r.evidence);
    // no switch (no target edition), but dedup still collapses to the survivor (id 7: has review+rating)
    assert_eq!(
        r.plan,
        vec![PlanAction::DeleteDuplicate { user_book_id: 8, edition_id: 100 }],
        "dedup is unconditional; only the switch needs a target edition: {:?}",
        r.plan
    );
}

#[test]
fn test_batch_lowest_id_wins_when_several_editions_carry_isbn() {
    let mut api = FakeApi::new();
    // response order is deliberately descending; lowest id must win
    api.editions = vec![edition(300, 42, "9780306406157"), edition(200, 42, "9780306406157")];
    api.user_books = vec![user_book(7, 42, 100, STATUS_READ, "1111111111111")];
    let hc = vec![hc_row("", "1111111111111")];
    let sg = vec![sg_row("9780306406157", "The Book", "A. Author")];
    let outcome = resolve(&api, &hc, &sg, &[]);
    let r = &outcome.resolutions[0];
    assert!(
        matches!(&r.plan[0], PlanAction::SwitchEdition { to_edition_id: 200, .. }),
        "lowest-id edition is the switch target: {:?}",
        r.plan
    );
}

#[test]
fn test_describe_includes_from_link_and_delete_data_loss_note() {
    let sw = PlanAction::SwitchEdition { user_book_id: 7, from_edition_id: 100, to_edition_id: 200, to_label: "L".to_string() };
    let d = sw.describe(true);
    assert!(d.contains("hardcover.app/id/edition/100"), "from-edition link: {}", d);
    assert!(d.contains("hardcover.app/id/edition/200"), "to-edition link: {}", d);
    let del = PlanAction::DeleteDuplicate { user_book_id: 8, edition_id: 100 };
    let dd = del.describe(true);
    assert!(dd.contains("rating/review"), "delete evidence states the data loss: {}", dd);
    assert!(dd.contains("journal survives"), "{}", dd);
}

#[test]
fn test_describe_short_has_no_links_for_preview_rows() {
    let actions = vec![
        PlanAction::SwitchEdition { user_book_id: 7, from_edition_id: 100, to_edition_id: 200, to_label: "Book — Hardcover".to_string() },
        PlanAction::DeleteDuplicate { user_book_id: 8, edition_id: 100 },
        PlanAction::Add { book_id: 42, edition_id: 200, label: "Book — Paperback".to_string() },
    ];
    for a in &actions {
        let short = a.describe(false);
        assert!(!short.contains("http"), "preview rows must not carry links: {}", short);
        assert!(!short.contains("hardcover.app"), "preview rows must not carry links: {}", short);
        // the full describe keeps the permanent links for the audit log
        assert!(a.describe(true).contains("hardcover.app"), "audit text keeps links: {}", a.describe(true));
    }
    assert!(actions[0].describe(false).contains("switch edition of shelf entry 7"));
    assert!(actions[1].describe(false).contains("delete duplicate shelf entry 8"));
    assert!(actions[2].describe(false).contains("add to Want to Read: book 42"));
}

#[test]
fn test_apply_writes_unsupported_operation_disables_rest_of_run() {
    // Real-world shape: Hardcover answers 403 {"error":"unsupported_operation",
    // "error_description":"Not available to API token"} when the token has no
    // write capability — this must disable writes for the run, not fail each.
    let mut api = FakeApi::new();
    api.fail_writes = Some(ApiError::new(
        r#"HTTP 403: {"error":"unsupported_operation","error_description":"Not available to API token"}"#,
        Some(403),
    ));
    let outcome = outcome_with_plan();
    let planned = Plan::build(&outcome.resolutions).selected_actions(&PlanOptions { writes_enabled: true, allow_deletes: true, allow_adds: true });
    let wo = apply_actions(&api, &planned);
    assert_eq!(wo.attempted, 1, "after the token-level 403 no further writes are attempted");
    assert_eq!(wo.applied, 0);
    assert_eq!(wo.failed, 1);
    assert_eq!(wo.skipped, 2);
    assert!(wo.scope_disabled, "unsupported_operation counts as writes-disabled");
    assert!(wo.warnings.iter().any(|w| w.contains("write:library")), "warning names the needed scope: {:?}", wo.warnings);
    assert!(wo.warnings.iter().any(|w| w.contains("disabled for this run")));
}

#[test]
fn test_apply_writes_with_progress_reports_monotonic_steps() {
    let api = FakeApi::new();
    let outcome = outcome_with_plan();
    let planned = Plan::build(&outcome.resolutions).selected_actions(&PlanOptions { writes_enabled: true, allow_deletes: true, allow_adds: true });
    let events = RefCell::new(Vec::new());
    let wo = apply_actions_with_progress(&api, &planned, &|done, total, current| {
        events.borrow_mut().push((done, total, current.to_string()));
    }, &|| false);
    assert_eq!(wo.applied, 3);
    let ev = events.borrow();
    assert_eq!(ev.last(), Some(&(3, 3, String::new())), "ends at total with no current action: {:?}", *ev);
    let dones: Vec<usize> = ev.iter().map(|e| e.0).collect();
    assert!(dones.windows(2).all(|w| w[0] <= w[1]), "monotonic: {:?}", dones);
    assert!(ev.iter().any(|e| e.2.contains("switch edition")), "current action is reported: {:?}", ev.iter().map(|e| e.2.clone()).collect::<Vec<_>>());
}

#[test]
fn test_apply_writes_cancel_stops_after_current_and_skips_rest() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let api = FakeApi::new();
    let outcome = outcome_with_plan();
    let planned = Plan::build(&outcome.resolutions).selected_actions(&PlanOptions { writes_enabled: true, allow_deletes: true, allow_adds: true }); // 3 actions
    // Cancel once the first action has completed: the progress callback reports
    // done=1 after it, and the cancel check runs before each subsequent action.
    let done = AtomicUsize::new(0);
    let wo = apply_actions_with_progress(
        &api,
        &planned,
        &|d, _t, _c| {
            done.store(d, Ordering::SeqCst);
        },
        &|| done.load(Ordering::SeqCst) >= 1,
    );
    assert_eq!(wo.attempted, 1, "only the first action was sent");
    assert_eq!(wo.applied, 1);
    assert_eq!(wo.skipped, 2, "the rest are skipped as cancelled");
    assert!(wo.results[1].error.as_deref().unwrap_or("").contains("cancelled"), "{:?}", wo.results[1]);
    assert!(wo.results[2].error.as_deref().unwrap_or("").contains("cancelled"));
    assert_eq!(wo.failed, 0, "cancelled is not a failure");
    assert_eq!(api.calls().len(), 1, "exactly one mutation reached the API: {:?}", api.calls());
}
