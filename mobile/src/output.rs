//! Android printing is pull based. Wait for onWrite before opening the document.
use crate::{
    bridge, compose,
    doc::Doc,
    job::{output_sequence, JobMsg, JobSpec, Target},
    layout,
    pdf_output::Pdf,
    printer,
    settings::{DpiMode, Duplex},
    text::FontCache,
    worker::Renderer,
};
use serde_json::json;
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::Receiver,
    },
};

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Format {
    #[default]
    Pdf,
    Png,
    Jpeg,
}
impl Format {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pdf => "PDF",
            Self::Png => "PNG",
            Self::Jpeg => "JPEG",
        }
    }
    fn ext(self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Png => "png",
            Self::Jpeg => "jpg",
        }
    }
}
struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
type Side = (Option<usize>, usize);
type Result<T> = std::result::Result<T, String>;
fn io(e: std::io::Error) -> String {
    e.to_string()
}

struct Job<'a> {
    spec: &'a JobSpec,
    sheets: Vec<layout::Sheet>,
    mm: (f32, f32),
    renderer: Option<Renderer>,
    fonts: FontCache,
}
impl Job<'_> {
    fn render(&mut self, (side, copy): Side, dpi: f32) -> Result<image::RgbImage> {
        let spec = self.spec;
        let s = &spec.settings;
        let pixels = self.mm.0 * self.mm.1 * (dpi / 25.4).powi(2);
        if pixels > 20_000_000. {
            return Err("Sheet too large for mobile. Reduce the DPI or paper size.".into());
        }
        let Some(i) = side else {
            return Ok(image::RgbImage::from_pixel(1, 1, image::Rgb([255; 3])));
        };
        if self.renderer.is_none() {
            let doc = Doc::open(
                &spec.path,
                &spec.more,
                spec.password.as_deref(),
                &s.cbz,
                &s.epub,
                &s.image,
            )
            .map_err(|e| format!("{e:?}"))?;
            let mut r = Renderer::new(doc, false);
            r.set_order(spec.order.clone());
            self.renderer = Some(r);
        }
        let r = self.renderer.as_mut().unwrap();
        let mut stamp = spec.stamp.clone();
        stamp.sheet_total = self.sheets.len();
        stamp.sheet_no = i + 1;
        stamp.copy = copy;
        r.prepare(&self.sheets[i])?;
        let img =
            compose::compose_sheet(&self.sheets[i], self.mm, dpi, s, r, &mut self.fonts, &stamp);
        if let Some(err) = r.error.take() {
            return Err(err);
        }
        Ok(img)
    }
    fn print_phase(&mut self, label: &str, phase: &[Side], cancel: &AtomicBool) -> Result<()> {
        let s = &self.spec.settings;
        let duplex = match s.duplex {
            Duplex::LongEdge => 2,
            Duplex::ShortEdge => 4,
            _ => 1,
        };
        let dpi = match s.dpi_mode {
            DpiMode::Printer => s.max_dpi.clamp(72, 300),
            DpiMode::Custom => s.custom_dpi.clamp(36, 2400),
        };
        let tmp = Temp(PathBuf::from(
            bridge(json!(["temp"]), None)?
                .as_str()
                .ok_or("No cache directory")?,
        ));
        let path = tmp.0.join("print.pdf");
        bridge(
            json!(["print", path, label, phase.len(), self.mm, duplex]),
            None,
        )?;
        loop {
            if cancel.load(Ordering::Relaxed) {
                bridge(json!(["abort"]), None)?;
                return Err("Cancelled".into());
            }
            let req = bridge(json!(["next"]), None)?;
            if req.is_null() {
                continue;
            }
            if req == "done" {
                return Ok(());
            }
            if req == "cancel" {
                return Err("Cancelled".into());
            }
            let write = || -> Result<()> {
                let media = serde_json::from_value(req[0].clone()).map_err(|e| e.to_string())?;
                let indices: Vec<usize> =
                    serde_json::from_value(req[1].clone()).map_err(|e| e.to_string())?;
                let mut pdf = Pdf::new(&path, indices.len(), media).map_err(io)?;
                // Android can ask for a low-cost preview before the final, full-resolution write.
                let res = if req[2] == true { dpi.min(120) } else { dpi };
                for i in indices {
                    if cancel.load(Ordering::Relaxed) || bridge(json!(["stopped"]), None)? == true {
                        return Err("Cancelled".into());
                    }
                    let img = self.render(*phase.get(i).ok_or("Invalid page")?, res as f32)?;
                    pdf.page(&img).map_err(io)?;
                }
                pdf.finish().map_err(io)
            };
            let mut write = write;
            let result = write();
            bridge(json!(["complete", result.err()]), None)?;
        }
    }
}

