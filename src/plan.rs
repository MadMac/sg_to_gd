//! The Plan: the set of suggested resolutions (review verdicts plus API
//! resolutions) built before anything is exported — and specifically the
//! planned writes (edition switch / dedup delete / API add) toward the
//! canonical shelf. Everything about selecting, confirming, applying, and
//! auditing planned writes lives behind this one module's interface; callers
//! (TUI app state, CLI mode, review/preview rendering, key handling) depend
//! only on it. Nothing is applied without confirmation (TUI) or the CLI flags.

use crate::hardcover_api::{
    ApiError, HardcoverApi, WRITE_SCOPE, book_link, edition_link, is_write_unavailable, status_name,
};
use crate::resolve::{ApiResolution, ResolveOutcome};
use crate::utils::DuplicateResolution;
use std::collections::{HashMap, HashSet};

/// A write action planned for one Storygraph row. Applied only after user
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

/// Key into a Plan's verdicts: which Storygraph row and which of its planned
/// write actions the verdict applies to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PlanKey {
    pub sg_index: usize,
    pub action_idx: usize,
}

/// Run-level gates for planned writes: `writes_enabled` is the global opt-out
/// for all writes, `allow_deletes` gates the destructive DeleteDuplicate
/// actions, `allow_adds` gates the Add actions. Switches are included whenever
/// writes are enabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlanOptions {
    pub writes_enabled: bool,
    pub allow_deletes: bool,
    pub allow_adds: bool,
}

/// One planned write action plus the Storygraph row context (for the audit log).
#[derive(Debug, Clone, PartialEq)]
pub struct PlannedAction {
    pub sg_index: usize,
    pub title: String,
    pub isbn: String,
    pub action: PlanAction,
}

/// Per-action outcome of a write application.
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

/// The Plan for a run: every planned write action of every resolved
/// Storygraph row, plus the per-action verdicts. Built from the API
/// resolutions; selection and application go through this interface only.
#[derive(Debug, Clone, Default)]
pub struct Plan {
    entries: Vec<PlanEntry>,
    verdicts: HashMap<PlanKey, bool>,
}

#[derive(Debug, Clone)]
struct PlanEntry {
    sg_index: usize,
    title: String,
    isbn: String,
    actions: Vec<PlanAction>,
}

impl Plan {
    /// Build the plan from resolved rows (rows without planned actions are
    /// skipped). Selection gates are supplied at query time via PlanOptions,
    /// so run-level toggles can change after the plan is built.
    pub fn build(resolutions: &[ApiResolution]) -> Plan {
        let entries = resolutions
            .iter()
            .filter(|r| !r.plan.is_empty())
            .map(|r| PlanEntry {
                sg_index: r.sg_index,
                title: r.title.clone().unwrap_or_default(),
                isbn: r.isbn.clone(),
                actions: r.plan.clone(),
            })
            .collect();
        Plan {
            entries,
            verdicts: HashMap::new(),
        }
    }

    /// True when the plan has no entries (no resolved row carried actions).
    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Whether a planned write action is selected (default: yes for every
    /// action; destructive deletes are additionally gated by PlanOptions).
    pub fn action_selected(&self, sg_index: usize, action_idx: usize, action: &PlanAction) -> bool {
        self.verdicts
            .get(&PlanKey { sg_index, action_idx })
            .copied()
            .unwrap_or_else(|| action.default_selected())
    }

    /// Toggle one planned action of one row.
    pub fn toggle_action(&mut self, sg_index: usize, action_idx: usize, action: &PlanAction) {
        let key = PlanKey { sg_index, action_idx };
        let cur = self.action_selected(sg_index, action_idx, action);
        self.verdicts.insert(key, !cur);
    }

    /// Toggle all planned actions of the given kind (switch / delete / add)
    /// for one Storygraph row.
    pub fn toggle_kind(&mut self, sg_index: usize, kind: PlanKind) {
        let Some(entry) = self.entries.iter().find(|e| e.sg_index == sg_index) else {
            return;
        };
        let actions: Vec<PlanAction> = entry.actions.clone();
        for (j, a) in actions.iter().enumerate() {
            if a.kind() == kind {
                self.toggle_action(sg_index, j, a);
            }
        }
    }

    /// Every planned write action that is applicable under the run options and
    /// selected: deletes require `allow_deletes`, adds require `allow_adds`,
    /// everything requires `writes_enabled`.
    pub fn selected_actions(&self, opts: &PlanOptions) -> Vec<PlannedAction> {
        if !opts.writes_enabled {
            return Vec::new();
        }
        let mut out = Vec::new();
        for e in &self.entries {
            for (j, a) in e.actions.iter().enumerate() {
                if a.is_delete() && !opts.allow_deletes {
                    continue;
                }
                if a.is_add() && !opts.allow_adds {
                    continue;
                }
                if self.action_selected(e.sg_index, j, a) {
                    out.push(PlannedAction {
                        sg_index: e.sg_index,
                        title: e.title.clone(),
                        isbn: e.isbn.clone(),
                        action: a.clone(),
                    });
                }
            }
        }
        out
    }

    /// True when at least one planned write action is applicable and selected —
    /// only then does the run stop at the plan-preview screen for explicit
    /// confirmation before anything is applied.
    pub fn has_selected_actions(&self, opts: &PlanOptions) -> bool {
        !self.selected_actions(opts).is_empty()
    }

    /// How many applicable actions the user deselected.
    pub fn deselected_count(&self, opts: &PlanOptions) -> usize {
        if !opts.writes_enabled {
            return 0;
        }
        let mut n = 0;
        for e in &self.entries {
            for (j, a) in e.actions.iter().enumerate() {
                if a.is_delete() && !opts.allow_deletes {
                    continue;
                }
                if a.is_add() && !opts.allow_adds {
                    continue;
                }
                if !self.action_selected(e.sg_index, j, a) {
                    n += 1;
                }
            }
        }
        n
    }

    /// Apply the selected actions through the API adapter.
    pub fn apply(&self, api: &dyn HardcoverApi, opts: &PlanOptions) -> WriteOutcome {
        apply_actions(api, &self.selected_actions(opts))
    }

    /// Apply the selected actions with progress and cooperative cancellation.
    pub fn apply_with_progress(
        &self,
        api: &dyn HardcoverApi,
        opts: &PlanOptions,
        progress: &dyn Fn(usize, usize, &str),
        cancel: &dyn Fn() -> bool,
    ) -> WriteOutcome {
        apply_actions_with_progress(api, &self.selected_actions(opts), progress, cancel)
    }
}

/// Apply planned writes sequentially (the API rejects concurrent writes).
/// A 403 showing the token cannot write (insufficient_scope naming
/// `write:library`, or `unsupported_operation`) disables all further writes
/// for the run with a single warning; other per-item failures are recorded and
/// the run continues.
pub fn apply_actions(api: &dyn HardcoverApi, actions: &[PlannedAction]) -> WriteOutcome {
    apply_actions_with_progress(api, actions, &|_done, _total, _current| {}, &|| false)
}

/// Same as `apply_actions`, but reports progress and supports cooperative
/// cancellation: `progress(done, total, current)` is called before each action
/// (with that action's short description) and once more at the end; when
/// `cancel()` returns true, the current action finishes but all remaining
/// actions are recorded as skipped ("cancelled by user") without being sent.
pub fn apply_actions_with_progress(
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

// ---------------------------------------------------------------------------
// Audit log
// ---------------------------------------------------------------------------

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
