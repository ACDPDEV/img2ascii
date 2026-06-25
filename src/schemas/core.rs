use image::DynamicImage;
use std::hash::Hash;

/// Type alias for the image crate's DynamicImage.
pub type Img = DynamicImage;

/// RGB color value represented as three 8-bit channels.
pub type Rgb = (u8, u8, u8);

/// A vertical pixel pair for half-block character rendering.
/// `top` maps to the foreground, `bottom` to the background of a ▀ character.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Cell {
    pub top: Rgb,
    pub bottom: Rgb,
    pub count: u32,
}
