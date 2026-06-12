use std::io::stdout;
use std::time::Duration;

use crossterm::{
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::prelude::*;
use ratatui::backend::CrosstermBackend;

mod app;
mod handler;
mod ui;
mod utils;

fn cli_mode(goodreads_file: &str, storygraph_file: &str) -> Result<(), Box<dyn std::error::Error>> {
    use std::fs;
    use utils::{get_goodreads_rows, get_storygraph_rows, find_missing_books, save_export, generate_output_filename};
    
    let goodreads_contents = fs::read_to_string(goodreads_file)?;
    let storygraph_contents = fs::read_to_string(storygraph_file)?;
    
    let cleaned_goodreads_rows = get_goodreads_rows(&goodreads_contents);
    let cleaned_storygraph_rows = get_storygraph_rows(&storygraph_contents);
    let export_rows = find_missing_books(cleaned_goodreads_rows, cleaned_storygraph_rows);
    
    let output_filename = generate_output_filename();
    save_export(&export_rows, &output_filename)?;
    
    println!("Exported {} books to {}", export_rows.len(), output_filename);
    Ok(())
}

fn tui_mode() -> Result<(), Box<dyn std::error::Error>> {
    enable_raw_mode()?;
    let mut stdout = stdout();
    execute!(stdout, EnterAlternateScreen)?;
    
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    
    let mut app = app::App::new();
    
    while app.running {
        terminal.draw(|f| ui::draw(f, &app))?;
        
        if crossterm::event::poll(Duration::from_millis(100))? {
            if let crossterm::event::Event::Key(key) = crossterm::event::read()? {
                handler::handle_key(&mut app, key.code);
            }
        }
    }
    
    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;
    
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    
    if args.len() >= 3 {
        return cli_mode(&args[1], &args[2]);
    }
    
    tui_mode()
}
