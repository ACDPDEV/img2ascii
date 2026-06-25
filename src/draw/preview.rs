use crate::schemas::Cell;

/// Print an ANSI truecolor preview of the image to stdout.
///
/// Each `Cell` represents a vertical pixel pair rendered as a ▀ (U+2580)
/// half-block character. The `top` color becomes the foreground, and `bottom`
/// becomes the background via ANSI escape sequences.
pub fn print_preview(rows: &[Vec<Cell>]) {
    for row in rows {
        let mut line = String::new();
        for cell in row {
            line.push_str(&format!(
                "\x1b[38;2;{};{};{}m\x1b[48;2;{};{};{}m",
                cell.top.0, cell.top.1, cell.top.2,
                cell.bottom.0, cell.bottom.1, cell.bottom.2
            ));
            for _ in 0..cell.count {
                line.push('\u{2580}');
            }
        }
        line.push_str("\x1b[0m");
        println!("{}", line);
    }
}
