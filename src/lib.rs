pub mod draw;
pub mod file;
pub mod img;
pub mod schemas;
pub mod tui;

use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};

use crate::schemas::{Rgb, TargetOs};

/// Sanitize a string to be a valid C++ identifier.
/// Replaces non-alphanumeric/underscore chars with '_', prefixes with '_' if starts with digit.
fn sanitize_cpp_identifier(s: &str) -> String {
    let mut result = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            result.push(c);
        } else {
            result.push('_');
        }
    }
    if result.is_empty() {
        result.push('_');
    } else if result.chars().next().unwrap().is_ascii_digit() {
        result.insert(0, '_');
    }
    result
}

/// Sanitize a string to be a safe filename (cross-platform).
/// Replaces filesystem-forbidden characters with '_'.
fn sanitize_filename(s: &str) -> String {
    // Trim leading/trailing spaces and dots (Windows forbids these)
    let trimmed = s.trim_start_matches(|c: char| c == '.' || c == ' ')
        .trim_end_matches(|c: char| c == '.' || c == ' ');

    // Windows reserved names: CON, PRN, AUX, NUL, COM1-9, LPT1-9
    // Check BEFORE replacing chars so CON.txt, PRN.log etc. are caught
    const RESERVED: &[&str] = &[
        "CON", "PRN", "AUX", "NUL",
        "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9",
        "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    let upper = trimmed.to_uppercase();
    let is_reserved = RESERVED.iter().any(|&r| upper == r || upper.starts_with(&format!("{}.", r)));

    // Forbidden on Windows: <>:"|?* and control chars 0x00-0x1F
    // Also replace path separators and backslash
    const FORBIDDEN: &[char] = &['<', '>', ':', '"', '|', '?', '*', '\\', '/'];
    let mut result = String::with_capacity(trimmed.len());
    for c in trimmed.chars() {
        if c.is_control() || FORBIDDEN.contains(&c) {
            result.push('_');
        } else {
            result.push(c);
        }
    }

    if is_reserved {
        result.insert(0, '_');
    }

    if result.is_empty() {
        result.push('_');
    }
    result
}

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
    /// Convert GIF frames to C++ header files (replaces gif2headers.sh)
    Gif2Headers {
        /// Input GIF file path
        #[arg(short, long)]
        input: PathBuf,

        /// Number of frames to extract (default: 10)
        #[arg(short, long, default_value_t = 10, value_parser = clap::value_parser!(u32).range(1..))]
        frames: u32,

        /// Output base name (default: input filename stem)
        #[arg(short, long)]
        name: Option<String>,

        /// Maximum width in characters (default: native)
        #[arg(long)]
        width: Option<u32>,

        /// Maximum height in characters (default: native)
        #[arg(long)]
        height: Option<u32>,

        /// Background color for transparent pixels (hex: #FF0000 or RGB: 255,0,0)
        #[arg(long, value_parser = parse_color)]
        bg: Option<Rgb>,

        /// Combine all headers into a single .h file
        #[arg(long)]
        single_file: bool,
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
    // Sanitize for C++ identifier validity (also safe for filesystem)
    let header_name = sanitize_cpp_identifier(&header_name);
    let header_name = sanitize_filename(&header_name);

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

/// Convert GIF frames to C++ header files.
///
/// Pipeline: decode GIF → extract N frames in memory → resize → convert to
/// Cell grids → render ANSI lines → emit C++ header(s).
///
/// In `single_file` mode, one `.h` file with shared preamble + multiple
/// inline variables (zero-padded names). Otherwise, individual `.h` files
/// per frame + a barrel header.
pub fn run_gif2headers(
    input: PathBuf,
    frames: u32,
    name: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    bg_color: Option<Rgb>,
    single_file: bool,
) -> Result<()> {
    let mut base_name = name.unwrap_or_else(|| {
        input
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("output")
            .to_string()
    });
    // Windows reserved names: check BEFORE sanitization so CON.txt, PRN.log etc. are caught
    {
        const RESERVED: &[&str] = &[
            "CON", "PRN", "AUX", "NUL",
            "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9",
            "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
        ];
        let upper = base_name.to_uppercase();
        if RESERVED.iter().any(|&r| upper == r || upper.starts_with(&format!("{}.", r))) {
            base_name.insert(0, '_');
        }
    }
    // Sanitize for C++ identifier validity (also safe for filesystem)
    let base_name = sanitize_cpp_identifier(&base_name);
    // Additional filesystem sanitization (reserved names, trailing dots/spaces)
    let base_name = sanitize_filename(&base_name);

    // Step 1: Extract frames in memory
    let dynamic_frames = img::extract_frames_memory(&input, frames)?;

    if dynamic_frames.is_empty() {
        anyhow::bail!("no frames extracted from {}", input.display());
    }

    if dynamic_frames.len() < frames as usize {
        eprintln!(
            "warning: requested {} frames but got {}",
            frames,
            dynamic_frames.len()
        );
    }

    // Step 2: Process each frame
    let mut frame_variables: Vec<(usize, Vec<String>)> = Vec::with_capacity(dynamic_frames.len());

for (i, frame) in dynamic_frames.iter().enumerate() {
        let resized = img::resize_image(frame.clone(), width, height);
        let rows = img::image_to_color_cells(resized);
        let lines = file::render_ansi_lines(&rows, bg_color);
        frame_variables.push((i, lines));
    }

    // Calculate dynamic zero-padding width based on frame count (min 2 digits)
    let frame_count = frame_variables.len();
    let width = frame_count.to_string().len().max(2);

    // Build final frame_variables with correct zero-padded names
    let mut final_frame_variables: Vec<(String, Vec<String>)> = Vec::with_capacity(frame_count);
    for (i, lines) in frame_variables {
        let var_name = format!("{}{:0width$}", base_name, i, width = width);
        final_frame_variables.push((var_name, lines));
    }
    let frame_variables = final_frame_variables;

    // Step 3: Write output
    if single_file {
        let content = file::generate_single_file_header(&base_name, &frame_variables);
        let out_path = format!("{}.h", base_name);
        std::fs::write(&out_path, content)
            .with_context(|| format!("writing single file header to {}", out_path))?;
        eprintln!("Created single-file header: {}", out_path);
    } else {
        // Multi-file mode: individual .h per frame + barrel
        let mut sprite_names: Vec<String> = Vec::with_capacity(frame_variables.len());

        for (var_name, lines) in &frame_variables {
            let content = file::generate_header_string(var_name, lines);
            let out_path = format!("{}.h", var_name);
            std::fs::write(&out_path, content)
                .with_context(|| format!("writing header to {}", out_path))?;
            sprite_names.push(var_name.clone());
        }

        // Write barrel header
        let barrel_name = format!("{}_barrel", base_name);
        let sprite_refs: Vec<&str> = sprite_names.iter().map(|s| s.as_str()).collect();
        file::cpp_write_barrel(&barrel_name, &sprite_refs)?;
        eprintln!(
            "Created {} frame headers + {}.h barrel",
            sprite_names.len(),
            barrel_name
        );
    }

    Ok(())
}
