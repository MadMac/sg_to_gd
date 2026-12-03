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
mod hardcover_api;
mod plan;
mod resolve;
mod ui;
mod utils;

struct CliOptions {
    target: Target,
    target_file: String,
    storygraph_file: String,
    /// --no-api: force pure CSV matching even when a token is present
    no_api: bool,
    /// --audit-log <path>: write API resolution log
    audit_log: Option<String>,
    /// --no-write: never issue API mutations (edition switch / dedup / add)
    no_write: bool,
    /// --dedup: also apply the destructive duplicate-shelf-entry deletions
    dedup: bool,
    /// --add-via-api: also add catalog-hit books to Want to Read via the API
    /// instead of leaving them in the CSV export
    add_via_api: bool,
}

fn parse_args(args: &[String]) -> Result<CliOptions, String> {
    let mut positional: Vec<&str> = Vec::new();
    let mut no_api = false;
    let mut audit_log: Option<String> = None;
    let mut no_write = false;
    let mut dedup = false;
    let mut add_via_api = false;
    let mut i = 1;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--no-api" => no_api = true,
            "--no-write" => no_write = true,
            "--dedup" => dedup = true,
            "--add-via-api" => add_via_api = true,
            "--audit-log" => {
                i += 1;
                audit_log = Some(
                    args.get(i)
                        .ok_or_else(|| "--audit-log requires a file path".to_string())?
                        .clone(),
                );
            }
            _ if arg.starts_with("--audit-log=") => {
                audit_log = Some(arg.trim_start_matches("--audit-log=").to_string());
            }
            _ if arg.starts_with('-') => return Err(format!("unknown flag: {}", arg)),
            _ => positional.push(arg),
        }
        i += 1;
    }

    let (target, files): (Target, &[&str]) = match positional.len() {
        2 => {
            // Backward compatible: two bare file paths default to Goodreads mode.
            if matches!(positional[0], "goodreads" | "hardcover") {
                return Err("subcommand needs two file arguments".to_string());
            }
            (Target::Goodreads, &positional[..])
        }
        3 if matches!(positional[0], "goodreads" | "hardcover") => {
            let t = if positional[0] == "hardcover" {
                Target::Hardcover
            } else {
                Target::Goodreads
            };
            (t, &positional[1..])
        }
        _ => {
            return Err("usage: sg_to_gd [goodreads|hardcover] <target_file> <storygraph_file> [--no-api] [--no-write] [--dedup] [--add-via-api] [--audit-log <path>]".to_string());
        }
    };

    Ok(CliOptions {
        target,
        target_file: files[0].to_string(),
        storygraph_file: files[1].to_string(),
        no_api,
        audit_log,
        no_write,
        dedup,
        add_via_api,
    })
}