pub fn run(
    spec: JobSpec,
    send: &dyn Fn(JobMsg),
    cont: &Receiver<bool>,
    cancel: &AtomicBool,
) -> Result<String> {
    let s = &spec.settings;
    let (mm, hw) = match &spec.target {
        Target::Export { sheet_mm, hw, .. } => (*sheet_mm, *hw),
        Target::Printer {
            name,
            devmode,
            caps,
        } => {
            let mut dm = devmode.clone();
            printer::apply_settings(&mut dm, s, spec.landscape, caps.as_ref());
            let g = printer::geometry(name, &dm).ok_or("Unknown paper size")?;
            (g.sheet_mm(), g.hw_margins())
        }
    };
    let sheets = layout::build_sheets(&spec.selection, mm, s, hw);
    let total = sheets.len();
    if total == 0 {
        return Err("Nothing to print".into());
    }
    let mut job = Job {
        spec: &spec,
        sheets,
        mm,
        renderer: None,
        fonts: FontCache::default(),
    };
    if let Target::Export { dir, format, .. } = &spec.target {
        let _cleanup = Temp(dir.clone());
        let dest = dir.join("document.pdf");
        let mut pdf = if *format == Format::Pdf {
            Some(
                Pdf::new(
                    &dest,
                    total,
                    [mm.0 * 72. / 25.4, mm.1 * 72. / 25.4, 0., 0., 0., 0.],
                )
                .map_err(io)?,
            )
        } else {
            None
        };
        for i in 0..total {
            if cancel.load(Ordering::Relaxed) {
                return Err("Cancelled".into());
            }
            send(JobMsg::Progress {
                done: i,
                total,
                label: crate::trf!("Rendering sheet {} of {}", i + 1, total),
            });
            let img = job.render((Some(i), 1), s.export_dpi as f32)?;
            if cancel.load(Ordering::Relaxed) {
                return Err("Cancelled".into());
            }
            if let Some(p) = &mut pdf {
                p.page(&img).map_err(io)?
            } else {
                let name = format!("sheet_{:03}.{}", i + 1, format.ext());
                let file = dir.join(&name);
                img.save(&file).map_err(|e| e.to_string())?;
                bridge(json!(["imageExport", file, name, format.ext()]), None)?;
                std::fs::remove_file(file).map_err(io)?;
            }
        }
        if let Some(p) = pdf {
            p.finish().map_err(io)?;
            bridge(json!(["pdfExport", dest]), None)?;
        }
        return Ok(format!(
            "✓ {} · {} {}",
            format.label(),
            total,
            crate::i18n::tr("Pages")
        ));
    }
    let label = if s.job_name.trim().is_empty() {
        &spec.stamp.file
    } else {
        &s.job_name
    };
    let seq = output_sequence(total, s);
    if s.duplex == Duplex::Manual {
        let fronts: Vec<_> = seq.iter().step_by(2).copied().collect();
        let mut backs: Vec<_> = seq.iter().skip(1).step_by(2).copied().collect();
        if s.manual_duplex_reverse {
            backs.reverse()
        }
        job.print_phase(&format!("{label} (fronts)"), &fronts, cancel)?;
        send(JobMsg::NeedFlip {
            sheets: backs.len(),
        });
        if cont.recv().unwrap_or(false) {
            job.print_phase(&format!("{label} (backs)"), &backs, cancel)?
        }
    } else {
        job.print_phase(label, &seq, cancel)?
    }
    Ok(format!("✓ {label}"))
}
