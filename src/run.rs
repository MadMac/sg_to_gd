//! The Run: one Sync pipeline behind a small interface — load the target and
//! Storygraph CSVs, fuzzy-match, resolve via the read-only API fallback (on a
//! worker thread in the TUI, synchronously in the CLI), apply review verdicts
//! to the export skip list, confirm and apply the Plan's writes, and build the
//! export. The TUI app state and the CLI mode are two adapters driving the same
//! Run; thread/channel plumbing is an implementation detail behind poll.

use crate::hardcover_api::HttpHardcoverApi;
use crate::plan::{Plan, PlanOptions, WriteOutcome};
use crate::resolve::{ApiResolution, ResolutionKind, ResolveOutcome};
use crate::utils::{
    DuplicateResolution, ExportRow, FuzzyMatch, GoodreadsRow, HardcoverRow, StorygraphCsv,
    StorygraphRow, Target, find_fuzzy_matches, find_hardcover_missing_books, find_missing_books,
    generate_output_filename_with_mode, get_goodreads_rows, get_hardcover_rows,
    get_storygraph_rows_with_indices, save_export, save_hardcover_export, selected_source_indices,
    validate_file,
};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc::Receiver};

/// Live progress of a background worker, shared with the main thread.
#[derive(Debug, Default)]
pub struct WorkerProgress {
    /// Rows resolved/applied so far
    pub done: std::sync::atomic::AtomicUsize,
    /// Total rows to process
    pub total: std::sync::atomic::AtomicUsize,
    /// API requests issued so far
    pub requests: std::sync::atomic::AtomicU64,
}

impl WorkerProgress {
    pub fn snapshot(&self) -> (usize, usize, u64) {
        (
            self.done.load(Ordering::Relaxed),
            self.total.load(Ordering::Relaxed),
            self.requests.load(Ordering::Relaxed),
        )
    }
}

/// One run of the Sync pipeline. Owns all loaded rows, the API fallback
/// workers, the Plan and its verdicts, the write worker, and the export.
pub struct Run {
    pub target: Target,
    pub target_file: String,
    pub storygraph_file: String,

    // Loaded data
    pub goodreads_rows: Vec<GoodreadsRow>,
    pub hardcover_rows: Vec<HardcoverRow>,
    pub storygraph_rows: Vec<StorygraphRow>,
    /// Raw Storygraph record index for each entry in storygraph_rows
    /// (position in the unfiltered CSV, matching StorygraphCsv::records)
    pub storygraph_raw_indices: Vec<usize>,
    pub storygraph_csv: Option<StorygraphCsv>,
    pub fuzzy_matches: Vec<FuzzyMatch>,

    // API fallback (read-only) + Plan
    pub api_enabled: bool,
    pub api_ran: bool,
    pub api_resolutions: Vec<ApiResolution>,
    pub api_warnings: Vec<String>,
    /// Review verdicts for fuzzy matches, keyed by fuzzy-match index.
    pub resolutions: HashMap<usize, DuplicateResolution>,
    /// Verdicts for API review items, keyed by their index in the review-item list.
    pub api_verdicts: HashMap<usize, DuplicateResolution>,
    pub plan: Plan,
    /// Test seam: (token, endpoint) used instead of env/.env + default endpoint.
    pub api_override: Option<(String, String)>,
    pub api_pending: bool,
    pub api_rx: Option<Receiver<ResolveOutcome>>,
    pub api_progress: Option<Arc<WorkerProgress>>,

    // Canonical-shelf run options + write-application worker
    /// Global opt-out for the destructive duplicate-entry deletions.
    pub dedup_enabled: bool,
    /// Global opt-out for all API writes (edition switch / dedup / add).
    pub writes_enabled: bool,
    pub writes_pending: bool,
    pub writes_rx: Option<Receiver<WriteOutcome>>,
    pub writes_progress: Option<Arc<WorkerProgress>>,
    pub writes_current: Option<Arc<Mutex<String>>>,
    pub writes_cancel: Option<Arc<AtomicBool>>,
    /// Deselect count computed when the preview was confirmed (for the summary).
    pub writes_deselected: usize,
    /// One-line summary of the applied writes.
    pub write_summary: Option<String>,

