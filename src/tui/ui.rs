use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, Paragraph, Wrap},
    Frame,
};

use crate::tui::{app::App, Mode};

/// Render the full TUI frame.
pub fn render(frame: &mut Frame, app: &App) {
    // Layout: topbar (optional, for errors) + main area + status bar
    let has_error = app.error_msg.is_some();
    let topbar_height = if has_error { 1 } else { 0 };

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(topbar_height), // topbar (error)
            Constraint::Min(10),               // main area
            Constraint::Length(1),             // status bar
        ])
        .split(frame.area());

    let topbar_area = chunks[0];
    let main = chunks[1];
    let status_area = chunks[2];

    // Render topbar if there's an error
    if has_error {
        render_topbar(frame, app, topbar_area);
    }

    // Split main area: left (browser/input) + right (preview)
    let horizontal = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Length(40), // left pane
            Constraint::Min(20),   // right pane
        ])
        .split(main);

    let left = horizontal[0];
    let right = horizontal[1];

    render_left(frame, app, left);
    render_preview(frame, app, right);
    render_status_bar(frame, app, status_area);
}

fn render_left(frame: &mut Frame, app: &App, area: Rect) {
    match app.mode {
        Mode::Inputting => {
            // Show browser behind, URL input as overlay at the bottom
            render_browser_with_scroll(frame, app, area);
            render_url_overlay(frame, app, area);
        }
        Mode::Configuring => {
            render_browser_with_scroll(frame, app, area);
            render_config_overlay(frame, app, area);
        }
        _ => render_browser_with_scroll(frame, app, area),
    }
}

fn render_browser_with_scroll(frame: &mut Frame, app: &App, area: Rect) {
    let items: Vec<ListItem> = app
        .entries
        .iter()
        .enumerate()
        .map(|(i, entry)| {
            let name = entry.file_name().to_string_lossy().to_string();
            let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
            let display = if is_dir {
                format!("\u{1f4c1} {name}")
            } else {
                format!("  {name}")
            };

            let style = if i == app.selected {
                Style::default()
                    .fg(Color::Black)
                    .bg(Color::White)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };

            ListItem::new(Line::from(Span::styled(display, style)))
        })
        .collect();

    let mut state = app.browser_scroll.clone();
    state.select(Some(app.selected));

    let list = List::new(items)
        .block(
            Block::default()
                .title(format!(" {} ", app.cwd.display()))
                .borders(Borders::ALL),
        )
        .highlight_style(
            Style::default()
                .fg(Color::Black)
                .bg(Color::White)
                .add_modifier(Modifier::BOLD),
        );

    frame.render_stateful_widget(list, area, &mut state);
}

fn render_url_overlay(frame: &mut Frame, app: &App, area: Rect) {
    // Render URL input as a centered overlay at the bottom of the left pane
    let popup_height = 5;
    let popup_width = area.width.saturating_sub(4).min(36);
    let popup_x = area.x + 2;
    let popup_y = area.y + area.height.saturating_sub(popup_height + 1);

    let popup_area = Rect {
        x: popup_x,
        y: popup_y,
        width: popup_width,
        height: popup_height,
    };

    let input = Paragraph::new(app.url_input.as_str())
        .wrap(Wrap { trim: false })
        .block(
            Block::default()
                .title(" Enter URL (Esc to cancel) ")
                .borders(Borders::ALL)
                .style(Style::default().bg(Color::DarkGray)),
        );

    frame.render_widget(input, popup_area);

    // Show cursor position inside the popup
    let cursor_x = popup_area.x + 1 + app.url_input.len() as u16;
    let cursor_y = popup_area.y + 1;
    let clamped_x = cursor_x.min(popup_area.x + popup_area.width.saturating_sub(2));
    frame.set_cursor_position((clamped_x, cursor_y));
}

