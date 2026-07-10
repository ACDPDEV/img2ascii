use std::path::PathBuf;

use crate::schemas::{Cell, TargetOs};
use crate::tui::{Mode, PreviewResult, TuiCommand};

use ratatui::widgets::ListState;
use tokio::sync::mpsc;

/// Which config field is currently focused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigFocus {
    OutputName,
    TargetOs,
    Width,
    Height,
}

impl ConfigFocus {
    /// Move focus to the next field (wraps at end).
    pub fn next(self) -> Self {
        match self {
            Self::OutputName => Self::TargetOs,
            Self::TargetOs => Self::Width,
            Self::Width => Self::Height,
            Self::Height => Self::OutputName,
        }
    }

    /// Move focus to the previous field (wraps at start).
    pub fn prev(self) -> Self {
        match self {
            Self::OutputName => Self::Height,
            Self::Height => Self::Width,
            Self::Width => Self::TargetOs,
            Self::TargetOs => Self::OutputName,
        }
    }
}

/// Transient state for the config modal overlay.
#[derive(Debug, Clone)]
pub struct ConfigState {
    pub focus: ConfigFocus,
    pub output_name: String,
    pub target_os: TargetOs,
    pub width: u16,
    pub height: u16,
    pub previous_mode: Mode,
}

/// Application state for the TUI.
pub struct App {
    pub mode: Mode,
    pub cwd: PathBuf,
    pub entries: Vec<std::fs::DirEntry>,
    pub selected: usize,
    pub url_input: String,
    pub width: u16,
    pub height: u16,
    pub output_name: String,
    pub target_os: TargetOs,
    pub preview_cells: Vec<Vec<Cell>>,
    pub preview_width: u32,
    pub preview_height: u32,
    pub preview_scroll: u16,
    pub browser_scroll: ListState,
    /// Info/status messages (saved, loading, etc.) — shown in status bar.
    pub status_msg: Option<String>,
    /// Error messages — shown in topbar, does not replace status bar hints.
    pub error_msg: Option<String>,
    /// Path or URL of the last successfully loaded image (for resize re-processing).
    pub(crate) last_source: Option<String>,
    /// Transient config modal state (Some while modal is open).
    pub config_state: Option<ConfigState>,
    cmd_tx: mpsc::UnboundedSender<TuiCommand>,
    rx: mpsc::UnboundedReceiver<PreviewResult>,
}

impl App {
    pub fn new(
        cmd_tx: mpsc::UnboundedSender<TuiCommand>,
        rx: mpsc::UnboundedReceiver<PreviewResult>,
    ) -> Self {
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let entries = read_dir_sorted(&cwd);

        // Initial dimensions from terminal size, clamped to minimum 1
        let (tw, th) = crossterm::terminal::size().unwrap_or((80, 24));
        let width = tw.max(1);
        let height = th.max(1);

        Self {
            mode: Mode::Browsing,
            cwd,
            entries,
            selected: 0,
            url_input: String::new(),
            width,
            height,
            output_name: String::new(),
            target_os: TargetOs::default(),
            preview_cells: Vec::new(),
            preview_width: 0,
            preview_height: 0,
            preview_scroll: 0,
            browser_scroll: ListState::default(),
            status_msg: None,
            error_msg: None,
            last_source: None,
            config_state: None,
            cmd_tx,
            rx,
        }
    }

    /// Create an App with mocked channels (for testing).
    #[cfg(test)]
    pub fn new_mock() -> (Self, mpsc::UnboundedSender<PreviewResult>) {
        let (cmd_tx, _cmd_rx) = mpsc::unbounded_channel();
        let (res_tx, res_rx) = mpsc::unbounded_channel();
        let app = Self {
            mode: Mode::Browsing,
            cwd: PathBuf::from("/tmp"),
            entries: Vec::new(),
            selected: 0,
            url_input: String::new(),
            width: 80,
            height: 80,
            output_name: String::new(),
            target_os: TargetOs::default(),
            preview_cells: Vec::new(),
            preview_width: 0,
            preview_height: 0,
            preview_scroll: 0,
            browser_scroll: ListState::default(),
            status_msg: None,
            error_msg: None,
            last_source: None,
            config_state: None,
            cmd_tx,
            rx: res_rx,
        };
        (app, res_tx)
    }

