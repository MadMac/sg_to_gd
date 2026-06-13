use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout, Margin, Rect},
    style::{Color, Style, Stylize},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, Paragraph, Wrap},
    Frame,
};
use crate::app::{ActiveSelection, App, AppStatus, Screen};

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
        Screen::FileSelection => draw_file_selection(f, app, layout[0]),
        Screen::Results => draw_results(f, app, layout[0]),
        Screen::DuplicateReview => draw_duplicate_review(f, app, layout[0]),
        Screen::Error => draw_error(f, app, layout[0]),
    }
    
    // Draw status bar
    draw_status_bar(f, app, layout[1]);
}

fn draw_file_selection(f: &mut Frame, app: &App, area: Rect) {
    let block = Block::default()
        .title(" sg_to_gd ".bold())
        .borders(Borders::ALL)
        .border_style(Style::new().fg(Color::Cyan));
    
    let inner = area.inner(Margin::new(1, 1));
    f.render_widget(block, area);
    
    // Create vertical layout: help text, selectors, file list
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .margin(0)
        .constraints([
            Constraint::Length(1),  // Help text
            Constraint::Length(5),  // Space for selectors
            Constraint::Min(5),    // File list takes remaining space
        ])
        .split(inner);
    
    // Help text
    let help_text = match app.active_selection {
        ActiveSelection::GoodreadsFile => "Use ↑/↓ to navigate, Enter to select Goodreads file",
        ActiveSelection::StorygraphFile => "Use ↑/↓ to navigate, Enter to select Storygraph file",
    };
    let help_para = Paragraph::new(help_text)
        .style(Style::new().fg(Color::Yellow))
        .alignment(Alignment::Center);
    f.render_widget(help_para, vertical[0]);
    
    // Create two-column layout for file selection
    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .margin(0)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(vertical[1]);
    
    // Draw Storygraph file selection
    draw_file_selector(f, app, columns[0], "Storygraph File", ActiveSelection::StorygraphFile);
    
    // Draw Goodreads file selection
    draw_file_selector(f, app, columns[1], "Goodreads File", ActiveSelection::GoodreadsFile);
    
    // Draw file list
    draw_file_list(f, app, vertical[2]);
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
        ActiveSelection::GoodreadsFile => app.get_selected_goodreads_file(),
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
    let selected_count = app.export_rows.iter().filter(|r| r.selected).count();
    let summary = Paragraph::new(format!(
        "Found {} books to export ({} selected)",
        app.export_rows.len(),
        selected_count
    ))
    .style(Style::new().fg(Color::Green).bold())
    .alignment(Alignment::Center);
    
    f.render_widget(summary, vertical[0]);
    
    // Output file
    if let Some(ref output) = app.output_file {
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
    if app.export_rows.is_empty() {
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
    
    let items: Vec<ListItem> = app.export_rows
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
            Constraint::Min(10),
            Constraint::Length(1),
        ])
        .split(inner);
    
    let total_matches = app.fuzzy_matches.len();
    let current_idx = app.current_match_index;
    
    if total_matches == 0 {
        let no_matches = Paragraph::new("No fuzzy matches found")
            .style(Style::new().fg(Color::Green))
            .alignment(Alignment::Center);
        f.render_widget(no_matches, vertical[0]);
        return;
    }
    
    let current_match = &app.fuzzy_matches[current_idx];
    let sg_row = &app.storygraph_rows[current_match.storygraph_index];
    let gd_row = &app.goodreads_rows[current_match.goodreads_index];
    
    let sg_title = sg_row.title.as_deref().unwrap_or("Unknown Title");
    let sg_author = sg_row.author.as_deref().unwrap_or("Unknown Author");
    let gd_title = gd_row.title.as_deref().unwrap_or("Unknown Title");
    let gd_author = gd_row.author.as_deref().unwrap_or("Unknown Author");
    let similarity_percent = (current_match.similarity_score * 100.0) as usize;
    
    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .margin(0)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(vertical[1]);
    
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
    
    let mut gd_content = Vec::new();
    gd_content.push(Line::from(Span::raw("Goodreads Book").fg(Color::Magenta).bold()));
    gd_content.push(Line::from(Span::raw("")));
    gd_content.push(Line::from(Span::raw(format!("Title:   {}", gd_title)).fg(Color::White)));
    gd_content.push(Line::from(Span::raw(format!("Author:  {}", gd_author)).fg(Color::Yellow)));
    gd_content.push(Line::from(Span::raw(format!("ISBN:    {}", gd_row.isbn)).fg(Color::Green)));
    if !gd_row.isbn13.is_empty() {
        gd_content.push(Line::from(Span::raw(format!("ISBN13:  {}", gd_row.isbn13)).fg(Color::Green)));
    }
    
    let gd_block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(Color::Magenta));
    let gd_inner = columns[1].inner(Margin::new(1, 1));
    f.render_widget(gd_block, columns[1]);
    let gd_para = Paragraph::new(gd_content);
    f.render_widget(gd_para, gd_inner);
    
    let similarity_text = Paragraph::new(format!("Similarity: {}%", similarity_percent))
        .style(Style::new().fg(Color::Yellow).bold())
        .alignment(Alignment::Center);
    f.render_widget(similarity_text, vertical[0]);
    
    let progress_text = Paragraph::new(format!(
        "Match {} of {} | {:>2}%",
        current_idx + 1,
        total_matches,
        ((current_idx + 1) as f32 / total_matches as f32 * 100.0) as usize
    ))
    .style(Style::new().fg(Color::Gray))
    .alignment(Alignment::Center);
    f.render_widget(progress_text, vertical[2]);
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
    let status_text = match app.status {
        AppStatus::Idle => "Ready",
        AppStatus::LoadingGoodreads => "Loading Goodreads...",
        AppStatus::LoadingStorygraph => "Loading Storygraph...",
        AppStatus::Complete => "Complete",
        AppStatus::Error(_) => "Error",
    };
    
    let key_hints = match app.screen {
        Screen::FileSelection => {
            let active_text = match app.active_selection {
                ActiveSelection::GoodreadsFile => "Goodreads",
                ActiveSelection::StorygraphFile => "Storygraph",
            };
            format!("Selecting: {} | Tab: Switch | ↑/↓: Navigate | Enter: Select | p: Process | q: Quit", active_text)
        }
        Screen::Results => "Space: Toggle | s: Save | b: Back | q: Quit".to_string(),
        Screen::DuplicateReview => "↑/↓: Navigate | y: Keep | n: Skip | a: Accept All | s: Skip All | c: Continue".to_string(),
        Screen::Error => "Press any key to continue".to_string(),
    };
    
    let status_span = Span::raw(format!(" {} ", status_text))
        .fg(Color::White)
        .bg(Color::DarkGray);
    
    let help_span = Span::raw(format!("  {} ", key_hints))
        .fg(Color::Gray);
    
    let line = Line::from(vec![status_span, help_span]);
    let paragraph = Paragraph::new(line);
    
    f.render_widget(paragraph, area);
}
