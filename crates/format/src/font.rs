//! What is in a font file (`.ttf`, `.otf`, and `.ttc` with several in one): what its faces are called, how heavy they
//! are, and how wide their letters. Only the tables that say so are read, so that hundreds of fonts can be looked
//! through in a moment. Nothing here draws a letter.
//!
//! The layout of the tables is that of the OpenType specification; numbers are big-endian. What to go by where fonts
//! disagree with it follows `craft-font-catalog` of the Craft libraries.

use std::io::{self, Read, Seek, SeekFrom};

use hs_doc::fonts::Face;

/// Tables larger than this say nothing about a font's name.
const MAX_TABLE: u32 = 4 << 20;
/// Faces in one file: more is not a font.
const MAX_FACES: u32 = 256;

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(at..at.checked_add(2)?)?.try_into().ok()?))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

/// Where a face's tables are.
struct Tables(Vec<([u8; 4], u32, u32)>);

impl Tables {
    fn at<R: Read + Seek>(r: &mut R, start: u64) -> io::Result<Option<Tables>> {
        r.seek(SeekFrom::Start(start))?;
        let mut head = [0; 12];
        r.read_exact(&mut head)?;
        if !matches!(&head[..4], [0, 1, 0, 0] | b"OTTO" | b"true") {
            return Ok(None);
        }
        let mut records = vec![0; usize::from(u16_at(&head, 4).unwrap_or(0)) * 16];
        r.read_exact(&mut records)?;
        let one = |b: &[u8]| Some((b.get(..4)?.try_into().ok()?, u32_at(b, 8)?, u32_at(b, 12)?));
        Ok(Some(Tables(records.as_chunks::<16>().0.iter().filter_map(|r| one(r)).collect())))
    }

    fn has(&self, tag: &[u8; 4]) -> bool {
        self.0.iter().any(|(t, _, _)| t == tag)
    }

    fn read<R: Read + Seek>(&self, r: &mut R, tag: &[u8; 4]) -> io::Result<Vec<u8>> {
        let Some((_, at, long)) = self.0.iter().find(|(t, _, long)| t == tag && *long <= MAX_TABLE) else { return Ok(Vec::new()) };
        r.seek(SeekFrom::Start(u64::from(*at)))?;
        let mut out = Vec::new();
        r.take(u64::from(*long)).read_to_end(&mut out)?;
        Ok(out)
    }
}

/// Where each face of the file begins.
fn starts<R: Read + Seek>(r: &mut R) -> io::Result<Vec<u64>> {
    r.seek(SeekFrom::Start(0))?;
    let mut head = [0; 12];
    r.read_exact(&mut head)?;
    if &head[..4] != b"ttcf" {
        return Ok(vec![0]);
    }
    let mut offsets = vec![0; u32_at(&head, 8).unwrap_or(0).min(MAX_FACES) as usize * 4];
    r.read_exact(&mut offsets)?;
    Ok(offsets.as_chunks::<4>().0.iter().filter_map(|b| u32_at(b, 0)).map(u64::from).collect())
}

/// The text `id` of a `name` table: in English if it is there, else in whatever language is.
fn name(table: &[u8], id: u16) -> Option<String> {
    let (count, texts) = (usize::from(u16_at(table, 2)?), usize::from(u16_at(table, 4)?));
    let record = |i: usize| {
        let at = 6 + i * 12;
        let field = |n: usize| u16_at(table, at + n * 2);
        (field(3)? == id).then_some(())?;
        let (platform, language) = (field(0)?, field(2)?);
        let from = texts + usize::from(field(5)?);
        let bytes = table.get(from..from + usize::from(field(4)?))?;
        let rank = match (platform, language) {
            (3, 0x0409) => 0,
            (0, _) => 1,
            (3, l) if l & 0x3ff == 9 => 2,
            (1, 0) => 3,
            (3, _) => 4,
            _ => 5,
        };
        let text = if platform == 1 {
            bytes.iter().map(|b| if b.is_ascii() { char::from(*b) } else { '\u{fffd}' }).collect()
        } else {
            String::from_utf16_lossy(&bytes.as_chunks::<2>().0.iter().filter_map(|b| u16_at(b, 0)).collect::<Vec<_>>())
        };
        Some((rank, text.trim().to_string()))
    };
    (0..count).filter_map(record).filter(|(_, t)| !t.is_empty()).min_by_key(|(rank, _)| *rank).map(|(_, t)| t)
}

