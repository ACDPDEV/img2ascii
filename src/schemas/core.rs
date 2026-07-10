use image::DynamicImage;
use std::fmt;
use std::hash::Hash;

/// Type alias for the image crate's DynamicImage.
pub type Img = DynamicImage;

/// RGB color value represented as three 8-bit channels.
pub type Rgb = (u8, u8, u8);

/// Target operating system for C++ header generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TargetOs {
    Windows,
    Linux,
}

impl Default for TargetOs {
    fn default() -> Self {
        Self::Windows
    }
}

impl fmt::Display for TargetOs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Windows => write!(f, "Windows"),
            Self::Linux => write!(f, "Linux"),
        }
    }
}

impl TargetOs {
    /// Toggle between Windows and Linux.
    pub fn toggle(self) -> Self {
        match self {
            Self::Windows => Self::Linux,
            Self::Linux => Self::Windows,
        }
    }
}

/// A vertical pixel pair for half-block character rendering.
/// `top` maps to the foreground, `bottom` to the background of a ▀ character.
/// If `top` is `None`, the foreground is transparent (terminal default).
/// If `bottom` is `None`, the background is transparent (terminal default).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Cell {
    pub top: Option<Rgb>,
    pub bottom: Option<Rgb>,
    pub count: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_os_default_is_windows() {
        assert_eq!(TargetOs::default(), TargetOs::Windows);
    }

    #[test]
    fn target_os_toggle_windows_to_linux() {
        assert_eq!(TargetOs::Windows.toggle(), TargetOs::Linux);
    }

    #[test]
    fn target_os_toggle_linux_to_windows() {
        assert_eq!(TargetOs::Linux.toggle(), TargetOs::Windows);
    }

    #[test]
    fn target_os_toggle_round_trip() {
        assert_eq!(TargetOs::Windows.toggle().toggle(), TargetOs::Windows);
        assert_eq!(TargetOs::Linux.toggle().toggle(), TargetOs::Linux);
    }

    #[test]
    fn target_os_display() {
        assert_eq!(TargetOs::Windows.to_string(), "Windows");
        assert_eq!(TargetOs::Linux.to_string(), "Linux");
    }
}
