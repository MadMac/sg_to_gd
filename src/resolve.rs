//! API resolution for Hardcover mode: the CSV diff stays the first choice for
//! the export, and the read-only Hardcover API resolves every Storygraph row —
//! ISBN misses and CSV-matched rows alike — against the catalog and the live
//! shelf to produce a suggested verdict with evidence plus planned writes
//! (edition switch / dedup / add) toward the canonical shelf. Nothing is
//! applied automatically here; callers apply suggestions after user confirmation
//! (TUI) or directly (CLI).

use crate::hardcover_api::{
    ApiError, BookSearchHit, Edition, HardcoverApi, SearchOptions, UserBook, WRITE_SCOPE, book_link,
    edition_link, is_write_unavailable, status_name,
};
use crate::utils::{DuplicateResolution, FuzzyMatch, StorygraphRow, TargetBook, isbn_variants};
use fuzzy_matcher::FuzzyMatcher;
use fuzzy_matcher::skim::SkimMatcherV2;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolutionKind {
    /// The Book is on the user's live shelf (the CSV export was stale or held a
    /// different edition's ISBN) — suggest skipping the row.
    ShelfHit,
    /// Found in the Hardcover catalog but not on any shelf — keep in the export,
    /// annotated with the resolved Book/Edition.
    CatalogHit,
    /// Not found anywhere — the CSV verdict stands.
    Unresolved,
}

impl ResolutionKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            ResolutionKind::ShelfHit => "shelf hit",
            ResolutionKind::CatalogHit => "catalog hit",
            ResolutionKind::Unresolved => "unresolved",
        }
    }
}

/// The API's answer for one Storygraph row: a suggested verdict plus
/// human-readable evidence (shelf status, edition, permanent link).
/// A write action planned for one shelf-hit row. Applied only after user
/// confirmation (TUI) or per CLI flags; never silently.
#[derive(Debug, Clone, PartialEq)]
pub enum PlanAction {
    /// Switch the shelf entry's edition to the catalog edition carrying the
    /// Storygraph ISBN. Only `edition_id` is set — status/rating/review survive.
    SwitchEdition {
        user_book_id: i64,
        from_edition_id: i64,
        to_edition_id: i64,
        to_label: String,
    },
    /// Delete a duplicate shelf entry for the same Book (irreversible for the
    /// row: its rating/review/progress are lost; the reading journal survives).
    DeleteDuplicate {
        user_book_id: i64,
        edition_id: i64,
    },
    /// Add the Book to the Want to Read shelf with the edition carrying the
    /// Storygraph ISBN (a catalog hit not yet on any shelf).
    Add {
        book_id: i64,
        edition_id: i64,
        label: String,
    },
}

/// Which kind of write a PlanAction is (for review-screen toggles).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanKind {
    Switch,
    Delete,
    Add,
}

impl PlanAction {
    pub fn kind(&self) -> PlanKind {
        match self {
            PlanAction::SwitchEdition { .. } => PlanKind::Switch,
            PlanAction::DeleteDuplicate { .. } => PlanKind::Delete,
            PlanAction::Add { .. } => PlanKind::Add,
        }
    }

