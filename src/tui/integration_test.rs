use tokio::sync::mpsc;

use crate::schemas::Cell;
use crate::tui::{Event, Mode, PreviewResult, TuiCommand};

/// Integration test: construct App with fake channels, send mock
/// TuiCommand → receive PreviewResult, verify state transitions and
/// preview buffer populated. No real filesystem/network needed.
#[tokio::test]
async fn integration_channel_flow() {
    // Set up channels
    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel::<TuiCommand>();
    let (res_tx, res_rx) = mpsc::unbounded_channel::<PreviewResult>();

    let mut app = crate::tui::app::App::new(cmd_tx, res_rx);

    // Initially in Browsing mode, empty preview
    assert_eq!(app.mode, Mode::Browsing);
    assert!(app.preview_cells.is_empty());

    // Simulate: user presses 'i' → enters Inputting mode
    app.handle_event(Event::Key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Char('i'),
        crossterm::event::KeyModifiers::empty(),
    )));
    assert_eq!(app.mode, Mode::Inputting);

    // Type a URL
    for c in "test.png".chars() {
        app.handle_event(Event::Key(crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Char(c),
            crossterm::event::KeyModifiers::empty(),
        )));
    }
    assert_eq!(app.url_input, "test.png");

    // Press Enter → sends LoadUrl command with dimensions, switches to Previewing
    app.handle_event(Event::Key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Enter,
        crossterm::event::KeyModifiers::empty(),
    )));
    assert_eq!(app.mode, Mode::Previewing);
    assert_eq!(app.status_msg, Some("Fetching…".into()));

    // Background task receives the command
    let cmd = cmd_rx.recv().await.expect("command should be sent");
    match cmd {
        TuiCommand::LoadUrl { url, width, height } => {
            assert_eq!(url, "test.png");
            assert!(width > 0);
            assert!(height > 0);
        }
        _ => panic!("expected LoadUrl"),
    }

    // Simulate background task completing with mock cells
    let mock_cells = vec![vec![Cell {
        top: Some((255, 0, 0)),
        bottom: Some((0, 0, 255)),
        count: 2,
    }]];
    res_tx
        .send(PreviewResult::Ok {
            cells: mock_cells.clone(),
            width: 55,
            height: 55,
        })
        .unwrap();

    // Tick triggers poll_background → applies the preview
    app.handle_event(Event::Tick);
    assert_eq!(app.preview_cells, mock_cells);
    assert_eq!(app.preview_width, 55);
    assert_eq!(app.preview_height, 55);
    assert!(app.status_msg.is_none());

    // Quit via Ctrl+C (q in Previewing returns to Browsing, not Quit)
    app.handle_event(Event::Key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Char('c'),
        crossterm::event::KeyModifiers::CONTROL,
    )));
    assert_eq!(app.mode, Mode::Quit);
}

/// Integration test: error from background task shows toast.
#[tokio::test]
async fn integration_error_toast() {
    let (cmd_tx, _cmd_rx) = mpsc::unbounded_channel::<TuiCommand>();
    let (res_tx, res_rx) = mpsc::unbounded_channel::<PreviewResult>();

    let mut app = crate::tui::app::App::new(cmd_tx, res_rx);

    // Simulate a background error
    res_tx
        .send(PreviewResult::Err("network timeout".into()))
        .unwrap();

    app.handle_event(Event::Tick);
    assert_eq!(
        app.error_msg,
        Some("Error: network timeout".into())
    );
    assert!(app.status_msg.is_none());
    assert!(app.preview_cells.is_empty());
}

/// Integration test: resize re-processes the last source.
#[tokio::test]
async fn integration_resize_flow() {
    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel::<TuiCommand>();
    let (res_tx, res_rx) = mpsc::unbounded_channel::<PreviewResult>();

    let mut app = crate::tui::app::App::new(cmd_tx, res_rx);

    // Simulate loading an image first
    res_tx
        .send(PreviewResult::Ok {
            cells: vec![vec![Cell {
                top: Some((100, 100, 100)),
                bottom: Some((50, 50, 50)),
                count: 1,
            }]],
            width: 80,
            height: 80,
        })
        .unwrap();
    app.handle_event(Event::Tick);
    assert_eq!(app.preview_width, 80);

    // Set mode to Previewing and trigger resize
    app.mode = Mode::Previewing;
    app.last_source = Some("test.png".into());
    app.handle_event(Event::Key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Char('+'),
        crossterm::event::KeyModifiers::empty(),
    )));

    // Width should have increased (mock starts at 80, +1 = 81)
    assert_eq!(app.width, 81);

    // Resize command should have been sent
    let cmd = cmd_rx.recv().await.expect("resize command");
    match cmd {
        TuiCommand::Resize { source, width, height } => {
            assert_eq!(source, "test.png");
            assert_eq!(width, Some(81));
            assert_eq!(height, Some(81));
        }
        _ => panic!("expected Resize command"),
    }
}

/// Integration test: q key does not quit during Inputting mode.
#[tokio::test]
async fn integration_q_not_quit_in_inputting() {
    let (cmd_tx, _cmd_rx) = mpsc::unbounded_channel::<TuiCommand>();
    let (_res_tx, res_rx) = mpsc::unbounded_channel::<PreviewResult>();

    let mut app = crate::tui::app::App::new(cmd_tx, res_rx);

    // Enter Inputting mode
    app.handle_event(Event::Key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Char('i'),
        crossterm::event::KeyModifiers::empty(),
    )));
    assert_eq!(app.mode, Mode::Inputting);

    // Press 'q' — should be appended to input, not quit
    app.handle_event(Event::Key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Char('q'),
        crossterm::event::KeyModifiers::empty(),
    )));
    assert_eq!(app.mode, Mode::Inputting);
    assert_eq!(app.url_input, "q");

    // Ctrl+C still quits
    app.handle_event(Event::Key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Char('c'),
        crossterm::event::KeyModifiers::CONTROL,
    )));
    assert_eq!(app.mode, Mode::Quit);
}