fn cli_mode(opts: CliOptions) -> Result<(), Box<dyn std::error::Error>> {
    use std::fs;
    use utils::{get_goodreads_rows, get_hardcover_rows, get_storygraph_rows, get_storygraph_rows_with_indices,
               find_missing_books, find_hardcover_missing_books, find_fuzzy_matches, save_export, save_hardcover_export,
               generate_output_filename_with_mode, selected_source_indices, StorygraphCsv};
    use resolve::{resolve, ResolutionKind};

    let target_contents = fs::read_to_string(&opts.target_file)?;
    let storygraph_contents = fs::read_to_string(&opts.storygraph_file)?;

    let output_filename = generate_output_filename_with_mode(opts.target);

    match opts.target {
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
            let sg_rows: Vec<utils::StorygraphRow> =
                indexed_storygraph_rows.iter().map(|(_, r)| r.clone()).collect();

            // API fallback: resolve ISBN misses against the Hardcover API when a
            // token is present and --no-api was not passed; then apply the opt-in
            // writes (edition switch always, dedup only with --dedup) unless
            // --no-write was passed.
            let mut skip_cleaned_indices: Vec<usize> = Vec::new();
            let mut all_writes_failed = false;
            if !opts.no_api {
                match hardcover_api::load_api_token() {
                    Ok(token) => {
                        let api = hardcover_api::HttpHardcoverApi::new(token);
                        // Early token/scope probe: one cheap request, so a bad token
                        // is reported before any real work (a 403 names the missing scope).
                        let probe = api.graphql("query TokenCheck { me { id } }", serde_json::json!({}));
                        if let Err(e) = probe {
                            eprintln!("Warning: Hardcover API unavailable ({}); using CSV-only results.", e);
                        } else {
                            let fuzzy = find_fuzzy_matches(&cleaned_target_rows, &sg_rows, 200);
                            let outcome = resolve(&api, &cleaned_target_rows, &sg_rows, &fuzzy);
                            for w in &outcome.warnings {
                                eprintln!("Warning: {}", w);
                            }
                            if !outcome.resolutions.is_empty() {
                                let shelf = outcome.skip_sg_indices.len();
                                let catalog = outcome.resolutions.iter()
                                    .filter(|r| r.kind == ResolutionKind::CatalogHit).count();
                                let unresolved = outcome.resolutions.iter()
                                    .filter(|r| r.kind == ResolutionKind::Unresolved).count();
                                println!(
                                    "API fallback: {} ISBN(s) not in the CSV checked via Hardcover API ({} requests): {} already on your shelf (excluded), {} catalog-only, {} unresolved",
                                    outcome.resolutions.len(), outcome.api_requests, shelf, catalog, unresolved
                                );
                            }

                            // Opt-in writes: edition switches are auto-applied; the
                            // destructive duplicate deletions need --dedup; adds need
                            // --add-via-api; --no-write disables all mutations.
                            let total_actions: usize = outcome.resolutions.iter().map(|r| r.plan.len()).sum();
                            let plan = plan::Plan::build(&outcome.resolutions);
                            let plan_opts = plan::PlanOptions {
                                writes_enabled: !opts.no_write,
                                allow_deletes: opts.dedup,
                                allow_adds: opts.add_via_api,
                            };
                            let mut write_outcome: Option<plan::WriteOutcome> = None;
                            if plan.has_selected_actions(&plan_opts) {
                                let wo = plan.apply(&api, &plan_opts);
                                for w in &wo.warnings {
                                    eprintln!("Warning: {}", w);
                                }
                                let skipped = total_actions.saturating_sub(wo.attempted);
                                let adds = wo.added_sg_indices().len();
                                println!(
                                    "API writes: {} applied ({} added via API), {} failed, {} not attempted{}",
                                    wo.applied,
                                    adds,
                                    wo.failed,
                                    skipped,
                                    if opts.dedup && opts.add_via_api { "" } else { " (deletes require --dedup, adds require --add-via-api)" }
                                );
                                // Exit non-zero only when writes were requested and
                                // every single one failed for real (a read-only token
                                // just gets the scope warning — checked after the export).
                                if wo.attempted > 0 && wo.applied == 0 && !wo.scope_disabled {
                                    all_writes_failed = true;
                                }
                                write_outcome = Some(wo);
                            }

                            if let Some(path) = &opts.audit_log
                                && (!outcome.resolutions.is_empty() || write_outcome.is_some())
                            {
                                let mut rows = plan::audit_rows(&outcome);
                                if let Some(wo) = &write_outcome {
                                    rows.extend(plan::write_audit_rows(wo));
                                }
                                plan::save_audit_rows(&rows, path)?;
                                println!("Audit log written to {}", path);
                            }

                            skip_cleaned_indices = outcome.skip_sg_indices;
                            // Rows successfully added via the API stay out of the
                            // CSV export; failed adds remain in it as fallback.
                            if let Some(wo) = &write_outcome {
                                skip_cleaned_indices.extend(wo.added_sg_indices());
                            }
                        }
                    }
                    Err(e) => {
                        eprintln!("Note: {} — using CSV-only results.", e);
                    }
                }
            }

            let filtered: Vec<(usize, utils::StorygraphRow)> = indexed_storygraph_rows
                .into_iter()
                .enumerate()
                .filter(|(i, _)| !skip_cleaned_indices.contains(i))
                .map(|(_, (idx, row))| (idx, row))
                .collect();
            let export_rows = find_hardcover_missing_books(cleaned_target_rows, filtered);
            let source_indices = selected_source_indices(&export_rows);
            save_hardcover_export(&storygraph_csv, &source_indices, &output_filename)?;
            println!("Exported {} books to {}", export_rows.len(), output_filename);
            // The export is never blocked by write failures; exit non-zero only
            // when writes were requested and every single one failed.
            if all_writes_failed {
                eprintln!("All requested API writes failed; the CSV export was still written.");
                std::process::exit(1);
            }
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
        // Apply the API fallback outcome whenever the worker finishes
        app.poll_api_result();
        // Same for the write-application worker (ApplyingWrites progress screen)
        app.poll_writes_result();
    }
    
    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;
    
    Ok(())
}

fn print_usage() -> ! {
    eprintln!("Usage: sg_to_gd [goodreads|hardcover] <target_file> <storygraph_file> [--no-api] [--no-write] [--dedup] [--add-via-api] [--audit-log <path>]");
    eprintln!("       sg_to_gd <target_file> <storygraph_file> (defaults to Goodreads mode)");
    eprintln!("       sg_to_gd            (interactive TUI mode)");
    eprintln!();
    eprintln!("Hardcover mode aims for a canonical shelf: one entry per book, on the edition Storygraph");
    eprintln!("tracks. When HARDCOVER_API_TOKEN is set (env or .env), every Storygraph row is resolved");
    eprintln!("against the Hardcover API (scopes: read:me, read:library, read:catalog) and your live");
    eprintln!("shelf: books already on a shelf are left out of the CSV export, entries on a different");
    eprintln!("edition are switched to the Storygraph edition (status/rating/review kept), duplicate");
    eprintln!("shelf entries are removed with --dedup, and --add-via-api adds catalog-found books to");
    eprintln!("Want to Read directly (they are then excluded from the CSV export). --no-api forces");
    eprintln!("CSV-only; --no-write disables all writes; --audit-log writes the API resolutions and");
    eprintln!("applied writes to a CSV. Without a token the run is CSV-only: no shelf check, switches,");
    eprintln!("dedup, or adds. In the TUI press ? for the same explanation on screen.");
    std::process::exit(1);
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();

    if args.len() == 1 {
        return tui_mode();
    }

    match parse_args(&args) {
        Ok(opts) => cli_mode(opts),
        Err(e) => {
            eprintln!("{}", e);
            print_usage();
        }
    }
}
