use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout, Margin, Rect},
    style::{Color, Style, Stylize},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, List, ListItem, Paragraph, Wrap},
    Frame,
};
use crate::app::{ActiveSelection, App, AppStatus, Screen};
use crate::utils::{DuplicateResolution, Target};

pub fn draw(f: &mut Frame, app: &App) {
    let rect = f.area();
    
    // Main layout
    let layout = Layout::default()
        .direction(Direction::Vertical)
        .margin(0)
        .constraints([
            Constraint::Min(0),  // Main content
            Constraint::Length(1), // Status bar
        ])
        .split(rect);
    
    // Draw main content based on screen
    match app.screen {
        Screen::ModeSelection => draw_mode_selection(f, app, layout[0]),
        Screen::FileSelection => draw_file_selection(f, app, layout[0]),
        Screen::Results => draw_results(f, app, layout[0]),
        Screen::DuplicateReview => draw_duplicate_review(f, app, layout[0]),
        Screen::PlanPreview => draw_plan_preview(f, app, layout[0]),
        Screen::ApplyingWrites => draw_applying_writes(f, app, layout[0]),
        Screen::Error => draw_error(f, app, layout[0]),
    }

    // Help overlay (`?`) on top of any screen
    if app.show_help {
        draw_help_overlay(f, rect);
    }

    // Draw status bar
    draw_status_bar(f, app, layout[1]);
}

/// `?` overlay: what each sync option does to the user's books.
fn draw_help_overlay(f: &mut Frame, area: Rect) {
    let lines = vec![
        Line::from(Span::raw("Hardcover sync — what happens to your books").fg(Color::Cyan).bold()),
        Line::from(Span::raw("")),
        Line::from(Span::raw("Goal: a canonical shelf — one entry per book, on the edition Storygraph tracks.").fg(Color::White)),
        Line::from(Span::raw("")),
        Line::from(Span::raw("Every Storygraph book is checked against your live Hardcover shelf (not just the CSV):").fg(Color::Gray)),
        Line::from(Span::raw("  • already on a shelf  -> left out of the CSV export; if it points at another").fg(Color::Gray)),
        Line::from(Span::raw("    edition, the entry is switched to the Storygraph edition (status/rating/review kept)").fg(Color::Gray)),
        Line::from(Span::raw("  • several entries for one book -> the duplicates are deleted (default on; that row's").fg(Color::Gray)),
        Line::from(Span::raw("    rating/review/progress are lost, the reading journal survives)").fg(Color::Gray)),
        Line::from(Span::raw("  • in the catalog only -> added to Want to Read on the Storygraph edition").fg(Color::Gray)),
        Line::from(Span::raw("  • not found anywhere -> stays in the CSV export as the fallback").fg(Color::Gray)),
        Line::from(Span::raw("")),
        Line::from(Span::raw("Keys: t = API fallback on/off | w = all writes on/off | d = dedup deletes on/off").fg(Color::Yellow)),
        Line::from(Span::raw("Review: Enter = accept the recommendation for this book | a = accept all").fg(Color::Yellow)),
        Line::from(Span::raw("        y/n = override keep/skip | e/x/d = toggle edition switch / add / delete").fg(Color::Yellow)),
        Line::from(Span::raw("Preview: Enter = apply everything listed | b = back to adjust").fg(Color::Yellow)),
        Line::from(Span::raw("")),
        Line::from(Span::raw("No API token? The run is CSV-only — no shelf check, switches, dedup, or adds.").fg(Color::Red)),
        Line::from(Span::raw("")),
        Line::from(Span::raw("Press ? or Esc to close").fg(Color::Gray)),
    ];
    let block = Block::default()
        .title(" Help ")
        .borders(Borders::ALL)
        .border_style(Style::new().fg(Color::Cyan));
    let para = Paragraph::new(lines).block(block).wrap(Wrap { trim: false });
    let width = 76.min(area.width.saturating_sub(4));
    let height = 22.min(area.height.saturating_sub(4));
    let overlay = Rect {
        x: area.x + (area.width.saturating_sub(width)) / 2,
        y: area.y + (area.height.saturating_sub(height)) / 2,
        width,
        height,
    };
    f.render_widget(Clear, overlay);
    f.render_widget(para, overlay);
}