/// Integration test: preview scroll works in Previewing mode.
#[tokio::test]
async fn integration_preview_scroll() {
    let (cmd_tx, _cmd_rx) = mpsc::unbounded_channel::<TuiCommand>();
    let (res_tx, res_rx) = mpsc::unbounded_channel::<PreviewResult>();

    let mut app = crate::tui::app::App::new(cmd_tx, res_rx);

    // Load a multi-row preview
    let cells: Vec<Vec<Cell>> = (0..10)
        .map(|i| {
            vec![Cell {
                top: Some((i as u8 * 25, 0, 0)),
                bottom: Some((0, 0, i as u8 * 25)),
                count: 1,
            }]
        })
        .collect();
    res_tx
        .send(PreviewResult::Ok {
            cells,
            width: 10,
            height: 10,
        })
        .unwrap();
    app.handle_event(Event::Tick);
    app.mode = Mode::Previewing;

    assert_eq!(app.preview_scroll, 0);

    // Scroll up
    app.handle_event(Event::Key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Up,
        crossterm::event::KeyModifiers::empty(),
    )));
    assert_eq!(app.preview_scroll, 1);

    // Scroll down
    app.handle_event(Event::Key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Down,
        crossterm::event::KeyModifiers::empty(),
    )));
    assert_eq!(app.preview_scroll, 0);

    // Saturating at 0
    app.handle_event(Event::Key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Down,
        crossterm::event::KeyModifiers::empty(),
    )));
    assert_eq!(app.preview_scroll, 0);
}

/// Integration test: open config → edit fields → Enter applies changes.
#[tokio::test]
async fn integration_config_open_edit_apply() {
    let (cmd_tx, _cmd_rx) = mpsc::unbounded_channel::<TuiCommand>();
    let (_res_tx, res_rx) = mpsc::unbounded_channel::<PreviewResult>();

    let mut app = crate::tui::app::App::new(cmd_tx, res_rx);
    app.width = 80;
    app.height = 80;

    // Open config from Browsing
    app.handle_event(Event::Key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Char('c'),
        crossterm::event::KeyModifiers::empty(),
    )));
    assert_eq!(app.mode, Mode::Configuring);
    assert!(app.config_state.is_some());

    // Tab to Width, increment
    app.handle_event(Event::Key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Tab,
        crossterm::event::KeyModifiers::empty(),
    ))); // → TargetOs
    app.handle_event(Event::Key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Tab,
        crossterm::event::KeyModifiers::empty(),
    ))); // → Width
    app.handle_event(Event::Key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Right,
        crossterm::event::KeyModifiers::empty(),
    )));
    assert_eq!(app.config_state.as_ref().unwrap().width, 81);

    // Apply
    app.handle_event(Event::Key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Enter,
        crossterm::event::KeyModifiers::empty(),
    )));
    assert_eq!(app.mode, Mode::Browsing);
    assert!(app.config_state.is_none());
    assert_eq!(app.width, 81);
}

/// Integration test: open config → edit fields → Esc reverts changes.
#[tokio::test]
async fn integration_config_open_edit_cancel() {
    let (cmd_tx, _cmd_rx) = mpsc::unbounded_channel::<TuiCommand>();
    let (_res_tx, res_rx) = mpsc::unbounded_channel::<PreviewResult>();

    let mut app = crate::tui::app::App::new(cmd_tx, res_rx);
    app.width = 80;
    app.height = 80;
    app.output_name = "original".into();

    // Open config from Previewing
    app.mode = Mode::Previewing;
    app.handle_event(Event::Key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Char('c'),
        crossterm::event::KeyModifiers::empty(),
    )));
    assert_eq!(app.mode, Mode::Configuring);

    // Change output name
    app.config_state.as_mut().unwrap().output_name = "changed".into();
    app.config_state.as_mut().unwrap().width = 999;

    // Cancel
    app.handle_event(Event::Key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Esc,
        crossterm::event::KeyModifiers::empty(),
    )));
    assert_eq!(app.mode, Mode::Previewing);
    assert!(app.config_state.is_none());
    // App state unchanged
    assert_eq!(app.output_name, "original");
    assert_eq!(app.width, 80);
}

/// Integration test: full config flow — toggle target_os, apply, verify.
#[tokio::test]
async fn integration_config_target_os_toggle_apply() {
    let (cmd_tx, _cmd_rx) = mpsc::unbounded_channel::<TuiCommand>();
    let (_res_tx, res_rx) = mpsc::unbounded_channel::<PreviewResult>();

    let mut app = crate::tui::app::App::new(cmd_tx, res_rx);

    assert_eq!(app.target_os, crate::schemas::TargetOs::Windows);

    app.handle_event(Event::Key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Char('c'),
        crossterm::event::KeyModifiers::empty(),
    )));

    // Tab to TargetOs
    app.handle_event(Event::Key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Tab,
        crossterm::event::KeyModifiers::empty(),
    )));
    assert_eq!(
        app.config_state.as_ref().unwrap().focus,
        crate::tui::app::ConfigFocus::TargetOs
    );

    // Toggle with Space
    app.handle_event(Event::Key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Char(' '),
        crossterm::event::KeyModifiers::empty(),
    )));
    assert_eq!(
        app.config_state.as_ref().unwrap().target_os,
        crate::schemas::TargetOs::Linux
    );

    // Apply
    app.handle_event(Event::Key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Enter,
        crossterm::event::KeyModifiers::empty(),
    )));
    assert_eq!(app.target_os, crate::schemas::TargetOs::Linux);
}
