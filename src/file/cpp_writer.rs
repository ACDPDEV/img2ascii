use std::fs::File;
use std::io::{self, BufWriter, Write};

use crate::schemas::{Cell, Rgb};

/// UTF-8 bytes for the glyph read from `QUADRANTS[12]` in
/// Common/UnicodeGlyphs.h. FG=top / BG=bottom matches the classic
/// "upper half block" technique: ▀ (U+2580).
///
/// NOTE: this is an assumption. If QUADRANTS[12] is a different glyph,
/// change this one constant and everything downstream still works.
const PIXEL_GLYPH: &str = "\u{2580}"; // ▀

/// Write a C++ header containing the image pre-rendered as a single
/// ANSI truecolor string constant.
///
/// All the heavy lifting (escape codes, run-length expansion of
/// repeated pixels, RESET/newline) happens here in Rust, once, at
/// asset-build time. The generated header just holds a `const string`
/// — no runtime concatenation, which matters since this gets pulled
/// into animations.
///
/// Windows console setup (codepage, virtual terminal processing) is
/// assumed to already be handled elsewhere and is intentionally not
/// emitted here.
///
/// If `bg_color` is provided, transparent pixels (None bottom) will use
/// that color as background instead of inheriting the previous color.
pub fn write_cpp_header(name: &str, rows: &[Vec<Cell>], bg_color: Option<Rgb>) -> io::Result<()> {
    let mut lines: Vec<String> = Vec::with_capacity(rows.len());

    for row in rows {
        let mut line = String::new();
        for cell in row {
            // Determine glyph: ▀ if top shown, ▄ if only bottom, space if both transparent
            let glyph = match (cell.top, cell.bottom) {
                (Some(_), Some(_)) | (Some(_), None) | (None, Some(_)) => {
                    if cell.top.is_some() {
                        PIXEL_GLYPH
                    } else {
                        "\u{2584}"
                    }
                }
                (None, None) => " ",
            };

            // Set foreground — reset to terminal default if transparent
            if let Some(fg) = cell.top {
                line.push_str(&format!("\\033[38;2;{};{};{}m", fg.0, fg.1, fg.2));
            } else if let Some(bg) = cell.bottom {
                // Only bottom present: use ▄ with fg=bottom color
                line.push_str(&format!("\\033[38;2;{};{};{}m", bg.0, bg.1, bg.2));
            }
            // top=None, bottom=None: space glyph — no fg code needed

            // Set background — reset to terminal default if transparent
            if cell.top.is_some() {
                if let Some(bg) = cell.bottom {
                    line.push_str(&format!("\\033[48;2;{};{};{}m", bg.0, bg.1, bg.2));
                } else if let Some(bg) = bg_color {
                    line.push_str(&format!("\\033[48;2;{};{};{}m", bg.0, bg.1, bg.2));
                } else {
                    // bottom=None, no bg_color: reset to terminal default
                    line.push_str("\\033[49m");
                }
            } else if cell.bottom.is_some() {
                // top=None: ▄ glyph, upper half must be terminal default
                line.push_str("\\033[49m");
            } else {
                // top=None, bottom=None: fully transparent
                if let Some(bg) = bg_color {
                    line.push_str(&format!("\\033[48;2;{};{};{}m", bg.0, bg.1, bg.2));
                } else {
                    line.push_str("\\033[0m");
                }
            }

            for _ in 0..cell.count {
                line.push_str(glyph);
            }
        }
        line.push_str("\\033[0m");
        lines.push(line);
    }

    let archivo = File::create(format!("{}.h", name))?;
    let mut w = BufWriter::new(archivo);

    writeln!(w, "#pragma once")?;
    writeln!(w)?;
    writeln!(w, "#include <string>")?;
    writeln!(w, "#include <vector>")?;
    writeln!(w)?;
    writeln!(
        w,
        "// ANSI truecolor sprite, precomputed at build time — zero runtime cost."
    )?;
    write!(w, "inline const std::vector<std::string> {} = {{", name)?;
    for (i, line) in lines.iter().enumerate() {
        if i > 0 {
            write!(w, ", ")?;
        }
        write!(w, "\"{}\"", line)?;
    }
    writeln!(w, "}};")?;

    Ok(())
}