    // Export
    /// Export skip list computed when leaving the review.
    pub pending_skip: Vec<usize>,
    pub export_rows: Vec<ExportRow>,
    pub output_file: Option<String>,
}

impl Run {
    pub fn new(
        target: Target,
        target_file: String,
        storygraph_file: String,
        api_override: Option<(String, String)>,
    ) -> Self {
        Run {
            target,
            target_file,
            storygraph_file,
            goodreads_rows: Vec::new(),
            hardcover_rows: Vec::new(),
            storygraph_rows: Vec::new(),
            storygraph_raw_indices: Vec::new(),
            storygraph_csv: None,
            fuzzy_matches: Vec::new(),
            api_enabled: true,
            api_ran: false,
            api_resolutions: Vec::new(),
            api_warnings: Vec::new(),
            resolutions: HashMap::new(),
            api_verdicts: HashMap::new(),
            plan: Plan::default(),
            api_override,
            api_pending: false,
            api_rx: None,
            api_progress: None,
            dedup_enabled: true,
            writes_enabled: true,
            writes_pending: false,
            writes_rx: None,
            writes_progress: None,
            writes_current: None,
            writes_cancel: None,
            writes_deselected: 0,
            write_summary: None,
            pending_skip: Vec::new(),
            export_rows: Vec::new(),
            output_file: None,
        }
    }

    /// Load and validate both CSVs and compute fuzzy matches.
    pub fn load(&mut self) -> Result<(), String> {
        let target_contents = fs::read_to_string(&self.target_file)
            .map_err(|e| format!("Failed to read target file: {}", e))?;
        validate_file(self.target, &target_contents)?;
        match self.target {
            Target::Goodreads => {
                self.goodreads_rows = get_goodreads_rows(&target_contents);
            }
            Target::Hardcover => {
                self.hardcover_rows = get_hardcover_rows(&target_contents);
            }
        }

        let storygraph_contents = fs::read_to_string(&self.storygraph_file)
            .map_err(|e| format!("Failed to read Storygraph file: {}", e))?;
        let indexed_sg_rows = get_storygraph_rows_with_indices(&storygraph_contents);
        self.storygraph_raw_indices = indexed_sg_rows.iter().map(|(idx, _)| *idx).collect();
        self.storygraph_rows = indexed_sg_rows.into_iter().map(|(_, row)| row).collect();
        if let Target::Hardcover = self.target {
            self.storygraph_csv = Some(StorygraphCsv::from_string(&storygraph_contents)?);
        }

        self.fuzzy_matches = match self.target {
            Target::Goodreads => find_fuzzy_matches(&self.goodreads_rows, &self.storygraph_rows, 200),
            Target::Hardcover => find_fuzzy_matches(&self.hardcover_rows, &self.storygraph_rows, 200),
        };
        Ok(())
    }

    /// Start the read-only API fallback on a worker thread (Hardcover mode
    /// only, when enabled and a token is available). Never blocks.
    pub fn start_api_fallback(&mut self) {
        self.api_ran = false;
        self.api_resolutions.clear();
        self.api_warnings.clear();
        self.api_verdicts.clear();
        self.plan = Plan::default();
        self.write_summary = None;
        self.resolutions.clear();
        self.api_pending = false;
        self.api_rx = None;
        self.api_progress = None;
        if self.target == Target::Hardcover && self.api_enabled {
            let token = match &self.api_override {
                Some((token, _)) => Ok(token.clone()),
                None => crate::hardcover_api::load_api_token(),
            };
            match token {
                Ok(token) => {
                    let hc_rows = self.hardcover_rows.clone();
                    let sg_rows = self.storygraph_rows.clone();
                    let fuzzy = self.fuzzy_matches.clone();
                    let endpoint_override = self.api_override.as_ref().map(|(_, e)| e.clone());
                    let progress = Arc::new(WorkerProgress::default());
                    let progress_in_worker = Arc::clone(&progress);
                    let (tx, rx) = std::sync::mpsc::channel();
                    std::thread::spawn(move || {
                        let api = match &endpoint_override {
                            Some(endpoint) => HttpHardcoverApi::with_endpoint(token, endpoint),
                            None => HttpHardcoverApi::new(token),
                        };
                        let outcome = crate::resolve::resolve_with_progress(
                            &api,
                            &hc_rows,
                            &sg_rows,
                            &fuzzy,
                            &|done, total, reqs| {
                                progress_in_worker.done.store(done, Ordering::Relaxed);
                                progress_in_worker.total.store(total, Ordering::Relaxed);
                                progress_in_worker.requests.store(reqs, Ordering::Relaxed);
                            },
                        );
                        let _ = tx.send(outcome);
                    });
                    self.api_rx = Some(rx);
                    self.api_progress = Some(progress);
                    self.api_pending = true;
                }
                Err(e) => {
                    self.api_warnings.push(e);
                }
            }
        }
    }