/// The lightest and heaviest of a font that can be drawn in every weight between (`fvar`).
fn range_of_weights(fvar: &[u8]) -> Option<(u16, u16)> {
    let (first, count, size) = (usize::from(u16_at(fvar, 4)?), usize::from(u16_at(fvar, 8)?), usize::from(u16_at(fvar, 10)?));
    let axis = (0..count).map(|i| first + i * size).find(|at| fvar.get(*at..at + 4) == Some(b"wght"))?;
    // 16.16 numbers: the whole part is enough.
    let (low, high) = (u16_at(fvar, axis + 4)?, u16_at(fvar, axis + 12)?);
    (low < high).then_some((low.max(1), high.min(1000)))
}

fn face<R: Read + Seek>(r: &mut R, start: u64, index: u32) -> io::Result<Option<Face>> {
    let Some(tables) = Tables::at(r, start)? else { return Ok(None) };
    let drawn = [b"glyf", b"CFF ", b"CFF2", b"VARC"].iter().any(|t| tables.has(t));
    if !drawn || ![b"cmap", b"head", b"hhea", b"hmtx", b"maxp"].iter().all(|t| tables.has(t)) {
        return Ok(None);
    }
    let (names, os2, head) = (tables.read(r, b"name")?, tables.read(r, b"OS/2")?, tables.read(r, b"head")?);
    // Without an OS/2 table the old marks for bold and italic in `head` are all there is.
    let marks = u16_at(&head, 44).unwrap_or(0);
    let weight = u16_at(&os2, 4).filter(|w| *w > 0).map_or(if marks & 1 == 0 { 400 } else { 700 }, |w| if w < 10 { w * 100 } else { w.min(1000) });
    // Not every slanted face says so where it should: its style's name does.
    let style = name(&names, 17).or_else(|| name(&names, 2)).unwrap_or_default().to_lowercase();
    let italic = u16_at(&os2, 62).map_or(marks & 2 != 0, |s| s & 0x201 != 0) || style.contains("italic") || style.contains("oblique");
    // The family as designers name it, with all its weights. One that is narrower or wider than usual keeps the
    // name that says so.
    let usual_width = u16_at(&os2, 6).is_none_or(|w| w == 5 || w == 0);
    let family = if usual_width { name(&names, 16).or_else(|| name(&names, 1)) } else { name(&names, 1).or_else(|| name(&names, 16)) };
    let Some(family) = family.filter(|f| !f.starts_with(['.', '@'])) else { return Ok(None) };
    let weights = range_of_weights(&tables.read(r, b"fvar")?).unwrap_or((weight, weight));
    let licence = name(&names, 13).or_else(|| name(&names, 0)).unwrap_or_default();
    let restricted = u16_at(&os2, 8).is_some_and(|t| t & 0x000f == 0x0002);
    let mut also: Vec<String> = [16, 1, 4].into_iter().filter_map(|id| name(&names, id)).filter(|n| *n != family).collect();
    also.dedup();
    Ok(Some(Face { family, also, weights, italic, index, licence, restricted }))
}

/// The faces in a font file that have letters to draw; none for a file that is no font.
pub fn faces<R: Read + Seek>(r: &mut R) -> io::Result<Vec<Face>> {
    let mut found = Vec::new();
    for (index, start) in starts(r)?.into_iter().enumerate() {
        found.extend(face(r, start, index as u32)?);
    }
    Ok(found)
}

