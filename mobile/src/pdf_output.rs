//! Stream one raster sheet at a time. Only the cross-reference table stays in memory.
use flate2::{write::ZlibEncoder, Compression};
use image::RgbImage;
use std::{
    fs::File,
    io::{self, BufWriter, Seek, Write},
    path::Path,
};

pub struct Pdf {
    file: BufWriter<File>,
    offsets: Vec<u64>,
    count: usize,
    media: [f32; 6], // paper width, height, left, top, right, bottom in points
}
impl Pdf {
    pub fn new(path: &Path, count: usize, media: [f32; 6]) -> io::Result<Self> {
        let mut p = Self {
            file: BufWriter::new(File::create(path)?),
            offsets: vec![0],
            count,
            media,
        };
        p.file.write_all(b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n")?;
        p.object()?;
        writeln!(p.file, "<< /Type /Catalog /Pages 2 0 R >>\nendobj")?;
        p.object()?;
        write!(p.file, "<< /Type /Pages /Count {count} /Kids [")?;
        for i in 0..count {
            write!(p.file, "{} 0 R ", i * 4 + 3)?;
        }
        writeln!(p.file, "] >>\nendobj")?;
        Ok(p)
    }
    fn object(&mut self) -> io::Result<()> {
        let id = self.offsets.len();
        self.offsets.push(self.file.stream_position()?);
        writeln!(self.file, "{id} 0 obj")
    }
    pub fn page(&mut self, img: &RgbImage) -> io::Result<()> {
        let [w, h, l, t, r, b] = self.media;
        let (iw, ih) = img.dimensions();
        let scale = ((w - l - r) / iw as f32).min((h - t - b) / ih as f32);
        if !(scale > 0.) {
            return Err(io::Error::other("No printable area"));
        }
        let (x, y) = (iw as f32 * scale, ih as f32 * scale);
        let cmd = format!(
            "q {x:.4} 0 0 {y:.4} {:.4} {:.4} cm /Image1 Do Q\n",
            (w + l - r - x) / 2.,
            (h + b - t - y) / 2.
        );
        let id = self.offsets.len();
        self.object()?;
        writeln!(self.file,"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w:.4} {h:.4}] /Resources << /XObject << /Image1 {} 0 R >> >> /Contents {} 0 R >>\nendobj",id+2,id+1)?;
        self.object()?;
        writeln!(
            self.file,
            "<< /Length {} >>\nstream\n{cmd}endstream\nendobj",
            cmd.len()
        )?;
        self.object()?;
        writeln!(self.file,"<< /Type /XObject /Subtype /Image /Width {iw} /Height {ih} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode /Length {} 0 R >>\nstream",id+3)?;
        let start = self.file.stream_position()?;
        let mut encoder = ZlibEncoder::new(&mut self.file, Compression::fast());
        encoder.write_all(img.as_raw())?;
        encoder.finish()?;
        let len = self.file.stream_position()? - start;
        writeln!(self.file, "\nendstream\nendobj")?;
        self.object()?;
        writeln!(self.file, "{len}\nendobj")
    }
    pub fn finish(mut self) -> io::Result<()> {
        let n = self.offsets.len();
        if n != 3 + 4 * self.count {
            return Err(io::Error::other("Incomplete PDF"));
        }
        let pos = self.file.stream_position()?;
        writeln!(self.file, "xref\n0 {n}\n0000000000 65535 f ")?;
        for off in &self.offsets[1..] {
            writeln!(self.file, "{off:010} 00000 n ")?;
        }
        writeln!(
            self.file,
            "trailer\n<< /Size {n} /Root 1 0 R >>\nstartxref\n{pos}\n%%EOF"
        )?;
        self.file.flush()
    }
}