    /// Resolve synchronously against the given API adapter (CLI path).
    pub fn resolve_now(&mut self, api: &dyn crate::hardcover_api::HardcoverApi) -> ResolveOutcome {
        let outcome = crate::resolve::resolve(api, &self.hardcover_rows, &self.storygraph_rows, &self.fuzzy_matches);
        self.apply_api_outcome(outcome.clone());
        outcome
    }

    /// Poll the API fallback worker; returns true when an outcome was applied.
    pub fn poll_api_result(&mut self) -> bool {
        if !self.api_pending {
            return false;
        }
        let Some(rx) = &self.api_rx else { return false };
        match rx.try_recv() {
            Ok(outcome) => {
                self.api_pending = false;
                self.api_rx = None;
                self.apply_api_outcome(outcome);
                true
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => false,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.api_pending = false;
                self.api_rx = None;
                self.api_warnings
                    .push("Hardcover API worker stopped unexpectedly; using CSV-only results".to_string());
                true
            }
        }
    }

    /// Store an API outcome and build the Plan from it.
    pub fn apply_api_outcome(&mut self, outcome: ResolveOutcome) {
        self.api_warnings = outcome.warnings;
        self.plan = Plan::build(&outcome.resolutions);
        self.api_resolutions = outcome.resolutions;
        self.api_ran = true;
    }

    /// Run-level gates for the plan: writes opt-out, dedup opt-out (adds are
    /// always allowed in the TUI; the CLI passes its own options).
    pub fn plan_options(&self) -> PlanOptions {
        PlanOptions {
            writes_enabled: self.writes_enabled,
            allow_deletes: self.dedup_enabled,
            allow_adds: true,
        }
    }

    /// API resolutions that need a review row: shelf hits, plus any resolution
    /// with a planned write action. Rows with fuzzy matches are excluded.
    pub fn api_review_items(&self) -> Vec<&ApiResolution> {
        let fuzzy_sgs: HashSet<usize> =
            self.fuzzy_matches.iter().map(|m| m.storygraph_index).collect();
        self.api_resolutions
            .iter()
            .filter(|r| {
                !fuzzy_sgs.contains(&r.sg_index)
                    && (r.kind == ResolutionKind::ShelfHit || !r.plan.is_empty())
            })
            .collect()
    }

    /// The API resolution for a given cleaned Storygraph row index, if any.
    pub fn api_resolution_for_sg(&self, sg_index: usize) -> Option<&ApiResolution> {
        self.api_resolutions.iter().find(|r| r.sg_index == sg_index)
    }

    /// The API resolution for the review item at the given virtual index
    /// (fuzzy match or API review item), if any.
    pub fn item_resolution_at(&self, index: usize) -> Option<&ApiResolution> {
        if index < self.fuzzy_matches.len() {
            let sg = self.fuzzy_matches[index].storygraph_index;
            self.api_resolution_for_sg(sg)
        } else {
            self.api_review_items()
                .get(index - self.fuzzy_matches.len())
                .copied()
        }
    }

    /// Total review items: fuzzy matches followed by API review items.
    pub fn review_total(&self) -> usize {
        self.fuzzy_matches.len() + self.api_review_items().len()
    }