/// Progress screen while the confirmed writes are applied in the background:
/// counter, the action currently in flight, and live warnings. The UI keeps
/// rendering because the main loop polls the worker channel.
fn draw_applying_writes(f: &mut Frame, app: &App, area: Rect) {
    let block = Block::default()
        .title(" Applying changes to your Hardcover shelf… ")
        .borders(Borders::ALL)
        .border_style(Style::new().fg(Color::Green));
    let inner = area.inner(Margin::new(1, 1));
    f.render_widget(block, area);

    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .margin(0)
        .constraints([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(3),
            Constraint::Length(1),
        ])
        .split(inner);

    let (done, total) = app.run
        .writes_progress
        .as_ref()
        .map(|p| p.snapshot())
        .map(|(d, t, _r)| (d, t))
        .unwrap_or((0, 0));
    let header = Paragraph::new(format!("Applying changes… {}/{}", done, total))
        .style(Style::new().fg(Color::Green).bold())
        .alignment(Alignment::Center);
    f.render_widget(header, vertical[0]);

    let current = app.run
        .writes_current
        .as_ref()
        .map(|c| c.lock().unwrap().clone())
        .unwrap_or_default();
    let current_para = Paragraph::new(if current.is_empty() {
        String::new()
    } else {
        format!("Now: {}", current)
    })
    .style(Style::new().fg(Color::White))
    .alignment(Alignment::Center)
    .wrap(Wrap { trim: false });
    f.render_widget(current_para, vertical[1]);

    let note = Paragraph::new("One change at a time — the API rejects concurrent writes. Esc/q: cancel after the current change.")
        .style(Style::new().fg(Color::Gray))
        .alignment(Alignment::Center);
    f.render_widget(note, vertical[2]);

    let warnings: Vec<Line> = app.run
        .api_warnings
        .iter()
        .take(5)
        .map(|w| Line::from(Span::raw(format!("Warning: {}", truncate_str(w, 140))).fg(Color::Yellow)))
        .collect();
    let warn_para = Paragraph::new(if warnings.is_empty() {
        vec![Line::from(Span::raw(""))]
    } else {
        warnings
    })
    .wrap(Wrap { trim: false });
    f.render_widget(warn_para, vertical[3]);

    let footer = Paragraph::new("Please wait — you will land on the results screen when done")
        .style(Style::new().fg(Color::Gray))
        .alignment(Alignment::Center);
    f.render_widget(footer, vertical[4]);
}

/// The "what will happen" screen: every selected planned write with its
/// consequence. Nothing is applied until the user confirms here.
fn draw_plan_preview(f: &mut Frame, app: &App, area: Rect) {
    let block = Block::default()
        .title(" What will happen — confirm to apply ")
        .borders(Borders::ALL)
        .border_style(Style::new().fg(Color::Yellow));
    let inner = area.inner(Margin::new(1, 1));
    f.render_widget(block, area);

    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .margin(0)
        .constraints([
            Constraint::Length(1),
            Constraint::Min(5),
            Constraint::Length(1),
        ])
        .split(inner);

    let header = if app.run.writes_enabled {
        Paragraph::new(format!(
            "{} planned change(s) for your Hardcover shelf — nothing has been applied yet",
            app.selected_planned_actions().len()
        ))
        .style(Style::new().fg(Color::Yellow).bold())
        .alignment(Alignment::Center)
    } else {
        Paragraph::new("Writes are off for this run — only the CSV export will be written")
            .style(Style::new().fg(Color::Yellow).bold())
            .alignment(Alignment::Center)
    };
    f.render_widget(header, vertical[0]);

    // Short, link-free action text (full links stay in the audit log) with
    // wrapping, so no row is ever cut off horizontally; ↑/↓ scrolls the list.
    let mut lines: Vec<Line> = Vec::new();
    for pa in app.selected_planned_actions() {
        let title = if pa.title.is_empty() { pa.isbn.clone() } else { pa.title.clone() };
        let a = &pa.action;
        let color = if a.is_delete() { Color::Red } else { Color::Green };
        let note = if a.is_delete() {
            " — irreversible for this row: rating/review/progress lost, journal survives"
        } else if matches!(a, crate::plan::PlanAction::SwitchEdition { .. }) {
            " — status, rating and review are kept"
        } else {
            " — new Want to Read entry on the Storygraph edition"
        };
        lines.push(Line::from(Span::raw(format!("• {}: {}{}", title, a.describe_short(), note))).fg(color));
    }
    if lines.is_empty() {
        lines.push(Line::from(Span::raw(
            "No shelf changes planned — only the CSV export will be written",
        )));
    }
    let body = Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .scroll((app.preview_scroll, 0));
    f.render_widget(body, vertical[1]);

    let footer = Paragraph::new("↑/↓: Scroll | Enter/c: apply and continue | b: back to review | ?: help | q: quit")
        .style(Style::new().fg(Color::Gray))
        .alignment(Alignment::Center);
    f.render_widget(footer, vertical[2]);
}

