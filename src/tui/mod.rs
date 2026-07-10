pub mod app;
pub mod events;
pub mod ui;

#[cfg(test)]
mod integration_test;

use std::path::PathBuf;

use image::GenericImageView;
use crate::schemas::Cell;
use tokio::sync::mpsc;

// ---------------------------------------------------------------------------
// Shared types
// ---------------------------------------------------------------------------

/// Application mode — drives layout and key handling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// File browser is active (left pane).
    Browsing,
    /// URL input field is active.
    Inputting,
    /// Image preview is shown.
    Previewing,
    /// Config modal overlay is open.
    Configuring,
    /// User requested quit.
    Quit,
}

/// A command sent from the event handler to the background task.
#[derive(Debug)]
pub enum TuiCommand {
    /// Load an image from a local path.
    LoadImage { path: PathBuf, width: u32, height: u32 },
    /// Fetch and decode an image from a URL.
    LoadUrl { url: String, width: u32, height: u32 },
    /// Re-render the last image at new dimensions.
    Resize {
        source: String,
        width: Option<u32>,
        height: Option<u32>,
    },
    /// Re-render using original image dimensions.
    ResetSize {
        source: String,
    },
}

/// Result returned by the background image-processing task.
#[derive(Debug)]
pub enum PreviewResult {
    /// Successful decode — raw cell grid with dimensions for styled rendering.
    Ok {
        cells: Vec<Vec<Cell>>,
        width: u32,
        height: u32,
    },
    /// Something went wrong (bad format, network error, …).
    Err(String),
}

/// Internal event multiplexed from crossterm + background channel + tick.
#[derive(Debug)]
pub enum Event {
    /// A terminal key press.
    Key(crossterm::event::KeyEvent),
    /// Periodic tick (100 ms) for re-rendering.
    Tick,
    /// Background task produced a preview result.
    PreviewReady(PreviewResult),
}

// ---------------------------------------------------------------------------
// Public entry point
// ---------------------------------------------------------------------------

/// Launch the interactive TUI.
pub async fn run_tui() -> color_eyre::Result<()> {
    use std::io::IsTerminal;

    // Non-TTY guard
    if !std::io::stdin().is_terminal() {
        eprintln!("error: `img2ascii tui` requires an interactive terminal (no piped input)");
        std::process::exit(1);
    }

    // crossterm setup
    crossterm::terminal::enable_raw_mode()?;
    let mut stdout = std::io::stdout();
    crossterm::execute!(
        stdout,
        crossterm::terminal::EnterAlternateScreen,
        crossterm::event::EnableMouseCapture
    )?;
    let backend = ratatui::backend::CrosstermBackend::new(stdout);
    let mut terminal = ratatui::Terminal::new(backend)?;

    // Channel pair: event loop → background task
    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel::<TuiCommand>();
    // Channel pair: background task → event loop
    let (res_tx, res_rx) = mpsc::unbounded_channel::<PreviewResult>();

    // Spawn the background worker
    let bg_handle = tokio::spawn(async move {
        bg_worker(&mut cmd_rx, &res_tx).await;
    });

    // Create the app state
    let mut app = app::App::new(cmd_tx, res_rx);

    // Spawn the event stream (crossterm + 100 ms tick)
    let event_rx = events::event_stream();
    let mut event_rx = std::pin::pin!(event_rx);

    // Main loop
    let result = run_app(&mut terminal, &mut app, &mut event_rx).await;

    // Restore terminal
    crossterm::terminal::disable_raw_mode()?;
    crossterm::execute!(
        terminal.backend_mut(),
        crossterm::terminal::LeaveAlternateScreen,
        crossterm::event::DisableMouseCapture
    )?;
    terminal.show_cursor()?;

    bg_handle.abort();

    result?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Run the main event loop until Mode::Quit.
async fn run_app<B: ratatui::backend::Backend>(
    terminal: &mut ratatui::Terminal<B>,
    app: &mut app::App,
    events: &mut (impl futures::Stream<Item = Event> + Unpin),
) -> color_eyre::Result<()> {
    loop {
        // Draw
        terminal.draw(|f| ui::render(f, app))?;

        // Wait for next event
        use futures::StreamExt;
        if let Some(event) = events.next().await {
            app.handle_event(event);
            if app.mode == Mode::Quit {
                break;
            }
        }
    }
    Ok(())
}

/// Background task: receives commands, does the heavy image work, sends back results.
async fn bg_worker(
    rx: &mut mpsc::UnboundedReceiver<TuiCommand>,
    tx: &mpsc::UnboundedSender<PreviewResult>,
) {
    while let Some(cmd) = rx.recv().await {
        let result = match cmd {
            TuiCommand::LoadImage { path, width, height } => {
                let input = path.to_string_lossy().to_string();
                process_image(&input, Some(width), Some(height)).await
            }
            TuiCommand::LoadUrl { url, width, height } => {
                process_image(&url, Some(width), Some(height)).await
            }
            TuiCommand::Resize { source, width, height } => {
                process_image(&source, width, height).await
            }
            TuiCommand::ResetSize { source } => {
                process_image(&source, None, None).await
            }
        };
        let _ = tx.send(result);
    }
}

/// Shared helper: resolve source → resize → render to raw cells.
async fn process_image(input: &str, w: Option<u32>, h: Option<u32>) -> PreviewResult {
    match crate::img::resolve_source(input).await {
        Ok(img) => {
            let resized = crate::img::resize_image(img, w, h);
            let (w_out, h_out) = resized.dimensions();
            let cells = crate::img::image_to_color_cells(resized);
            PreviewResult::Ok { cells, width: w_out, height: h_out }
        }
        Err(e) => PreviewResult::Err(e.to_string()),
    }
}

// ---------------------------------------------------------------------------
// Module tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_equality() {
        assert_eq!(Mode::Browsing, Mode::Browsing);
        assert_ne!(Mode::Browsing, Mode::Quit);
    }

    #[test]
    fn preview_result_ok_holds_cells() {
        use crate::schemas::Cell;
        let cells = vec![vec![Cell {
            top: Some((255, 0, 0)),
            bottom: Some((0, 0, 255)),
            count: 2,
        }]];
        let result = PreviewResult::Ok { cells: cells.clone(), width: 10, height: 5 };
        match result {
            PreviewResult::Ok { cells: c, width, height } => {
                assert_eq!(c, cells);
                assert_eq!(width, 10);
                assert_eq!(height, 5);
            }
            _ => panic!("expected Ok variant"),
        }
    }
}
