// From the Crew (2026-12-18): Gordon's reference for the svg_xml contract (crew/contracts/hs_svg_xml.md),
// which passes his hidden tests; landed after review while the coding campaign was still running.
#[derive(Debug, Clone, PartialEq)]
pub struct Element {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Element>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XmlError {
    pub at: usize,
    pub message: String,
}

pub const MAX_LEN: usize = 2_000_000;
pub const MAX_DEPTH: usize = 256;

impl Element {
    pub fn attr(&self, name: &str) -> Option<&str> {
        for (key, value) in &self.attrs {
            let local = key.rsplit_once(':').map_or(key.as_str(), |(_, rest)| rest);
            if local == name {
                return Some(value.as_str());
            }
        }
        None
    }
}

fn is_name_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || b == b':'
}

fn is_name_char(b: u8) -> bool {
    is_name_start(b) || b.is_ascii_digit() || b == b'-' || b == b'.'
}

fn parse_name_at(bytes: &[u8], pos: &mut usize) -> Option<String> {
    let start = *pos;
    if *pos >= bytes.len() || !is_name_start(bytes[*pos]) {
        return None;
    }
    *pos += 1;
    while *pos < bytes.len() && is_name_char(bytes[*pos]) {
        *pos += 1;
    }
    let mut name = String::with_capacity(*pos - start);
    for &b in &bytes[start..*pos] {
        name.push(b as char);
    }
    Some(name)
}

fn skip_ws(bytes: &[u8], pos: &mut usize) {
    while *pos < bytes.len() && matches!(bytes[*pos], b' ' | b'\t' | b'\r' | b'\n') {
        *pos += 1;
    }
}