    /// Set the verdict for the review item at a virtual index.
    pub fn set_resolution_at(&mut self, index: usize, resolution: DuplicateResolution) {
        if index < self.fuzzy_matches.len() {
            self.resolutions.insert(index, resolution);
        } else {
            self.api_verdicts
                .insert(index - self.fuzzy_matches.len(), resolution);
        }
    }

    /// The recommended verdict for the review item at a virtual index: the API
    /// suggestion when one exists, otherwise Skip (the CSV-only default).
    pub fn recommendation_at(&self, index: usize) -> DuplicateResolution {
        self.item_resolution_at(index)
            .map(|r| r.suggestion)
            .unwrap_or(DuplicateResolution::SkipStorygraph)
    }

    /// Compute the export skip list from the review verdicts: fuzzy matches
    /// skipped by verdict, plus API shelf hits skipped by verdict.
    pub fn compute_skip(&self) -> Vec<usize> {
        let mut sg_indices_to_skip: Vec<usize> = Vec::new();
        for (match_idx, fuzzy_match) in self.fuzzy_matches.iter().enumerate() {
            match self.resolutions.get(&match_idx) {
                Some(DuplicateResolution::SkipStorygraph) | None => {
                    sg_indices_to_skip.push(fuzzy_match.storygraph_index);
                }
                Some(DuplicateResolution::KeepBoth) => {}
            }
        }
        for (i, r) in self.api_review_items().iter().enumerate() {
            if r.kind != ResolutionKind::ShelfHit {
                continue;
            }
            let verdict = self
                .api_verdicts
                .get(&i)
                .copied()
                .unwrap_or(DuplicateResolution::SkipStorygraph);
            if verdict == DuplicateResolution::SkipStorygraph {
                sg_indices_to_skip.push(r.sg_index);
            }
        }
        sg_indices_to_skip
    }

    /// Build export rows from storygraph_rows, skipping the given cleaned-list
    /// indices. Respects the target mode and preserves raw record indices.
    pub fn find_missing_rows_filtered<F: Fn(usize) -> bool>(&self, keep: F) -> Vec<ExportRow> {
        match self.target {
            Target::Goodreads => {
                let filtered: Vec<StorygraphRow> = self.storygraph_rows.iter().enumerate()
                    .filter(|(idx, _)| keep(*idx))
                    .map(|(_, row)| row.clone())
                    .collect();
                find_missing_books(self.goodreads_rows.clone(), filtered)
            }
            Target::Hardcover => {
                let filtered: Vec<(usize, StorygraphRow)> = self.storygraph_rows.iter().enumerate()
                    .filter(|(idx, _)| keep(*idx))
                    .map(|(idx, row)| (self.storygraph_raw_indices[idx], row.clone()))
                    .collect();
                find_hardcover_missing_books(self.hardcover_rows.clone(), filtered)
            }
        }
    }

    /// Build the export from the pending skip list.
    pub fn export_with_skip(&mut self) {
        self.export_rows =
            self.find_missing_rows_filtered(|idx| !self.pending_skip.contains(&idx));
        self.output_file = Some(generate_output_filename_with_mode(self.target));
    }

    /// Save the current export rows to the output file.
    pub fn save_export(&self) -> Result<(), String> {
        let output_file = self.output_file.as_ref().ok_or("No output file specified")?;
        match self.target {
            Target::Goodreads => save_export(&self.export_rows, output_file),
            Target::Hardcover => {
                if let Some(ref storygraph_csv) = self.storygraph_csv {
                    let source_indices = selected_source_indices(&self.export_rows);
                    save_hardcover_export(storygraph_csv, &source_indices, output_file)
                } else {
                    Err("Storygraph CSV data not loaded".to_string())
                }
            }
        }
    }

    /// Build an API client from the test override or the env/.env token.
    pub fn make_api_client(&self) -> Option<HttpHardcoverApi> {
        let token = match &self.api_override {
            Some((t, _)) => t.clone(),
            None => crate::hardcover_api::load_api_token().ok()?,
        };
        Some(match &self.api_override {
            Some((_, e)) => HttpHardcoverApi::with_endpoint(token, e),
            None => HttpHardcoverApi::new(token),
        })
    }

