use sg_to_gd::hardcover_api::*;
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
    UserBook {
        id,
        book_id,
        edition_id,
        status_id,
        book_title: Some("The Book".to_string()),
        edition_isbn_10: String::new(),
        edition_isbn_13: isbn13.to_string(),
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
fn test_no_isbn_misses_means_no_api_calls() {
    let api = FakeApi::new();
    let hc = vec![hc_row("", "9780306406157")];
    let sg = vec![sg_row("9780306406157", "The Book", "A. Author")];
    let outcome = resolve(&api, &hc, &sg, &[]);
    assert!(outcome.resolutions.is_empty());
    assert!(outcome.skip_sg_indices.is_empty());
    assert!(outcome.warnings.is_empty());
    assert!(api.calls().is_empty(), "lazy: shelf must not be fetched when there are no triggers");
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
