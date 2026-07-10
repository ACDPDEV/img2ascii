use crate::schemas::Cell;

/// Print an ANSI truecolor preview of the image to stdout.
///
/// Each `Cell` represents a vertical pixel pair rendered using block characters:
/// - Both top & bottom present: ▀ (U+2580) — fg=top, bg=bottom
/// - Only bottom present:      ▀ (U+2580) — fg=top, bg=default
/// - Only top present:         ▄ (U+2584) — fg=bottom, bg=default
/// - Neither present:          (space)    — fully transparent
pub fn print_preview(rows: &[Vec<Cell>]) {
    for row in rows {
        let mut line = String::new();
        for cell in row {
            let glyph = match (cell.top, cell.bottom) {
                (Some(_), Some(_)) | (Some(_), None) | (None, Some(_)) => {
                    // Determine character: ▀ if top is shown, ▄ if only bottom
                    if cell.top.is_some() { '\u{2580}' } else { '\u{2584}' }
                }
                (None, None) => ' ', // Fully transparent — invisible
            };

            // Set foreground
            if let Some(fg) = cell.top {
                line.push_str(&format!("\x1b[38;2;{};{};{}m", fg.0, fg.1, fg.2));
            } else if let Some(bg) = cell.bottom {
                // Only bottom present: use ▄ with fg=bottom color
                line.push_str(&format!("\x1b[38;2;{};{};{}m", bg.0, bg.1, bg.2));
            } else {
                line.push_str("\x1b[39m");
            }

            // Set background — only emit bg color for ▀ (top present),
            // because ▄ (top absent) uses fg for the lower half and
            // the upper half must stay terminal default.
            if cell.top.is_some() {
                if let Some(bg) = cell.bottom {
                    line.push_str(&format!("\x1b[48;2;{};{};{}m", bg.0, bg.1, bg.2));
                } else {
                    // Reset bg — required even for spaces (they show bg color)
                    line.push_str("\x1b[49m");
                }
            } else {
                // ▄ glyph: upper half must be default, not bottom color
                line.push_str("\x1b[49m");
            }

            for _ in 0..cell.count {
                line.push(glyph);
            }
        }
        line.push_str("\x1b[0m");
        println!("{}", line);
    }
}
