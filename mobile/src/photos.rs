use crate::bridge;
use image::RgbaImage;
use serde_json::json;
use std::{fs::File, io::BufReader, path::Path};
fn tiff(path: &Path) -> Result<tiff::decoder::Decoder<BufReader<File>>, String> {
    tiff::decoder::Decoder::new(BufReader::new(File::open(path).map_err(|e| e.to_string())?))
        .map_err(|e| e.to_string())
}
pub fn sizes(path: &Path, multi: bool) -> Result<Vec<(u32, u32)>, String> {
    if multi {
        let mut d = tiff(path)?;
        let mut pages = vec![];
        loop {
            pages.push(d.dimensions().map_err(|e| e.to_string())?);
            if !d.more_images() || pages.len() >= 2000 {
                break;
            }
            d.next_image().map_err(|e| e.to_string())?;
        }
        Ok(pages)
    } else {
        let v = bridge(json!(["size", path]), None)?;
        Ok(vec![serde_json::from_value(v).map_err(|e| e.to_string())?])
    }
}
pub fn decode_image(
    path: &Path,
    frame: u32,
    scale: f32,
    manage: bool,
) -> Result<RgbaImage, String> {
    if manage || image::image_dimensions(path).is_err() {
        if let Ok(v) = bridge(json!(["size", path]), None) {
            let (w, h): (u32, u32) = serde_json::from_value(v).map_err(|e| e.to_string())?;
            if frame == 0 && w as u64 * h as u64 <= 40_000_000 {
                let mut img = RgbaImage::new(w, h);
                if bridge(json!(["photo", path, manage]), Some(img.as_mut())).is_ok() {
                    return Ok(shrink(img, scale));
                }
            }
        }
    }
    let img = if frame == 0 {
        image::open(path).map_err(|e| e.to_string())?.to_rgba8()
    } else {
        let mut d = tiff(path)?;
        d.seek_to_image(frame as usize).map_err(|e| e.to_string())?;
        let (w, h) = d.dimensions().map_err(|e| e.to_string())?;
        let color = d.colortype().map_err(|e| e.to_string())?;
        let data = match d.read_image().map_err(|e| e.to_string())? {
            tiff::decoder::DecodingResult::U8(b) => b,
            tiff::decoder::DecodingResult::U16(b) => {
                b.into_iter().map(|v| (v >> 8) as u8).collect()
            }
            _ => return Err("Unsupported TIFF bit depth".into()),
        };
        use tiff::ColorType::*;
        let mut out = RgbaImage::new(w, h);
        for (i, p) in out.pixels_mut().enumerate() {
            p.0 = match color {
                Gray(_) => [data[i], data[i], data[i], 255],
                GrayA(_) => [data[i * 2], data[i * 2], data[i * 2], data[i * 2 + 1]],
                RGB(_) => [data[i * 3], data[i * 3 + 1], data[i * 3 + 2], 255],
                RGBA(_) => data[i * 4..i * 4 + 4].try_into().unwrap(),
                _ => return Err("Unsupported TIFF color type".into()),
            }
        }
        out
    };
    Ok(shrink(img, scale))
}
fn shrink(img: RgbaImage, s: f32) -> RgbaImage {
    if s >= 1.0 {
        img
    } else {
        image::imageops::thumbnail(
            &img,
            ((img.width() as f32 * s) as u32).max(1),
            ((img.height() as f32 * s) as u32).max(1),
        )
    }
}
