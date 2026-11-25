use crossterm::event::KeyCode;
use crate::app::{App, Screen};

pub fn handle_key(app: &mut App, key: KeyCode) {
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
            }
        }
        KeyCode::Char('t') => {
            if app.screen == Screen::FileSelection || app.screen == Screen::DuplicateReview {
                app.toggle_api_fallback();
            }
        }
        KeyCode::Char('e') => {
            if app.screen == Screen::DuplicateReview {
                app.toggle_plan_actions(crate::resolve::PlanKind::Switch);
            }
        }
        KeyCode::Char('d') => {
            if app.screen == Screen::DuplicateReview {
                app.toggle_plan_actions(crate::resolve::PlanKind::Delete);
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
                _ => {}
            }
        }
        KeyCode::Up => {
            match app.screen {
                Screen::ModeSelection => app.move_mode_selection_up(),
                Screen::FileSelection | Screen::Results => app.move_selection_up(),
                Screen::DuplicateReview => app.previous_match(),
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
                app.accept_all();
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
            if app.screen == Screen::DuplicateReview {
                app.apply_resolutions_and_continue();
            }
        }
        _ => {}
    }
}
