use image::GenericImageView;
use image::imageops::FilterType;

use crate::schemas::Img;

pub fn resize_image(img: Img, max_w: Option<u32>, max_h: Option<u32>) -> Img {
    match (max_w, max_h) {
        (Some(w), Some(h)) => img.resize(w, h, FilterType::Nearest),
        (Some(w), None) => {
            let (_, h) = img.dimensions();
            img.resize(w, h, FilterType::Nearest)
        }
        (None, Some(h)) => {
            let (w, _) = img.dimensions();
            img.resize(w, h, FilterType::Nearest)
        }
        (None, None) => img, // Return original image
    }
}