fn draw_mode_selection(f: &mut Frame, app: &App, area: Rect) {
    let block = Block::default()
        .title(" sg_to_gd ".bold())
        .borders(Borders::ALL)
        .border_style(Style::new().fg(Color::Cyan));
    
    let inner = area.inner(Margin::new(1, 1));
    f.render_widget(block, area);
    
    // Help text
    let help_para = Paragraph::new("Select Sync Target | Use ↑/↓ to navigate | Enter to confirm | Esc to quit")
        .style(Style::new().fg(Color::Yellow))
        .alignment(Alignment::Center);
    f.render_widget(help_para, inner);
    
    // Mode selection list
    let modes = vec!["Goodreads Sync", "Hardcover Sync"];
    let items: Vec<ListItem> = modes
        .iter()
        .map(|mode| {
            let content = Line::from(Span::raw(*mode));
            ListItem::new(content)
        })
        .collect();
    
    let list = List::new(items)
        .highlight_style(Style::new().fg(Color::Green).bold())
        .highlight_symbol("> ");
    
    let list_area = Rect {
        x: inner.x,
        y: inner.y + 2,
        width: inner.width,
        height: inner.height - 2,
    };
    
    f.render_stateful_widget(list, list_area, &mut app.mode_list_state.clone());
}

fn draw_file_selection(f: &mut Frame, app: &App, area: Rect) {
    let block = Block::default()
        .title(" sg_to_gd ".bold())
        .borders(Borders::ALL)
        .border_style(Style::new().fg(Color::Cyan));
    
    let inner = area.inner(Margin::new(1, 1));
    f.render_widget(block, area);
    
    // Mode indicator
    let mode_text = match app.target {
        Target::Goodreads => "Mode: Goodreads Sync",
        Target::Hardcover => "Mode: Hardcover Sync",
    };
    let mode_para = Paragraph::new(mode_text)
        .style(Style::new().fg(Color::Yellow).bold())
        .alignment(Alignment::Center);
    
    // Create vertical layout: mode, help text, selectors, file list
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .margin(0)
        .constraints([
            Constraint::Length(1),  // Mode indicator
            Constraint::Length(1),  // Help text
            Constraint::Length(5),  // Space for selectors
            Constraint::Min(5),    // File list takes remaining space
        ])
        .split(inner);
    
    // Draw mode indicator
    f.render_widget(mode_para, vertical[0]);
    
    // Help text
    let help_text = match app.active_selection {
        ActiveSelection::TargetFile => match app.target {
            Target::Goodreads => "Use ↑/↓ to navigate, Enter to select Goodreads file",
            Target::Hardcover => "Use ↑/↓ to navigate, Enter to select Hardcover file",
        },
        ActiveSelection::StorygraphFile => "Use ↑/↓ to navigate, Enter to select Storygraph file",
    };
    let help_para = Paragraph::new(help_text)
        .style(Style::new().fg(Color::Yellow))
        .alignment(Alignment::Center);
    f.render_widget(help_para, vertical[1]);
    
    // Create two-column layout for file selection
    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .margin(0)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(vertical[2]);
    
    // Draw Storygraph file selection
    draw_file_selector(f, app, columns[0], "Storygraph File", ActiveSelection::StorygraphFile);
    
    // Draw target file selection (Goodreads or Hardcover based on mode)
    let target_label = match app.target {
        Target::Goodreads => "Goodreads File",
        Target::Hardcover => "Hardcover File",
    };
    draw_file_selector(f, app, columns[1], target_label, ActiveSelection::TargetFile);
    
    // Draw file list
    draw_file_list(f, app, vertical[3]);
}

