use std::path::Path;

use anyhow::{Context, Result};

use crate::schemas::Img;

use super::fetch_image;

/// Load an image from a local file path.
pub fn load_image(path: impl AsRef<Path>) -> Result<Img> {
    let path = path.as_ref();
    image::open(path).with_context(|| format!("loading {}", path.display()))
}

/// Resolve an input string to an image.
///
/// - If the input matches `^https?://`, it is fetched via HTTP.
/// - If the input is an existing file path, it is loaded from disk.
/// - Otherwise, an error is returned.
pub async fn resolve_source(input: &str) -> Result<Img> {
    if input.starts_with("http://") || input.starts_with("https://") {
        fetch_image(input).await
    } else if Path::new(input).exists() {
        load_image(input)
    } else {
        anyhow::bail!("input must be a URL (http/https) or a file path")
    }
}
