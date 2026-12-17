use crate::settings::*;
use serde_json::json;
#[derive(Clone, Debug, Default)]
pub struct PrinterInfo {
    pub name: String,
    pub port: String,
    pub driver: String,
    pub comment: String,
    pub location: String,
    pub status: u32,
    pub jobs: u32,
    pub is_default: bool,
}
#[derive(Clone, Debug)]
pub struct Paper {
    pub id: u16,
    pub name: String,
    pub w_mm: f32,
    pub h_mm: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Caps {
    pub papers: Vec<Paper>,
    pub bins: Vec<(u16, String)>,
    pub media: Vec<(u32, String)>,
    pub resolutions: Vec<(i32, i32)>,
    pub duplex: bool,
    pub color: bool,
    pub max_copies: i32,
    pub collate: bool,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Geometry {
    pub dpi_x: i32,
    pub dpi_y: i32,
    pub phys_w: i32,
    pub phys_h: i32,
    pub off_x: i32,
    pub off_y: i32,
    pub print_w: i32,
    pub print_h: i32,
}

impl Geometry {
    pub fn sheet_mm(&self) -> (f32, f32) {
        (
            self.phys_w as f32 / self.dpi_x as f32 * 25.4,
            self.phys_h as f32 / self.dpi_y as f32 * 25.4,
        )
    }
    /// Non-printable margins in mm: top, right, bottom, left.
    pub fn hw_margins(&self) -> [f32; 4] {
        let mx = 25.4 / self.dpi_x as f32;
        let my = 25.4 / self.dpi_y as f32;
        [
            self.off_y as f32 * my,
            (self.phys_w - self.print_w - self.off_x).max(0) as f32 * mx,
            (self.phys_h - self.print_h - self.off_y).max(0) as f32 * my,
            self.off_x as f32 * mx,
        ]
    }
}
pub fn resolve_spool(s: &Settings) -> SpoolFormat {
    match (s.spool, s.color_mode) {
        (SpoolFormat::Auto, ColorMode::Color) => SpoolFormat::Rgb24,
        (SpoolFormat::Auto, ColorMode::Grayscale) => SpoolFormat::Gray8,
        (SpoolFormat::Auto, _) => SpoolFormat::Mono1,
        (f, _) => f,
    }
}
pub fn list_printers() -> Vec<PrinterInfo> {
    vec![PrinterInfo {
        name: "Android Print".into(),
        is_default: true,
        ..Default::default()
    }]
}
pub fn capabilities(_: &PrinterInfo, _: &[u8]) -> Caps {
    let papers = [
        (9, "A4", 210., 297.),
        (8, "A3", 297., 420.),
        (11, "A5", 148., 210.),
        (70, "A6", 105., 148.),
        (1, "Letter", 215.9, 279.4),
        (5, "Legal", 215.9, 355.6),
        (13, "B5", 182., 257.),
        (75, "10 × 15 cm", 100., 150.),
        (3, "Tabloid", 279.4, 431.8),
    ]
    .into_iter()
    .map(|(id, n, w_mm, h_mm)| Paper {
        id,
        name: n.into(),
        w_mm,
        h_mm,
    })
    .collect();
    Caps {
        papers,
        color: true,
        duplex: true,
        collate: true,
        max_copies: 9999,
        ..Default::default()
    }
}
pub struct Defaults {
    pub paper: u16,
}
pub fn read_devmode(_: &[u8]) -> Defaults {
    Defaults { paper: 9 }
}
pub fn default_devmode(_: &str) -> Option<Vec<u8>> {
    Some(vec![9])
}
pub fn apply_settings(dm: &mut Vec<u8>, s: &Settings, landscape: bool, caps: Option<&Caps>) {
    let (w, h) = if s.paper_id == 256 {
        (s.custom_paper_mm[0], s.custom_paper_mm[1])
    } else {
        caps.and_then(|c| c.papers.iter().find(|p| p.id == s.paper_id))
            .map(|p| (p.w_mm, p.h_mm))
            .unwrap_or((210., 297.))
    };
    let (w, h) = if landscape {
        (w.max(h), w.min(h))
    } else {
        (w.min(h), w.max(h))
    };
    let duplex = match s.duplex {
        Duplex::LongEdge => 2,
        Duplex::ShortEdge => 4,
        _ => 1,
    };
    *dm = serde_json::to_vec(&(w, h, duplex)).unwrap();
}
pub fn geometry(_: &str, dm: &[u8]) -> Option<Geometry> {
    let (w, h, _): (f32, f32, u8) = serde_json::from_slice(dm).ok()?;
    let (x, y) = (
        (w * 300. / 25.4).round() as i32,
        (h * 300. / 25.4).round() as i32,
    );
    Some(Geometry {
        dpi_x: 300,
        dpi_y: 300,
        phys_w: x,
        phys_h: y,
        print_w: x,
        print_h: y,
        ..Default::default()
    })
}
