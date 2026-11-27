use crate::resolve::{ApiResolution, PlanAction, PlanKind, ResolutionKind};

/// Key into `App::plan_verdicts`: which Storygraph row and which of its planned
/// write actions the verdict applies to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PlanKey {
    pub sg_index: usize,
    pub action_idx: usize,
}
use crate::utils::{ExportRow, FuzzyMatch, GoodreadsRow, HardcoverRow, StorygraphRow, StorygraphCsv, Target, DuplicateResolution, get_csv_files_in_directory, find_missing_books, find_hardcover_missing_books, find_fuzzy_matches, generate_output_filename_with_mode, get_goodreads_rows, get_hardcover_rows, get_storygraph_rows_with_indices, save_export, save_hardcover_export, selected_source_indices, validate_file};
use std::collections::{HashMap, HashSet};
use ratatui::widgets::ListState;
use std::fs;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

/// Live progress of the background API fallback, shared with the worker thread.
#[derive(Debug, Default)]
pub struct ApiProgress {
    /// Storygraph rows resolved so far
    pub done: AtomicUsize,
    /// Total rows to resolve (ISBN misses)
    pub total: AtomicUsize,
    /// API requests issued so far
    pub requests: AtomicU64,
}

impl ApiProgress {
    pub fn snapshot(&self) -> (usize, usize, u64) {
        (
            self.done.load(Ordering::Relaxed),
            self.total.load(Ordering::Relaxed),
            self.requests.load(Ordering::Relaxed),
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum AppStatus {
    Idle,
    LoadingGoodreads,
    LoadingStorygraph,
    ResolvingApi,
    /// Planned writes are being applied on a worker thread.
    ApplyingWrites,
    Complete,
    Error(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Screen {
    ModeSelection,
    FileSelection,
    Results,
    DuplicateReview,
    /// "What will happen" confirmation: lists every selected planned write with
    /// its consequence; nothing is applied until confirmed here.
    PlanPreview,
    /// Progress screen while the confirmed writes are applied in the background.
    ApplyingWrites,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ActiveSelection {
    TargetFile,
    StorygraphFile,
}

pub struct App {
    pub running: bool,
    pub screen: Screen,
    pub status: AppStatus,
    pub progress: u8,
    pub message: String,
    
    // Mode selection
    pub target: Target,
    pub mode_list_state: ListState,
    
    // File selection
    pub target_file: Option<String>,
    pub storygraph_file: Option<String>,
    pub csv_files: Vec<String>,
    pub file_list_state: ListState,
    pub active_selection: ActiveSelection,
    
    // Processing
    pub goodreads_rows: Vec<GoodreadsRow>,
    pub hardcover_rows: Vec<HardcoverRow>,
    pub storygraph_rows: Vec<StorygraphRow>,
    /// Raw Storygraph record index for each entry in storygraph_rows
    /// (position in the unfiltered CSV, matching StorygraphCsv::records)
    pub storygraph_raw_indices: Vec<usize>,
    pub storygraph_csv: Option<StorygraphCsv>,
    
    // Results
    pub export_rows: Vec<ExportRow>,
    pub output_file: Option<String>,
    pub results_list_state: ListState,
    
    // Duplicate review
    pub fuzzy_matches: Vec<FuzzyMatch>,
    pub current_match_index: usize,
    pub resolutions: HashMap<usize, DuplicateResolution>,

    // Hardcover API fallback (read-only). Review items are fuzzy matches followed
    // by API shelf-hit items; current_match_index indexes that combined list.
    pub api_enabled: bool,
    pub api_ran: bool,
    pub api_resolutions: Vec<ApiResolution>,
    pub api_warnings: Vec<String>,
    /// Verdicts for API shelf-hit review items, keyed by their index in the
    /// shelf-hit list (virtual review index minus fuzzy_matches.len()).
    pub api_verdicts: HashMap<usize, DuplicateResolution>,
    /// Write-plan toggles keyed by PlanKey; absent = default (switches selected,
    /// deletes unselected).
    pub plan_verdicts: HashMap<PlanKey, bool>,
    /// One-line summary of the applied writes, shown in the status bar.
    pub write_summary: Option<String>,
    /// Test seam: (token, endpoint) used instead of env/.env + default endpoint.
    pub api_override: Option<(String, String)>,
    /// The API fallback runs on a worker thread; the UI polls this channel so
    /// slow HTTP calls never block rendering.
    pub api_pending: bool,
    pub api_rx: Option<std::sync::mpsc::Receiver<crate::resolve::ResolveOutcome>>,
    /// Live progress numbers for the status bar while the worker runs.
    pub api_progress: Option<Arc<ApiProgress>>,

    // Canonical-shelf run options (TUI). Dedup deletes are default-on with an
    // opt-out; all writes are default-on with an opt-out.
    /// Global opt-out for the destructive duplicate-entry deletions.
    pub dedup_enabled: bool,
    /// Global opt-out for all API writes (edition switch / dedup / add).
    pub writes_enabled: bool,
    /// `?` help overlay visibility.
    pub show_help: bool,
    /// Export skip list computed when leaving the review; consumed when the
    /// plan preview is confirmed (or immediately when there is nothing to show).
    pub pending_skip: Vec<usize>,
    /// Vertical scroll offset of the plan-preview list (↑/↓ on that screen).
    pub preview_scroll: u16,

    // Write-application worker (mirrors the read-only API fallback pattern):
    // confirming the preview spawns a thread that applies the selected writes
    // sequentially; the main loop polls the channel so rendering never blocks.
    pub writes_pending: bool,
    pub writes_rx: Option<std::sync::mpsc::Receiver<crate::resolve::WriteOutcome>>,
    /// Live progress counters for the ApplyingWrites screen (done/total).
    pub writes_progress: Option<Arc<ApiProgress>>,
    /// Short description of the action currently in flight.
    pub writes_current: Option<Arc<Mutex<String>>>,
    /// Cooperative cancel: the in-flight write finishes, the rest are skipped.
    pub writes_cancel: Option<Arc<AtomicBool>>,
    /// Deselect count computed when the preview was confirmed (for the summary).
    pub writes_deselected: usize,
}

impl Default for App {
    fn default() -> Self {
        let mut file_list_state = ListState::default();
        file_list_state.select(Some(0));
        
        let mut results_list_state = ListState::default();
        results_list_state.select(Some(0));
        
        let mut mode_list_state = ListState::default();
        mode_list_state.select(Some(0));
        
        App {
            running: true,
            screen: Screen::ModeSelection,
            status: AppStatus::Idle,
            progress: 0,
            message: String::new(),
            target: Target::Goodreads,
            mode_list_state,
            target_file: None,
            storygraph_file: None,
            csv_files: Vec::new(),
            file_list_state,
            active_selection: ActiveSelection::StorygraphFile,
            goodreads_rows: Vec::new(),
            hardcover_rows: Vec::new(),
            storygraph_rows: Vec::new(),
            storygraph_raw_indices: Vec::new(),
            storygraph_csv: None,
            export_rows: Vec::new(),
            output_file: None,
            results_list_state,
            fuzzy_matches: Vec::new(),
            current_match_index: 0,
            resolutions: HashMap::new(),
            api_enabled: true,
            api_ran: false,
            api_resolutions: Vec::new(),
            api_warnings: Vec::new(),
            api_verdicts: HashMap::new(),
            plan_verdicts: HashMap::new(),
            write_summary: None,
            api_override: None,
            api_pending: false,
            api_rx: None,
            api_progress: None,
            dedup_enabled: true,
            writes_enabled: true,
            show_help: false,
            pending_skip: Vec::new(),
            preview_scroll: 0,
            writes_pending: false,
            writes_rx: None,
            writes_progress: None,
            writes_current: None,
            writes_cancel: None,
            writes_deselected: 0,
        }
    }
}

impl App {
    pub fn new() -> Self {
        let mut app = App::default();
        app.load_csv_files();
        app
    }
    
    pub fn load_csv_files(&mut self) {
        self.csv_files = get_csv_files_in_directory(".");
        if !self.csv_files.is_empty() {
            self.file_list_state.select(Some(0));
        }
    }
    
    pub fn select_file(&mut self) {
        if let Some(selected) = self.file_list_state.selected() {
            if selected < self.csv_files.len() {
                match self.active_selection {
                    ActiveSelection::TargetFile => {
                        self.target_file = Some(self.csv_files[selected].clone());
                    }
                    ActiveSelection::StorygraphFile => {
                        self.storygraph_file = Some(self.csv_files[selected].clone());
                    }
                }
            }
        }
    }
    
    pub fn move_selection_down(&mut self) {
        match self.screen {
            Screen::FileSelection => {
                if let Some(selected) = self.file_list_state.selected() {
                    let new_selection = selected.saturating_add(1).min(self.csv_files.len().saturating_sub(1));
                    self.file_list_state.select(Some(new_selection));
                } else if !self.csv_files.is_empty() {
                    self.file_list_state.select(Some(0));
                }
            }
            Screen::Results => {
                if let Some(selected) = self.results_list_state.selected() {
                    let new_selection = selected.saturating_add(1).min(self.export_rows.len().saturating_sub(1));
                    self.results_list_state.select(Some(new_selection));
                } else if !self.export_rows.is_empty() {
                    self.results_list_state.select(Some(0));
                }
            }
            _ => {}
        }
    }
    
    pub fn move_selection_up(&mut self) {
        match self.screen {
            Screen::FileSelection => {
                if let Some(selected) = self.file_list_state.selected() {
                    let new_selection = selected.saturating_sub(1);
                    self.file_list_state.select(Some(new_selection));
                }
            }
            Screen::Results => {
                if let Some(selected) = self.results_list_state.selected() {
                    let new_selection = selected.saturating_sub(1);
                    self.results_list_state.select(Some(new_selection));
                }
            }
            _ => {}
        }
    }
    
    pub fn move_mode_selection_down(&mut self) {
        if let Some(selected) = self.mode_list_state.selected() {
            let new_selection = selected.saturating_add(1).min(1); // Only 2 modes: 0 and 1
            self.mode_list_state.select(Some(new_selection));
        } else {
            self.mode_list_state.select(Some(0));
        }
    }
    
    pub fn move_mode_selection_up(&mut self) {
        if let Some(selected) = self.mode_list_state.selected() {
            let new_selection = selected.saturating_sub(1);
            self.mode_list_state.select(Some(new_selection));
        }
    }
    
    pub fn select_mode(&mut self) {
        if let Some(selected) = self.mode_list_state.selected() {
            self.target = match selected {
                0 => Target::Goodreads,
                1 => Target::Hardcover,
                _ => Target::Goodreads,
            };
            self.screen = Screen::FileSelection;
            self.load_csv_files();
        }
    }
    
    pub fn switch_active_selection(&mut self) {
        self.active_selection = match self.active_selection {
            ActiveSelection::TargetFile => ActiveSelection::StorygraphFile,
            ActiveSelection::StorygraphFile => ActiveSelection::TargetFile,
        };
    }
    
    pub fn toggle_book_selection(&mut self) {
        if let Some(selected) = self.results_list_state.selected() {
            if selected < self.export_rows.len() {
                self.export_rows[selected].selected = !self.export_rows[selected].selected;
            }
        }
    }
    
    pub fn process_files(&mut self) -> Result<(), String> {
        if self.api_pending {
            return Ok(()); // API fallback still running; poll_api_result will finish
        }
        let target_file = self.target_file.as_ref().ok_or("No target file selected")?;
        let sg_file = self.storygraph_file.as_ref().ok_or("No Storygraph file selected")?;
        
        self.status = AppStatus::LoadingGoodreads;
        self.progress = 0;
        
        // Load and validate target file based on mode
        let target_contents = fs::read_to_string(target_file)
            .map_err(|e| format!("Failed to read target file: {}", e))?;
        
        // Validate target file has required columns
        validate_file(self.target, &target_contents)?;
        
        match self.target {
            Target::Goodreads => {
                self.goodreads_rows = get_goodreads_rows(&target_contents);
            }
            Target::Hardcover => {
                self.hardcover_rows = get_hardcover_rows(&target_contents);
            }
        }
        
        self.progress = 50;
        self.status = AppStatus::LoadingStorygraph;
        
        // Load Storygraph file, keeping raw record indices for export
        let storygraph_contents = fs::read_to_string(sg_file)
            .map_err(|e| format!("Failed to read Storygraph file: {}", e))?;
        
        let indexed_sg_rows = get_storygraph_rows_with_indices(&storygraph_contents);
        self.storygraph_raw_indices = indexed_sg_rows.iter().map(|(idx, _)| *idx).collect();
        self.storygraph_rows = indexed_sg_rows.into_iter().map(|(_, row)| row).collect();
        
        // Also parse as StringRecords for Hardcover mode
        if let Target::Hardcover = self.target {
            self.storygraph_csv = Some(StorygraphCsv::from_string(&storygraph_contents)?);
        }
        
        self.progress = 75;
        
        // Find fuzzy matches based on mode
        self.fuzzy_matches = match self.target {
            Target::Goodreads => find_fuzzy_matches(&self.goodreads_rows, &self.storygraph_rows, 200),
            Target::Hardcover => find_fuzzy_matches(&self.hardcover_rows, &self.storygraph_rows, 200),
        };

        // Hardcover API fallback (read-only) runs on a worker thread so slow
        // HTTP calls never block the UI; poll_api_result applies the outcome.
        self.start_api_fallback();

        if self.api_pending {
            self.status = AppStatus::ResolvingApi;
            self.message = "Resolving ISBNs via the Hardcover API...".to_string();
            return Ok(());
        }
        self.finish_processing();

        Ok(())
    }

    /// Decide the next screen once CSV matching (and any API fallback) is done.
    fn finish_processing(&mut self) {
        self.progress = 100;
        if !self.fuzzy_matches.is_empty() || !self.api_review_items().is_empty() {
            self.current_match_index = 0;
            self.status = AppStatus::Complete;
            self.screen = Screen::DuplicateReview;
        } else {
            self.export_rows = self.find_missing_rows_filtered(|_| true);
            self.output_file = Some(generate_output_filename_with_mode(self.target));
            self.status = AppStatus::Complete;
            self.screen = Screen::Results;
        }
    }

    /// Start the read-only API fallback on a worker thread (Hardcover mode only,
    /// when enabled and a token is available). Never blocks: poll_api_result
    /// applies the outcome when it arrives.
    pub fn start_api_fallback(&mut self) {
        self.api_ran = false;
        self.api_resolutions.clear();
        self.api_warnings.clear();
        self.api_verdicts.clear();
        self.plan_verdicts.clear();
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
                    let progress = Arc::new(ApiProgress::default());
                    let progress_in_worker = Arc::clone(&progress);
                    let (tx, rx) = std::sync::mpsc::channel();
                    std::thread::spawn(move || {
                        let api = match &endpoint_override {
                            Some(endpoint) => crate::hardcover_api::HttpHardcoverApi::with_endpoint(token, endpoint),
                            None => crate::hardcover_api::HttpHardcoverApi::new(token),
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

    /// Poll the API fallback worker; when the outcome arrives, apply it and
    /// advance the screen (or refresh the review if already reviewing).
    pub fn poll_api_result(&mut self) {
        if !self.api_pending {
            return;
        }
        let Some(rx) = &self.api_rx else { return };
        match rx.try_recv() {
            Ok(outcome) => {
                self.api_pending = false;
                self.api_rx = None;
                self.apply_api_outcome(outcome);
                if self.screen == Screen::DuplicateReview {
                    self.current_match_index = 0;
                } else {
                    self.finish_processing();
                }
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.api_pending = false;
                self.api_rx = None;
                self.api_warnings
                    .push("Hardcover API worker stopped unexpectedly; using CSV-only results".to_string());
                if self.screen != Screen::DuplicateReview {
                    self.finish_processing();
                }
            }
        }
    }

    /// Store an API outcome and pre-seed review suggestions from it.
    fn apply_api_outcome(&mut self, outcome: crate::resolve::ResolveOutcome) {
        self.api_warnings = outcome.warnings;
        self.api_resolutions = outcome.resolutions;
        self.api_ran = true;
        // Pre-seed fuzzy match resolutions from API suggestions
        for (mi, m) in self.fuzzy_matches.iter().enumerate() {
            if let Some(r) = self
                .api_resolutions
                .iter()
                .find(|r| r.sg_index == m.storygraph_index)
            {
                self.resolutions.insert(mi, r.suggestion);
            }
        }
        // Pre-seed API review items with their suggestion
        let suggestions: Vec<DuplicateResolution> =
            self.api_review_items().into_iter().map(|r| r.suggestion).collect();
        for (i, s) in suggestions.into_iter().enumerate() {
            self.api_verdicts.insert(i, s);
        }
    }

    /// Global opt-out for the destructive duplicate-entry deletions (default on).
    pub fn toggle_dedup(&mut self) {
        self.dedup_enabled = !self.dedup_enabled;
    }

    /// Global opt-out for all API writes (default on).
    pub fn toggle_writes(&mut self) {
        self.writes_enabled = !self.writes_enabled;
    }

    /// `?` help overlay.
    pub fn toggle_help(&mut self) {
        self.show_help = !self.show_help;
    }

    /// Toggle the read-only Hardcover API fallback for this run. On the review
    /// screen the resolution is re-run (or cleared) in the background.
    pub fn toggle_api_fallback(&mut self) {
        self.api_enabled = !self.api_enabled;
        if self.screen == Screen::DuplicateReview {
            self.current_match_index = 0;
            self.start_api_fallback();
            if !self.api_pending {
                // fallback disabled or no token: back to pure CSV review
                self.api_resolutions.clear();
                self.api_warnings.clear();
                self.api_verdicts.clear();
                self.resolutions.clear();
            }
        }
    }

    /// API resolutions that need a review row: shelf hits, plus any resolution
    /// with a planned write action (e.g. an add on a catalog hit). Rows with
    /// fuzzy matches are excluded (they appear as fuzzy review items).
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

    /// The API resolution for the review item at the current virtual index
    /// (fuzzy match or shelf-hit item), if any.
    pub fn current_item_resolution(&self) -> Option<&ApiResolution> {
        if self.current_match_index < self.fuzzy_matches.len() {
            let sg = self.fuzzy_matches[self.current_match_index].storygraph_index;
            self.api_resolution_for_sg(sg)
        } else {
            self.api_review_items()
                .get(self.current_match_index - self.fuzzy_matches.len())
                .copied()
        }
    }

    /// Whether a planned write action is selected (default: switches yes, deletes no).
    pub fn plan_action_selected(&self, sg_index: usize, action_idx: usize, action: &PlanAction) -> bool {
        self.plan_verdicts
            .get(&PlanKey { sg_index, action_idx })
            .copied()
            .unwrap_or_else(|| action.default_selected())
    }

    /// Toggle all plan actions of the current review item of the given kind
    /// (switch / delete / add).
    pub fn toggle_plan_actions(&mut self, kind: PlanKind) {
        let Some(r) = self.current_item_resolution() else { return };
        let sg_index = r.sg_index;
        let plan: Vec<(PlanKind, bool)> = r
            .plan
            .iter()
            .map(|a| (a.kind(), a.default_selected()))
            .collect();
        for (j, (k, def)) in plan.into_iter().enumerate() {
            if k == kind {
                let key = PlanKey { sg_index, action_idx: j };
                let cur = self.plan_verdicts.get(&key).copied().unwrap_or(def);
                self.plan_verdicts.insert(key, !cur);
            }
        }
    }

    /// Build an API client from the test override or the env/.env token.
    fn make_api_client(&self) -> Option<crate::hardcover_api::HttpHardcoverApi> {
        let token = match &self.api_override {
            Some((t, _)) => t.clone(),
            None => crate::hardcover_api::load_api_token().ok()?,
        };
        Some(match &self.api_override {
            Some((_, e)) => crate::hardcover_api::HttpHardcoverApi::with_endpoint(token, e),
            None => crate::hardcover_api::HttpHardcoverApi::new(token),
        })
    }

    /// Total review items: fuzzy matches followed by API review items.
    pub fn review_total(&self) -> usize {
        self.fuzzy_matches.len() + self.api_review_items().len()
    }
    
    /// Build export rows from storygraph_rows, skipping the given cleaned-list
    /// indices. Respects the current target mode and preserves raw record
    /// indices in source_index for Hardcover exports.
    fn find_missing_rows_filtered<F: Fn(usize) -> bool>(&self, keep: F) -> Vec<ExportRow> {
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
    
    pub fn save_results(&mut self) -> Result<(), String> {
        let output_file = self.output_file.as_ref().ok_or("No output file specified")?;
        
        match self.target {
            Target::Goodreads => {
                save_export(&self.export_rows, output_file)?;
            }
            Target::Hardcover => {
                if let Some(ref storygraph_csv) = self.storygraph_csv {
                    let source_indices = selected_source_indices(&self.export_rows);
                    save_hardcover_export(storygraph_csv, &source_indices, output_file)?;
                } else {
                    return Err("Storygraph CSV data not loaded".to_string());
                }
            }
        }
        
        self.message = format!("Saved to {}", output_file);
        self.status = AppStatus::Complete;
        
        Ok(())
    }
    
    pub fn set_error(&mut self, message: String) {
        self.status = AppStatus::Error(message.clone());
        self.message = message;
        self.screen = Screen::Error;
    }
    
    pub fn clear_error(&mut self) {
        self.status = AppStatus::Idle;
        self.message = String::new();
        self.screen = Screen::FileSelection;
    }
    
    pub fn go_back(&mut self) {
        if self.screen == Screen::FileSelection {
            // Going back to mode selection
            self.screen = Screen::ModeSelection;
            self.target_file = None;
            self.storygraph_file = None;
            self.goodreads_rows.clear();
            self.hardcover_rows.clear();
            self.storygraph_rows.clear();
            self.storygraph_raw_indices.clear();
            self.storygraph_csv = None;
            self.api_resolutions.clear();
            self.api_warnings.clear();
            self.api_verdicts.clear();
            self.plan_verdicts.clear();
            self.write_summary = None;
            self.api_ran = false;
            self.api_pending = false;
            self.api_rx = None;
            self.api_progress = None;
            self.show_help = false;
            self.pending_skip.clear();
            self.preview_scroll = 0;
            self.writes_pending = false;
            self.writes_rx = None;
            self.writes_progress = None;
            self.writes_current = None;
            self.writes_cancel = None;
            self.writes_deselected = 0;
        } else {
            self.screen = Screen::FileSelection;
        }
        self.status = AppStatus::Idle;
        self.progress = 0;
    }
    
    pub fn next_match(&mut self) {
        if self.current_match_index + 1 < self.review_total() {
            self.current_match_index += 1;
        }
    }

    pub fn previous_match(&mut self) {
        if self.current_match_index > 0 {
            self.current_match_index -= 1;
        }
    }

    /// Set the verdict for the review item at a virtual index (fuzzy matches
    /// first, then API shelf-hit items).
    pub fn set_resolution_at(&mut self, index: usize, resolution: DuplicateResolution) {
        if index < self.fuzzy_matches.len() {
            self.resolutions.insert(index, resolution);
        } else {
            self.api_verdicts
                .insert(index - self.fuzzy_matches.len(), resolution);
        }
    }

    pub fn set_resolution(&mut self, resolution: DuplicateResolution) {
        self.set_resolution_at(self.current_match_index, resolution);
    }

    /// The recommended verdict for the review item at a virtual index: the API
    /// suggestion when one exists, otherwise Skip (the CSV-only default for
    /// fuzzy matches). One per-book decision drives both the export verdict and
    /// the planned writes — there is no hidden verdict gate.
    pub fn recommendation_at(&self, index: usize) -> DuplicateResolution {
        if index < self.fuzzy_matches.len() {
            let sg = self.fuzzy_matches[index].storygraph_index;
            self.api_resolution_for_sg(sg)
                .map(|r| r.suggestion)
                .unwrap_or(DuplicateResolution::SkipStorygraph)
        } else {
            self.api_review_items()
                .get(index - self.fuzzy_matches.len())
                .map(|r| r.suggestion)
                .unwrap_or(DuplicateResolution::SkipStorygraph)
        }
    }

    /// Accept the recommendation for the current book and advance.
    pub fn accept_current(&mut self) {
        let rec = self.recommendation_at(self.current_match_index);
        self.set_resolution_at(self.current_match_index, rec);
        if self.current_match_index + 1 < self.review_total() {
            self.next_match();
        } else {
            // If this was the last match, automatically continue
            self.apply_resolutions_and_continue();
        }
    }

    pub fn skip_current(&mut self) {
        self.set_resolution(DuplicateResolution::SkipStorygraph);
        if self.current_match_index + 1 < self.review_total() {
            self.next_match();
        } else {
            // If this was the last match, automatically continue
            self.apply_resolutions_and_continue();
        }
    }

    /// Bulk action: accept the recommendation for every book.
    pub fn accept_all_recommendations(&mut self) {
        for i in 0..self.review_total() {
            let rec = self.recommendation_at(i);
            self.set_resolution_at(i, rec);
        }
        self.apply_resolutions_and_continue();
    }

    pub fn skip_all(&mut self) {
        for i in 0..self.review_total() {
            self.set_resolution_at(i, DuplicateResolution::SkipStorygraph);
        }
        self.apply_resolutions_and_continue();
    }

    /// Every planned write action that is selected and enabled (the same set
    /// `plan_confirmed_writes` turns into worker actions): deletes require
    /// `dedup_enabled`, all writes require `writes_enabled`.
    pub fn selected_planned_actions(&self) -> Vec<(&ApiResolution, usize, &PlanAction)> {
        if self.target != Target::Hardcover || !self.api_ran || !self.writes_enabled {
            return Vec::new();
        }
        let mut out = Vec::new();
        for r in &self.api_resolutions {
            for (j, a) in r.plan.iter().enumerate() {
                if a.is_delete() && !self.dedup_enabled {
                    continue;
                }
                if self.plan_action_selected(r.sg_index, j, a) {
                    out.push((r, j, a));
                }
            }
        }
        out
    }

    /// True when at least one planned write action is selected and enabled —
    /// only then does the run stop at the plan-preview screen for explicit
    /// confirmation before anything is applied.
    pub fn has_selected_planned_actions(&self) -> bool {
        !self.selected_planned_actions().is_empty()
    }

    /// Leave the review: compute the export skip list, then either show the
    /// plan preview (writes are selected) or finish straight to results.
    pub fn apply_resolutions_and_continue(&mut self) {
        let mut sg_indices_to_skip: Vec<usize> = Vec::new();

        for (match_idx, fuzzy_match) in self.fuzzy_matches.iter().enumerate() {
            if let Some(resolution) = self.resolutions.get(&match_idx) {
                match resolution {
                    DuplicateResolution::SkipStorygraph => {
                        sg_indices_to_skip.push(fuzzy_match.storygraph_index);
                    }
                    DuplicateResolution::KeepBoth => {
                        // Keep the book
                    }
                }
            } else {
                sg_indices_to_skip.push(fuzzy_match.storygraph_index);
            }
        }

        // API review items (pre-seeded with the API suggestion; the user can
        // override each one in the review). Verdicts are keyed by position in
        // the full review list (shelf hits plus planned-action rows) — the
        // same positions set_resolution_at writes — so iterate that list and
        // apply each shelf hit's verdict from its own review slot.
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
        if self.has_selected_planned_actions() {
            self.screen = Screen::PlanPreview;
            self.status = AppStatus::Complete;
        } else {
            self.finish_after_review();
        }
    }

    /// Plan the selected writes (no mutation): returns the actions to apply and
    /// how many applicable actions the user deselected. The review
    /// recommendation and the export verdict are one decision, so there is no
    /// verdict gate here; destructive deletes additionally require the global
    /// `dedup_enabled` opt-out to be on (default).
    fn plan_confirmed_writes(&self) -> (Vec<crate::resolve::PlannedAction>, usize) {
        if self.target != Target::Hardcover || !self.api_ran || !self.writes_enabled {
            return (Vec::new(), 0);
        }
        let selected = self.selected_planned_actions();
        let mut deselected = 0usize;
        for r in &self.api_resolutions {
            for (j, a) in r.plan.iter().enumerate() {
                if a.is_delete() && !self.dedup_enabled {
                    continue;
                }
                if !self.plan_action_selected(r.sg_index, j, a) {
                    deselected += 1;
                }
            }
        }
        let actions = selected
            .into_iter()
            .map(|(r, _j, a)| crate::resolve::PlannedAction {
                sg_index: r.sg_index,
                title: r.title.clone().unwrap_or_default(),
                isbn: r.isbn.clone(),
                action: a.clone(),
            })
            .collect();
        (actions, deselected)
    }

    /// Confirm the plan preview: apply the selected writes on a worker thread
    /// (so the UI never freezes) and show the ApplyingWrites progress screen.
    /// Destructive deletes only ever run through this explicit confirmation.
    /// Without an API client or without actions, finishes synchronously.
    pub fn confirm_plan_preview(&mut self) {
        let (actions, deselected) = self.plan_confirmed_writes();
        self.writes_deselected = deselected;
        let Some(api) = self.make_api_client() else {
            self.complete_writes(crate::resolve::WriteOutcome::default());
            return;
        };
        if actions.is_empty() {
            self.complete_writes(crate::resolve::WriteOutcome::default());
            return;
        }
        let progress = Arc::new(ApiProgress::default());
        let current = Arc::new(Mutex::new(String::new()));
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = std::sync::mpsc::channel();
        let p = Arc::clone(&progress);
        let c = Arc::clone(&current);
        let x = Arc::clone(&cancel);
        std::thread::spawn(move || {
            let outcome = crate::resolve::apply_writes_with_progress(
                &api,
                &actions,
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
        self.screen = Screen::ApplyingWrites;
        self.status = AppStatus::ApplyingWrites;
    }

    /// Poll the write worker; when the outcome arrives, record the summary and
    /// finish to the results screen.
    pub fn poll_writes_result(&mut self) {
        if !self.writes_pending {
            return;
        }
        let Some(rx) = &self.writes_rx else { return };
        match rx.try_recv() {
            Ok(wo) => {
                self.writes_pending = false;
                self.writes_rx = None;
                self.complete_writes(wo);
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.writes_pending = false;
                self.writes_rx = None;
                self.api_warnings
                    .push("Hardcover write worker stopped unexpectedly; no writes were applied".to_string());
                self.complete_writes(crate::resolve::WriteOutcome::default());
            }
        }
    }

    /// Cooperative cancel: the in-flight write finishes, the rest are skipped.
    pub fn cancel_writes(&mut self) {
        if let Some(c) = &self.writes_cancel {
            c.store(true, Ordering::Relaxed);
        }
    }

    /// Store the write outcome (summary + warnings), add API-added rows to the
    /// export skip list, and build the results screen.
    fn complete_writes(&mut self, wo: crate::resolve::WriteOutcome) {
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
        self.finish_after_review();
    }

    /// Back from the plan preview to the review, keeping all verdicts so the
    /// user can adjust before confirming.
    pub fn back_from_preview(&mut self) {
        if self.screen == Screen::PlanPreview {
            self.screen = Screen::DuplicateReview;
            self.preview_scroll = 0;
        }
    }

    /// Scroll the plan-preview list (↑/↓), clamped to the item count.
    pub fn preview_scroll_down(&mut self) {
        let max = self.selected_planned_actions().len().saturating_sub(1) as u16;
        self.preview_scroll = self.preview_scroll.saturating_add(1).min(max);
    }

    pub fn preview_scroll_up(&mut self) {
        self.preview_scroll = self.preview_scroll.saturating_sub(1);
    }

    /// Build the export from the pending skip list and move to results. Writes
    /// (if any) have already been applied by the worker by the time this runs.
    fn finish_after_review(&mut self) {
        self.export_rows = self.find_missing_rows_filtered(|idx| !self.pending_skip.contains(&idx));
        self.output_file = Some(generate_output_filename_with_mode(self.target));
        self.screen = Screen::Results;
        self.fuzzy_matches.clear();
        self.resolutions.clear();
        self.api_verdicts.clear();
        self.plan_verdicts.clear();
        self.pending_skip.clear();
        self.preview_scroll = 0;
        self.current_match_index = 0;
    }
    
    pub fn get_selected_target_file(&self) -> Option<&str> {
        self.target_file.as_deref()
    }
    
    pub fn get_selected_storygraph_file(&self) -> Option<&str> {
        self.storygraph_file.as_deref()
    }
}
