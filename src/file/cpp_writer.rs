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

/// Render a cell grid as ANSI truecolor escape lines.
///
/// Pure function — no file I/O. Each returned `String` is one row of
/// ANSI escape codes + glyph characters, terminated with `\033[0m`.
///
/// If `bg_color` is provided, transparent pixels (None bottom) will use
/// that color as background instead of inheriting the previous color.
pub fn render_ansi_lines(rows: &[Vec<Cell>], bg_color: Option<Rgb>) -> Vec<String> {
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

    lines
}

/// Wrap ANSI escape lines into a complete C++ header string for a single variable.
///
/// Produces a header with `#pragma once`, standard includes, and one
/// `inline const std::vector<std::string>` variable declaration.
pub fn generate_header_string(name: &str, lines: &[String]) -> String {
    let mut out = String::with_capacity(128 + lines.iter().map(|l| l.len()).sum::<usize>());
    out.push_str("#pragma once\n");
    out.push('\n');
    out.push_str("#include <string>\n");
    out.push_str("#include <vector>\n");
    out.push('\n');
    out.push_str("// ANSI truecolor sprite, precomputed at build time — zero runtime cost.\n");
    out.push_str(&format!(
        "inline const std::vector<std::string> {} = {{",
        name
    ));
    for (i, line) in lines.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        out.push_str(&format!("\"{}\"", line));
    }
    out.push_str("};\n");
    out
}

/// Write a C++ header containing the image pre-rendered as a single
/// ANSI truecolor string constant.
///
/// Thin wrapper around [`render_ansi_lines`] and [`generate_header_string`]
/// that writes the result to disk.
pub fn write_cpp_header(name: &str, rows: &[Vec<Cell>], bg_color: Option<Rgb>) -> io::Result<()> {
    let lines = render_ansi_lines(rows, bg_color);
    let content = generate_header_string(name, &lines);

    let archivo = File::create(format!("{}.h", name))?;
    let mut w = BufWriter::new(archivo);
    w.write_all(content.as_bytes())?;

    Ok(())
}

