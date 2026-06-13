use crate::utils::{ExportRow, FuzzyMatch, GoodreadsRow, StorygraphRow, DuplicateResolution, get_csv_files_in_directory, find_missing_books, find_fuzzy_matches, generate_output_filename, get_goodreads_rows, get_storygraph_rows, save_export};
use std::collections::HashMap;
use ratatui::widgets::ListState;
use std::fs;

#[derive(Debug, Clone, PartialEq)]
pub enum AppStatus {
    Idle,
    LoadingGoodreads,
    LoadingStorygraph,
    Complete,
    Error(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Screen {
    FileSelection,
    Results,
    DuplicateReview,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ActiveSelection {
    GoodreadsFile,
    StorygraphFile,
}

pub struct App {
    pub running: bool,
    pub screen: Screen,
    pub status: AppStatus,
    pub progress: u8,
    pub message: String,
    
    // File selection
    pub goodreads_file: Option<String>,
    pub storygraph_file: Option<String>,
    pub csv_files: Vec<String>,
    pub file_list_state: ListState,
    pub active_selection: ActiveSelection,
    
    // Processing
    pub goodreads_rows: Vec<GoodreadsRow>,
    pub storygraph_rows: Vec<StorygraphRow>,
    
    // Results
    pub export_rows: Vec<ExportRow>,
    pub output_file: Option<String>,
    pub results_list_state: ListState,
    
    // Duplicate review
    pub fuzzy_matches: Vec<FuzzyMatch>,
    pub current_match_index: usize,
    pub resolutions: HashMap<usize, DuplicateResolution>,
}

impl Default for App {
    fn default() -> Self {
        let mut file_list_state = ListState::default();
        file_list_state.select(Some(0));
        
        let mut results_list_state = ListState::default();
        results_list_state.select(Some(0));
        
        App {
            running: true,
            screen: Screen::FileSelection,
            status: AppStatus::Idle,
            progress: 0,
            message: String::new(),
            goodreads_file: None,
            storygraph_file: None,
            csv_files: Vec::new(),
            file_list_state,
            active_selection: ActiveSelection::StorygraphFile,
            goodreads_rows: Vec::new(),
            storygraph_rows: Vec::new(),
            export_rows: Vec::new(),
            output_file: None,
            results_list_state,
            fuzzy_matches: Vec::new(),
            current_match_index: 0,
            resolutions: HashMap::new(),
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
                    ActiveSelection::GoodreadsFile => {
                        self.goodreads_file = Some(self.csv_files[selected].clone());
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
    
    pub fn switch_active_selection(&mut self) {
        self.active_selection = match self.active_selection {
            ActiveSelection::GoodreadsFile => ActiveSelection::StorygraphFile,
            ActiveSelection::StorygraphFile => ActiveSelection::GoodreadsFile,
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
        let gd_file = self.goodreads_file.as_ref().ok_or("No Goodreads file selected")?;
        let sg_file = self.storygraph_file.as_ref().ok_or("No Storygraph file selected")?;
        
        self.status = AppStatus::LoadingGoodreads;
        self.progress = 0;
        
        let goodreads_contents = fs::read_to_string(gd_file)
            .map_err(|e| format!("Failed to read Goodreads file: {}", e))?;
        
        self.goodreads_rows = get_goodreads_rows(&goodreads_contents);
        self.progress = 50;
        self.status = AppStatus::LoadingStorygraph;
        
        let storygraph_contents = fs::read_to_string(sg_file)
            .map_err(|e| format!("Failed to read Storygraph file: {}", e))?;
        
        self.storygraph_rows = get_storygraph_rows(&storygraph_contents);
        self.progress = 75;
        
        self.fuzzy_matches = find_fuzzy_matches(&self.goodreads_rows, &self.storygraph_rows, 200);
        
        self.progress = 100;
        
        if !self.fuzzy_matches.is_empty() {
            self.current_match_index = 0;
            self.status = AppStatus::Complete;
            self.screen = Screen::DuplicateReview;
        } else {
            self.export_rows = find_missing_books(self.goodreads_rows.clone(), self.storygraph_rows.clone());
            self.output_file = Some(generate_output_filename());
            self.status = AppStatus::Complete;
            self.screen = Screen::Results;
        }
        
        Ok(())
    }
    
    pub fn save_results(&mut self) -> Result<(), String> {
        let output_file = self.output_file.as_ref().ok_or("No output file specified")?;
        
        save_export(&self.export_rows, output_file)?;
        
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
        self.screen = Screen::FileSelection;
        self.status = AppStatus::Idle;
        self.progress = 0;
    }
    
    pub fn next_match(&mut self) {
        if self.current_match_index + 1 < self.fuzzy_matches.len() {
            self.current_match_index += 1;
        }
    }
    
    pub fn previous_match(&mut self) {
        if self.current_match_index > 0 {
            self.current_match_index -= 1;
        }
    }
    
    pub fn set_resolution(&mut self, resolution: DuplicateResolution) {
        self.resolutions.insert(self.current_match_index, resolution);
    }
    
    pub fn accept_current(&mut self) {
        self.set_resolution(DuplicateResolution::KeepBoth);
        if self.current_match_index + 1 < self.fuzzy_matches.len() {
            self.next_match();
        } else {
            // If this was the last match, automatically continue
            self.apply_resolutions_and_continue();
        }
    }
    
    pub fn skip_current(&mut self) {
        self.set_resolution(DuplicateResolution::SkipStorygraph);
        if self.current_match_index + 1 < self.fuzzy_matches.len() {
            self.next_match();
        } else {
            // If this was the last match, automatically continue
            self.apply_resolutions_and_continue();
        }
    }
    
    pub fn accept_all(&mut self) {
        for i in 0..self.fuzzy_matches.len() {
            self.resolutions.insert(i, DuplicateResolution::KeepBoth);
        }
    }
    
    pub fn skip_all(&mut self) {
        for i in 0..self.fuzzy_matches.len() {
            self.resolutions.insert(i, DuplicateResolution::SkipStorygraph);
        }
    }
    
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
        
        let mut filtered_sg_rows = Vec::new();
        for (idx, sg_row) in self.storygraph_rows.iter().enumerate() {
            if !sg_indices_to_skip.contains(&idx) {
                filtered_sg_rows.push(sg_row.clone());
            }
        }
        
        self.export_rows = find_missing_books(self.goodreads_rows.clone(), filtered_sg_rows);
        self.output_file = Some(generate_output_filename());
        self.screen = Screen::Results;
        self.fuzzy_matches.clear();
        self.resolutions.clear();
        self.current_match_index = 0;
    }
    
    pub fn get_selected_goodreads_file(&self) -> Option<&str> {
        self.goodreads_file.as_deref()
    }
    
    pub fn get_selected_storygraph_file(&self) -> Option<&str> {
        self.storygraph_file.as_deref()
    }
}