fn draw_file_selector(f: &mut Frame, app: &App, area: Rect, title: &str, selection_type: ActiveSelection) {
    let is_active = app.active_selection == selection_type;
    
    let border_style = if is_active {
        Style::new().fg(Color::Green).bold()
    } else {
        Style::new().fg(Color::Gray)
    };
    
    let title_with_indicator = if is_active {
        format!("{} ← ACTIVE", title)
    } else {
        title.to_string()
    };
    
    let block = Block::default()
        .title(title_with_indicator)
        .borders(Borders::ALL)
        .border_style(border_style);
    
    let inner = area.inner(Margin::new(1, 1));
    f.render_widget(block, area);
    
    // Display selected file
    let selected_file = match selection_type {
        ActiveSelection::TargetFile => app.get_selected_target_file(),
        ActiveSelection::StorygraphFile => app.get_selected_storygraph_file(),
    };
    
    let file_text = selected_file.unwrap_or("None selected");
    let paragraph = Paragraph::new(file_text)
        .style(if is_active { Style::new().fg(Color::Green) } else { Style::new().fg(Color::Gray) })
        .alignment(Alignment::Left)
        .wrap(Wrap { trim: false });
    
    f.render_widget(paragraph, inner);
}

fn draw_file_list(f: &mut Frame, app: &App, area: Rect) {
    if app.csv_files.is_empty() {
        let no_files = Paragraph::new("No CSV files found in current directory")
            .style(Style::new().fg(Color::Yellow))
            .alignment(Alignment::Center);
        f.render_widget(no_files, area);
        return;
    }
    
    let block = Block::default()
        .title("Available CSV Files")
        .borders(Borders::ALL)
        .border_style(Style::new().fg(Color::Blue));
    
    let inner = area.inner(Margin::new(1, 1));
    f.render_widget(block, area);
    
    let items: Vec<ListItem> = app.csv_files
        .iter()
        .map(|file| {
            let content = Line::from(Span::raw(file.clone()));
            ListItem::new(content)
        })
        .collect();
    
    let list = List::new(items)
        .highlight_style(Style::new().fg(Color::Green).bold())
        .highlight_symbol("> ");
    
    f.render_stateful_widget(list, inner, &mut app.file_list_state.clone());
}



fn draw_results(f: &mut Frame, app: &App, area: Rect) {
    let block = Block::default()
        .title("Results")
        .borders(Borders::ALL)
        .border_style(Style::new().fg(Color::Cyan));
    
    let inner = area.inner(Margin::new(1, 1));
    f.render_widget(block, area);
    
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .margin(0)
        .constraints([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(5),
            Constraint::Length(1),
        ])
        .split(inner);
    
    // Summary
    let selected_count = app.run.export_rows.iter().filter(|r| r.selected).count();
    let mode_text = match app.target {
        Target::Goodreads => "to Goodreads",
        Target::Hardcover => "to Hardcover",
    };
    let summary = Paragraph::new(format!(
        "Found {} books to export {} ({} selected)",
        app.run.export_rows.len(),
        mode_text,
        selected_count
    ))
    .style(Style::new().fg(Color::Green).bold())
    .alignment(Alignment::Center);
    
    f.render_widget(summary, vertical[0]);
    
    // Output file
    if let Some(ref output) = app.run.output_file {
        let output_para = Paragraph::new(format!("Output: {}", output))
            .style(Style::new().fg(Color::Cyan))
            .alignment(Alignment::Center);
        f.render_widget(output_para, vertical[1]);
    }
    
    // Book list
    draw_book_list(f, app, vertical[2]);
    
    // Save message
    if !app.message.is_empty() {
        let msg_para = Paragraph::new(&*app.message)
            .style(Style::new().fg(Color::Green))
            .alignment(Alignment::Center);
        f.render_widget(msg_para, vertical[3]);
    } else {
        let help_para = Paragraph::new("Space: Toggle | s: Save | b: Back | q: Quit")
            .style(Style::new().fg(Color::Gray))
            .alignment(Alignment::Center);
        f.render_widget(help_para, vertical[3]);
    }
}

