use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufWriter, Write};

use crate::schemas::{Cell, Rgb};

/// Write a C++ header file containing the image as ANSI truecolor output.
///
/// The header declares individual `FG1`, `FG2`... and `BG1`, `BG2`... color
/// variables (scoped inside a function to avoid symbol clashes when multiple
/// headers are included), plus helper functions `enable_truecolor()` and
/// `repeat_pixel()`.
pub fn write_cpp_header(name: &str, rows: &[Vec<Cell>]) -> io::Result<()> {
    // 1. Collect unique palette (in order of first appearance)
    let mut palette: Vec<Rgb> = Vec::new();
    let mut color_index: HashMap<Rgb, usize> = HashMap::new();

    for row in rows {
        for cell in row {
            for c in [cell.top, cell.bottom] {
                if !color_index.contains_key(&c) {
                    color_index.insert(c, palette.len());
                    palette.push(c);
                }
            }
        }
    }

    let archivo = File::create(format!("{}.h", name))?;
    let mut w = BufWriter::new(archivo);

    writeln!(w, "#pragma once")?;
    writeln!(w, "#include <iostream>")?;
    writeln!(w, "#include <string>")?;
    writeln!(w, "#include <windows.h>")?;
    writeln!(w, "using namespace std;")?;
    writeln!(w)?;

    writeln!(w, "void {}_enable_truecolor() {{", name)?;
    writeln!(w, "    SetConsoleOutputCP(437);")?;
    writeln!(w, "    HANDLE hOut = GetStdHandle(STD_OUTPUT_HANDLE);")?;
    writeln!(w, "    DWORD mode = 0;")?;
    writeln!(w, "    GetConsoleMode(hOut, &mode);")?;
    writeln!(
        w,
        "    SetConsoleMode(hOut, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING);"
    )?;
    writeln!(w, "}}")?;
    writeln!(w)?;

    writeln!(
        w,
        "string repeat_pixel(int count, char c = (char)223) {{"
    )?;
    writeln!(w, "    string result;")?;
    writeln!(w, "    for (int i = 0; i < count; i++) {{")?;
    writeln!(w, "        result += c;")?;
    writeln!(w, "    }}")?;
    writeln!(w, "    return result;")?;
    writeln!(w, "}}")?;
    writeln!(w)?;

    writeln!(w, "void {}() {{", name)?;
    writeln!(w, "    {}_enable_truecolor();", name)?;
    writeln!(w)?;

    // 2. Declare one variable per color: FG1, FG2... and BG1, BG2...
    for (i, rgb) in palette.iter().enumerate() {
        writeln!(
            w,
            "    const string FG{} = \"\\033[38;2;{};{};{}m\";",
            i + 1,
            rgb.0,
            rgb.1,
            rgb.2
        )?;
    }
    writeln!(w)?;
    for (i, rgb) in palette.iter().enumerate() {
        writeln!(
            w,
            "    const string BG{} = \"\\033[48;2;{};{};{}m\";",
            i + 1,
            rgb.0,
            rgb.1,
            rgb.2
        )?;
    }
    writeln!(w)?;

    // 3. Draw using named variables
    for row in rows {
        for cell in row {
            let top_n = color_index[&cell.top] + 1;
            let bottom_n = color_index[&cell.bottom] + 1;
            write!(
                w,
                "    cout << FG{} << BG{} << repeat_pixel({});",
                top_n,
                bottom_n,
                cell.count
            )?;
        }
        writeln!(w, "    cout << \"\\033[0m\" << endl;")?;
    }

    writeln!(w, "}}")?;
    Ok(())
}
