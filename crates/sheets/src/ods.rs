//! OpenDocument spreadsheets (`.ods`, LibreOffice's own): the tables in `content.xml`. The file writes a date and a
//! number out in words of its own beside what is shown, so nothing has to be reckoned.

use std::io::{Cursor, Read};

use craft_xml::{El, Limits, Options};
use zip::ZipArchive;

use crate::{COLUMNS, ROWS, Sheet, money, number, put};

/// The most `content.xml` may unpack to.
const MOST: u64 = 256 << 20;
/// The most files such a package has.
const ENTRIES: u64 = 10_000;

fn entry(bytes: &[u8], name: &str, most: u64) -> Option<Vec<u8>> {
    craft_zip::check_entry_count(bytes, ENTRIES).ok()?;
    let mut zip = ZipArchive::new(Cursor::new(bytes)).ok()?;
    let file = zip.by_name(name).ok()?;
    let mut out = Vec::new();
    file.take(most + 1).read_to_end(&mut out).ok()?;
    (out.len() as u64 <= most).then_some(out)
}

pub(crate) fn is(bytes: &[u8]) -> bool {
    entry(bytes, "mimetype", 200).is_some_and(|m| m.starts_with(b"application/vnd.oasis.opendocument.spreadsheet"))
}

pub(crate) fn read(bytes: &[u8]) -> Result<Vec<Sheet>, String> {
    let content = entry(bytes, "content.xml", MOST).ok_or("the file is damaged, or needs a password")?;
    let limits = Limits { max_nodes: 6_000_000, max_attrs_total: 12_000_000, ..Limits::DEFAULT };
    let root = Options::local().with_limits(limits).parse(&content).map_err(|e| e.to_string())?;
    let book = root.path(&["body", "spreadsheet"]).ok_or("the file is damaged, or needs a password")?;
    Ok(book.children("table").map(|t| (t.attr("name").unwrap_or("Sheet").to_string(), rows(t))).collect())
}

fn rows(table: &El) -> Vec<Vec<String>> {
    /// Rows may stand in groups, and those that repeat at the top of a page in one of their own.
    fn walk(of: &El, at: &mut usize, out: &mut Vec<Vec<String>>) {
        for e in of.elements() {
            match e.name.as_str() {
                "table-row" => {
                    let again = e.attr("number-rows-repeated").and_then(|n| n.parse::<usize>().ok()).unwrap_or(1);
                    let cells = cells(e);
                    // Thousands of empty rows at the end are written as one.
                    if cells.iter().any(|(_, t)| !t.is_empty()) {
                        for row in *at..at.saturating_add(again).min(ROWS) {
                            for (column, text) in &cells {
                                put(out, row, *column, text.clone());
                            }
                        }
                    }
                    *at = at.saturating_add(again);
                }
                "table-rows" | "table-header-rows" | "table-row-group" => walk(e, at, out),
                _ => {}
            }
        }
    }
    let (mut at, mut out) = (0, Vec::new());
    walk(table, &mut at, &mut out);
    out
}

fn cells(row: &El) -> Vec<(usize, String)> {
    let mut at = 0usize;
    let mut out = Vec::new();
    for c in row.elements().filter(|e| e.is("table-cell") || e.is("covered-table-cell")) {
        let again = c.attr("number-columns-repeated").and_then(|n| n.parse::<usize>().ok()).unwrap_or(1);
        let text = said(c);
        if !text.is_empty() {
            out.extend((at..at.saturating_add(again).min(COLUMNS)).map(|column| (column, text.clone())));
        }
        at = at.saturating_add(again);
    }
    out
}

