use crossterm::event::KeyCode;
use crate::app::{App, Screen};

pub fn handle_key(app: &mut App, key: KeyCode) {
    match key {
        KeyCode::Esc => {
            if app.screen == Screen::Error {
                app.clear_error();
            } else if app.screen == Screen::Results {
                app.go_back();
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
        KeyCode::Char('s') => {
            if app.screen == Screen::Results {
                match app.save_results() {
                    Ok(_) => {}
                    Err(e) => app.set_error(e),
                }
            }
        }
        KeyCode::Char('b') => {
            if app.screen == Screen::Results {
                app.go_back();
            }
        }
        KeyCode::Char('?') => {
            // Help overlay could be added here
        }
        KeyCode::Enter => {
            match app.screen {
                Screen::FileSelection => {
                    app.select_file();
                }
                Screen::Results => {
                    app.toggle_book_selection();
                }
                Screen::Error => {
                    app.clear_error();
                }
            }
        }
        KeyCode::Down => {
            app.move_selection_down();
        }
        KeyCode::Up => {
            app.move_selection_up();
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
        _ => {}
    }
}