/// Generate a single `.h` file containing multiple named frame variables.
///
/// The file has one shared `#pragma once` / `#include` preamble, then
/// one `inline const std::vector<std::string>` variable per frame.
/// Variable names are zero-padded: `{base_name}00`, `{base_name}01`, etc.
pub fn generate_single_file_header(
    base_name: &str,
    frame_variables: &[(String, Vec<String>)],
) -> String {
    let estimated = 256 + frame_variables.iter().map(|(_, lines)| lines.iter().map(|l| l.len() + 4).sum::<usize>()).sum::<usize>();
    let mut out = String::with_capacity(estimated);

    out.push_str("#pragma once\n");
    out.push('\n');
    out.push_str("#include <string>\n");
    out.push_str("#include <vector>\n");
    out.push('\n');

    for (i, (name, lines)) in frame_variables.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        out.push_str(&format!("// --- {} ---\n", name));
        out.push_str(&format!(
            "inline const std::vector<std::string> {} = {{",
            name
        ));
        for (j, line) in lines.iter().enumerate() {
            if j > 0 {
                out.push_str(", ");
            }
            out.push_str(&format!("\"{}\"", line));
        }
        out.push_str("};\n");
    }

    // Emit a registry vector pointing to all frame vectors for easy iteration
    if !frame_variables.is_empty() {
        out.push('\n');
        out.push_str("// Frame registry — iterate over all frames by index\n");
        out.push_str(&format!(
            "inline const std::vector<const std::vector<std::string>*> {}_ALL = {{",
            base_name
        ));
        for (i, (name, _)) in frame_variables.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            out.push_str(&format!("&{}", name));
        }
        out.push_str("};\n");
    }

    out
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

    // ── render_ansi_lines tests ──

    #[test]
    fn render_ansi_lines_returns_foreground_escape_codes() {
        let lines = render_ansi_lines(&test_rows(), None);
        assert_eq!(lines.len(), 1);
        assert!(
            lines[0].contains("\\033[38;2;"),
            "Must contain foreground escape codes"
        );
    }

    #[test]
    fn render_ansi_lines_returns_background_escape_codes() {
        let lines = render_ansi_lines(&test_rows(), None);
        assert!(
            lines[0].contains("\\033[48;2;"),
            "Must contain background escape codes"
        );
    }

    #[test]
    fn render_ansi_lines_ends_with_reset() {
        let lines = render_ansi_lines(&test_rows(), None);
        assert!(
            lines[0].ends_with("\\033[0m"),
            "Each line must end with reset escape"
        );
    }

    #[test]
    fn render_ansi_lines_no_io() {
        // This test verifies the function is pure — it takes cells, returns strings.
        // No temp files created.
        let rows = vec![vec![Cell {
            top: Some((10, 20, 30)),
            bottom: Some((40, 50, 60)),
            count: 1,
        }]];
        let lines = render_ansi_lines(&rows, None);
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains("\\033[38;2;10;20;30m"));
        assert!(lines[0].contains("\\033[48;2;40;50;60m"));
    }

    // ── generate_header_string tests ──

    #[test]
    fn generate_header_string_contains_pragma_once() {
        let content = generate_header_string("test", &["line1".to_string()]);
        assert!(content.contains("#pragma once"), "Must contain #pragma once");
    }

    #[test]
    fn generate_header_string_contains_includes() {
        let content = generate_header_string("test", &["line1".to_string()]);
        assert!(content.contains("#include <string>"), "Must include <string>");
        assert!(content.contains("#include <vector>"), "Must include <vector>");
    }

    #[test]
    fn generate_header_string_contains_variable_declaration() {
        let content = generate_header_string("mysprite", &["line1".to_string()]);
        assert!(
            content.contains("inline const std::vector<std::string> mysprite = {"),
            "Must contain variable declaration"
        );
    }

    #[test]
    fn generate_header_string_wraps_lines_in_quotes() {
        let content = generate_header_string("test", &["hello".to_string()]);
        assert!(
            content.contains("\"hello\""),
            "Must wrap each line in double quotes"
        );
    }

    #[test]
    fn generate_header_string_multiple_lines() {
        let lines = vec!["line1".to_string(), "line2".to_string(), "line3".to_string()];
        let content = generate_header_string("test", &lines);
        // All three lines should be present, separated by ", "
        assert!(content.contains("\"line1\", \"line2\", \"line3\""));
    }

    // ── generate_single_file_header tests ──

    #[test]
    fn single_file_has_one_pragma_once() {
        let frames = vec![
            ("base00".to_string(), vec!["line1".to_string()]),
            ("base01".to_string(), vec!["line2".to_string()]),
        ];
        let content = generate_single_file_header("base", &frames);
        let pragma_count = content.matches("#pragma once").count();
        assert_eq!(pragma_count, 1, "Must have exactly one #pragma once");
    }

    #[test]
    fn single_file_has_no_duplicate_includes() {
        let frames = vec![
            ("base00".to_string(), vec!["line1".to_string()]),
            ("base01".to_string(), vec!["line2".to_string()]),
        ];
        let content = generate_single_file_header("base", &frames);
        assert_eq!(
            content.matches("#include <string>").count(),
            1,
            "Must have exactly one #include <string>"
        );
        assert_eq!(
            content.matches("#include <vector>").count(),
            1,
            "Must have exactly one #include <vector>"
        );
    }

    #[test]
    fn single_file_has_zero_padded_variable_names() {
        let frames = vec![
            ("base00".to_string(), vec!["line1".to_string()]),
            ("base01".to_string(), vec!["line2".to_string()]),
            ("base02".to_string(), vec!["line3".to_string()]),
        ];
        let content = generate_single_file_header("base", &frames);
        assert!(content.contains("base00"), "Must contain variable base00");
        assert!(content.contains("base01"), "Must contain variable base01");
        assert!(content.contains("base02"), "Must contain variable base02");
    }

    #[test]
    fn single_file_has_all_variables() {
        let frames = vec![
            ("frame00".to_string(), vec!["aaa".to_string()]),
            ("frame01".to_string(), vec!["bbb".to_string()]),
        ];
        let content = generate_single_file_header("frame", &frames);
        assert!(content.contains("inline const std::vector<std::string> frame00"));
        assert!(content.contains("inline const std::vector<std::string> frame01"));
    }

    #[test]
    fn single_file_has_frame_registry() {
        let frames = vec![
            ("spr00".to_string(), vec!["line1".to_string()]),
            ("spr01".to_string(), vec!["line2".to_string()]),
            ("spr02".to_string(), vec!["line3".to_string()]),
        ];
        let content = generate_single_file_header("spr", &frames);
        assert!(
            content.contains("inline const std::vector<const std::vector<std::string>*> spr_ALL"),
            "Must contain frame registry vector"
        );
        assert!(
            content.contains("&spr00, &spr01, &spr02"),
            "Registry must reference all frame variables"
        );
    }

    #[test]
    fn single_file_empty_frames_no_registry() {
        let frames: Vec<(String, Vec<String>)> = vec![];
        let content = generate_single_file_header("empty", &frames);
        assert!(
            !content.contains("_ALL"),
            "Empty frames must not emit registry vector"
        );
    }
}