fn find_seq(bytes: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return if from <= bytes.len() { Some(from) } else { None };
    }
    if from > bytes.len() || needle.len() > bytes.len() - from {
        return None;
    }
    let last = bytes.len() - needle.len();
    let mut i = from;
    while i <= last {
        if &bytes[i..i + needle.len()] == needle {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn unclosed_tag(at: usize) -> XmlError {
    XmlError { at, message: String::from("unclosed tag") }
}

fn bad_attribute(at: usize) -> XmlError {
    XmlError { at, message: String::from("bad attribute") }
}

fn decode_entity_token(token: &str) -> Option<char> {
    match token {
        "&amp;" => return Some('&'),
        "&lt;" => return Some('<'),
        "&gt;" => return Some('>'),
        "&quot;" => return Some('"'),
        "&apos;" => return Some('\''),
        _ => {}
    }
    let body = token.strip_prefix('&')?.strip_suffix(';')?;
    let rest = body.strip_prefix('#')?;
    if let Some(hex) = rest.strip_prefix('x') {
        if hex.is_empty() || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let mut value: u32 = 0;
        for b in hex.bytes() {
            let digit = match b {
                b'0'..=b'9' => (b - b'0') as u32,
                b'a'..=b'f' => (b - b'a' + 10) as u32,
                b'A'..=b'F' => (b - b'A' + 10) as u32,
                _ => return None,
            };
            value = value.checked_mul(16)?.checked_add(digit)?;
        }
        return char::from_u32(value);
    }
    if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut value: u32 = 0;
    for b in rest.bytes() {
        let digit = (b - b'0') as u32;
        value = value.checked_mul(10)?.checked_add(digit)?;
    }
    char::from_u32(value)
}

fn decode_entities(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = String::with_capacity(value.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'&' {
            if let Some(ch) = value[i..].chars().next() {
                out.push(ch);
                i += ch.len_utf8();
            } else {
                break;
            }
            continue;
        }
        let mut end = i + 1;
        while end < bytes.len() && bytes[end] != b';' {
            end += 1;
        }
        if end == bytes.len() {
            out.push('&');
            i += 1;
            continue;
        }
        let token = &value[i..=end];
        if let Some(ch) = decode_entity_token(token) {
            out.push(ch);
        } else {
            out.push_str(token);
        }
        i = end + 1;
    }
    out
}

/// A start tag read: its name, attributes, whether it closed itself, and where it ended.
type StartTag = (String, Vec<(String, String)>, bool, usize);

fn parse_start_tag(xml: &str, bytes: &[u8], start: usize) -> Result<StartTag, XmlError> {
    let len = bytes.len();
    let mut pos = start + 1;
    let name = match parse_name_at(bytes, &mut pos) {
        Some(name) => name,
        None => return Err(unclosed_tag(start)),
    };
    let mut attrs = Vec::new();
    let self_closing;
    loop {
        skip_ws(bytes, &mut pos);
        if pos >= len {
            return Err(unclosed_tag(start));
        }
        match bytes[pos] {
            b'>' => {
                pos += 1;
                self_closing = false;
                break;
            }
            b'/' => {
                if pos + 1 >= len {
                    return Err(unclosed_tag(start));
                }
                if bytes[pos + 1] == b'>' {
                    pos += 2;
                    self_closing = true;
                    break;
                }
                return Err(bad_attribute(start));
            }
            _ => {}
        }
        let attr_name = match parse_name_at(bytes, &mut pos) {
            Some(name) => name,
            None => return Err(bad_attribute(start)),
        };
        skip_ws(bytes, &mut pos);
        if pos >= len {
            return Err(unclosed_tag(start));
        }
        if bytes[pos] != b'=' {
            return Err(bad_attribute(start));
        }
        pos += 1;
        skip_ws(bytes, &mut pos);
        if pos >= len {
            return Err(unclosed_tag(start));
        }
        let quote = bytes[pos];
        if quote != b'"' && quote != b'\'' {
            return Err(bad_attribute(start));
        }
        pos += 1;
        let value_start = pos;
        while pos < len && bytes[pos] != quote {
            pos += 1;
        }
        if pos >= len {
            return Err(unclosed_tag(start));
        }
        let raw_value = &xml[value_start..pos];
        let value = decode_entities(raw_value);
        pos += 1;
        attrs.push((attr_name, value));
    }
    Ok((name, attrs, self_closing, pos))
}

pub fn parse(xml: &str) -> Result<Element, XmlError> {
    if xml.len() > MAX_LEN {
        return Err(XmlError { at: 0, message: String::from("too long") });
    }
    let bytes = xml.as_bytes();
    let len = bytes.len();
    let mut pos = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) { 3 } else { 0 };
    let last_gt = bytes.iter().rposition(|&b| b == b'>');
    let mut stack: Vec<(Element, usize)> = Vec::new();

    while pos < len {
        while pos < len && bytes[pos] != b'<' {
            pos += 1;
        }
        if pos >= len {
            break;
        }
        let start = pos;

        if bytes[start..].starts_with(b"<?") {
            match find_seq(bytes, start + 2, b"?>") {
                Some(end) => {
                    pos = end + 2;
                    continue;
                }
                None => return Err(unclosed_tag(start)),
            }
        }
        if bytes[start..].starts_with(b"<!--") {
            match find_seq(bytes, start + 4, b"-->") {
                Some(end) => {
                    pos = end + 3;
                    continue;
                }
                None => return Err(unclosed_tag(start)),
            }
        }
        if bytes[start..].starts_with(b"<![CDATA[") {
            match find_seq(bytes, start + 9, b"]]>") {
                Some(end) => {
                    pos = end + 3;
                    continue;
                }
                None => return Err(unclosed_tag(start)),
            }
        }
        if bytes[start..].starts_with(b"<!DOCTYPE") {
            let mut i = start + 9;
            let mut quote: Option<u8> = None;
            let mut depth: usize = 0;
            let mut ended = None;
            while i < len {
                let b = bytes[i];
                if let Some(q) = quote {
                    if b == q {
                        quote = None;
                    }
                    i += 1;
                    continue;
                }
                match b {
                    b'\'' | b'"' => {
                        quote = Some(b);
                        i += 1;
                    }
                    b'[' => {
                        depth += 1;
                        i += 1;
                    }
                    b']' => {
                        depth = depth.saturating_sub(1);
                        i += 1;
                    }
                    b'>' if depth == 0 => {
                        ended = Some(i);
                        break;
                    }
                    _ => i += 1,
                }
            }
            match ended {
                Some(end) => {
                    pos = end + 1;
                    continue;
                }
                None => return Err(unclosed_tag(start)),
            }
        }
        if bytes[start..].starts_with(b"<!") {
            match find_seq(bytes, start + 2, b">") {
                Some(end) => {
                    pos = end + 1;
                    continue;
                }
                None => return Err(unclosed_tag(start)),
            }
        }
        if bytes[start..].starts_with(b"</") {
            match find_seq(bytes, start + 2, b">") {
                Some(end) => {
                    let mut name_pos = start + 2;
                    let mut found = String::new();
                    if let Some(name) = parse_name_at(bytes, &mut name_pos) {
                        found = name;
                    }
                    if let Some((open, _)) = stack.last() {
                        if open.name != found {
                            return Err(XmlError { at: start, message: format!("expected </{}>, found </{}>", open.name, found) });
                        }
                    } else {
                        pos = end + 1;
                        continue;
                    }
                    if let Some((elem, _)) = stack.pop() {
                        if let Some((parent, _)) = stack.last_mut() {
                            parent.children.push(elem);
                        } else {
                            return Ok(elem);
                        }
                    }
                    pos = end + 1;
                    continue;
                }
                None => return Err(unclosed_tag(start)),
            }
        }
        if start + 1 < len && is_name_start(bytes[start + 1]) {
            let (name, attrs, self_closing, end) = parse_start_tag(xml, bytes, start)?;
            if stack.len() >= MAX_DEPTH {
                return Err(XmlError { at: start, message: String::from("too deep") });
            }
            let elem = Element { name, attrs, children: Vec::new() };
            if self_closing {
                if let Some((parent, _)) = stack.last_mut() {
                    parent.children.push(elem);
                } else {
                    return Ok(elem);
                }
            } else {
                stack.push((elem, start));
            }
            pos = end;
            continue;
        }

        let has_later_gt = match last_gt {
            Some(g) => g > start,
            None => false,
        };
        if !has_later_gt {
            return Err(unclosed_tag(start));
        }
        pos = start + 1;
    }

    if let Some((open, start)) = stack.last() {
        return Err(XmlError { at: *start, message: format!("unclosed element {}", open.name) });
    }
    Err(XmlError { at: 0, message: String::from("no element") })
}
