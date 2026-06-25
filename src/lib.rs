pub mod draw;
pub mod file;
pub mod img;
pub mod schemas;

use anyhow::Result;
use clap::Parser;

#[derive(Parser)]
#[command(name = "img2ascii", about = "Convert images to ANSI truecolor ASCII art")]
pub struct Cli {
    /// Input: file path or HTTP(S) URL
    pub input: String,

    /// Output name for the C++ header file (without .h extension)
    #[arg(short, long)]
    pub name: Option<String>,

    /// Maximum width in characters
    #[arg(long, default_value_t = 55)]
    pub width: u32,

    /// Maximum height in characters
    #[arg(long, default_value_t = 55)]
    pub height: u32,
}

/// Run the img2ascii pipeline with parsed CLI arguments.
pub async fn run(cli: Cli) -> Result<()> {
    let img = img::resolve_source(&cli.input).await?;
    let resized = img::resize_image(img, cli.width, cli.height);
    let rows = img::image_to_color_cells(resized);

    // Derive header name from input if not provided
    let name = cli.name.unwrap_or_else(|| {
        std::path::Path::new(&cli.input)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("output")
            .to_string()
    });

    file::write_cpp_header(&name, &rows)?;
    draw::print_preview(&rows);

    Ok(())
}
