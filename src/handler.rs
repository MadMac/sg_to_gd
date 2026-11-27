use crossterm::event::KeyCode;
use crate::app::{App, Screen};

pub fn handle_key(app: &mut App, key: KeyCode) {
    // The help overlay is modal-ish: ? toggles it, Esc closes it first.
    if key == KeyCode::Char('?') {
        app.toggle_help();
        return;
    }
    if app.show_help && key == KeyCode::Esc {
        app.show_help = false;
        return;
    }
    // While writes are being applied, Esc/q cancel cooperatively (the in-flight
    // write finishes, the rest are skipped) instead of quitting mid-run.
    if app.screen == Screen::ApplyingWrites && (key == KeyCode::Esc || key == KeyCode::Char('q')) {
        app.cancel_writes();
        return;
    }
    match key {
        KeyCode::Esc => {
            if app.screen == Screen::Error {
                app.clear_error();
            } else if app.screen == Screen::Results {
                app.go_back();
            } else if app.screen == Screen::FileSelection {
                app.go_back();
            } else if app.screen == Screen::ModeSelection {
                app.running = false;
            } else {
                app.running = false;
            }
        }
        KeyCode::Char('q') => {
            app.running = false;
        }
        KeyCode::Char('p') => {
            if app.screen == Screen::FileSelection {
                match app.process_files() {
                    Ok(_) => {}
                    Err(e) => app.set_error(e),
                }
            }
        }
        KeyCode::Char('b') => {
            if app.screen == Screen::Results || app.screen == Screen::FileSelection {
                app.go_back();
            } else if app.screen == Screen::PlanPreview {
                app.back_from_preview();
            }
        }
        KeyCode::Char('t') => {
            if app.screen == Screen::FileSelection || app.screen == Screen::DuplicateReview {
                app.toggle_api_fallback();
            }
        }
        KeyCode::Char('d') => {
            match app.screen {
                Screen::FileSelection => app.toggle_dedup(),
                Screen::DuplicateReview => app.toggle_plan_actions(crate::resolve::PlanKind::Delete),
                _ => {}
            }
        }
        KeyCode::Char('w') => {
            if app.screen == Screen::FileSelection {
                app.toggle_writes();
            }
        }
        KeyCode::Char('e') => {
            if app.screen == Screen::DuplicateReview {
                app.toggle_plan_actions(crate::resolve::PlanKind::Switch);
            }
        }
        KeyCode::Char('x') => {
            if app.screen == Screen::DuplicateReview {
                app.toggle_plan_actions(crate::resolve::PlanKind::Add);
            }
        }
        KeyCode::Char('?') => {
            // Help overlay could be added here
        }
        KeyCode::Enter => {
            match app.screen {
                Screen::ModeSelection => {
                    app.select_mode();
                }
                Screen::FileSelection => {
                    app.select_file();
                }
                Screen::Results => {
                    app.toggle_book_selection();
                }
                Screen::DuplicateReview => {
                    app.accept_current();
                }
                Screen::PlanPreview => {
                    app.confirm_plan_preview();
                }
                Screen::ApplyingWrites => {
                    // writes are applied on the worker; nothing to do on Enter
                }
                Screen::Error => {
                    app.clear_error();
                }
            }
        }
        KeyCode::Down => {
            match app.screen {
                Screen::ModeSelection => app.move_mode_selection_down(),
                Screen::FileSelection | Screen::Results => app.move_selection_down(),
                Screen::DuplicateReview => app.next_match(),
                Screen::PlanPreview => app.preview_scroll_down(),
                _ => {}
            }
        }
        KeyCode::Up => {
            match app.screen {
                Screen::ModeSelection => app.move_mode_selection_up(),
                Screen::FileSelection | Screen::Results => app.move_selection_up(),
                Screen::DuplicateReview => app.previous_match(),
                Screen::PlanPreview => app.preview_scroll_up(),
                _ => {}
            }
        }
        KeyCode::Tab => {
            if app.screen == Screen::FileSelection {
                app.switch_active_selection();
            }
        }
        KeyCode::Char(' ') => {
            if app.screen == Screen::Results {
                app.toggle_book_selection();
            }
        }
        KeyCode::Char('y') => {
            if app.screen == Screen::DuplicateReview {
                app.accept_current();
            }
        }
        KeyCode::Char('n') => {
            if app.screen == Screen::DuplicateReview {
                app.skip_current();
            }
        }
        KeyCode::Char('a') => {
            if app.screen == Screen::DuplicateReview {
                app.accept_all_recommendations();
            }
        }
        KeyCode::Char('s') => {
            match app.screen {
                Screen::DuplicateReview => app.skip_all(),
                Screen::Results => {
                    match app.save_results() {
                        Ok(_) => {}
                        Err(e) => app.set_error(e),
                    }
                }
                _ => {}
            }
        }
        KeyCode::Char('c') => {
            match app.screen {
                Screen::DuplicateReview => app.apply_resolutions_and_continue(),
                Screen::PlanPreview => app.confirm_plan_preview(),
                _ => {}
            }
        }
        _ => {}
    }
}
