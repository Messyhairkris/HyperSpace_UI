//! A PDF whose pages are pictures of cards: as small a writer as that takes. A PNG's pixels go into a PDF as they are,
//! packed the way PNG packs them, which PDF can unpack by itself.

/// One being written.
pub(crate) struct Pdf {
    /// The size of every page, in points: 72 to the inch.
    size: (f64, f64),
    out: Vec<u8>,
    /// Where each object begins; the first two, the catalogue and the list of pages, are written last.
    at: Vec<usize>,
    pages: Vec<usize>,
}

/// The size of a PNG with three colours of eight bits, and its packed pixels.
fn pixels(png: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let mut rest = png.strip_prefix(b"\x89PNG\r\n\x1a\n")?;
    let mut size = None;
    let mut data = Vec::new();
    while let Some((length, after)) = rest.split_first_chunk::<4>() {
        let length = u32::from_be_bytes(*length) as usize;
        let (kind, after) = after.split_first_chunk::<4>()?;
        let body = after.get(..length)?;
        match kind {
            b"IHDR" => {
                let number = |from: usize| body.get(from..from + 4)?.try_into().ok().map(u32::from_be_bytes);
                // Eight bits, three colours, no interlacing.
                if body.get(8..13)? != [8, 2, 0, 0, 0] {
                    return None;
                }
                size = Some((number(0)?, number(4)?));
            }
            b"IDAT" => data.extend_from_slice(body),
            b"IEND" => break,
            _ => {}
        }
        rest = after.get(length + 4..)?;
    }
    size.map(|(w, h)| (w, h, data))
}

impl Pdf {
    pub(crate) fn new(width: f64, height: f64) -> Pdf {
        Pdf { size: (width, height), out: b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec(), at: vec![0, 0], pages: Vec::new() }
    }

    /// Writes an object and gives its number.
    fn object(&mut self, dictionary: &str, stream: Option<&[u8]>) -> usize {
        self.at.push(self.out.len());
        let n = self.at.len();
        self.out.extend_from_slice(format!("{n} 0 obj\n{dictionary}\n").as_bytes());
        if let Some(bytes) = stream {
            self.out.extend_from_slice(b"stream\n");
            self.out.extend_from_slice(bytes);
            self.out.extend_from_slice(b"\nendstream\n");
        }
        self.out.extend_from_slice(b"endobj\n");
        n
    }

    /// One more page, filled with a picture.
    pub(crate) fn page(&mut self, png: &[u8]) -> Option<()> {
        let (w, h, data) = pixels(png)?;
        let picture = format!(
            "<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode \
             /DecodeParms << /Predictor 15 /Colors 3 /BitsPerComponent 8 /Columns {w} >> /Length {} >>",
            data.len()
        );
        let picture = self.object(&picture, Some(&data));
        let (width, height) = self.size;
        let draw = format!("q {width:.2} 0 0 {height:.2} 0 0 cm /P Do Q");
        let draw = self.object(&format!("<< /Length {} >>", draw.len()), Some(draw.as_bytes()));
        let page = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {width:.2} {height:.2}] /Resources << /XObject << /P {picture} 0 R >> >> /Contents {draw} 0 R >>"
        );
        let page = self.object(&page, None);
        self.pages.push(page);
        Some(())
    }

    /// The whole file; `title` is what a reader calls it.
    pub(crate) fn finish(mut self, title: &str) -> Vec<u8> {
        // Letters beyond the simplest go in as UTF-16, written in hexadecimal.
        let title: String = title.encode_utf16().map(|u| format!("{u:04X}")).collect();
        let info = self.object(&format!("<< /Title <FEFF{title}> /Producer (HyperSpace) >>"), None);
        let pages: String = self.pages.iter().map(|n| format!("{n} 0 R ")).collect();
        for (n, dictionary) in
            [(1, "<< /Type /Catalog /Pages 2 0 R >>".to_string()), (2, format!("<< /Type /Pages /Kids [{pages}] /Count {} >>", self.pages.len()))]
        {
            self.at[n - 1] = self.out.len();
            self.out.extend_from_slice(format!("{n} 0 obj\n{dictionary}\nendobj\n").as_bytes());
        }
        let table = self.out.len();
        self.out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", self.at.len() + 1).as_bytes());
        for at in &self.at {
            self.out.extend_from_slice(format!("{at:010} 00000 n \n").as_bytes());
        }
        self.out.extend_from_slice(
            format!("trailer\n<< /Size {} /Root 1 0 R /Info {info} 0 R >>\nstartxref\n{table}\n%%EOF\n", self.at.len() + 1).as_bytes(),
        );
        self.out
    }
}

#[cfg(test)]
mod tests {
    use super::{Pdf, pixels};

    /// A PNG by hand: its parts, with sums nobody looks at here.
    fn png(colour: u8, data: &[&[u8]]) -> Vec<u8> {
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut part = |kind: &[u8], body: &[u8]| {
            out.extend_from_slice(&(body.len() as u32).to_be_bytes());
            out.extend_from_slice(kind);
            out.extend_from_slice(body);
            out.extend_from_slice(&[0; 4]);
        };
        part(b"IHDR", &[0, 0, 0, 2, 0, 0, 0, 1, 8, colour, 0, 0, 0]);
        data.iter().for_each(|d| part(b"IDAT", d));
        part(b"IEND", &[]);
        out
    }

    #[test]
    fn a_pngs_pixels_are_taken_as_they_are() {
        assert_eq!(pixels(&png(2, &[b"ab", b"cd"])), Some((2, 1, b"abcd".to_vec())));
        assert_eq!(pixels(&png(6, &[b"ab"])), None, "one with four colours has to be made otherwise");
        assert_eq!(pixels(b"no picture"), None);
        assert_eq!(pixels(&png(2, &[b"ab"])[..40]), None);
    }

    /// Every number in the table at the end points at its object, or a reader finds nothing.
    #[test]
    fn the_table_at_the_end_is_right() {
        let mut pdf = Pdf::new(600.0, 450.0);
        for _ in 0..3 {
            pdf.page(&png(2, &[b"pixels"])).unwrap();
        }
        assert!(pdf.page(b"").is_none());
        let bytes = pdf.finish("F\u{ea}te");
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("/Count 3") && text.contains("<FEFF004600EA00740065>"));
        let start: usize = text.lines().rev().nth(1).unwrap().parse().unwrap();
        let table = std::str::from_utf8(&bytes[start..]).unwrap();
        let entries: Vec<usize> = table.lines().skip(3).take_while(|l| l.ends_with("n ")).map(|l| l[..10].parse().unwrap()).collect();
        assert_eq!(entries.len(), 2 + 3 * 3 + 1);
        for (i, at) in entries.iter().enumerate() {
            assert!(bytes[*at..].starts_with(format!("{} 0 obj", i + 1).as_bytes()), "object {}", i + 1);
        }
    }
}
