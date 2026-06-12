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
    
    // Create two-column layout for file selection
    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .margin(0)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(inner);
    
    // Draw Goodreads file selection
    draw_file_selector(f, app, columns[0], "Goodreads File", ActiveSelection::GoodreadsFile);
    
    // Draw Storygraph file selection
    draw_file_selector(f, app, columns[1], "Storygraph File", ActiveSelection::StorygraphFile);
    
    // Draw file list
    draw_file_list(f, app, inner);
}

fn draw_file_selector(f: &mut Frame, app: &App, area: Rect, title: &str, selection_type: ActiveSelection) {
    let is_active = app.active_selection == selection_type;
    
    let border_style = if is_active {
        Style::new().fg(Color::Green).bold()
    } else {
        Style::new().fg(Color::Gray)
    };
    
    let block = Block::default()
        .title(title)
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
        Screen::FileSelection => "Tab: Switch | Enter: Select | p: Process | q: Quit",
        Screen::Results => "Space: Toggle | s: Save | b: Back | q: Quit",
        Screen::Error => "Press any key to continue",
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