fn draw_book_list(f: &mut Frame, app: &App, area: Rect) {
    if app.run.export_rows.is_empty() {
        let no_books = Paragraph::new("No books to export")
            .style(Style::new().fg(Color::Yellow))
            .alignment(Alignment::Center);
        f.render_widget(no_books, area);
        return;
    }
    
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(Color::Blue));
    
    let inner = area.inner(Margin::new(1, 1));
    f.render_widget(block, area);
    
    let items: Vec<ListItem> = app.run.export_rows
        .iter()
        .enumerate()
        .map(|(i, row)| {
            let mut content = Vec::new();
            
            let checkbox = if row.selected { "[x]" } else { "[ ]" };
            content.push(Span::raw(checkbox));
            content.push(Span::raw(" "));
            
            content.push(Span::raw(&row.isbn).fg(Color::White).bold());
            content.push(Span::raw(" "));
            
            if let Some(ref title) = row.title {
                content.push(Span::raw(title).fg(Color::Cyan));
            }
            
            if let Some(ref author) = row.author {
                content.push(Span::raw(" by "));
                content.push(Span::raw(author).fg(Color::Yellow));
            }
            
            let mut line = Line::from(content);
            
            if let Some(selected) = app.results_list_state.selected() {
                if i == selected {
                    line = line.style(Style::new().bg(Color::DarkGray));
                }
            }
            
            ListItem::new(line)
        })
        .collect();
    
    let list = List::new(items);
    
    f.render_stateful_widget(list, inner, &mut app.results_list_state.clone());
}

fn draw_duplicate_review(f: &mut Frame, app: &App, area: Rect) {
    let block = Block::default()
        .title(" Review Potential Duplicates ")
        .borders(Borders::ALL)
        .border_style(Style::new().fg(Color::Yellow));
    
    let inner = area.inner(Margin::new(1, 1));
    f.render_widget(block, area);
    
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .margin(0)
        .constraints([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(10),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .split(inner);
    
    let total_matches = app.review_total();
    let current_idx = app.current_match_index;
    let fuzzy_len = app.run.fuzzy_matches.len();

    // API review items (shelf hits, planned adds) come after the fuzzy matches
    if current_idx >= fuzzy_len {
        draw_api_review_item(f, app, area, current_idx, fuzzy_len, total_matches);
        return;
    }
    
    if total_matches == 0 {
        let no_matches = Paragraph::new("No fuzzy matches found")
            .style(Style::new().fg(Color::Green))
            .alignment(Alignment::Center);
        f.render_widget(no_matches, vertical[0]);
        return;
    }
    
    let current_match = &app.run.fuzzy_matches[current_idx];
    let sg_row = &app.run.storygraph_rows[current_match.storygraph_index];
    
    let sg_title = sg_row.title.as_deref().unwrap_or("Unknown Title");
    let sg_author = sg_row.author.as_deref().unwrap_or("Unknown Author");
    
    // Get target row based on mode
    let (target_label, target_color, target_title, target_author, target_isbn, target_isbn13) = match app.target {
        Target::Goodreads => {
            let gd_row = &app.run.goodreads_rows[current_match.target_index];
            (
                "Goodreads Book",
                Color::Magenta,
                gd_row.title.as_deref().unwrap_or("Unknown Title"),
                gd_row.author.as_deref().unwrap_or("Unknown Author"),
                &gd_row.isbn as &str,
                &gd_row.isbn13 as &str,
            )
        }
        Target::Hardcover => {
            let hc_row = &app.run.hardcover_rows[current_match.target_index];
            (
                "Hardcover Book",
                Color::Yellow,
                hc_row.title.as_deref().unwrap_or("Unknown Title"),
                hc_row.author.as_deref().unwrap_or("Unknown Author"),
                &hc_row.isbn as &str,
                &hc_row.isbn13 as &str,
            )
        }
    };
    
    let similarity_percent = current_match.similarity_score;
    
    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .margin(0)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(vertical[2]);
    
    let mut sg_content = Vec::new();
    sg_content.push(Line::from(Span::raw("Storygraph Book").fg(Color::Cyan).bold()));
    sg_content.push(Line::from(Span::raw("")));
    sg_content.push(Line::from(Span::raw(format!("Title:   {}", sg_title)).fg(Color::White)));
    sg_content.push(Line::from(Span::raw(format!("Author:  {}", sg_author)).fg(Color::Yellow)));
    sg_content.push(Line::from(Span::raw(format!("ISBN:    {}", sg_row.isbn)).fg(Color::Green)));
    
    let sg_block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(Color::Cyan));
    let sg_inner = columns[0].inner(Margin::new(1, 1));
    f.render_widget(sg_block, columns[0]);
    let sg_para = Paragraph::new(sg_content);
    f.render_widget(sg_para, sg_inner);
    
    let mut target_content = Vec::new();
    target_content.push(Line::from(Span::raw(target_label).fg(target_color).bold()));
    target_content.push(Line::from(Span::raw("")));
    target_content.push(Line::from(Span::raw(format!("Title:   {}", target_title)).fg(Color::White)));
    target_content.push(Line::from(Span::raw(format!("Author:  {}", target_author)).fg(Color::Yellow)));
    target_content.push(Line::from(Span::raw(format!("ISBN:    {}", target_isbn)).fg(Color::Green)));
    if !target_isbn13.is_empty() {
        target_content.push(Line::from(Span::raw(format!("ISBN13:  {}", target_isbn13)).fg(Color::Green)));
    }
    // Planned write actions for this row (edition switch / dedup), if the API planned any
    if let Some(r) = app.api_resolution_for_sg(current_match.storygraph_index) {
        target_content.extend(plan_lines(app, r));
    }

    let target_block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(target_color));
    let target_inner = columns[1].inner(Margin::new(1, 1));
    f.render_widget(target_block, columns[1]);
    let target_para = Paragraph::new(target_content);
    f.render_widget(target_para, target_inner);
    
    let similarity_text = Paragraph::new(format!(
        "Similarity: {:.0}% — is this the same book already in your {} library?",
        similarity_percent,
        app.target.display_name()
    ))
    .style(Style::new().fg(Color::Yellow).bold())
    .alignment(Alignment::Center);
    f.render_widget(similarity_text, vertical[0]);
    
    // When the API resolved this Storygraph row, show its evidence + suggestion
    let meaning_text = match app.api_resolution_for_sg(current_match.storygraph_index) {
        Some(r) => Paragraph::new(format!(
            "API: {} — suggest {}",
            r.evidence,
            if r.suggestion == DuplicateResolution::SkipStorygraph { "Skip" } else { "Keep" }
        ))
        .style(Style::new().fg(Color::Green))
        .alignment(Alignment::Center),
        None => Paragraph::new(
            "Keep = export the Storygraph book anyway | Skip = leave it out of the export"
        )
        .style(Style::new().fg(Color::Gray))
        .alignment(Alignment::Center),
    };
    f.render_widget(meaning_text, vertical[1]);
    
    let progress_text = Paragraph::new(format!(
        "Match {} of {} | {:>2}%",
        current_idx + 1,
        total_matches,
        ((current_idx + 1) as f32 / total_matches as f32 * 100.0) as usize
    ))
    .style(Style::new().fg(Color::Gray))
    .alignment(Alignment::Center);
    f.render_widget(progress_text, vertical[3]);
    
    let kept = app.run.resolutions.values().filter(|r| **r == DuplicateResolution::KeepBoth).count()
        + app.run.api_verdicts.values().filter(|r| **r == DuplicateResolution::KeepBoth).count();
    let skipped = app.run.resolutions.values().filter(|r| **r == DuplicateResolution::SkipStorygraph).count()
        + app.run.api_verdicts.values().filter(|r| **r == DuplicateResolution::SkipStorygraph).count();
    let decided_text = Paragraph::new(format!(
        "Decided: {} kept, {} skipped",
        kept, skipped,
    ))
    .style(Style::new().fg(Color::Gray))
    .alignment(Alignment::Center);
    f.render_widget(decided_text, vertical[4]);
}

