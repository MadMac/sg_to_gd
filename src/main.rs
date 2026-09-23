use std::io::stdout;
use std::time::Duration;

use crossterm::{
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::prelude::*;
use ratatui::backend::CrosstermBackend;
use utils::Target;

mod app;
mod handler;
mod ui;
mod utils;

fn cli_mode(target: Target, target_file: &str, storygraph_file: &str) -> Result<(), Box<dyn std::error::Error>> {
    use std::fs;
    use utils::{get_goodreads_rows, get_hardcover_rows, get_storygraph_rows, 
               find_missing_books, find_hardcover_missing_books, save_export, save_hardcover_export, 
               generate_output_filename_with_mode, StorygraphCsv};
    
    let target_contents = fs::read_to_string(target_file)?;
    let storygraph_contents = fs::read_to_string(storygraph_file)?;
    
    let (export_rows, storygraph_csv) = match target {
        Target::Goodreads => {
            let cleaned_target_rows = get_goodreads_rows(&target_contents);
            let cleaned_storygraph_rows = get_storygraph_rows(&storygraph_contents);
            let export_rows = find_missing_books(cleaned_target_rows, cleaned_storygraph_rows);
            (export_rows, None)
        }
        Target::Hardcover => {
            let cleaned_target_rows = get_hardcover_rows(&target_contents);
            let cleaned_storygraph_rows = get_storygraph_rows(&storygraph_contents);
            let export_rows = find_hardcover_missing_books(cleaned_target_rows, cleaned_storygraph_rows);
            let storygraph_csv = StorygraphCsv::from_string(&storygraph_contents)?;
            (export_rows, Some(storygraph_csv))
        }
    };
    
    let output_filename = generate_output_filename_with_mode(target);
    
    match target {
        Target::Goodreads => {
            save_export(&export_rows, &output_filename)?;
        }
        Target::Hardcover => {
            if let Some(storygraph_csv) = storygraph_csv {
                let source_indices: Vec<usize> = export_rows
                    .iter()
                    .map(|row| row.source_index)
                    .collect();
                save_hardcover_export(&storygraph_csv, &source_indices, &output_filename)?;
            }
        }
    }
    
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
    
    // Parse subcommand if present
    if args.len() >= 3 {
        let target = match args[1].as_str() {
            "goodreads" => Target::Goodreads,
            "hardcover" => Target::Hardcover,
            _ => {
                // Backward compatibility: if no subcommand, check if we have exactly 2 files
                // and default to Goodreads mode
                if args.len() == 3 {
                    Target::Goodreads
                } else {
                    eprintln!("Unknown subcommand: {}", args[1]);
                    eprintln!("Usage: sg_to_gd [goodreads|hardcover] <target_file> <storygraph_file>");
                    eprintln!("       sg_to_gd <goodreads_file> <storygraph_file> (backward compatible)");
                    std::process::exit(1);
                }
            }
        };
        
        // For backward compatibility: if args[1] is a file (not a subcommand), shift arguments
        if args.len() == 3 && !matches!(target, Target::Goodreads | Target::Hardcover) {
            // This shouldn't happen due to the match above, but just in case
            return cli_mode(Target::Goodreads, &args[1], &args[2]);
        }
        
        if args.len() >= 4 && matches!(target, Target::Goodreads | Target::Hardcover) {
            return cli_mode(target, &args[2], &args[3]);
        } else if args.len() == 3 {
            // Backward compatible mode: sg_to_gd <file1> <file2>
            return cli_mode(Target::Goodreads, &args[1], &args[2]);
        }
    }
    
    tui_mode()
}
