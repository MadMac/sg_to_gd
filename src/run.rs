//! The Run: one Sync pipeline behind a small interface — load the target and
//! Storygraph CSVs, fuzzy-match, resolve via the read-only API fallback (on a
//! worker thread in the TUI, synchronously in the CLI), apply review verdicts
//! to the export skip list, confirm and apply the Plan's writes, and export.
//! The TUI app state and the CLI mode are two adapters driving the same Run;
//! all fields are private — everything crosses this interface.

use crate::hardcover_api::{HardcoverApi, HttpHardcoverApi};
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
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc::Receiver};

/// Live progress of a background worker, shared with the main thread.
#[derive(Debug, Default)]
pub struct WorkerProgress {
    /// Rows resolved/applied so far
    pub done: AtomicUsize,
    /// Total rows to process
    pub total: AtomicUsize,
    /// API requests issued so far
    pub requests: AtomicU64,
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

/// Outcome of one worker poll.
enum Poll<T> {
    Pending,
    Ready(T),
    Disconnected,
}

/// One background worker: a pending flag, the result channel, and optional
/// live progress / in-flight label / cooperative-cancel flag. Both the API
/// fallback and the write application use this one shape.
struct Worker<T> {
    pending: bool,
    rx: Option<Receiver<T>>,
    progress: Option<Arc<WorkerProgress>>,
    current: Option<Arc<Mutex<String>>>,
    cancel: Option<Arc<AtomicBool>>,
}

impl<T> Default for Worker<T> {
    fn default() -> Self {
        Worker {
            pending: false,
            rx: None,
            progress: None,
            current: None,
            cancel: None,
        }
    }
}

impl<T> Worker<T> {
    fn poll(&mut self) -> Poll<T> {
        if !self.pending {
            return Poll::Pending;
        }
        let Some(rx) = &self.rx else { return Poll::Pending };
        match rx.try_recv() {
            Ok(v) => {
                self.pending = false;
                self.rx = None;
                Poll::Ready(v)
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => Poll::Pending,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.pending = false;
                self.rx = None;
                Poll::Disconnected
            }
        }
    }

    fn reset(&mut self) {
        self.pending = false;
        self.rx = None;
        self.progress = None;
        self.current = None;
        self.cancel = None;
    }
}

/// One run of the Sync pipeline. Owns all loaded rows, the API fallback
/// worker, the Plan and its verdicts, the write worker, and the export.
pub struct Run {
    target: Target,
    target_file: String,
    storygraph_file: String,

    // Loaded data
    goodreads_rows: Vec<GoodreadsRow>,
    hardcover_rows: Vec<HardcoverRow>,
    storygraph_rows: Vec<StorygraphRow>,
    /// Raw Storygraph record index for each entry in storygraph_rows
    storygraph_raw_indices: Vec<usize>,
    storygraph_csv: Option<StorygraphCsv>,
    fuzzy_matches: Vec<FuzzyMatch>,

    // API fallback worker + Plan + review verdicts
    api_worker: Worker<ResolveOutcome>,
    api_enabled: bool,
    api_ran: bool,
    api_resolutions: Vec<ApiResolution>,
    api_warnings: Vec<String>,
    resolutions: HashMap<usize, DuplicateResolution>,
    api_verdicts: HashMap<usize, DuplicateResolution>,
    plan: Plan,
    /// Test seam: (token, endpoint) used instead of env/.env + default endpoint.
    api_override: Option<(String, String)>,

    // Canonical-shelf run options + write worker
    dedup_enabled: bool,
    writes_enabled: bool,
    writes_worker: Worker<WriteOutcome>,
    writes_deselected: usize,
    write_summary: Option<String>,