/// Which picture the letter `c` has, by one of the `cmap`'s tables.
fn glyph(map: &[u8], c: u32) -> Option<u32> {
    match u16_at(map, 0)? {
        4 => {
            let segments = usize::from(u16_at(map, 6)?) / 2;
            let c = u16::try_from(c).ok()?;
            let i = (0..segments).find(|i| u16_at(map, 14 + i * 2).is_some_and(|end| end >= c))?;
            let field = |n: usize| 16 + (segments * n + i) * 2;
            let first = u16_at(map, field(1))?;
            if first > c {
                return None;
            }
            let (delta, offset) = (u16_at(map, field(2))?, usize::from(u16_at(map, field(3))?));
            if offset == 0 {
                return Some(u32::from(c.wrapping_add(delta)));
            }
            let id = u16_at(map, field(3) + offset + usize::from(c - first) * 2)?;
            (id != 0).then(|| u32::from(id.wrapping_add(delta)))
        }
        6 => {
            let (first, count) = (u32::from(u16_at(map, 6)?), u32::from(u16_at(map, 8)?));
            let i = c.checked_sub(first).filter(|i| *i < count)?;
            u16_at(map, 10 + i as usize * 2).map(u32::from)
        }
        12 => (0..u32_at(map, 12)? as usize).map(|i| 16 + i * 12).find_map(|at| {
            let (first, last, id) = (u32_at(map, at)?, u32_at(map, at + 4)?, u32_at(map, at + 8)?);
            (first..=last).contains(&c).then(|| id + (c - first))
        }),
        _ => None,
    }
    .filter(|id| *id != 0)
}

