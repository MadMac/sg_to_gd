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
    use utils::{get_goodreads_rows, get_hardcover_rows, get_storygraph_rows, get_storygraph_rows_with_indices,
               find_missing_books, find_hardcover_missing_books, save_export, save_hardcover_export,
               generate_output_filename_with_mode, selected_source_indices, StorygraphCsv};
    
    let target_contents = fs::read_to_string(target_file)?;
    let storygraph_contents = fs::read_to_string(storygraph_file)?;
    
    let output_filename = generate_output_filename_with_mode(target);
    
    match target {
        Target::Goodreads => {
            let cleaned_target_rows = get_goodreads_rows(&target_contents);
            let cleaned_storygraph_rows = get_storygraph_rows(&storygraph_contents);
            let export_rows = find_missing_books(cleaned_target_rows, cleaned_storygraph_rows);
            save_export(&export_rows, &output_filename)?;
            println!("Exported {} books to {}", export_rows.len(), output_filename);
        }
        Target::Hardcover => {
            let cleaned_target_rows = get_hardcover_rows(&target_contents);
            let indexed_storygraph_rows = get_storygraph_rows_with_indices(&storygraph_contents);
            let storygraph_csv = StorygraphCsv::from_string(&storygraph_contents)?;
            let export_rows = find_hardcover_missing_books(cleaned_target_rows, indexed_storygraph_rows);
            let source_indices = selected_source_indices(&export_rows);
            save_hardcover_export(&storygraph_csv, &source_indices, &output_filename)?;
            println!("Exported {} books to {}", export_rows.len(), output_filename);
        }
    }
    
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

fn print_usage() -> ! {
    eprintln!("Usage: sg_to_gd [goodreads|hardcover] <target_file> <storygraph_file>");
    eprintln!("       sg_to_gd <target_file> <storygraph_file> (defaults to Goodreads mode)");
    std::process::exit(1);
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    
    // args includes the binary name, so args.len() == 3 means two user arguments.
    match args.len() {
        1 => tui_mode(),
        3 => {
            // Backward compatible: two bare file paths default to Goodreads mode.
            // A subcommand with only one file is a usage error.
            if matches!(args[1].as_str(), "goodreads" | "hardcover") {
                print_usage();
            }
            cli_mode(Target::Goodreads, &args[1], &args[2])
        }
        4 => match args[1].as_str() {
            "goodreads" => cli_mode(Target::Goodreads, &args[2], &args[3]),
            "hardcover" => cli_mode(Target::Hardcover, &args[2], &args[3]),
            _ => print_usage(),
        },
        _ => print_usage(),
    }
}