/// Write a barrel header that just `#include`s every generated sprite
/// header, so consumers only need one `#include "barrel.h"` to pull
/// in all the sprites instead of listing each one by hand.
///
/// `sprite_names` must match the `name` values previously passed to
/// `write_cpp_header` (without the `.h` extension). This function does
/// not generate the sprites themselves — call `write_cpp_header` for
/// each one first.
pub fn write_barrel_header(barrel_name: &str, sprite_names: &[&str]) -> io::Result<()> {
    let archivo = File::create(format!("{}.h", barrel_name))?;
    let mut w = BufWriter::new(archivo);

    writeln!(w, "#pragma once")?;
    writeln!(w)?;
    for name in sprite_names {
        writeln!(w, "#include \"{}.h\"", name)?;
    }

    Ok(())
}

/// Alias for `write_barrel_header` with the `cpp_write_` prefix.
pub fn cpp_write_barrel(barrel_name: &str, sprite_names: &[&str]) -> io::Result<()> {
    write_barrel_header(barrel_name, sprite_names)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_rows() -> Vec<Vec<Cell>> {
        vec![vec![Cell {
            top: Some((255, 0, 0)),
            bottom: Some((0, 0, 255)),
            count: 2,
        }]]
    }

    #[test]
    fn output_is_pure_ansi() {
        let dir = std::env::temp_dir().join("img2ascii_test_ansi");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("test_ansi");
        let name = path.to_string_lossy();

        write_cpp_header(&name, &test_rows(), None).unwrap();

        let content = std::fs::read_to_string(format!("{}.h", name)).unwrap();
        assert!(
            content.contains("ANSI truecolor"),
            "Output must have ANSI comment"
        );
        assert!(
            content.contains("\\033[38;2;"),
            "Output must use foreground escape codes"
        );
        assert!(
            content.contains("\\033[48;2;"),
            "Output must use background escape codes when transparent_bg=false"
        );
        assert!(
            content.contains("#pragma once"),
            "Output must have pragma once"
        );
        assert!(
            content.contains("#include <string>"),
            "Output must include <string>"
        );

        let _ = std::fs::remove_file(format!("{}.h", name));
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn transparent_bg_still_emits_background_codes() {
        let dir = std::env::temp_dir().join("img2ascii_test_transparent");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("test_transparent");
        let name = path.to_string_lossy();

        write_cpp_header(&name, &test_rows(), None).unwrap();

        let content = std::fs::read_to_string(format!("{}.h", name)).unwrap();
        assert!(
            content.contains("\\033[38;2;"),
            "Must emit foreground escape codes"
        );
        assert!(
            content.contains("\\033[48;2;"),
            "Must emit background escape codes even when transparent_bg=true — \
             transparent_bg no longer suppresses bg codes"
        );

        let _ = std::fs::remove_file(format!("{}.h", name));
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn transparent_bg_with_none_bottom() {
        let dir = std::env::temp_dir().join("img2ascii_test_transparent_none");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("test_transparent_none");
        let name = path.to_string_lossy();

        let rows = vec![vec![Cell {
            top: Some((255, 0, 0)),
            bottom: None,
            count: 2,
        }]];

        // None bottom: reset bg to terminal default
        write_cpp_header(&name, &rows, None).unwrap();
        let content = std::fs::read_to_string(format!("{}.h", name)).unwrap();
        assert!(
            !content.contains("\\033[48;2;"),
            "None bottom must not emit background color"
        );
        assert!(
            content.contains("\\033[49m"),
            "None bottom must emit bg reset to terminal default"
        );

        let _ = std::fs::remove_file(format!("{}.h", name));
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn none_top_with_some_bottom_omits_bg_escape() {
        let dir = std::env::temp_dir().join("img2ascii_test_none_top");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("test_none_top");
        let name = path.to_string_lossy();

        let rows = vec![vec![Cell {
            top: None,
            bottom: Some((0, 0, 255)),
            count: 1,
        }]];

        write_cpp_header(&name, &rows, None).unwrap();
        let content = std::fs::read_to_string(format!("{}.h", name)).unwrap();

        // ▄ glyph: fg = bottom color (lower half), bg reset to terminal default
        assert!(
            content.contains("\\033[38;2;0;0;255m"),
            "Must emit fg=bottom for▄ glyph"
        );
        assert!(
            !content.contains("\\033[48;2;"),
            "Must NOT emit bg color — upper half must stay default"
        );
        assert!(
            content.contains("\\033[49m"),
            "Must emit bg reset to terminal default for upper half"
        );

        let _ = std::fs::remove_file(format!("{}.h", name));
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn mixed_cells_bg_and_none_preserves_previous() {
        let dir = std::env::temp_dir().join("img2ascii_test_mixed");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("test_mixed");
        let name = path.to_string_lossy();

        let rows = vec![vec![
            Cell {
                top: Some((255, 0, 0)),
                bottom: Some((0, 0, 255)),
                count: 1,
            },
            Cell {
                top: Some((0, 255, 0)),
                bottom: None,
                count: 1,
            },
        ]];

        write_cpp_header(&name, &rows, None).unwrap();
        let content = std::fs::read_to_string(format!("{}.h", name)).unwrap();

        // Cell 1 sets bg blue
        assert!(
            content.contains("\\033[48;2;0;0;255m"),
            "Cell 1 must set bg to blue"
        );
        // Cell 2: bottom=None → reset bg to terminal default
        assert!(
            content.contains("\\033[49m"),
            "Cell 2 with None bottom must reset bg to terminal default"
        );

        let _ = std::fs::remove_file(format!("{}.h", name));
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn fully_transparent_cells_emit_full_reset_before_space() {
        let dir = std::env::temp_dir().join("img2ascii_test_fully_transparent");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("test_fully_transparent");
        let name = path.to_string_lossy();

        let rows = vec![vec![Cell {
            top: None,
            bottom: None,
            count: 2,
        }]];

        // No bg_color → full reset
        write_cpp_header(&name, &rows, None).unwrap();
        let content = std::fs::read_to_string(format!("{}.h", name)).unwrap();
        assert!(
            content.contains("\\033[0m"),
            "Fully transparent cell must emit full reset before space"
        );
        assert!(
            !content.contains("\\033[39m"),
            "Fully transparent cell must NOT emit fg reset"
        );
        assert!(
            !content.contains("\\033[49m"),
            "Fully transparent cell must NOT emit bg reset"
        );

        let _ = std::fs::remove_file(format!("{}.h", name));
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn bg_color_used_for_fully_transparent_cells() {
        let dir = std::env::temp_dir().join("img2ascii_test_fully_transparent_bg");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("test_fully_transparent_bg");
        let name = path.to_string_lossy();

        let rows = vec![vec![Cell {
            top: None,
            bottom: None,
            count: 2,
        }]];

        // bg_color provided → space gets that background
        let bg = Some((30, 30, 50));
        write_cpp_header(&name, &rows, bg).unwrap();
        let content = std::fs::read_to_string(format!("{}.h", name)).unwrap();
        assert!(
            content.contains("\\033[48;2;30;30;50m"),
            "Fully transparent cell must use bg_color as background"
        );

        let _ = std::fs::remove_file(format!("{}.h", name));
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn bg_color_used_for_transparent_bottom() {
        let dir = std::env::temp_dir().join("img2ascii_test_bg_color");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("test_bg_color");
        let name = path.to_string_lossy();

        let rows = vec![vec![Cell {
            top: Some((255, 0, 0)),
            bottom: None,
            count: 1,
        }]];

        let bg = Some((0, 0, 255));
        write_cpp_header(&name, &rows, bg).unwrap();
        let content = std::fs::read_to_string(format!("{}.h", name)).unwrap();
        assert!(
            content.contains("\\033[38;2;255;0;0m"),
            "Must emit fg=red for top pixel"
        );
        assert!(
            content.contains("\\033[48;2;0;0;255m"),
            "Must use bg_color for transparent bottom"
        );

        let _ = std::fs::remove_file(format!("{}.h", name));
        let _ = std::fs::remove_dir(&dir);
    }
}