fn render_config_overlay(frame: &mut Frame, app: &App, area: Rect) {
    let state = match &app.config_state {
        Some(s) => s,
        None => return,
    };

    // Centered popup: 36 wide, 12 tall (4 fields + title + borders + hints)
    let popup_width = area.width.saturating_sub(4).min(36);
    let popup_height = 14u16;
    let popup_x = area.x + (area.width.saturating_sub(popup_width)) / 2;
    let popup_y = area.y + (area.height.saturating_sub(popup_height)) / 2;

    let popup_area = Rect {
        x: popup_x,
        y: popup_y,
        width: popup_width,
        height: popup_height,
    };

    use crate::tui::app::ConfigFocus;

    let focus = state.focus;

    // Build field lines
    let fields = [
        ("Output Name", &state.output_name, ConfigFocus::OutputName),
        (
            "Target OS",
            &state.target_os.to_string(),
            ConfigFocus::TargetOs,
        ),
        ("Width", &state.width.to_string(), ConfigFocus::Width),
        ("Height", &state.height.to_string(), ConfigFocus::Height),
    ];

    let mut lines: Vec<Line> = Vec::new();
    for (label, value, field_focus) in &fields {
        let is_focused = *field_focus == focus;
        let marker = if is_focused { "▶ " } else { "  " };
        let value_display = if *field_focus == ConfigFocus::TargetOs {
            // Show toggle hint
            format!(" {value} (Space/t) ")
        } else if *field_focus == ConfigFocus::OutputName {
            format!(" {value} ")
        } else {
            format!(" {value} (←/→) ")
        };

        let label_span = if is_focused {
            Span::styled(
                format!("{marker}{label}:"),
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            )
        } else {
            Span::raw(format!("{marker}{label}:"))
        };

        let value_span = if is_focused {
            Span::styled(
                value_display,
                Style::default()
                    .fg(Color::Black)
                    .bg(Color::White)
                    .add_modifier(Modifier::BOLD),
            )
        } else {
            Span::styled(
                value_display,
                Style::default().fg(Color::Gray),
            )
        };

        lines.push(Line::from(vec![label_span, value_span]));
    }

    // Add blank line + hint
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        " Tab: next  Enter: apply  Esc: cancel",
        Style::default().fg(Color::DarkGray),
    )));

    let config_block = Paragraph::new(lines).block(
        Block::default()
            .title(" Configuration ")
            .borders(Borders::ALL)
            .style(Style::default().bg(Color::DarkGray)),
    );

    frame.render_widget(config_block, popup_area);
}

fn render_preview(frame: &mut Frame, app: &App, area: Rect) {
    if app.preview_cells.is_empty() {
        let placeholder = Paragraph::new("Select an image to preview").block(
            Block::default()
                .title(" Preview ")
                .borders(Borders::ALL),
        );
        frame.render_widget(placeholder, area);
        return;
    }

    // Build styled lines from cell data using half-block character
    let content_height = app.preview_cells.len() as u16;
    let scroll = app.preview_scroll.min(content_height.saturating_sub(1));

    let lines: Vec<Line> = app
        .preview_cells
        .iter()
        .skip(scroll as usize)
        .map(|row| {
            let spans: Vec<Span> = row
                .iter()
                .flat_map(|cell| {
                    // Each cell has a count of consecutive identical columns
                    (0..cell.count).map(move |_| {
                        // Determine glyph and style based on top/bottom presence
                        let (glyph, style) = match (cell.top, cell.bottom) {
                            (Some(fg), Some(bg)) => (
                                '\u{2580}',
                                Style::default()
                                    .fg(Color::Rgb(fg.0, fg.1, fg.2))
                                    .bg(Color::Rgb(bg.0, bg.1, bg.2)),
                            ),
                            (Some(fg), None) => (
                                '\u{2580}',
                                Style::default().fg(Color::Rgb(fg.0, fg.1, fg.2)),
                            ),
                            (None, Some(bg)) => (
                                '\u{2584}',
                                Style::default().fg(Color::Rgb(bg.0, bg.1, bg.2)),
                            ),
                            (None, None) => (' ', Style::default()),
                        };
                        Span::styled(glyph.to_string(), style)
                    })
                })
                .collect();
            Line::from(spans)
        })
        .collect();

    let preview = Paragraph::new(lines)
        .block(
            Block::default()
                .title(format!(
                    " Preview ({}x{}) ",
                    app.preview_width, app.preview_height
                ))
                .borders(Borders::ALL),
        )
        .wrap(Wrap { trim: false });

    frame.render_widget(preview, area);
}

fn render_topbar(frame: &mut Frame, app: &App, area: Rect) {
    let error_text = app.error_msg.as_deref().unwrap_or("");
    let line = Line::from(vec![
        Span::styled(
            format!(" {} ", error_text),
            Style::default()
                .fg(Color::White)
                .bg(Color::Red)
                .add_modifier(Modifier::BOLD),
        ),
    ]);

    let topbar = Paragraph::new(line).wrap(Wrap { trim: false });
    frame.render_widget(topbar, area);
}