    // Export
    pending_skip: Vec<usize>,
    export_rows: Vec<ExportRow>,
    output_file: Option<String>,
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
            api_worker: Worker::default(),
            api_enabled: true,
            api_ran: false,
            api_resolutions: Vec::new(),
            api_warnings: Vec::new(),
            resolutions: HashMap::new(),
            api_verdicts: HashMap::new(),
            plan: Plan::default(),
            api_override,
            dedup_enabled: true,
            writes_enabled: true,
            writes_worker: Worker::default(),
            writes_deselected: 0,
            write_summary: None,
            pending_skip: Vec::new(),
            export_rows: Vec::new(),
            output_file: None,
        }
    }

    // ----- accessors (the only way other modules read Run state) -----

    #[allow(dead_code)] // used by integration tests via the lib
    pub fn target(&self) -> Target {
        self.target
    }
    pub fn set_target(&mut self, target: Target) {
        self.target = target;
    }
    pub fn set_files(&mut self, target_file: String, storygraph_file: String) {
        self.target_file = target_file;
        self.storygraph_file = storygraph_file;
    }
    pub fn goodreads_rows(&self) -> &[GoodreadsRow] {
        &self.goodreads_rows
    }
    pub fn hardcover_rows(&self) -> &[HardcoverRow] {
        &self.hardcover_rows
    }
    pub fn storygraph_rows(&self) -> &[StorygraphRow] {
        &self.storygraph_rows
    }
    #[allow(dead_code)] // used by integration tests via the lib
    pub fn storygraph_raw_indices(&self) -> &[usize] {
        &self.storygraph_raw_indices
    }
    pub fn fuzzy_matches(&self) -> &[FuzzyMatch] {
        &self.fuzzy_matches
    }
    pub fn fuzzy_matches_mut(&mut self) -> &mut Vec<FuzzyMatch> {
        &mut self.fuzzy_matches
    }
    pub fn export_rows(&self) -> &[ExportRow] {
        &self.export_rows
    }
    pub fn export_rows_mut(&mut self) -> &mut Vec<ExportRow> {
        &mut self.export_rows
    }
    pub fn output_file(&self) -> Option<&str> {
        self.output_file.as_deref()
    }
    pub fn api_enabled(&self) -> bool {
        self.api_enabled
    }
    pub fn set_api_enabled(&mut self, enabled: bool) {
        self.api_enabled = enabled;
    }
    #[allow(dead_code)] // used by integration tests via the lib
    pub fn api_ran(&self) -> bool {
        self.api_ran
    }
    #[allow(dead_code)] // used by integration tests via the lib
    pub fn set_api_ran(&mut self, ran: bool) {
        self.api_ran = ran;
    }
    #[allow(dead_code)] // used by integration tests via the lib
    pub fn api_resolutions(&self) -> &[ApiResolution] {
        &self.api_resolutions
    }
    pub fn api_resolutions_mut(&mut self) -> &mut Vec<ApiResolution> {
        &mut self.api_resolutions
    }
    pub fn api_warnings(&self) -> &[String] {
        &self.api_warnings
    }
    #[allow(dead_code)] // used by integration tests via the lib
    pub fn resolutions(&self) -> &HashMap<usize, DuplicateResolution> {
        &self.resolutions
    }
    pub fn resolutions_mut(&mut self) -> &mut HashMap<usize, DuplicateResolution> {
        &mut self.resolutions
    }
    pub fn api_verdicts(&self) -> &HashMap<usize, DuplicateResolution> {
        &self.api_verdicts
    }
    pub fn api_verdicts_mut(&mut self) -> &mut HashMap<usize, DuplicateResolution> {
        &mut self.api_verdicts
    }
    /// Kept/skipped verdict counts across fuzzy and API review items.
    pub fn decided_counts(&self) -> (usize, usize) {
        let count = |m: &HashMap<usize, DuplicateResolution>, v: DuplicateResolution| {
            m.values().filter(|r| **r == v).count()
        };
        (
            count(&self.resolutions, DuplicateResolution::KeepBoth)
                + count(&self.api_verdicts, DuplicateResolution::KeepBoth),
            count(&self.resolutions, DuplicateResolution::SkipStorygraph)
                + count(&self.api_verdicts, DuplicateResolution::SkipStorygraph),
        )
    }
    pub fn plan(&self) -> &Plan {
        &self.plan
    }
    pub fn plan_mut(&mut self) -> &mut Plan {
        &mut self.plan
    }
    pub fn dedup_enabled(&self) -> bool {
        self.dedup_enabled
    }
    pub fn set_dedup_enabled(&mut self, enabled: bool) {
        self.dedup_enabled = enabled;
    }
    pub fn writes_enabled(&self) -> bool {
        self.writes_enabled
    }
    pub fn set_writes_enabled(&mut self, enabled: bool) {
        self.writes_enabled = enabled;
    }
    pub fn api_pending(&self) -> bool {
        self.api_worker.pending
    }
    #[allow(dead_code)] // used by integration tests via the lib
    pub fn writes_pending(&self) -> bool {
        self.writes_worker.pending
    }
    pub fn api_progress_snapshot(&self) -> (usize, usize, u64) {
        self.api_worker
            .progress
            .as_ref()
            .map(|p| p.snapshot())
            .unwrap_or((0, 0, 0))
    }
    pub fn writes_progress_snapshot(&self) -> (usize, usize) {
        self.writes_worker
            .progress
            .as_ref()
            .map(|p| p.snapshot())
            .map(|(d, t, _r)| (d, t))
            .unwrap_or((0, 0))
    }
    pub fn writes_current_snapshot(&self) -> String {
        self.writes_worker
            .current
            .as_ref()
            .map(|c| c.lock().unwrap().clone())
            .unwrap_or_default()
    }
    pub fn write_summary(&self) -> Option<&str> {
        self.write_summary.as_deref()
    }
    #[allow(dead_code)] // used by integration tests via the lib
    pub fn api_override(&self) -> Option<&(String, String)> {
        self.api_override.as_ref()
    }
    #[allow(dead_code)] // used by integration tests via the lib
    pub fn set_api_override(&mut self, override_: Option<(String, String)>) {
        self.api_override = override_;
    }

    // ----- test seams -----

    /// Set the API resolutions and rebuild the Plan from them (test seam).
    pub fn set_api_resolutions(&mut self, resolutions: Vec<ApiResolution>) {
        self.plan = Plan::build(&resolutions);
        self.api_resolutions = resolutions;
        self.api_ran = true;
    }
    #[allow(dead_code)] // used by integration tests via the lib
    pub fn set_goodreads_rows_for_test(&mut self, rows: Vec<GoodreadsRow>) {
        self.goodreads_rows = rows;
    }
    #[allow(dead_code)] // used by integration tests via the lib
    pub fn set_hardcover_rows_for_test(&mut self, rows: Vec<HardcoverRow>) {
        self.hardcover_rows = rows;
    }
    #[allow(dead_code)] // used by integration tests via the lib
    pub fn set_storygraph_rows_for_test(&mut self, rows: Vec<StorygraphRow>) {
        self.storygraph_rows = rows;
    }
    #[allow(dead_code)] // used by integration tests via the lib
    pub fn set_storygraph_raw_indices_for_test(&mut self, indices: Vec<usize>) {
        self.storygraph_raw_indices = indices;
    }
    #[allow(dead_code)] // used by integration tests via the lib
    pub fn set_api_pending_for_test(&mut self, pending: bool) {
        self.api_worker.pending = pending;
    }
    /// Install a result channel on the API worker and mark it pending (test seam).
    #[allow(dead_code)] // used by integration tests via the lib
    pub fn set_api_worker_channel_for_test(&mut self, rx: Receiver<ResolveOutcome>) {
        self.api_worker.rx = Some(rx);
        self.api_worker.pending = true;
    }
    #[allow(dead_code)] // used by integration tests via the lib
    pub fn set_writes_pending_for_test(&mut self, pending: bool) {
        self.writes_worker.pending = pending;
    }
    /// Install a cooperative-cancel flag on the write worker (test seam).
    #[allow(dead_code)] // used by integration tests via the lib
    pub fn set_writes_cancel_for_test(&mut self, cancel: Arc<AtomicBool>) {
        self.writes_worker.cancel = Some(cancel);
    }
    /// Whether the write worker's cancel flag is set (test seam).
    #[allow(dead_code)] // used by integration tests via the lib
    pub fn writes_cancelled_for_test(&self) -> bool {
        self.writes_worker
            .cancel
            .as_ref()
            .map(|c| c.load(Ordering::Relaxed))
            .unwrap_or(false)
    }

    // ----- pipeline -----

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
        self.api_worker.reset();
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
                    self.api_worker.rx = Some(rx);
                    self.api_worker.progress = Some(progress);
                    self.api_worker.pending = true;
                }
                Err(e) => {
                    self.api_warnings.push(e);
                }
            }
        }
    }

    /// Resolve synchronously against the given API adapter (CLI path).
    pub fn resolve_now(&mut self, api: &dyn HardcoverApi) -> ResolveOutcome {
        let outcome =
            crate::resolve::resolve(api, &self.hardcover_rows, &self.storygraph_rows, &self.fuzzy_matches);
        self.apply_api_outcome(outcome.clone());
        outcome
    }

    /// Poll the API fallback worker; returns true when an outcome arrived
    /// (applied, or the worker died and a CSV-only warning was recorded).
    pub fn poll_api_result(&mut self) -> bool {
        match self.api_worker.poll() {
            Poll::Ready(outcome) => {
                self.apply_api_outcome(outcome);
                true
            }
            Poll::Disconnected => {
                self.api_warnings
                    .push("Hardcover API worker stopped unexpectedly; using CSV-only results".to_string());
                true
            }
            Poll::Pending => false,
        }
    }

    /// Store an API outcome and build the Plan from it.
    fn apply_api_outcome(&mut self, outcome: ResolveOutcome) {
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

    /// Apply the review verdicts: compute the export skip list (fuzzy matches
    /// skipped by verdict, plus API shelf hits skipped by verdict) and store
    /// it as the run's pending skip list. The single place skip indices are
    /// composed.
    pub fn apply_verdicts(&mut self) {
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
        self.pending_skip = sg_indices_to_skip;
    }

    /// Add indices to the pending export skip list (API shelf hits from the
    /// CLI resolution, successfully added rows after writes).
    pub fn extend_skip(&mut self, indices: impl IntoIterator<Item = usize>) {
        self.pending_skip.extend(indices);
    }

    /// Build export rows from storygraph_rows, skipping the pending skip list.
    /// Respects the target mode and preserves raw record indices.
    fn build_export_rows(&self) -> Vec<ExportRow> {
        match self.target {
            Target::Goodreads => {
                let filtered: Vec<StorygraphRow> = self.storygraph_rows.iter().enumerate()
                    .filter(|(idx, _)| !self.pending_skip.contains(idx))
                    .map(|(_, row)| row.clone())
                    .collect();
                find_missing_books(self.goodreads_rows.clone(), filtered)
            }
            Target::Hardcover => {
                let filtered: Vec<(usize, StorygraphRow)> = self.storygraph_rows.iter().enumerate()
                    .filter(|(idx, _)| !self.pending_skip.contains(idx))
                    .map(|(idx, row)| (self.storygraph_raw_indices[idx], row.clone()))
                    .collect();
                find_hardcover_missing_books(self.hardcover_rows.clone(), filtered)
            }
        }
    }

    /// Build the export rows from the pending skip list and pick the output
    /// filename (no save — the TUI lets the user review before saving).
    pub fn build_export(&mut self) {
        self.export_rows = self.build_export_rows();
        self.output_file = Some(generate_output_filename_with_mode(self.target));
    }

    /// Export: build the export rows from the pending skip list, pick the
    /// output filename, and save. Returns the number of exported rows.
    pub fn export(&mut self) -> Result<usize, String> {
        self.build_export();
        self.save_export()?;
        Ok(self.export_rows.len())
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
        self.writes_worker.rx = Some(rx);
        self.writes_worker.progress = Some(progress);
        self.writes_worker.current = Some(current);
        self.writes_worker.cancel = Some(cancel);
        self.writes_worker.pending = true;
        None
    }

    /// Poll the write worker; returns the outcome when it arrives.
    pub fn poll_writes_result(&mut self) -> Option<WriteOutcome> {
        match self.writes_worker.poll() {
            Poll::Ready(wo) => Some(wo),
            Poll::Disconnected => {
                self.api_warnings
                    .push("Hardcover write worker stopped unexpectedly; no writes were applied".to_string());
                Some(WriteOutcome::default())
            }
            Poll::Pending => None,
        }
    }

    /// Cooperative cancel: the in-flight write finishes, the rest are skipped.
    pub fn cancel_writes(&mut self) {
        if let Some(c) = &self.writes_worker.cancel {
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
        self.extend_skip(added);
        self.writes_worker.progress = None;
        self.writes_worker.current = None;
        self.writes_worker.cancel = None;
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
        self.api_worker.reset();
        self.pending_skip.clear();
        self.export_rows.clear();
        self.output_file = None;
        self.writes_worker.reset();
        self.writes_deselected = 0;
    }
}