/// One review line per planned write action: `[x]`/`[ ]` selection marker plus
/// the action description (switches green, destructive deletes red).
fn plan_lines(app: &App, r: &crate::resolve::ApiResolution) -> Vec<Line<'static>> {
    r.plan
        .iter()
        .enumerate()
        .map(|(j, a)| {
            let selected = app.plan_action_selected(r.sg_index, j, a);
            let mark = if selected { "[x]" } else { "[ ]" };
            let color = if a.is_delete() { Color::Red } else { Color::Green };
            Line::from(Span::raw(format!("{} {}", mark, a.describe())).fg(color))
        })
        .collect()
}

/// Render an API shelf-hit review item (a Storygraph row whose ISBN was not in
/// the Hardcover CSV but was resolved via the read-only API).
fn draw_api_review_item(
    f: &mut Frame,
    app: &App,
    area: Rect,
    current_idx: usize,
    fuzzy_len: usize,
    total_matches: usize,
) {
    let block = Block::default()
        .title(" Review API Resolution ")
        .borders(Borders::ALL)
        .border_style(Style::new().fg(Color::Green));

    let inner = area.inner(Margin::new(1, 1));
    f.render_widget(block, area);

    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .margin(0)
        .constraints([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(10),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .split(inner);

    let item = &app.api_review_items()[current_idx - fuzzy_len];
    let sg_row = &app.run.storygraph_rows[item.sg_index];
    let verdict = app.run
        .api_verdicts
        .get(&(current_idx - fuzzy_len))
        .copied()
        .unwrap_or(item.suggestion);

    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .margin(0)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(vertical[2]);

    let mut sg_content = Vec::new();
    sg_content.push(Line::from(Span::raw("Storygraph Book").fg(Color::Cyan).bold()));
    sg_content.push(Line::from(Span::raw("")));
    sg_content.push(Line::from(Span::raw(format!("Title:   {}", sg_row.title.as_deref().unwrap_or("Unknown Title"))).fg(Color::White)));
    sg_content.push(Line::from(Span::raw(format!("Author:  {}", sg_row.author.as_deref().unwrap_or("Unknown Author"))).fg(Color::Yellow)));
    sg_content.push(Line::from(Span::raw(format!("ISBN:    {}", sg_row.isbn)).fg(Color::Green)));
    let sg_block = Block::default().borders(Borders::ALL).border_style(Style::new().fg(Color::Cyan));
    let sg_inner = columns[0].inner(Margin::new(1, 1));
    f.render_widget(sg_block, columns[0]);
    f.render_widget(Paragraph::new(sg_content), sg_inner);

    let mut api_content = Vec::new();
    api_content.push(Line::from(Span::raw("Hardcover API resolution").fg(Color::Green).bold()));
    api_content.push(Line::from(Span::raw("")));
    api_content.push(Line::from(Span::raw("ISBN not found in your Hardcover CSV export").fg(Color::Gray)));
    api_content.push(Line::from(Span::raw("")));
    api_content.push(Line::from(Span::raw(format!("Evidence: {}", item.evidence)).fg(Color::White)));
    if let Some(link) = &item.link {
        api_content.push(Line::from(Span::raw(format!("Link: {}", link)).fg(Color::Blue)));
    }
    // Planned write actions: switches pre-selected, deletes opt-in (e/d to toggle)
    api_content.extend(plan_lines(app, item));
    let api_block = Block::default().borders(Borders::ALL).border_style(Style::new().fg(Color::Green));
    let api_inner = columns[1].inner(Margin::new(1, 1));
    f.render_widget(api_block, columns[1]);
    f.render_widget(Paragraph::new(api_content).wrap(Wrap { trim: false }), api_inner);

    let header = Paragraph::new(format!(
        "API resolution ({}) — suggest {} (pre-selected; y/n to override)",
        item.kind.as_str(),
        if verdict == DuplicateResolution::SkipStorygraph { "Skip" } else { "Keep" }
    ))
    .style(Style::new().fg(Color::Green).bold())
    .alignment(Alignment::Center);
    f.render_widget(header, vertical[0]);

    let meaning_text = Paragraph::new(
        "Keep = export the Storygraph book anyway | Skip = leave it out of the export"
    )
    .style(Style::new().fg(Color::Gray))
    .alignment(Alignment::Center);
    f.render_widget(meaning_text, vertical[1]);

    let progress_text = Paragraph::new(format!(
        "Match {} of {} | {:>2}%",
        current_idx + 1,
        total_matches,
        ((current_idx + 1) as f32 / total_matches as f32 * 100.0) as usize
    ))
    .style(Style::new().fg(Color::Gray))
    .alignment(Alignment::Center);
    f.render_widget(progress_text, vertical[3]);

    let kept = app.run.resolutions.values().filter(|r| **r == DuplicateResolution::KeepBoth).count()
        + app.run.api_verdicts.values().filter(|r| **r == DuplicateResolution::KeepBoth).count();
    let skipped = app.run.resolutions.values().filter(|r| **r == DuplicateResolution::SkipStorygraph).count()
        + app.run.api_verdicts.values().filter(|r| **r == DuplicateResolution::SkipStorygraph).count();
    let decided_text = Paragraph::new(format!("Decided: {} kept, {} skipped", kept, skipped))
        .style(Style::new().fg(Color::Gray))
        .alignment(Alignment::Center);
    f.render_widget(decided_text, vertical[4]);
}

fn draw_error(f: &mut Frame, app: &App, area: Rect) {
    let block = Block::default()
        .title("Error")
        .borders(Borders::ALL)
        .border_style(Style::new().fg(Color::Red));
    
    let inner = area.inner(Margin::new(2, 2));
    f.render_widget(block, area);
    
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .margin(1)
        .constraints([
            Constraint::Min(1),
            Constraint::Length(1),
        ])
        .split(inner);
    
    // Error message
    let error_para = Paragraph::new(&*app.message)
        .style(Style::new().fg(Color::Red))
        .alignment(Alignment::Center)
        .wrap(Wrap { trim: false });
    
    f.render_widget(error_para, vertical[0]);
    
    // Instructions
    let help_para = Paragraph::new("Press any key to continue")
        .style(Style::new().fg(Color::Gray))
        .alignment(Alignment::Center);
    
    f.render_widget(help_para, vertical[1]);
}

fn draw_status_bar(f: &mut Frame, app: &App, area: Rect) {
    let status_text: String = match app.status {
        AppStatus::Idle => "Ready".to_string(),
        AppStatus::LoadingGoodreads => match app.target {
            Target::Goodreads => "Loading Goodreads...",
            Target::Hardcover => "Loading Hardcover...",
        }
        .to_string(),
        AppStatus::LoadingStorygraph => "Loading Storygraph...".to_string(),
        AppStatus::ResolvingApi => match &app.run.api_progress {
            Some(p) => {
                let (done, total, reqs) = p.snapshot();
                format!(
                    "Resolving via Hardcover API... {}/{} ISBNs checked ({} requests)",
                    done, total, reqs
                )
            }
            None => "Resolving via Hardcover API...".to_string(),
        },
        AppStatus::ApplyingWrites => match &app.run.writes_progress {
            Some(p) => {
                let (done, total, _reqs) = p.snapshot();
                format!("Applying changes... {}/{}", done, total)
            }
            None => "Applying changes...".to_string(),
        },
        AppStatus::Complete => "Complete".to_string(),
        AppStatus::Error(_) => "Error".to_string(),
    };
    
    let key_hints = match app.screen {
        Screen::ModeSelection => "↑/↓: Navigate | Enter: Select | Esc: Quit".to_string(),
        Screen::FileSelection => {
            if app.run.api_pending {
                "Resolving via Hardcover API... | q: Quit".to_string()
            } else {
                let active_text = match app.active_selection {
                    ActiveSelection::TargetFile => match app.target {
                        Target::Goodreads => "Goodreads",
                        Target::Hardcover => "Hardcover",
                    },
                    ActiveSelection::StorygraphFile => "Storygraph",
                };
                let api_hint = if app.target == Target::Hardcover {
                    format!(
                        " | t: API {} | w: writes {} | d: dedup {}",
                        on_off(app.run.api_enabled),
                        on_off(app.run.writes_enabled),
                        on_off(app.run.dedup_enabled)
                    )
                } else {
                    String::new()
                };
                format!("Selecting: {} | Tab: Switch | ↑/↓: Navigate | Enter: Select | p: Process | b: Back | ?: Help | q: Quit{}", active_text, api_hint)
            }
        }
        Screen::Results => "Space: Toggle | s: Save | b: Back | ?: Help | q: Quit".to_string(),
        Screen::DuplicateReview => "Enter/y: Accept recommendation | n: Skip | a: Accept all recommendations | s: Skip all | c: Continue | e: Switch | x: Add | d: Delete | t: API on/off | ?: Help | q: Quit".to_string(),
        Screen::PlanPreview => "↑/↓: Scroll | Enter/c: Apply and continue | b: Back to review | ?: Help | q: Quit".to_string(),
        Screen::ApplyingWrites => "Applying changes in the background… | Esc/q: Cancel after the current change | ?: Help".to_string(),
        Screen::Error => "Press any key to continue".to_string(),
    };
    
    // Surface API fallback warnings (e.g. missing token/scope, rate limited)
    let warning = app.run
        .api_warnings
        .first()
        .map(|w| format!(" API warning: {} ", truncate_str(w, 120)))
        .unwrap_or_default();
    let write_note = app.run
        .write_summary
        .as_ref()
        .map(|s| format!(" {} ", s))
        .unwrap_or_default();
    let status_span = Span::raw(format!(" {}{}{} ", status_text, warning, write_note))
        .fg(if warning.is_empty() { Color::White } else { Color::Yellow })
        .bg(Color::DarkGray);
    
    let help_span = Span::raw(format!("  {} ", key_hints))
        .fg(Color::Gray);
    
    let line = Line::from(vec![status_span, help_span]);
    let paragraph = Paragraph::new(line);
    
    f.render_widget(paragraph, area);
}

fn truncate_str(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

fn on_off(b: bool) -> &'static str {
    if b { "on" } else { "off" }
}