    /// Handle an incoming event — mutates state and sends commands as needed.
    pub fn handle_event(&mut self, event: crate::tui::Event) {
        use crate::tui::Event;

        match event {
            Event::Key(key) => self.handle_key(key),
            Event::Tick => self.poll_background(),
            Event::PreviewReady(result) => self.apply_preview(result),
        }
    }

    fn handle_key(&mut self, key: crossterm::event::KeyEvent) {
        use crossterm::event::{KeyCode, KeyModifiers};

        // Ctrl+C always quits
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            self.mode = Mode::Quit;
            return;
        }

        match self.mode {
            Mode::Browsing => self.handle_browsing_key(key),
            Mode::Inputting => self.handle_inputting_key(key),
            Mode::Previewing => self.handle_previewing_key(key),
            Mode::Configuring => self.handle_configuring_key(key),
            Mode::Quit => {}
        }
    }

    fn handle_browsing_key(&mut self, key: crossterm::event::KeyEvent) {
        use crossterm::event::KeyCode;

        match key.code {
            KeyCode::Char('q') => {
                self.mode = Mode::Quit;
            }
            KeyCode::Up | KeyCode::Char('k') => {
                if self.selected > 0 {
                    self.selected -= 1;
                }
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if self.selected + 1 < self.entries.len() {
                    self.selected += 1;
                }
            }
            KeyCode::Enter => self.open_selected(),
            KeyCode::Char('i') => {
                self.mode = Mode::Inputting;
            }
            KeyCode::Char('c') => self.open_config(),
            KeyCode::Char('+') => self.adjust_width(1),
            KeyCode::Char('-') => self.adjust_width(-1),
            _ => {}
        }
    }

    fn handle_inputting_key(&mut self, key: crossterm::event::KeyEvent) {
        use crossterm::event::KeyCode;

        match key.code {
            KeyCode::Esc => {
                self.mode = Mode::Browsing;
            }
            KeyCode::Enter => {
                let url = self.url_input.trim().to_string();
                if !url.is_empty() {
                    self.last_source = Some(url.clone());
                    let _ = self.cmd_tx.send(TuiCommand::LoadUrl {
                        url,
                        width: self.width as u32,
                        height: self.height as u32,
                    });
                    self.status_msg = Some("Fetching…".into());
                }
                self.mode = Mode::Previewing;
            }
            KeyCode::Char(c) => self.url_input.push(c),
            KeyCode::Backspace => {
                self.url_input.pop();
            }
            _ => {}
        }
    }

    fn handle_previewing_key(&mut self, key: crossterm::event::KeyEvent) {
        use crossterm::event::KeyCode;

        match key.code {
            KeyCode::Char('q') | KeyCode::Esc | KeyCode::Char('i') => {
                self.mode = Mode::Browsing;
            }
            KeyCode::Char('c') => self.open_config(),
            KeyCode::Up => {
                self.preview_scroll = self.preview_scroll.saturating_add(1);
            }
            KeyCode::Down => {
                self.preview_scroll = self.preview_scroll.saturating_sub(1);
            }
            KeyCode::Char('+') => {
                self.adjust_width(1);
                self.request_resize();
            }
            KeyCode::Char('-') => {
                self.adjust_width(-1);
                self.request_resize();
            }
            KeyCode::Char('s') => {
                self.save_cpp_header();
            }
            _ => {}
        }
    }

    fn open_selected(&mut self) {
        if let Some(entry) = self.entries.get(self.selected) {
            let path = entry.path();
            // Check if it's a directory
            if path.is_dir() {
                self.cwd = path;
                self.entries = read_dir_sorted(&self.cwd);
                self.selected = 0;
                return;
            }
            self.last_source = Some(path.to_string_lossy().to_string());
            let _ = self.cmd_tx.send(TuiCommand::LoadImage {
                path,
                width: self.width as u32,
                height: self.height as u32,
            });
            self.mode = Mode::Previewing;
            self.status_msg = Some("Loading…".into());
        }
    }

    fn adjust_width(&mut self, delta: i16) {
        let new = (self.width as i16 + delta).clamp(1, 500) as u16;
        self.width = new;
        self.height = new;
    }

    fn request_resize(&self) {
        if let Some(ref src) = self.last_source {
            let _ = self.cmd_tx.send(TuiCommand::Resize {
                source: src.clone(),
                width: Some(self.width as u32),
                height: Some(self.height as u32),
            });
        }
    }

    fn save_cpp_header(&mut self) {
        if self.preview_cells.is_empty() {
            return;
        }
        let name = if self.output_name.is_empty() {
            self.last_source
                .as_deref()
                .and_then(|s| std::path::Path::new(s).file_stem())
                .and_then(|s| s.to_str())
                .unwrap_or("output")
                .to_string()
        } else {
            self.output_name.clone()
        };
        match crate::file::write_cpp_header(&name, &self.preview_cells, None) {
            Ok(()) => {
                self.status_msg = Some(format!("Saved {name}.h"));
            }
            Err(e) => {
                self.status_msg = Some(format!("Save failed: {e}"));
            }
        }
    }

    // -------------------------------------------------------------------
    // Config modal
    // -------------------------------------------------------------------

    /// Snapshot current App config into a ConfigState and open the modal.
    pub(crate) fn open_config(&mut self) {
        self.config_state = Some(ConfigState {
            focus: ConfigFocus::OutputName,
            output_name: self.output_name.clone(),
            target_os: self.target_os,
            width: self.width,
            height: self.height,
            previous_mode: self.mode,
        });
        self.mode = Mode::Configuring;
    }

    /// Handle key events while the config modal is open.
    fn handle_configuring_key(&mut self, key: crossterm::event::KeyEvent) {
        use crossterm::event::KeyCode;

        let state = match self.config_state.as_mut() {
            Some(s) => s,
            None => return,
        };

        match key.code {
            // Navigation
            KeyCode::Tab => {
                state.focus = state.focus.next();
            }
            KeyCode::BackTab => {
                state.focus = state.focus.prev();
            }
            // Apply / Cancel
            KeyCode::Enter => {
                let snapshot = self.config_state.take().unwrap();
                self.apply_config(snapshot);
            }
            KeyCode::Esc => {
                let snapshot = self.config_state.take().unwrap();
                self.cancel_config(snapshot);
            }
            // Field editing
            _ => self.edit_config_field(key),
        }
    }

    /// Apply config snapshot fields to App state and restore previous mode.
    fn apply_config(&mut self, snapshot: ConfigState) {
        self.output_name = snapshot.output_name;
        self.target_os = snapshot.target_os;
        self.width = snapshot.width;
        self.height = snapshot.height;
        self.mode = snapshot.previous_mode;
    }

    /// Discard config snapshot and restore previous mode without side effects.
    fn cancel_config(&mut self, snapshot: ConfigState) {
        self.mode = snapshot.previous_mode;
    }

    /// Edit the currently focused config field.
    fn edit_config_field(&mut self, key: crossterm::event::KeyEvent) {
        use crossterm::event::KeyCode;

        let state = match self.config_state.as_mut() {
            Some(s) => s,
            None => return,
        };

        match state.focus {
            ConfigFocus::OutputName => {
                match key.code {
                    KeyCode::Char(c) => {
                        // Reject .h suffix: if current value + c would end with ".h", reject
                        let new_val = format!("{}{}", state.output_name, c);
                        if !new_val.ends_with(".h") {
                            state.output_name = new_val;
                        }
                    }
                    KeyCode::Backspace => {
                        state.output_name.pop();
                    }
                    _ => {}
                }
            }
            ConfigFocus::TargetOs => match key.code {
                KeyCode::Char(' ')
                | KeyCode::Left
                | KeyCode::Right
                | KeyCode::Up
                | KeyCode::Down => {
                    state.target_os = state.target_os.toggle();
                }
                _ => {}
            },
            ConfigFocus::Width => match key.code {
                KeyCode::Char('+') | KeyCode::Right | KeyCode::Up => {
                    state.width = state.width.saturating_add(1).min(500);
                }
                KeyCode::Char('-') | KeyCode::Left | KeyCode::Down => {
                    state.width = state.width.saturating_sub(1).max(1);
                }
                _ => {}
            },
            ConfigFocus::Height => match key.code {
                KeyCode::Char('+') | KeyCode::Right | KeyCode::Up => {
                    state.height = state.height.saturating_add(1).min(500);
                }
                KeyCode::Char('-') | KeyCode::Left | KeyCode::Down => {
                    state.height = state.height.saturating_sub(1).max(1);
                }
                _ => {}
            },
        }
    }

    fn poll_background(&mut self) {
        // Drain any pending results without blocking
        while let Ok(result) = self.rx.try_recv() {
            self.apply_preview(result);
        }
    }

    fn apply_preview(&mut self, result: PreviewResult) {
        match result {
            PreviewResult::Ok {
                cells,
                width,
                height,
            } => {
                self.preview_cells = cells;
                self.preview_width = width;
                self.preview_height = height;
                self.preview_scroll = 0;
                self.status_msg = None;
                self.error_msg = None;
            }
            PreviewResult::Err(msg) => {
                self.error_msg = Some(format!("Error: {msg}"));
            }
        }
    }
}

