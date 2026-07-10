pub mod draw;
pub mod file;
pub mod img;
pub mod schemas;
pub mod tui;

use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand};

use crate::schemas::{Rgb, TargetOs};

/// Parse a color string as RGB triplet (e.g. "255,128,0") or hex (e.g. "#FF8000" or "FF8000").
fn parse_color(s: &str) -> anyhow::Result<Rgb> {
    let s = s.trim().trim_start_matches('#');

    // Try hex first: 6 hex digits
    if s.len() == 6 {
        let r = u8::from_str_radix(&s[0..2], 16)?;
        let g = u8::from_str_radix(&s[2..4], 16)?;
        let b = u8::from_str_radix(&s[4..6], 16)?;
        return Ok((r, g, b));
    }

    // Try RGB triplet: "r,g,b"
    let parts: Vec<&str> = s.split(',').collect();
    if parts.len() == 3 {
        let r: u8 = parts[0].trim().parse()?;
        let g: u8 = parts[1].trim().parse()?;
        let b: u8 = parts[2].trim().parse()?;
        return Ok((r, g, b));
    }

    anyhow::bail!("invalid color '{s}': expected hex (#FF8000) or RGB (255,128,0)")
}

#[derive(Parser)]
#[command(
    name = "img2ascii",
    about = "Convert images to ANSI truecolor ASCII art"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Commands>,

    /// Input: file path or HTTP(S) URL (omit to launch TUI)
    pub input: Option<String>,

    /// Output name for the C++ header file (without .h extension)
    #[arg(short, long)]
    pub name: Option<String>,

    /// Maximum width in characters (default: use original image width)
    #[arg(long)]
    pub width: Option<u32>,

    /// Maximum height in characters (default: use original image height)
    #[arg(long)]
    pub height: Option<u32>,

    /// Target OS for C++ header generation: windows or linux
    #[arg(long, value_enum, default_value_t = TargetOsArg::Windows)]
    pub target_os: TargetOsArg,

    /// Launch interactive TUI for live preview
    #[arg(long)]
    pub tui: bool,

    /// Background color for transparent pixels (hex: #FF0000 or RGB: 255,0,0)
    #[arg(long, value_parser = parse_color)]
    pub bg: Option<Rgb>,
}

#[derive(Subcommand)]
pub enum Commands {
    /// Convert an image to ASCII art and optionally generate a C++ header
    Run {
        /// Input: file path or HTTP(S) URL
        input: Option<String>,

        /// Output name for the C++ header file (without .h extension)
        #[arg(short, long)]
        name: Option<String>,

        /// Maximum width in characters (default: use original image width)
        #[arg(long)]
        width: Option<u32>,

        /// Maximum height in characters (default: use original image height)
        #[arg(long)]
        height: Option<u32>,

        /// Target OS for C++ header generation: windows or linux
        #[arg(long, value_enum, default_value_t = TargetOsArg::Windows)]
        target_os: TargetOsArg,

        /// Launch interactive TUI for live preview
        #[arg(long)]
        tui: bool,

        /// Background color for transparent pixels (hex: #FF0000 or RGB: 255,0,0)
        #[arg(long, value_parser = parse_color)]
        bg: Option<Rgb>,
    },
    /// Extract evenly-spaced frames from a GIF as PNG images
    Gif {
        /// Input GIF file path
        #[arg(short, long)]
        input: PathBuf,

        /// Number of frames to extract
        #[arg(short, long)]
        frames: u32,

        /// Output directory for extracted frames
        #[arg(short = 'd', long)]
        output_dir: PathBuf,
    },
    /// Generate a barrel header that includes multiple sprite headers
    Barrel {
        /// Output barrel header name (without .h extension)
        #[arg(short, long)]
        name: String,

        /// List of sprite header names to include (without .h extension)
        #[arg(short, long, value_delimiter = ',')]
        sprites: Vec<String>,
    },
}

#[derive(clap::ValueEnum, Clone, Copy, PartialEq, Eq)]
pub enum TargetOsArg {
    Windows,
    Linux,
}

impl From<TargetOsArg> for TargetOs {
    fn from(arg: TargetOsArg) -> Self {
        match arg {
            TargetOsArg::Windows => TargetOs::Windows,
            TargetOsArg::Linux => TargetOs::Linux,
        }
    }
}

/// Run the img2ascii batch pipeline with parsed CLI arguments.
pub async fn run(
    input: String,
    name: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    _target_os: TargetOs,
    bg_color: Option<Rgb>,
) -> Result<()> {
    let img = img::resolve_source(&input).await?;
    let resized = img::resize_image(img, width, height);
    let rows = img::image_to_color_cells(resized);

    // Derive header name from input if not provided
    let header_name = name.unwrap_or_else(|| {
        std::path::Path::new(&input)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("output")
            .to_string()
    });

    file::write_cpp_header(&header_name, &rows, bg_color)?;
    draw::print_preview(&rows);

    Ok(())
}

/// Extract evenly-spaced frames from a GIF file as PNG images.
pub fn run_gif(input: PathBuf, frames: u32, output_dir: PathBuf) -> Result<()> {
    img::extract_frames(&input, frames, &output_dir)
}

/// Generate a barrel header that includes multiple sprite headers.
pub fn run_barrel(name: String, sprites: Vec<String>) -> Result<()> {
    let sprite_refs: Vec<&str> = sprites.iter().map(|s| s.as_str()).collect();
    file::cpp_write_barrel(&name, &sprite_refs)?;
    Ok(())
}
