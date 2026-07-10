use image::GenericImageView;

use crate::schemas::{Cell, Img};

/// Convert an image to rows of color cells for half-block rendering.
///
/// Each cell represents a vertical pair of pixels: `top` becomes the foreground
/// color, `bottom` becomes the background color of a ▀ character.
/// If a pixel has alpha=0 (transparent), the corresponding field is set to `None`.
/// Consecutive columns with the same top/bottom pair are merged into a single cell with an
/// incremented count.
pub fn image_to_color_cells(img: Img) -> Vec<Vec<Cell>> {
    let (w, h) = img.dimensions();
    let rgba = img.to_rgba8();

    let mut rows: Vec<Vec<Cell>> = Vec::with_capacity((h as usize + 1) / 2);

    for y in (0..h).step_by(2) {
        let mut row_cells: Vec<Cell> = Vec::new();
        for x in 0..w {
            let tp = rgba.get_pixel(x, y);
            let top = if tp[3] == 0 { None } else { Some((tp[0], tp[1], tp[2])) };

            // If there is no bottom row (odd height), bottom = top (solid fill)
            let (bottom, bottom_alpha) = if y + 1 < h {
                let bp = rgba.get_pixel(x, y + 1);
                ((bp[0], bp[1], bp[2]), bp[3])
            } else {
                match top {
                    Some(t) => (t, tp[3]),
                    None => ((0, 0, 0), 0),
                }
            };

            // If bottom pixel is transparent (alpha=0), set bottom to None
            let bottom = if bottom_alpha == 0 {
                None
            } else {
                Some(bottom)
            };

            match row_cells.last_mut() {
                Some(cell) if cell.top == top && cell.bottom == bottom => {
                    cell.count += 1;
                }
                _ => row_cells.push(Cell {
                    top,
                    bottom,
                    count: 1,
                }),
            }
        }
        rows.push(row_cells);
    }

    rows
}