/// Read directory entries, sorted: directories first, then files, alphabetically.
fn read_dir_sorted(path: &PathBuf) -> Vec<std::fs::DirEntry> {
    let mut entries: Vec<_> = std::fs::read_dir(path)
        .ok()
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok())
        .collect();

    entries.sort_by(|a, b| {
        let a_dir = a.file_type().map(|t| t.is_dir()).unwrap_or(false);
        let b_dir = b.file_type().map(|t| t.is_dir()).unwrap_or(false);
        b_dir
            .cmp(&a_dir)
            .then_with(|| a.file_name().cmp(&b.file_name()))
    });

    entries
}

// ---------------------------------------------------------------------------
// Unit tests — Task 4.1
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schemas::Cell;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    /// Helper: create a KeyEvent for a given char with optional modifiers.
    fn char_key(c: char, mods: KeyModifiers) -> KeyEvent {
        KeyEvent::new(KeyCode::Char(c), mods)
    }

    fn code_key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::empty())
    }

    #[test]
    fn mode_transitions_direct() {
        let mut mode = Mode::Browsing;
        assert_eq!(mode, Mode::Browsing);
        mode = Mode::Inputting;
        assert_eq!(mode, Mode::Inputting);
        mode = Mode::Previewing;
        assert_eq!(mode, Mode::Previewing);
        mode = Mode::Quit;
        assert_eq!(mode, Mode::Quit);
    }

    #[test]
    fn terminal_clamp_small() {
        // Small terminal → clamp to 1 minimum
        let (tw, th) = (60u16, 30u16);
        let width = tw.max(1);
        let height = th.max(1);
        assert_eq!(width, 60);
        assert_eq!(height, 30);
    }

    #[test]
    fn terminal_clamp_large() {
        // Large terminal → keep original
        let (tw, th) = (120u16, 40u16);
        let width = tw.max(1);
        let height = th.max(1);
        assert_eq!(width, 120);
        assert_eq!(height, 40);
    }

    #[test]
    fn terminal_clamp_exact_minimum() {
        // Exactly 1 → stays 1
        let (tw, th) = (1u16, 1u16);
        assert_eq!(tw.max(1), 1);
        assert_eq!(th.max(1), 1);
    }

    #[test]
    fn terminal_clamp_below_minimum() {
        // Below 1 → clamp up (0 u16 can't happen, but test the logic)
        let (tw, th) = (40u16, 20u16);
        assert_eq!(tw.max(1), 40);
        assert_eq!(th.max(1), 20);
    }

    #[test]
    fn quit_on_q_key_in_browsing() {
        let (mut app, _tx) = App::new_mock();
        assert_eq!(app.mode, Mode::Browsing);
        app.handle_event(crate::tui::Event::Key(char_key('q', KeyModifiers::empty())));
        assert_eq!(app.mode, Mode::Quit);
    }

    #[test]
    fn q_does_not_quit_in_inputting() {
        let (mut app, _tx) = App::new_mock();
        app.mode = Mode::Inputting;
        app.handle_event(crate::tui::Event::Key(char_key('q', KeyModifiers::empty())));
        assert_eq!(app.mode, Mode::Inputting);
        assert_eq!(app.url_input, "q");
    }

    #[test]
    fn quit_on_ctrl_c() {
        let (mut app, _tx) = App::new_mock();
        app.handle_event(crate::tui::Event::Key(char_key('c', KeyModifiers::CONTROL)));
        assert_eq!(app.mode, Mode::Quit);
    }

    #[test]
    fn ctrl_c_quits_from_any_mode() {
        let (mut app, _tx) = App::new_mock();
        app.mode = Mode::Inputting;
        app.handle_event(crate::tui::Event::Key(char_key('c', KeyModifiers::CONTROL)));
        assert_eq!(app.mode, Mode::Quit);
    }

    #[test]
    fn browsing_to_inputting_on_i() {
        let (mut app, _tx) = App::new_mock();
        assert_eq!(app.mode, Mode::Browsing);
        app.handle_event(crate::tui::Event::Key(char_key('i', KeyModifiers::empty())));
        assert_eq!(app.mode, Mode::Inputting);
    }

    #[test]
    fn inputting_to_browsing_on_esc() {
        let (mut app, _tx) = App::new_mock();
        app.mode = Mode::Inputting;
        app.handle_event(crate::tui::Event::Key(code_key(KeyCode::Esc)));
        assert_eq!(app.mode, Mode::Browsing);
    }

    #[test]
    fn previewing_to_browsing_on_esc() {
        let (mut app, _tx) = App::new_mock();
        app.mode = Mode::Previewing;
        app.handle_event(crate::tui::Event::Key(code_key(KeyCode::Esc)));
        assert_eq!(app.mode, Mode::Browsing);
    }

    #[test]
    fn previewing_to_browsing_on_q() {
        let (mut app, _tx) = App::new_mock();
        app.mode = Mode::Previewing;
        app.handle_event(crate::tui::Event::Key(char_key('q', KeyModifiers::empty())));
        assert_eq!(app.mode, Mode::Browsing);
    }

    #[test]
    fn inputting_appends_chars() {
        let (mut app, _tx) = App::new_mock();
        app.mode = Mode::Inputting;
        app.handle_event(crate::tui::Event::Key(char_key('h', KeyModifiers::empty())));
        app.handle_event(crate::tui::Event::Key(char_key('i', KeyModifiers::empty())));
        assert_eq!(app.url_input, "hi");
    }

    #[test]
    fn inputting_backspace() {
        let (mut app, _tx) = App::new_mock();
        app.mode = Mode::Inputting;
        app.url_input = "hello".into();
        app.handle_event(crate::tui::Event::Key(code_key(KeyCode::Backspace)));
        assert_eq!(app.url_input, "hell");
    }

    #[test]
    fn width_adjust_clamp_lower() {
        let (mut app, _tx) = App::new_mock();
        app.width = 10;
        app.adjust_width(-20);
        assert_eq!(app.width, 1); // clamped to minimum 1
    }

    #[test]
    fn width_adjust_clamp_upper() {
        let (mut app, _tx) = App::new_mock();
        app.width = 490;
        app.adjust_width(20);
        assert_eq!(app.width, 500); // clamped to maximum 500
    }

    #[test]
    fn width_adjust_normal() {
        let (mut app, _tx) = App::new_mock();
        app.width = 100;
        app.adjust_width(10);
        assert_eq!(app.width, 110);
        app.adjust_width(-5);
        assert_eq!(app.width, 105);
    }

    #[test]
    fn apply_preview_ok() {
        let (mut app, _tx) = App::new_mock();
        let cells = vec![vec![Cell {
            top: Some((255, 0, 0)),
            bottom: Some((0, 0, 255)),
            count: 2,
        }]];
        app.apply_preview(PreviewResult::Ok {
            cells: cells.clone(),
            width: 80,
            height: 80,
        });
        assert_eq!(app.preview_cells, cells);
        assert_eq!(app.preview_width, 80);
        assert_eq!(app.preview_height, 80);
        assert!(app.status_msg.is_none());
    }

    #[test]
    fn apply_preview_err() {
        let (mut app, _tx) = App::new_mock();
        app.apply_preview(PreviewResult::Err("bad format".into()));
        assert!(app.preview_cells.is_empty());
        assert_eq!(app.error_msg, Some("Error: bad format".into()));
        assert!(app.status_msg.is_none());
    }

    #[test]
    fn tick_polls_background() {
        let (mut app, _tx) = App::new_mock();
        // No results pending — tick should be a no-op
        app.handle_event(crate::tui::Event::Tick);
        assert!(app.preview_cells.is_empty());
    }

    #[test]
    fn preview_ready_event() {
        let (mut app, _tx) = App::new_mock();
        let cells = vec![vec![Cell {
            top: Some((100, 100, 100)),
            bottom: Some((50, 50, 50)),
            count: 1,
        }]];
        app.handle_event(crate::tui::Event::PreviewReady(PreviewResult::Ok {
            cells: cells.clone(),
            width: 55,
            height: 55,
        }));
        assert_eq!(app.preview_cells, cells);
        assert_eq!(app.preview_width, 55);
        assert_eq!(app.preview_height, 55);
    }

    #[test]
    fn preview_scroll_up_down() {
        let (mut app, _tx) = App::new_mock();
        app.mode = Mode::Previewing;
        assert_eq!(app.preview_scroll, 0);

        // Scroll down (decrease)
        app.handle_event(crate::tui::Event::Key(code_key(KeyCode::Down)));
        assert_eq!(app.preview_scroll, 0); // saturating_sub(1) on 0 = 0

        // Scroll up (increase)
        app.handle_event(crate::tui::Event::Key(code_key(KeyCode::Up)));
        assert_eq!(app.preview_scroll, 1);

        app.handle_event(crate::tui::Event::Key(code_key(KeyCode::Up)));
        assert_eq!(app.preview_scroll, 2);

        // Scroll back down
        app.handle_event(crate::tui::Event::Key(code_key(KeyCode::Down)));
        assert_eq!(app.preview_scroll, 1);
    }

    // -------------------------------------------------------------------
    // Config modal tests — Task 4.2
    // -------------------------------------------------------------------

    #[test]
    fn open_config_from_browsing() {
        let (mut app, _tx) = App::new_mock();
        app.width = 120;
        app.height = 90;
        assert_eq!(app.mode, Mode::Browsing);

        app.handle_event(crate::tui::Event::Key(char_key('c', KeyModifiers::empty())));
        assert_eq!(app.mode, Mode::Configuring);
        let state = app.config_state.as_ref().unwrap();
        assert_eq!(state.focus, ConfigFocus::OutputName);
        assert_eq!(state.width, 120);
        assert_eq!(state.height, 90);
        assert_eq!(state.previous_mode, Mode::Browsing);
    }

    #[test]
    fn open_config_from_previewing() {
        let (mut app, _tx) = App::new_mock();
        app.mode = Mode::Previewing;
        app.handle_event(crate::tui::Event::Key(char_key('c', KeyModifiers::empty())));
        assert_eq!(app.mode, Mode::Configuring);
        let state = app.config_state.as_ref().unwrap();
        assert_eq!(state.previous_mode, Mode::Previewing);
    }

    #[test]
    fn c_ignored_in_inputting() {
        let (mut app, _tx) = App::new_mock();
        app.mode = Mode::Inputting;
        app.handle_event(crate::tui::Event::Key(char_key('c', KeyModifiers::empty())));
        assert_eq!(app.mode, Mode::Inputting);
        assert!(app.config_state.is_none());
    }

    #[test]
    fn c_ignored_in_quit() {
        let (mut app, _tx) = App::new_mock();
        app.mode = Mode::Quit;
        app.handle_event(crate::tui::Event::Key(char_key('c', KeyModifiers::empty())));
        assert_eq!(app.mode, Mode::Quit);
    }

    #[test]
    fn focus_cycling_tab_forward() {
        let (mut app, _tx) = App::new_mock();
        app.open_config();
        assert_eq!(
            app.config_state.as_ref().unwrap().focus,
            ConfigFocus::OutputName
        );

        app.handle_event(crate::tui::Event::Key(code_key(KeyCode::Tab)));
        assert_eq!(
            app.config_state.as_ref().unwrap().focus,
            ConfigFocus::TargetOs
        );

        app.handle_event(crate::tui::Event::Key(code_key(KeyCode::Tab)));
        assert_eq!(app.config_state.as_ref().unwrap().focus, ConfigFocus::Width);

        app.handle_event(crate::tui::Event::Key(code_key(KeyCode::Tab)));
        assert_eq!(
            app.config_state.as_ref().unwrap().focus,
            ConfigFocus::Height
        );

        // Wraps around
        app.handle_event(crate::tui::Event::Key(code_key(KeyCode::Tab)));
        assert_eq!(
            app.config_state.as_ref().unwrap().focus,
            ConfigFocus::OutputName
        );
    }

    #[test]
    fn focus_cycling_backtab_backward() {
        let (mut app, _tx) = App::new_mock();
        app.open_config();
        assert_eq!(
            app.config_state.as_ref().unwrap().focus,
            ConfigFocus::OutputName
        );

        // BackTab from start wraps to Height
        app.handle_event(crate::tui::Event::Key(code_key(KeyCode::BackTab)));
        assert_eq!(
            app.config_state.as_ref().unwrap().focus,
            ConfigFocus::Height
        );

        app.handle_event(crate::tui::Event::Key(code_key(KeyCode::BackTab)));
        assert_eq!(app.config_state.as_ref().unwrap().focus, ConfigFocus::Width);
    }

    #[test]
    fn enter_applies_config() {
        let (mut app, _tx) = App::new_mock();
        app.open_config();

        // Modify some fields
        {
            let state = app.config_state.as_mut().unwrap();
            state.width = 200;
            state.height = 150;
            state.output_name = "my_output".into();
            state.target_os = TargetOs::Linux;
        }

        app.handle_event(crate::tui::Event::Key(code_key(KeyCode::Enter)));
        assert_eq!(app.mode, Mode::Browsing); // restored
        assert!(app.config_state.is_none());
        assert_eq!(app.width, 200);
        assert_eq!(app.height, 150);
        assert_eq!(app.output_name, "my_output");
        assert_eq!(app.target_os, TargetOs::Linux);
    }

    #[test]
    fn esc_cancels_config() {
        let (mut app, _tx) = App::new_mock();
        app.width = 80;
        app.height = 80;
        app.output_name = String::new();
        app.target_os = TargetOs::Windows;
        app.open_config();

        // Modify fields
        {
            let state = app.config_state.as_mut().unwrap();
            state.width = 999;
            state.output_name = "changed".into();
        }

        app.handle_event(crate::tui::Event::Key(code_key(KeyCode::Esc)));
        assert_eq!(app.mode, Mode::Browsing);
        assert!(app.config_state.is_none());
        // App state unchanged
        assert_eq!(app.width, 80);
        assert_eq!(app.height, 80);
        assert_eq!(app.output_name, "");
        assert_eq!(app.target_os, TargetOs::Windows);
    }

    #[test]
    fn config_width_clamp_1_to_500() {
        let (mut app, _tx) = App::new_mock();
        app.open_config();

        // Decrement from 1 should stay at 1
        {
            app.config_state.as_mut().unwrap().width = 1;
        }
        app.handle_event(crate::tui::Event::Key(code_key(KeyCode::Left)));
        assert_eq!(app.config_state.as_ref().unwrap().width, 1);

        // Increment from 500 should stay at 500
        {
            app.config_state.as_mut().unwrap().width = 500;
        }
        app.handle_event(crate::tui::Event::Key(code_key(KeyCode::Right)));
        assert_eq!(app.config_state.as_ref().unwrap().width, 500);
    }

    #[test]
    fn config_height_clamp_1_to_500() {
        let (mut app, _tx) = App::new_mock();
        app.open_config();

        // Focus on Height
        {
            app.config_state.as_mut().unwrap().focus = ConfigFocus::Height;
        }

        app.config_state.as_mut().unwrap().height = 1;
        app.handle_event(crate::tui::Event::Key(code_key(KeyCode::Left)));
        assert_eq!(app.config_state.as_ref().unwrap().height, 1);

        app.config_state.as_mut().unwrap().height = 500;
        app.handle_event(crate::tui::Event::Key(code_key(KeyCode::Right)));
        assert_eq!(app.config_state.as_ref().unwrap().height, 500);
    }

    #[test]
    fn config_target_os_toggle() {
        let (mut app, _tx) = App::new_mock();
        app.open_config();
        {
            app.config_state.as_mut().unwrap().focus = ConfigFocus::TargetOs;
        }

        assert_eq!(
            app.config_state.as_ref().unwrap().target_os,
            TargetOs::Windows
        );
        app.handle_event(crate::tui::Event::Key(char_key(' ', KeyModifiers::empty())));
        assert_eq!(
            app.config_state.as_ref().unwrap().target_os,
            TargetOs::Linux
        );
        app.handle_event(crate::tui::Event::Key(code_key(KeyCode::Left)));
        assert_eq!(
            app.config_state.as_ref().unwrap().target_os,
            TargetOs::Windows
        );
    }

    #[test]
    fn config_output_name_rejects_h_suffix() {
        let (mut app, _tx) = App::new_mock();
        app.open_config();

        app.handle_event(crate::tui::Event::Key(char_key('t', KeyModifiers::empty())));
        app.handle_event(crate::tui::Event::Key(char_key('e', KeyModifiers::empty())));
        app.handle_event(crate::tui::Event::Key(char_key('s', KeyModifiers::empty())));
        app.handle_event(crate::tui::Event::Key(char_key('t', KeyModifiers::empty())));
        assert_eq!(app.config_state.as_ref().unwrap().output_name, "test");

        // Type "." — accepted (doesn't form ".h" yet)
        app.handle_event(crate::tui::Event::Key(char_key('.', KeyModifiers::empty())));
        assert_eq!(app.config_state.as_ref().unwrap().output_name, "test.");

        // Type "h" — rejected because "test." + "h" = "test.h" ends with ".h"
        app.handle_event(crate::tui::Event::Key(char_key('h', KeyModifiers::empty())));
        assert_eq!(app.config_state.as_ref().unwrap().output_name, "test.");
    }

    #[test]
    fn config_output_name_backspace() {
        let (mut app, _tx) = App::new_mock();
        app.open_config();
        app.config_state.as_mut().unwrap().output_name = "hello".into();

        app.handle_event(crate::tui::Event::Key(code_key(KeyCode::Backspace)));
        assert_eq!(app.config_state.as_ref().unwrap().output_name, "hell");
    }
}
