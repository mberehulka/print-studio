use crate::bridge;
use serde_json::json;
use std::path::Path;
pub fn init_thread() {}
#[derive(Debug)]
pub enum OpenError {
    NeedPassword,
    Other(String),
}
pub struct PdfDoc {
    id: u64,
    sizes: Vec<(f32, f32)>,
    measured: Vec<bool>,
}
impl Drop for PdfDoc {
    fn drop(&mut self) {
        let _ = bridge(json!(["close", self.id]), None);
    }
}
impl PdfDoc {
    pub fn open(path: &Path, password: Option<&str>) -> Result<Self, OpenError> {
        let v = bridge(json!(["pdf", path, password.unwrap_or("")]), None).map_err(|s| {
            if s == "password" {
                OpenError::NeedPassword
            } else {
                OpenError::Other(s)
            }
        })?;
        let (id, count, first): (u64, usize, (f32, f32)) =
            serde_json::from_value(v).map_err(|e| OpenError::Other(e.to_string()))?;
        let mut measured = vec![false; count];
        measured[0] = true;
        Ok(Self {
            id,
            sizes: vec![first; count],
            measured,
        })
    }
    pub fn measure(&mut self, index: usize) -> Result<(f32, f32), String> {
        if !self.measured[index] {
            let v = bridge(json!(["measure", self.id, index]), None)?;
            self.sizes[index] = serde_json::from_value(v).map_err(|e| e.to_string())?;
            self.measured[index] = true;
        }
        let (w, h) = self.sizes[index];
        Ok((w * 25.4 / 72., h * 25.4 / 72.))
    }
    pub fn page_count(&self) -> usize {
        self.sizes.len()
    }
    pub fn sizes_mm(&self) -> Vec<(f32, f32)> {
        self.sizes
            .iter()
            .map(|(w, h)| (w * 25.4 / 72., h * 25.4 / 72.))
            .collect()
    }
    pub fn render(
        &self,
        index: usize,
        src: [f32; 4],
        w: u32,
        h: u32,
    ) -> Result<image::RgbaImage, String> {
        let mut img = image::RgbaImage::new(w, h);
        bridge(
            json!(["render", self.id, index, src, w, h]),
            Some(img.as_mut()),
        )?;
        Ok(img)
    }
}