    /// Confirm the plan: apply the selected writes on a worker thread (so the
    /// UI never freezes). Destructive deletes only ever run through this
    /// explicit confirmation. Without an API client or actions, finishes
    /// synchronously with an empty outcome.
    pub fn confirm_writes(&mut self) -> Option<WriteOutcome> {
        let opts = self.plan_options();
        self.writes_deselected = self.plan.deselected_count(&opts);
        let Some(api) = self.make_api_client() else {
            return Some(WriteOutcome::default());
        };
        if !self.plan.has_selected_actions(&opts) {
            return Some(WriteOutcome::default());
        }
        let progress = Arc::new(WorkerProgress::default());
        let current = Arc::new(Mutex::new(String::new()));
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = std::sync::mpsc::channel();
        let p = Arc::clone(&progress);
        let c = Arc::clone(&current);
        let x = Arc::clone(&cancel);
        let plan = self.plan.clone();
        std::thread::spawn(move || {
            let outcome = plan.apply_with_progress(
                &api,
                &opts,
                &|done, total, cur| {
                    p.done.store(done, Ordering::Relaxed);
                    p.total.store(total, Ordering::Relaxed);
                    *c.lock().unwrap() = cur.to_string();
                },
                &|| x.load(Ordering::Relaxed),
            );
            let _ = tx.send(outcome);
        });
        self.writes_rx = Some(rx);
        self.writes_progress = Some(progress);
        self.writes_current = Some(current);
        self.writes_cancel = Some(cancel);
        self.writes_pending = true;
        None
    }

    /// Poll the write worker; returns the outcome when it arrives.
    pub fn poll_writes_result(&mut self) -> Option<WriteOutcome> {
        if !self.writes_pending {
            return None;
        }
        let Some(rx) = &self.writes_rx else { return None };
        match rx.try_recv() {
            Ok(wo) => {
                self.writes_pending = false;
                self.writes_rx = None;
                Some(wo)
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.writes_pending = false;
                self.writes_rx = None;
                self.api_warnings
                    .push("Hardcover write worker stopped unexpectedly; no writes were applied".to_string());
                Some(WriteOutcome::default())
            }
        }
    }

    /// Cooperative cancel: the in-flight write finishes, the rest are skipped.
    pub fn cancel_writes(&mut self) {
        if let Some(c) = &self.writes_cancel {
            c.store(true, Ordering::Relaxed);
        }
    }

    /// Store the write outcome (summary + warnings) and add API-added rows to
    /// the export skip list.
    pub fn complete_writes(&mut self, wo: WriteOutcome) {
        let adds = wo.results.iter().filter(|r| r.ok && r.action.is_add()).count();
        self.write_summary = Some(format!(
            "Writes: {} applied ({} added via API), {} failed, {} skipped",
            wo.applied,
            adds,
            wo.failed,
            self.writes_deselected + wo.skipped
        ));
        let added = wo.added_sg_indices();
        self.api_warnings.extend(wo.warnings);
        self.pending_skip.extend(added);
        self.writes_progress = None;
        self.writes_current = None;
        self.writes_cancel = None;
    }

    /// Clear all run data (going back to file selection).
    pub fn reset(&mut self) {
        self.goodreads_rows.clear();
        self.hardcover_rows.clear();
        self.storygraph_rows.clear();
        self.storygraph_raw_indices.clear();
        self.storygraph_csv = None;
        self.fuzzy_matches.clear();
        self.api_resolutions.clear();
        self.api_warnings.clear();
        self.api_verdicts.clear();
        self.resolutions.clear();
        self.plan = Plan::default();
        self.write_summary = None;
        self.api_ran = false;
        self.api_pending = false;
        self.api_rx = None;
        self.api_progress = None;
        self.pending_skip.clear();
        self.export_rows.clear();
        self.output_file = None;
        self.writes_pending = false;
        self.writes_rx = None;
        self.writes_progress = None;
        self.writes_current = None;
        self.writes_cancel = None;
        self.writes_deselected = 0;
    }
}