fn said(c: &El) -> String {
    let value = || c.attr("value").and_then(|v| v.parse::<f64>().ok());
    let said = match c.attr("value-type") {
        Some("float" | "currency") => {
            let shown = shown(c);
            // `01234`: a number shown with its zeros.
            let zeros = shown.len() > 1 && shown.starts_with('0') && shown.bytes().all(|b| b.is_ascii_digit());
            // `48,50 €`: with two places, as money has.
            let after = shown.rsplit_once(['.', ',']).map(|(_, after)| after.chars().take_while(char::is_ascii_digit).count());
            let two = after == Some(2);
            if zeros { Some(shown) } else { value().map(if two { money } else { number }) }
        }
        Some("percentage") => value().map(|n| format!("{}%", number(n * 100.0))),
        Some("date") => c.attr("date-value").map(|d| {
            let (day, time) = d.split_once('T').unwrap_or((d, ""));
            let time = time.split('.').next().unwrap_or_default();
            let time = time.strip_suffix(":00").filter(|t| t.len() == 5).unwrap_or(time);
            if time.is_empty() || time == "00:00" { day.to_string() } else { format!("{day} {time}") }
        }),
        Some("boolean") => c.attr("boolean-value").map(|b| if b == "true" { "yes".into() } else { "no".into() }),
        Some("string") => c.attr("string-value").map(str::to_string),
        _ => None,
    };
    said.unwrap_or_else(|| shown(c)).trim().to_string()
}

/// The paragraphs of a cell as they are shown, without its note.
fn shown(c: &El) -> String {
    fn words(e: &El, out: &mut String) {
        for n in &e.children {
            match n {
                craft_xml::Node::Text(t) => out.push_str(t),
                craft_xml::Node::El(e) => match e.name.as_str() {
                    "s" => out.push_str(&" ".repeat(e.attr("c").and_then(|n| n.parse::<usize>().ok()).unwrap_or(1).min(100))),
                    "tab" => out.push(' '),
                    "line-break" => out.push('\n'),
                    "annotation" => {}
                    _ => words(e, out),
                },
                _ => {}
            }
        }
    }
    let one = |p: &El| {
        let mut text = String::new();
        words(p, &mut text);
        text
    };
    c.children("p").map(one).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Write};

    use zip::write::SimpleFileOptions;

    fn made(content: &str) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, text) in [("mimetype", "application/vnd.oasis.opendocument.spreadsheet"), ("content.xml", content)] {
            zip.start_file(name, SimpleFileOptions::default()).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn tables_become_rows() {
        let content = r#"<office:document-content xmlns:office="o" xmlns:table="t" xmlns:text="x"><office:body><office:spreadsheet>
          <table:table table:name="Guests">
            <table:table-column table:number-columns-repeated="4"/>
            <table:table-header-rows><table:table-row>
              <table:table-cell office:value-type="string"><text:p>Name</text:p></table:table-cell>
              <table:table-cell office:value-type="string"><text:p>Born</text:p></table:table-cell>
              <table:table-cell office:value-type="string"><text:p>Share</text:p></table:table-cell>
              <table:table-cell office:value-type="string"><text:p>Post code</text:p></table:table-cell>
            </table:table-row></table:table-header-rows>
            <table:table-row>
              <table:table-cell office:value-type="string"><office:annotation><text:p>a note</text:p></office:annotation><text:p>Ada<text:s text:c="2"/>L.</text:p></table:table-cell>
              <table:table-cell office:value-type="date" office:date-value="1815-12-10"><text:p>10.12.15</text:p></table:table-cell>
              <table:table-cell office:value-type="percentage" office:value="0.125"><text:p>13%</text:p></table:table-cell>
              <table:table-cell office:value-type="float" office:value="1234"><text:p>01234</text:p></table:table-cell>
            </table:table-row>
            <table:table-row table:number-rows-repeated="2">
              <table:table-cell table:number-columns-repeated="2" office:value-type="float" office:value="7"><text:p>7,00</text:p></table:table-cell>
              <table:table-cell table:number-columns-repeated="16382"/>
            </table:table-row>
            <table:table-row table:number-rows-repeated="1048570"><table:table-cell table:number-columns-repeated="16384"/></table:table-row>
          </table:table></office:spreadsheet></office:body></office:document-content>"#;
        let bytes = made(content);
        assert!(super::is(&bytes));
        let sheets = crate::read(&bytes).unwrap();
        let want: Vec<Vec<&str>> = vec![
            vec!["Name", "Born", "Share", "Post code"],
            vec!["Ada  L.", "1815-12-10", "12.5%", "01234"],
            vec!["7.00", "7.00"],
            vec!["7.00", "7.00"],
        ];
        assert_eq!(
            (sheets[0].0.as_str(), &sheets[0].1),
            ("Guests", &want.iter().map(|r| r.iter().map(|t| t.to_string()).collect()).collect::<Vec<Vec<String>>>())
        );
        assert!(crate::read(&made("<nothing/>")).unwrap_err().contains("damaged"));
    }
}
