use crate::plan::{PlanAction, PlanKind, PlannedAction};
use crate::resolve::ApiResolution;
use crate::run::Run;
use crate::utils::{DuplicateResolution, Target, get_csv_files_in_directory};
use ratatui::widgets::ListState;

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

/// TUI application state: screen and list state only. All rows, workers, the
/// Plan, verdicts, and the export live in the Run, which this drives.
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

    // Results list
    pub results_list_state: ListState,

    // Duplicate review navigation (indexes into the Run's review items)
    pub current_match_index: usize,

    // Help overlay and plan-preview scroll
    /// `?` help overlay visibility.
    pub show_help: bool,
    /// Vertical scroll offset of the plan-preview list (↑/↓ on that screen).
    pub preview_scroll: u16,

    /// The sync pipeline (rows, API workers, plan, writes, export).
    pub run: Run,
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
            results_list_state,
            current_match_index: 0,
            show_help: false,
            preview_scroll: 0,
            run: Run::new(Target::Goodreads, String::new(), String::new(), None),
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
                    let new_selection = selected.saturating_add(1).min(self.run.export_rows().len().saturating_sub(1));
                    self.results_list_state.select(Some(new_selection));
                } else if !self.run.export_rows().is_empty() {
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
            if selected < self.run.export_rows().len() {
                self.run.export_rows_mut()[selected].selected = !self.run.export_rows()[selected].selected;
            }
        }
    }

    /// Load both files, compute fuzzy matches, and start the API fallback
    /// worker (Hardcover mode). Screen advancement happens in
    /// finish_processing / poll_api_result.
    pub fn process_files(&mut self) -> Result<(), String> {
        if self.run.api_pending() {
            return Ok(()); // API fallback still running; poll_api_result will finish
        }
        let target_file = self.target_file.clone().ok_or("No target file selected")?;
        let sg_file = self.storygraph_file.clone().ok_or("No Storygraph file selected")?;

        self.status = AppStatus::LoadingGoodreads;
        self.progress = 0;

        self.run.set_target(self.target);
        self.run.set_files(target_file, sg_file);
        self.run.load()?;

        self.progress = 75;
        self.status = AppStatus::LoadingStorygraph;
        self.run.start_api_fallback();

        if self.run.api_pending() {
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
        if !self.run.fuzzy_matches().is_empty() || !self.run.api_review_items().is_empty() {
            self.current_match_index = 0;
            self.status = AppStatus::Complete;
            self.screen = Screen::DuplicateReview;
        } else {
            self.run.build_export();
            self.status = AppStatus::Complete;
            self.screen = Screen::Results;
        }
    }

    /// Poll the API fallback worker; when the outcome arrives, pre-seed review
    /// suggestions and advance the screen.
    pub fn poll_api_result(&mut self) {
        if !self.run.poll_api_result() {
            return;
        }
        // Pre-seed fuzzy match resolutions from API suggestions
        let seeds: Vec<(usize, DuplicateResolution)> = self
            .run
            .fuzzy_matches()
            .iter()
            .enumerate()
            .filter_map(|(mi, m)| {
                self.run
                    .api_resolution_for_sg(m.storygraph_index)
                    .map(|r| (mi, r.suggestion))
            })
            .collect();
        for (mi, s) in seeds {
            self.run.resolutions_mut().insert(mi, s);
        }
        // Pre-seed API review items with their suggestion
        let suggestions: Vec<DuplicateResolution> = self
            .run
            .api_review_items()
            .into_iter()
            .map(|r| r.suggestion)
            .collect();
        for (i, s) in suggestions.into_iter().enumerate() {
            self.run.api_verdicts_mut().insert(i, s);
        }
        if self.screen == Screen::DuplicateReview {
            self.current_match_index = 0;
        } else {
            self.finish_processing();
        }
    }

    /// Global opt-out for the destructive duplicate-entry deletions (default on).
    pub fn toggle_dedup(&mut self) {
        let d = !self.run.dedup_enabled();
        self.run.set_dedup_enabled(d);
    }

    /// Global opt-out for all API writes (default on).
    pub fn toggle_writes(&mut self) {
        let w = !self.run.writes_enabled();
        self.run.set_writes_enabled(w);
    }

    /// `?` help overlay.
    pub fn toggle_help(&mut self) {
        self.show_help = !self.show_help;
    }

    /// Toggle the read-only Hardcover API fallback for this run. On the review
    /// screen the resolution is re-run (or cleared) in the background.
    pub fn toggle_api_fallback(&mut self) {
        let a = !self.run.api_enabled();
        self.run.set_api_enabled(a);
        if self.screen == Screen::DuplicateReview {
            self.current_match_index = 0;
            self.run.start_api_fallback();
            if !self.run.api_pending() {
                // fallback disabled or no token: back to pure CSV review
                self.run.api_resolutions_mut().clear();
                self.run.api_verdicts_mut().clear();
                self.run.resolutions_mut().clear();
            }
        }
    }

    /// Set the API resolutions and rebuild the Plan from them (test seam).
    #[allow(dead_code)]
    pub fn set_api_resolutions(&mut self, resolutions: Vec<ApiResolution>) {
        self.run.set_api_resolutions(resolutions);
    }

    /// Total review items: fuzzy matches followed by API review items.
    pub fn review_total(&self) -> usize {
        self.run.review_total()
    }

    /// API resolutions that need a review row (shelf hits + planned actions).
    pub fn api_review_items(&self) -> Vec<&ApiResolution> {
        self.run.api_review_items()
    }

    /// The API resolution for a given cleaned Storygraph row index, if any.
    pub fn api_resolution_for_sg(&self, sg_index: usize) -> Option<&ApiResolution> {
        self.run.api_resolution_for_sg(sg_index)
    }

    /// Whether a planned write action is selected (default: yes).
    pub fn plan_action_selected(&self, sg_index: usize, action_idx: usize, action: &PlanAction) -> bool {
        self.run.plan().action_selected(sg_index, action_idx, action)
    }

    /// Toggle all plan actions of the current review item of the given kind
    /// (switch / delete / add).
    pub fn toggle_plan_actions(&mut self, kind: PlanKind) {
        let Some(sg_index) = self
            .run
            .item_resolution_at(self.current_match_index)
            .map(|r| r.sg_index)
        else {
            return;
        };
        self.run.plan_mut().toggle_kind(sg_index, kind);
    }

    /// Every planned write action that is selected and enabled under the current
    /// run options (writes opt-out, dedup opt-out).
    pub fn selected_planned_actions(&self) -> Vec<PlannedAction> {
        let opts = self.run.plan_options();
        self.run.plan().selected_actions(&opts)
    }

    /// True when at least one planned write action is selected and enabled —
    /// only then does the run stop at the plan-preview screen for explicit
    /// confirmation before anything is applied.
    pub fn has_selected_planned_actions(&self) -> bool {
        let opts = self.run.plan_options();
        self.run.plan().has_selected_actions(&opts)
    }

    pub fn save_results(&mut self) -> Result<(), String> {
        self.run.save_export()?;
        let output_file = self.run.output_file().unwrap_or_default().to_string();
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
            self.run.reset();
            self.show_help = false;
        } else {
            self.screen = Screen::FileSelection;
        }
        self.status = AppStatus::Idle;
        self.progress = 0;
    }

    pub fn next_match(&mut self) {
        if self.current_match_index + 1 < self.run.review_total() {
            self.current_match_index += 1;
        }
    }

    pub fn previous_match(&mut self) {
        if self.current_match_index > 0 {
            self.current_match_index -= 1;
        }
    }

    /// Accept the recommendation for the current book and advance.
    pub fn accept_current(&mut self) {
        let rec = self.run.recommendation_at(self.current_match_index);
        self.run.set_resolution_at(self.current_match_index, rec);
        if self.current_match_index + 1 < self.run.review_total() {
            self.next_match();
        } else {
            // If this was the last match, automatically continue
            self.apply_resolutions_and_continue();
        }
    }

    pub fn skip_current(&mut self) {
        self.run
            .set_resolution_at(self.current_match_index, DuplicateResolution::SkipStorygraph);
        if self.current_match_index + 1 < self.run.review_total() {
            self.next_match();
        } else {
            // If this was the last match, automatically continue
            self.apply_resolutions_and_continue();
        }
    }

    /// Bulk action: accept the recommendation for every book.
    pub fn accept_all_recommendations(&mut self) {
        for i in 0..self.run.review_total() {
            let rec = self.run.recommendation_at(i);
            self.run.set_resolution_at(i, rec);
        }
        self.apply_resolutions_and_continue();
    }

    pub fn skip_all(&mut self) {
        for i in 0..self.run.review_total() {
            self.run.set_resolution_at(i, DuplicateResolution::SkipStorygraph);
        }
        self.apply_resolutions_and_continue();
    }

    /// Leave the review: compute the export skip list, then either show the
    /// plan preview (writes are selected) or finish straight to results.
    pub fn apply_resolutions_and_continue(&mut self) {
        self.run.set_target(self.target);
        self.run.apply_verdicts();
        if self.has_selected_planned_actions() {
            self.screen = Screen::PlanPreview;
            self.status = AppStatus::Complete;
        } else {
            self.finish_after_review();
        }
    }

    /// Confirm the plan preview: apply the selected writes on a worker thread
    /// (so the UI never freezes) and show the ApplyingWrites progress screen.
    /// Destructive deletes only ever run through this explicit confirmation.
    /// Without an API client or without actions, finishes synchronously.
    pub fn confirm_plan_preview(&mut self) {
        match self.run.confirm_writes() {
            Some(wo) => self.complete_writes(wo),
            None => {
                self.screen = Screen::ApplyingWrites;
                self.status = AppStatus::ApplyingWrites;
            }
        }
    }

    /// Poll the write worker; when the outcome arrives, record the summary and
    /// finish to the results screen.
    pub fn poll_writes_result(&mut self) {
        if let Some(wo) = self.run.poll_writes_result() {
            self.complete_writes(wo);
        }
    }

    /// Cooperative cancel: the in-flight write finishes, the rest are skipped.
    pub fn cancel_writes(&mut self) {
        self.run.cancel_writes();
    }

    /// Store the write outcome (summary + warnings), add API-added rows to the
    /// export skip list, and build the results screen.
    fn complete_writes(&mut self, wo: crate::plan::WriteOutcome) {
        self.run.complete_writes(wo);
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
        self.run.build_export();
        self.screen = Screen::Results;
        self.run.fuzzy_matches_mut().clear();
        self.run.resolutions_mut().clear();
        self.run.api_verdicts_mut().clear();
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