/// How wide the characters from space to `~` are in face `index` of the font file `font`, in thousandths of its
/// size; `None` for a font without such letters (one of signs, say). One that comes in every weight is measured as
/// its file has it.
pub fn widths(font: &[u8], index: u32) -> Option<[u16; 95]> {
    let mut r = io::Cursor::new(font);
    let start = *starts(&mut r).ok()?.get(index as usize)?;
    let tables = Tables::at(&mut r, start).ok()??;
    let mut table = |tag| tables.read(&mut r, tag).unwrap_or_default();
    let (cmap, head, hhea, hmtx) = (table(b"cmap"), table(b"head"), table(b"hhea"), table(b"hmtx"));
    let (unit, given) = (f64::from(u16_at(&head, 18).filter(|u| *u > 0)?), usize::from(u16_at(&hhea, 34).filter(|n| *n > 0)?));
    let maps: Vec<&[u8]> = (0..usize::from(u16_at(&cmap, 2)?)).filter_map(|i| cmap.get(u32_at(&cmap, 4 + i * 8 + 4)? as usize..)).collect();
    let wide = |c: u32| {
        let id = maps.iter().find_map(|m| glyph(m, c))? as usize;
        // Those after the last one given are as wide as it is.
        u16_at(&hmtx, id.min(given - 1) * 4).map(|w| (f64::from(w) * 1000.0 / unit).round() as u16)
    };
    let mut out = [0; 95];
    for (i, w) in out.iter_mut().enumerate() {
        *w = wide(32 + i as u32)?;
    }
    Some(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::io::Cursor;

    use super::{faces, widths};

    /// A font file with the names `texts` (id, text), of `weight`, and letters all `wide` thousandths wide; `extra`
    /// more tables.
    pub(crate) fn made(texts: &[(u16, &str)], weight: u16, italic: bool, wide: u16, extra: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
        let be = |n: &[u16]| n.iter().flat_map(|v| v.to_be_bytes()).collect::<Vec<u8>>();
        let (mut records, mut strings) = (Vec::new(), Vec::new());
        for (id, t) in texts {
            let t = be(&t.encode_utf16().collect::<Vec<_>>());
            records.extend(be(&[3, 1, 0x0409, *id, t.len() as u16, strings.len() as u16]));
            strings.extend(t);
        }
        let name = [be(&[0, texts.len() as u16, 6 + texts.len() as u16 * 12]), records, strings].concat();
        let mut os2 = be(&[4, 500, weight, 5]);
        os2.resize(62, 0);
        os2.extend(be(&[u16::from(italic)]));
        let mut head = vec![0; 54];
        head[18..20].copy_from_slice(&2000_u16.to_be_bytes());
        let mut hhea = vec![0; 36];
        hhea[35] = 2;
        // Characters 32 to 126 are the pictures 1 to 95.
        let map = be(&[4, 32, 0, 4, 0, 0, 0, 126, 0xffff, 0, 32, 0xffff, 1_u16.wrapping_sub(32), 1, 0, 0]);
        let cmap = [be(&[0, 1, 3, 1, 0, 12]), map].concat();
        let mut tables: Vec<(&[u8; 4], Vec<u8>)> = vec![
            (b"OS/2", os2),
            (b"cmap", cmap),
            (b"glyf", vec![0; 4]),
            (b"head", head),
            (b"hhea", hhea),
            (b"hmtx", be(&[9, 0, wide * 2, 0])),
            (b"maxp", vec![0; 6]),
            (b"name", name),
        ];
        tables.extend(extra.iter().map(|(t, b)| (*t, b.clone())));
        let mut file = [vec![0, 1, 0, 0], be(&[tables.len() as u16, 0, 0, 0])].concat();
        let mut at = file.len() + tables.len() * 16;
        for (tag, bytes) in &tables {
            file.extend(*tag);
            file.extend([0, at as u32, bytes.len() as u32].iter().flat_map(|n| n.to_be_bytes()));
            at += bytes.len();
        }
        tables.iter().for_each(|(_, b)| file.extend(b));
        file
    }

    #[test]
    fn a_font_says_what_it_is() {
        let one = made(&[(1, "Sea Semibold"), (16, "Sea"), (13, "For anyone.")], 600, true, 500, &[]);
        let f = faces(&mut Cursor::new(&one)).unwrap();
        assert_eq!((f.len(), f[0].family.as_str(), f[0].weights, f[0].italic, f[0].licence.as_str()), (1, "Sea", (600, 600), true, "For anyone."));
        assert_eq!((f[0].also.clone(), f[0].restricted), (vec!["Sea Semibold".to_string()], false));
        let slanted = made(&[(1, "Sea"), (2, "Bold Oblique")], 700, false, 500, &[]);
        assert!(faces(&mut Cursor::new(&slanted)).unwrap()[0].italic);
        assert_eq!(widths(&one, 0), Some([500; 95]));
        assert_eq!(widths(&one, 1), None);

        let mut fvar = vec![0, 1, 0, 0, 0, 16, 0, 2, 0, 1, 0, 20, 0, 0, 0, 0];
        fvar.extend(b"wght");
        for n in [200_u16, 400, 900] {
            fvar.extend([n.to_be_bytes(), [0, 0]].concat());
        }
        fvar.extend([0; 4]);
        let all = made(&[(1, "Wave")], 400, false, 400, &[(b"fvar", fvar)]);
        assert_eq!(faces(&mut Cursor::new(&all)).unwrap()[0].weights, (200, 900));
    }

    #[test]
    fn what_is_no_font_is_no_font() {
        for bytes in [&b"MZ"[..], b"not a font at all, only words", &[0; 64], b"ttcf\0\x01\0\0\xff\xff\xff\xff"] {
            assert!(faces(&mut Cursor::new(bytes)).unwrap_or_default().is_empty());
            assert_eq!(widths(bytes, 0), None);
        }
        // Cut off anywhere, it is no font either, or as much of one as there is; it never stops the program.
        let whole = made(&[(1, "Sea")], 400, false, 500, &[]);
        for end in 0..whole.len() {
            let _ = (faces(&mut Cursor::new(&whole[..end])), widths(&whole[..end], 0));
        }
        assert!(faces(&mut Cursor::new(made(&[(1, ".Hidden")], 400, false, 1, &[]))).unwrap().is_empty());
    }
}
