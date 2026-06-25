use image::imageops::FilterType;

use crate::schemas::Img;

pub fn resize_image(img: Img, max_w: u32, max_h: u32) -> Img {
    img.resize(max_w, max_h, FilterType::Nearest)
}