    pub fn kind_str(&self) -> &'static str {
        match self {
            PlanAction::SwitchEdition { .. } => "change_edition",
            PlanAction::DeleteDuplicate { .. } => "delete_duplicate",
            PlanAction::Add { .. } => "add_user_book",
        }
    }

    pub fn is_delete(&self) -> bool {
        self.kind() == PlanKind::Delete
    }

    pub fn is_add(&self) -> bool {
        self.kind() == PlanKind::Add
    }

    /// Review-screen default: every planned action is selected (dedup deletes
    /// are default-on). Destructive deletes are gated by the plan-preview
    /// confirmation and the global dedup opt-out, not by a per-book default.
    pub fn default_selected(&self) -> bool {
        true
    }

    /// Short, link-free description for on-screen previews (the audit log keeps
    /// the full `describe()` with permanent links).
    pub fn describe_short(&self) -> String {
        match self {
            PlanAction::SwitchEdition {
                user_book_id,
                from_edition_id,
                to_edition_id,
                to_label,
            } => format!(
                "switch edition of shelf entry {} from edition {} to {} ({})",
                user_book_id, from_edition_id, to_edition_id, to_label
            ),
            PlanAction::DeleteDuplicate {
                user_book_id,
                edition_id,
            } => format!(
                "delete duplicate shelf entry {} (edition {})",
                user_book_id, edition_id
            ),
            PlanAction::Add {
                book_id,
                edition_id,
                label,
            } => format!(
                "add to Want to Read: book {} with edition {} ({})",
                book_id, edition_id, label
            ),
        }
    }

    pub fn describe(&self) -> String {
        match self {
            PlanAction::SwitchEdition {
                user_book_id,
                from_edition_id,
                to_edition_id,
                to_label,
            } => format!(
                "switch edition of shelf entry {} from edition {} ({}) to {} — {} ({})",
                user_book_id,
                from_edition_id,
                edition_link(*from_edition_id),
                to_edition_id,
                to_label,
                edition_link(*to_edition_id)
            ),
            PlanAction::DeleteDuplicate {
                user_book_id,
                edition_id,
            } => format!(
                "delete duplicate shelf entry {} (edition {}, {}) — irreversible: this row's rating/review/progress are lost (the reading journal survives)",
                user_book_id,
                edition_id,
                edition_link(*edition_id)
            ),
            PlanAction::Add {
                book_id,
                edition_id,
                label,
            } => format!(
                "add to Want to Read: book {} ({}) with edition {} — {} ({})",
                book_id,
                book_link(*book_id),
                edition_id,
                label,
                edition_link(*edition_id)
            ),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ApiResolution {
    /// Index into the cleaned Storygraph row list (same indexing as FuzzyMatch).
    pub sg_index: usize,
    pub isbn: String,
    pub title: Option<String>,
    pub author: Option<String>,
    pub kind: ResolutionKind,
    /// True when the row also fuzzy-matched 2+ target rows (ambiguous match).
    pub ambiguous: bool,
    pub suggestion: DuplicateResolution,
    pub evidence: String,
    pub book_id: Option<i64>,
    pub book_slug: Option<String>,
    pub edition_id: Option<i64>,
    pub shelf_status_id: Option<i64>,
    /// Permanent Hardcover link (hardcover.app/id/book/{id}).
    pub link: Option<String>,
    /// Write actions planned for this row (empty unless a shelf hit needs an
    /// edition switch and/or dedup).
    pub plan: Vec<PlanAction>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ResolveOutcome {
    /// One entry per triggered (ISBN-missed) Storygraph row.
    pub resolutions: Vec<ApiResolution>,
    /// Cleaned-list indices the API suggests skipping (shelf hits).
    pub skip_sg_indices: Vec<usize>,
    /// Non-fatal problems (API errors); when set, results are CSV-only.
    pub warnings: Vec<String>,
    /// Number of API requests issued during resolution.
    pub api_requests: u64,
}

/// One row of the optional audit log. Resolution rows leave the write columns
/// empty; write rows (kind `change_edition`/`delete_duplicate`) leave
/// `suggestion`/`book_slug`/`shelf_status` empty.
#[derive(Debug, Clone, serde::Serialize)]
pub struct AuditRow {
    pub sg_index: usize,
    pub title: String,
    pub isbn: String,
    pub kind: String,
    pub suggestion: String,
    pub evidence: String,
    pub book_slug: String,
    pub edition_id: String,
    pub shelf_status: String,
    pub link: String,
    pub user_book_id: String,
    pub from_edition_id: String,
    pub to_edition_id: String,
    pub result: String,
}

pub fn audit_rows(outcome: &ResolveOutcome) -> Vec<AuditRow> {
    outcome
        .resolutions
        .iter()
        .map(|r| AuditRow {
            sg_index: r.sg_index,
            title: r.title.clone().unwrap_or_default(),
            isbn: r.isbn.clone(),
            kind: if r.ambiguous {
                format!("ambiguous {}", r.kind.as_str())
            } else {
                r.kind.as_str().to_string()
            },
            suggestion: match r.suggestion {
                DuplicateResolution::KeepBoth => "keep".to_string(),
                DuplicateResolution::SkipStorygraph => "skip".to_string(),
            },
            evidence: r.evidence.clone(),
            book_slug: r.book_slug.clone().unwrap_or_default(),
            edition_id: r.edition_id.map(|i| i.to_string()).unwrap_or_default(),
            shelf_status: r.shelf_status_id.map(status_name).unwrap_or("").to_string(),
            link: r.link.clone().unwrap_or_default(),
            user_book_id: String::new(),
            from_edition_id: String::new(),
            to_edition_id: String::new(),
            result: String::new(),
        })
        .collect()
}

/// Audit rows for applied/skipped write actions.
pub fn write_audit_rows(outcome: &WriteOutcome) -> Vec<AuditRow> {
    outcome
        .results
        .iter()
        .map(|r| {
            let (user_book_id, from_edition_id, to_edition_id, edition_id, link) = match &r.action {
                PlanAction::SwitchEdition {
                    user_book_id,
                    from_edition_id,
                    to_edition_id,
                    ..
                } => (
                    user_book_id.to_string(),
                    from_edition_id.to_string(),
                    to_edition_id.to_string(),
                    to_edition_id.to_string(),
                    edition_link(*to_edition_id),
                ),
                PlanAction::DeleteDuplicate {
                    user_book_id,
                    edition_id,
                } => (
                    user_book_id.to_string(),
                    String::new(),
                    String::new(),
                    edition_id.to_string(),
                    edition_link(*edition_id),
                ),
                PlanAction::Add {
                    book_id,
                    edition_id,
                    ..
                } => (
                    // the new shelf entry's id returned by the insert mutation
                    r.new_user_book_id
                        .map(|i| i.to_string())
                        .unwrap_or_default(),
                    String::new(),
                    edition_id.to_string(),
                    edition_id.to_string(),
                    book_link(*book_id),
                ),
            };
            AuditRow {
                sg_index: r.sg_index,
                title: r.title.clone(),
                isbn: r.isbn.clone(),
                kind: r.action.kind_str().to_string(),
                suggestion: "apply".to_string(),
                evidence: r.action.describe(),
                book_slug: String::new(),
                edition_id,
                shelf_status: String::new(),
                link,
                user_book_id,
                from_edition_id,
                to_edition_id,
                result: if r.skipped_duplicate {
                    "skipped: already added earlier in this run".to_string()
                } else {
                    match &r.error {
                        None => "applied".to_string(),
                        Some(e) => format!("failed: {}", e),
                    }
                },
            }
        })
        .collect()
}

/// Write audit rows (resolutions and/or write results) to a CSV file.
pub fn save_audit_rows(rows: &[AuditRow], filename: &str) -> Result<(), String> {
    let file = std::fs::File::create(filename).map_err(|e| e.to_string())?;
    let mut writer = csv::Writer::from_writer(file);
    for row in rows {
        writer.serialize(row).map_err(|e| e.to_string())?;
    }
    writer.flush().map_err(|e| e.to_string())?;
    Ok(())
}

/// Record an API failure and the CSV-only consequence in the outcome.
fn warn_csv_only(outcome: &mut ResolveOutcome, e: &crate::hardcover_api::ApiError) {
    outcome
        .warnings
        .push(format!("Hardcover API unavailable ({}); using CSV-only results", e));
}

/// Evidence string for a shelf hit.
fn shelf_hit_evidence(ub: &UserBook) -> String {
    format!(
        "already on your Hardcover shelf ({}), edition {} ({}) — {}",
        ub.status_name(),
        ub.edition_id,
        if !ub.edition_isbn_13.is_empty() {
            ub.edition_isbn_13.clone()
        } else {
            ub.edition_isbn_10.clone()
        },
        edition_link(ub.edition_id)
    )
}

/// Resolve every Storygraph row against the Hardcover catalog and the live
/// shelf (the CSV match alone cannot detect wrong-edition or duplicate shelf
/// entries). Pure orchestration over the `HardcoverApi` seam; any API failure
/// aborts to CSV-only results with a warning.
pub fn resolve<T: TargetBook>(
    api: &dyn HardcoverApi,
    _target_rows: &[T],
    sg_rows: &[StorygraphRow],
    fuzzy_matches: &[FuzzyMatch],
) -> ResolveOutcome {
    resolve_with_progress(api, _target_rows, sg_rows, fuzzy_matches, &|_done, _total, _reqs| {})
}

/// Same as `resolve`, but reports progress: `progress(done, total, requests)`
/// where `done`/`total` count resolved Storygraph rows (total = all rows) and
/// `requests` is the API request count so far.
pub fn resolve_with_progress<T: TargetBook>(
    api: &dyn HardcoverApi,
    _target_rows: &[T],
    sg_rows: &[StorygraphRow],
    fuzzy_matches: &[FuzzyMatch],
    progress: &dyn Fn(usize, usize, u64),
) -> ResolveOutcome {
    let mut outcome = ResolveOutcome::default();

    // Trigger: every Storygraph row. ISBN misses are the interesting cases, but
    // matched rows are resolved too — the live shelf may hold the book under a
    // different edition or as duplicate entries (a stale CSV cannot show that).
    // Ambiguous fuzzy matches are noted in the evidence.
    let triggers: Vec<usize> = (0..sg_rows.len()).collect();
    let total = triggers.len();
    progress(0, total, api.request_count());
    let ambiguous: HashMap<usize, usize> = {
        let mut counts: HashMap<usize, usize> = HashMap::new();
        for m in fuzzy_matches {
            *counts.entry(m.storygraph_index).or_insert(0) += 1;
        }
        counts
    };

    // Step 1: one batched editions lookup for all missed ISBNs (both formats).
    let mut query_isbns: Vec<String> = Vec::new();
    for &i in &triggers {
        for v in isbn_variants(&sg_rows[i].isbn) {
            if !query_isbns.contains(&v) {
                query_isbns.push(v);
            }
        }
    }
    let editions = match api.editions_by_isbns(&query_isbns) {
        Ok(e) => e,
        Err(e) => {
            warn_csv_only(&mut outcome, &e);
            return outcome;
        }
    };
    // Lowest id wins when several usable editions carry the same ISBN, so the
    // switch target is deterministic regardless of API row order.
    let mut editions = editions;
    editions.sort_by_key(|e| e.id);
    let mut edition_by_isbn: HashMap<String, Edition> = HashMap::new();
    for ed in editions.into_iter().filter(|e| e.is_usable()) {
        for v in isbn_variants(&ed.isbn_13).into_iter().chain(isbn_variants(&ed.isbn_10)) {
            edition_by_isbn.entry(v).or_insert_with(|| ed.clone());
        }
    }

    // Steps 2-3: per leftover miss, exact ISBN search, then verified
    // title+author search. Batch hits already know their edition; search hits
    // may need a book_details call for the edition to annotate.
    // sg_index -> (book_id, slug, edition if already known)
    let mut resolved_book: HashMap<usize, (i64, String, Option<Edition>)> = HashMap::new();
    for &i in &triggers {
        let isbn = &sg_rows[i].isbn;
        if let Some(ed) = isbn_variants(isbn).iter().find_map(|v| edition_by_isbn.get(v)) {
            resolved_book.insert(
                i,
                (ed.book_id, ed.book_slug.clone().unwrap_or_default(), Some(ed.clone())),
            );
        }
    }
    progress(resolved_book.len(), total, api.request_count());
    let mut processed = resolved_book.len();
    for &i in &triggers {
        if resolved_book.contains_key(&i) {
            continue;
        }
        let isbn = sg_rows[i].isbn.clone();
        let title = sg_rows[i].title.clone().unwrap_or_default();
        let author = sg_rows[i].author.clone().unwrap_or_default();

        let hits = match api.search_books(&isbn, &SearchOptions::exact_isbn()) {
            Ok(h) => h,
            Err(e) => {
                warn_csv_only(&mut outcome, &e);
                return outcome;
            }
        };
        if let Some(hit) = hits.iter().find(|h| h.carries_isbn(&isbn)) {
            resolved_book.insert(i, (hit.book_id, hit.slug.clone(), None));
            continue;
        }

        // Title+author fallback, accepted only on positive verification.
        let query = format!("{} {}", title, author);
        let hits = match api.search_books(&query, &SearchOptions::title_author()) {
            Ok(h) => h,
            Err(e) => {
                warn_csv_only(&mut outcome, &e);
                return outcome;
            }
        };
        if let Some(hit) = hits.iter().find(|h| verifies(&isbn, title.as_str(), author.as_str(), h)) {
            resolved_book.insert(i, (hit.book_id, hit.slug.clone(), None));
        }
        processed += 1;
        progress(processed, total, api.request_count());
    }

    // Live shelf check, fetched once per run for all rows.
    let shelf = match api.my_user_books() {
        Ok(s) => s,
        Err(e) => {
            warn_csv_only(&mut outcome, &e);
            return outcome;
        }
    };

    // Group shelf entries per Book (a Book can have several entries after
    // duplicate-prone imports — that's what dedup collapses).
    let mut shelf_by_book: HashMap<i64, Vec<&UserBook>> = HashMap::new();
    for ub in &shelf {
        shelf_by_book.entry(ub.book_id).or_default().push(ub);
    }
    progress(total, total, api.request_count());

    for &i in &triggers {
        let sg = &sg_rows[i];
        let ambiguous_here = ambiguous.get(&i).copied().unwrap_or(0) >= 2;
        let mut rr = match resolved_book.get(&i) {
            Some((book_id, slug, known_edition)) => {
                let book_id = *book_id;
                // One book_details call when the batch lookup didn't already
                // identify the edition (search-resolved books).
                let details = if known_edition.is_none() {
                    api.book_details(book_id).ok().flatten()
                } else {
                    None
                };
                // Switch target: the usable catalog edition carrying the
                // Storygraph ISBN (exact match only, lowest id on ties — no
                // default-edition fallback for a switch).
                let target_edition: Option<Edition> = match known_edition {
                    Some(ed) => Some(ed.clone()),
                    None => details.as_ref().and_then(|d| {
                        d.editions
                            .iter()
                            .filter(|e| e.is_usable() && e.matches_isbn(&sg.isbn))
                            .min_by_key(|e| e.id)
                            .cloned()
                    }),
                };
                // Annotation edition for catalog hits (default-edition fallback ok).
                let (ann_id, ann_label) = match known_edition {
                    Some(ed) => (Some(ed.id), Some(ed.label())),
                    None => details
                        .as_ref()
                        .and_then(|d| d.edition_for_isbn(&sg.isbn))
                        .map(|e| (Some(e.id), Some(e.label())))
                        .unwrap_or((None, None)),
                };
                match shelf_by_book.get(&book_id) {
                    Some(ubs) if !ubs.is_empty() => {
                        let surv = pick_survivor(ubs, target_edition.as_ref().map(|e| e.id));
                        let sub = ubs[surv];
                        // Dedup is unconditional: one shelf entry per Book survives.
                        // The switch only happens when a target edition exists
                        // and differs from the survivor's current one.
                        let mut plan = Vec::new();
                        if let Some(t) = &target_edition
                            && sub.edition_id != t.id
                        {
                            plan.push(PlanAction::SwitchEdition {
                                user_book_id: sub.id,
                                from_edition_id: sub.edition_id,
                                to_edition_id: t.id,
                                to_label: t.label(),
                            });
                        }
                        for (idx, ub) in ubs.iter().enumerate() {
                            if idx != surv {
                                plan.push(PlanAction::DeleteDuplicate {
                                    user_book_id: ub.id,
                                    edition_id: ub.edition_id,
                                });
                            }
                        }
                        let mut evidence = shelf_hit_evidence(sub);
                        if target_edition.is_none() {
                            evidence = format!(
                                "{}; no Hardcover edition carries ISBN {} — keeping current edition",
                                evidence,
                                if sg.isbn.is_empty() { "<none>" } else { &sg.isbn }
                            );
                        }
                        RowResolution {
                            kind: ResolutionKind::ShelfHit,
                            suggestion: DuplicateResolution::SkipStorygraph,
                            evidence,
                            book_id: Some(book_id),
                            book_slug: Some(slug.clone()),
                            edition_id: Some(sub.edition_id),
                            shelf_status_id: Some(sub.status_id),
                            plan,
                        }
                    }
                    _ => {
                        // Catalog hit (not on any shelf): plan an API add when an
                        // exact-ISBN usable edition exists; otherwise the row
                        // stays in the CSV export (no default-edition guess).
                        let plan = match &target_edition {
                            Some(t) => vec![PlanAction::Add {
                                book_id,
                                edition_id: t.id,
                                label: t.label(),
                            }],
                            None => Vec::new(),
                        };
                        RowResolution {
                            kind: ResolutionKind::CatalogHit,
                            suggestion: DuplicateResolution::KeepBoth,
                            evidence: format!(
                                "found in Hardcover catalog as book {} — {}",
                                book_id,
                                match (&ann_id, &ann_label) {
                                    (Some(eid), Some(label)) => format!("{} ({})", label, edition_link(*eid)),
                                    (Some(eid), None) => format!("edition {} ({})", eid, edition_link(*eid)),
                                    _ => "edition unknown".to_string(),
                                }
                            ),
                            book_id: Some(book_id),
                            book_slug: Some(slug.clone()),
                            edition_id: ann_id,
                            shelf_status_id: None,
                            plan,
                        }
                    }
                }
            }
            None => {
                // No catalog identity; still a shelf hit if a shelf entry's
                // edition carries this ISBN directly (then it is already the
                // right edition — no switch possible or needed).
                match shelf.iter().find(|ub| ub.matches_isbn(&sg.isbn)) {
                    Some(ub) => RowResolution {
                        kind: ResolutionKind::ShelfHit,
                        suggestion: DuplicateResolution::SkipStorygraph,
                        evidence: shelf_hit_evidence(ub),
                        book_id: Some(ub.book_id),
                        book_slug: None,
                        edition_id: Some(ub.edition_id),
                        shelf_status_id: Some(ub.status_id),
                        plan: Vec::new(),
                    },
                    None => RowResolution {
                        kind: ResolutionKind::Unresolved,
                        suggestion: DuplicateResolution::KeepBoth,
                        evidence: "not found in Hardcover catalog — unresolved via API".to_string(),
                        book_id: None,
                        book_slug: None,
                        edition_id: None,
                        shelf_status_id: None,
                        plan: Vec::new(),
                    },
                }
            }
        };

        if ambiguous_here {
            rr.evidence = format!("ambiguous fuzzy match; {}", rr.evidence);
        }

        if rr.suggestion == DuplicateResolution::SkipStorygraph {
            outcome.skip_sg_indices.push(i);
        }
        outcome.resolutions.push(ApiResolution {
            sg_index: i,
            isbn: sg.isbn.clone(),
            title: sg.title.clone(),
            author: sg.author.clone(),
            kind: rr.kind,
            ambiguous: ambiguous_here,
            suggestion: rr.suggestion,
            evidence: rr.evidence,
            book_id: rr.book_id,
            book_slug: rr.book_slug,
            edition_id: rr.edition_id,
            shelf_status_id: rr.shelf_status_id,
            link: rr.book_id.map(book_link),
            plan: rr.plan,
        });
    }

    outcome.api_requests = api.request_count();
    outcome
}

/// Per-row resolution fields before they are packed into an `ApiResolution`.
struct RowResolution {
    kind: ResolutionKind,
    suggestion: DuplicateResolution,
    evidence: String,
    book_id: Option<i64>,
    book_slug: Option<String>,
    edition_id: Option<i64>,
    shelf_status_id: Option<i64>,
    plan: Vec<PlanAction>,
}

/// Pick the surviving shelf entry when a Book has several: an entry already on
/// the target edition wins (lowest id on ties); otherwise the entry with the
/// most data — has_review, then rating, then most recent update — tie-break
/// lowest id. The survivor keeps its status; only its edition may be switched.
fn pick_survivor(ubs: &[&UserBook], target_edition_id: Option<i64>) -> usize {
    if let Some(t) = target_edition_id {
        let mut cands: Vec<usize> = (0..ubs.len()).filter(|&i| ubs[i].edition_id == t).collect();
        if !cands.is_empty() {
            cands.sort_by_key(|&i| ubs[i].id);
            return cands[0];
        }
    }
    let mut order: Vec<usize> = (0..ubs.len()).collect();
    order.sort_by(|&a, &b| {
        let cmp = |x: &UserBook, y: &UserBook| {
            x.has_review
                .cmp(&y.has_review)
                // Option ordering: None (no rating) sorts below any rating
                .then(x.rating.partial_cmp(&y.rating).unwrap_or(std::cmp::Ordering::Equal))
                .then(x.updated_at.cmp(&y.updated_at))
        };
        cmp(ubs[b], ubs[a]).then(ubs[a].id.cmp(&ubs[b].id))
    });
    order[0]
}

// ---------------------------------------------------------------------------
// Write application (opt-in mutations, applied after confirmation)
// ---------------------------------------------------------------------------

/// One planned write action plus the Storygraph row context (for the audit log).
#[derive(Debug, Clone, PartialEq)]
pub struct PlannedAction {
    pub sg_index: usize,
    pub title: String,
    pub isbn: String,
    pub action: PlanAction,
}

/// Per-action outcome of `apply_writes`.
#[derive(Debug, Clone, PartialEq)]
pub struct WriteResult {
    pub sg_index: usize,
    pub title: String,
    pub isbn: String,
    pub action: PlanAction,
    pub ok: bool,
    pub error: Option<String>,
    /// For successful adds: the new shelf entry's id returned by the API.
    pub new_user_book_id: Option<i64>,
    /// True when an add was deduplicated (the Book was already inserted earlier
    /// in this run): handled for the CSV export, but not applied and not failed.
    pub skipped_duplicate: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct WriteOutcome {
    pub results: Vec<WriteResult>,
    pub warnings: Vec<String>,
    /// Mutations actually sent (skipped-after-scope-rejection don't count).
    pub attempted: usize,
    pub applied: usize,
    pub failed: usize,
    /// Planned actions never sent because a 403 disabled writes for the run.
    pub skipped: usize,
    /// True when the API rejected writes for the run (403 insufficient_scope or
    /// unsupported_operation — the token cannot write at all).
    pub scope_disabled: bool,
}

impl WriteOutcome {
    /// sg indices of rows successfully added via the API — these must be
    /// excluded from the CSV export (failed adds stay in it as fallback).
    pub fn added_sg_indices(&self) -> Vec<usize> {
        self.results
            .iter()
            .filter(|r| r.ok && r.action.is_add())
            .map(|r| r.sg_index)
            .collect()
    }
}

/// Build the planned actions for an outcome. `allow_deletes` gates the
/// destructive DeleteDuplicate actions (CLI `--dedup`); `allow_adds` gates the
/// Add actions (CLI `--add-via-api`); switches are included whenever
/// `writes_enabled`.
pub fn collect_planned_actions(
    outcome: &ResolveOutcome,
    writes_enabled: bool,
    allow_deletes: bool,
    allow_adds: bool,
) -> Vec<PlannedAction> {
    if !writes_enabled {
        return Vec::new();
    }
    let mut out = Vec::new();
    for r in &outcome.resolutions {
        for a in &r.plan {
            if a.is_delete() && !allow_deletes {
                continue;
            }
            if a.is_add() && !allow_adds {
                continue;
            }
            out.push(PlannedAction {
                sg_index: r.sg_index,
                title: r.title.clone().unwrap_or_default(),
                isbn: r.isbn.clone(),
                action: a.clone(),
            });
        }
    }
    out
}

/// Apply planned writes sequentially (the API rejects concurrent writes).
/// A 403 showing the token cannot write (insufficient_scope naming
/// `write:library`, or `unsupported_operation`) disables all further writes
/// for the run with a single warning; other per-item failures are recorded and
/// the run continues.
pub fn apply_writes(api: &dyn HardcoverApi, actions: &[PlannedAction]) -> WriteOutcome {
    apply_writes_with_progress(api, actions, &|_done, _total, _current| {}, &|| false)
}

/// Same as `apply_writes`, but reports progress and supports cooperative
/// cancellation: `progress(done, total, current)` is called before each action
/// (with that action's short description) and once more at the end; when
/// `cancel()` returns true, the current action finishes but all remaining
/// actions are recorded as skipped ("cancelled by user") without being sent.
pub fn apply_writes_with_progress(
    api: &dyn HardcoverApi,
    actions: &[PlannedAction],
    progress: &dyn Fn(usize, usize, &str),
    cancel: &dyn Fn() -> bool,
) -> WriteOutcome {
    let mut out = WriteOutcome::default();
    let mut writes_disabled = false;
    let total = actions.len();
    // One insert per Book per run: a Storygraph list naming the same Book twice
    // must not create duplicate shelf entries.
    let mut added_books: HashSet<i64> = HashSet::new();
    for (n, pa) in actions.iter().enumerate() {
        let result_for = |ok: bool, error: Option<String>, new_id: Option<i64>| WriteResult {
            sg_index: pa.sg_index,
            title: pa.title.clone(),
            isbn: pa.isbn.clone(),
            action: pa.action.clone(),
            ok,
            error,
            new_user_book_id: new_id,
            skipped_duplicate: false,
        };
        if cancel() {
            // Cooperative cancel: nothing more is sent; remaining actions are
            // skipped, not failed and not attempted.
            out.skipped += 1;
            out.results.push(result_for(
                false,
                Some("cancelled by user".to_string()),
                None,
            ));
            progress(n, total, "");
            continue;
        }
        progress(n, total, &pa.action.describe_short());
        if writes_disabled {
            out.skipped += 1;
            out.results.push(result_for(
                false,
                Some("skipped: writes disabled after the API rejected the write scope".to_string()),
                None,
            ));
            continue;
        }
        if let PlanAction::Add { book_id, .. } = &pa.action
            && added_books.contains(book_id)
        {
            // Already added earlier in this run: no second insert, but the
            // row is still handled (excluded from the CSV export).
            out.skipped += 1;
            let mut r = result_for(true, None, None);
            r.skipped_duplicate = true;
            out.results.push(r);
            continue;
        }
        // One match on the action kind; adds also yield the new shelf entry id.
        let res: Result<Option<i64>, ApiError> = match &pa.action {
            PlanAction::SwitchEdition {
                user_book_id,
                to_edition_id,
                ..
            } => api
                .set_user_book_edition(*user_book_id, *to_edition_id)
                .map(|_| None),
            PlanAction::DeleteDuplicate {
                user_book_id, ..
            } => api.delete_user_book(*user_book_id).map(|_| None),
            PlanAction::Add {
                book_id,
                edition_id,
                ..
            } => api
                .add_user_book(*book_id, *edition_id, crate::hardcover_api::STATUS_WANT_TO_READ)
                .map(Some),
        };
        out.attempted += 1;
        match res {
            Ok(new_id) => {
                if let PlanAction::Add { book_id, .. } = &pa.action {
                    added_books.insert(*book_id);
                }
                out.applied += 1;
                out.results.push(result_for(true, None, new_id));
            }
            Err(e) => {
                out.failed += 1;
                if is_write_unavailable(&e) {
                    writes_disabled = true;
                    out.scope_disabled = true;
                    out.warnings.push(format!(
                        "Hardcover API token cannot write (needs the {} scope) — writes disabled for this run ({}); the CSV export is unaffected",
                        WRITE_SCOPE, e
                    ));
                } else {
                    out.warnings.push(format!("write failed ({}): {}", pa.action.kind_str(), e));
                }
                out.results.push(result_for(false, Some(e.to_string()), None));
            }
        }
        progress(n + 1, total, "");
    }
    progress(total, total, "");
    out
}

/// Positive verification of a title+author search hit: the hit's ISBN list
/// contains the Storygraph ISBN, or title (incl. alternative titles) and
/// author both match closely.
fn verifies(isbn: &str, sg_title: &str, sg_author: &str, hit: &BookSearchHit) -> bool {
    if hit.carries_isbn(isbn) {
        return true;
    }
    let matcher = SkimMatcherV2::default();
    let title_ok = {
        let mut titles = vec![hit.title.clone()];
        titles.extend(hit.alternative_titles.iter().cloned());
        titles.iter().any(|t| {
            if let (Some(score), Some(self_score)) = (
                matcher.fuzzy_match(t, sg_title),
                matcher.fuzzy_match(t, t),
            ) && self_score > 0
            {
                score as f32 / self_score as f32 * 100.0 >= 85.0
            } else {
                false
            }
        })
    };
    let author_l = sg_author.to_lowercase();
    let author_ok = !author_l.is_empty()
        && hit
            .author_names
            .iter()
            .any(|a| a.to_lowercase().contains(&author_l) || author_l.contains(&a.to_lowercase()));
    title_ok && author_ok
}