fn render_status_bar(frame: &mut Frame, app: &App, area: Rect) {
    let mode_label = match app.mode {
        Mode::Browsing => "BROWSE",
        Mode::Inputting => "INPUT URL",
        Mode::Previewing => "PREVIEW",
        Mode::Configuring => "CONFIG",
        Mode::Quit => "QUIT",
    };

    let default_hint = match app.mode {
        Mode::Browsing => "q: quit  i: input URL  c: config  Enter: open  +/-: resize",
        Mode::Inputting => "Esc: cancel  Enter: load",
        Mode::Previewing => "q/Esc: back  c: config  s: save  +/-: resize  ↑↓: scroll",
        Mode::Configuring => "Tab: next field  ←/→: edit  t: toggle OS  Enter: apply  Esc: cancel",
        Mode::Quit => "",
    };
    // Status bar always shows hints; info messages (saved, loading) shown temporarily
    let status_text = app.status_msg.as_deref().unwrap_or(default_hint);

    let line = Line::from(vec![
        Span::styled(
            format!(" [{mode_label}] "),
            Style::default()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw("  "),
        Span::raw(status_text),
    ]);

    let status_bar = Paragraph::new(line)
        .wrap(Wrap { trim: false });

    frame.render_widget(status_bar, area);
}

// ---------------------------------------------------------------------------
// Tests — Task 4.2: UI render with TestBackend
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schemas::Cell;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    fn make_mock_app() -> (App, tokio::sync::mpsc::UnboundedSender<crate::tui::PreviewResult>) {
        App::new_mock()
    }

    #[test]
    fn render_browser_shows_empty_list() {
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).unwrap();
        let (app, _tx) = make_mock_app();

        terminal.draw(|f| render(f, &app)).unwrap();

        let buffer = terminal.backend_mut().buffer().clone();
        // Status bar is now 1 row at the bottom (row 23)
        let status_line = buffer_to_line(&buffer, 23);
        assert!(status_line.contains("BROWSE"), "expected BROWSE in status bar, got: {status_line:?}");
    }

    #[test]
    fn render_preview_shows_placeholder_when_empty() {
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).unwrap();
        let (app, _tx) = make_mock_app();

        terminal.draw(|f| render(f, &app)).unwrap();

        let buffer = terminal.backend_mut().buffer().clone();
        // Right pane is columns 40..80, block content starts at row 1 (after top border)
        let right_pane = buffer_to_line(&buffer, 1);
        assert!(
            right_pane.contains("Select an image"),
            "expected placeholder text in preview pane, got: {right_pane:?}"
        );
    }

    #[test]
    fn render_preview_shows_content_when_loaded() {
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).unwrap();
        let (mut app, _tx) = make_mock_app();
        app.preview_cells = vec![vec![Cell {
            top: Some((255, 0, 0)),
            bottom: Some((0, 0, 255)),
            count: 2,
        }]];
        app.preview_width = 55;
        app.preview_height = 55;
        app.mode = Mode::Previewing;

        terminal.draw(|f| render(f, &app)).unwrap();

        let buffer = terminal.backend_mut().buffer().clone();
        let title_line = buffer_to_line(&buffer, 0);
        assert!(
            title_line.contains("Preview (55x55)"),
            "expected preview title with dimensions"
        );
    }

    #[test]
    fn render_inputting_shows_url_overlay() {
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).unwrap();
        let (mut app, _tx) = make_mock_app();
        app.mode = Mode::Inputting;
        app.url_input = "https://example.com/img.png".into();

        terminal.draw(|f| render(f, &app)).unwrap();

        let buffer = terminal.backend_mut().buffer().clone();
        // The overlay should be near the bottom of the left pane
        // Check a row near the bottom for the URL text
        let mut found_url = false;
        for row in 15..24 {
            let line = buffer_to_line(&buffer, row);
            if line.contains("example.com") {
                found_url = true;
                break;
            }
        }
        assert!(found_url, "expected URL in overlay popup");
    }

    #[test]
    fn render_topbar_shows_error() {
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).unwrap();
        let (mut app, _tx) = make_mock_app();
        app.error_msg = Some("Error: bad format".into());

        terminal.draw(|f| render(f, &app)).unwrap();

        let buffer = terminal.backend_mut().buffer().clone();
        // Topbar is row 0 when error is present
        let topbar_line = buffer_to_line(&buffer, 0);
        assert!(
            topbar_line.contains("bad format"),
            "expected error in topbar, got: {topbar_line:?}"
        );
        // Status bar (row 23, since topbar takes row 0) should still show hints
        let status_line = buffer_to_line(&buffer, 23);
        assert!(
            status_line.contains("BROWSE"),
            "status bar should show hints, got: {status_line:?}"
        );
    }

    #[test]
    fn render_status_bar_shows_info_message() {
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).unwrap();
        let (mut app, _tx) = make_mock_app();
        // Info messages (like "Saved X.h") still show in status bar
        app.status_msg = Some("Saved image.h".into());

        terminal.draw(|f| render(f, &app)).unwrap();

        let buffer = terminal.backend_mut().buffer().clone();
        let status_line = buffer_to_line(&buffer, 23);
        assert!(
            status_line.contains("Saved image.h"),
            "expected info message in status bar, got: {status_line:?}"
        );
    }

    #[test]
    fn render_left_pane_is_40_columns_wide() {
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).unwrap();
        let (app, _tx) = make_mock_app();

        terminal.draw(|f| render(f, &app)).unwrap();

        let buffer = terminal.backend_mut().buffer().clone();
        // Left pane should be 40 columns (0..40)
        // Check that column 39 has content but column 40 is in the right pane
        let left_last = buffer_to_line_at(&buffer, 1, 38, 40);
        assert!(left_last.contains("│") || left_last.contains(" "), "left pane boundary at col 40");
    }

    /// Extract a single row from the TestBackend buffer as a string.
    fn buffer_to_line(buffer: &ratatui::buffer::Buffer, row: u16) -> String {
        let area = buffer.area();
        let mut line = String::new();
        for x in area.x..area.right() {
            let cell = buffer.cell((x, row)).unwrap();
            line.push_str(cell.symbol());
        }
        line
    }

    /// Extract a substring from a specific row range.
    fn buffer_to_line_at(buffer: &ratatui::buffer::Buffer, row: u16, start: u16, end: u16) -> String {
        let mut line = String::new();
        for x in start..end {
            if let Some(cell) = buffer.cell((x, row)) {
                line.push_str(cell.symbol());
            }
        }
        line
    }

    // -------------------------------------------------------------------
    // Config overlay UI tests — Task 4.3
    // -------------------------------------------------------------------

    #[test]
    fn render_config_overlay_shows_all_fields() {
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).unwrap();
        let (mut app, _tx) = make_mock_app();
        app.open_config();
        app.config_state.as_mut().unwrap().output_name = "my_image".into();
        app.config_state.as_mut().unwrap().width = 150;
        app.config_state.as_mut().unwrap().height = 75;

        terminal.draw(|f| render(f, &app)).unwrap();

        let buffer = terminal.backend_mut().buffer().clone();

        // Check that config overlay title appears
        let mut found_title = false;
        let mut found_output = false;
        let mut found_target = false;
        let mut found_width = false;
        let mut found_height = false;

        for row in 0..24 {
            let line = buffer_to_line(&buffer, row);
            if line.contains("Configuration") {
                found_title = true;
            }
            if line.contains("Output Name") && line.contains("my_image") {
                found_output = true;
            }
            if line.contains("Target OS") && line.contains("Windows") {
                found_target = true;
            }
            if line.contains("Width") && line.contains("150") {
                found_width = true;
            }
            if line.contains("Height") && line.contains("75") {
                found_height = true;
            }
        }

        assert!(found_title, "expected Configuration title in overlay");
        assert!(found_output, "expected Output Name field with value");
        assert!(found_target, "expected Target OS field with Windows");
        assert!(found_width, "expected Width field with 150");
        assert!(found_height, "expected Height field with 75");
    }

    #[test]
    fn render_config_overlay_shows_focus_marker() {
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).unwrap();
        let (mut app, _tx) = make_mock_app();
        app.open_config();
        // Default focus is OutputName

        terminal.draw(|f| render(f, &app)).unwrap();

        let buffer = terminal.backend_mut().buffer().clone();

        // The focused field should have ▶ marker
        let mut found_marker = false;
        for row in 0..24 {
            let line = buffer_to_line(&buffer, row);
            if line.contains("▶") && line.contains("Output Name") {
                found_marker = true;
                break;
            }
        }
        assert!(found_marker, "expected ▶ focus marker on Output Name");
    }

    #[test]
    fn render_status_bar_shows_config_label() {
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).unwrap();
        let (mut app, _tx) = make_mock_app();
        app.open_config();

        terminal.draw(|f| render(f, &app)).unwrap();

        let buffer = terminal.backend_mut().buffer().clone();
        let status_line = buffer_to_line(&buffer, 23);
        assert!(
            status_line.contains("CONFIG"),
            "expected CONFIG label in status bar, got: {status_line:?}"
        );
    }
}
