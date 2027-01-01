//! Reads the cells of a sheet from an XLSX file: as much of the format as the
//! files with the coefficients of a propeller need.

use std::io::Read as _;

use flate2::read::DeflateDecoder;

/// A row: the letter of each column and what its cell shows.
pub type Row = Vec<(String, String)>;

fn number(bytes: &[u8], place: usize, count: usize) -> Result<usize, String> {
    let bytes = bytes.get(place..place + count).ok_or("the file ends too soon")?;
    Ok(bytes.iter().rev().fold(0, |value, byte| value << 8 | usize::from(*byte)))
}

/// The text of a member of a ZIP file, found in the directory at its end.
fn member(file: &[u8], name: &str) -> Result<String, String> {
    let end = file.windows(4).rposition(|own| own == b"PK\x05\x06").ok_or("this is no ZIP file")?;
    let mut place = number(file, end + 16, 4)?;
    for _ in 0..number(file, end + 10, 2)? {
        let length = number(file, place + 28, 2)?;
        if file.get(place + 46..place + 46 + length) == Some(name.as_bytes()) {
            let (packed, start) = (number(file, place + 20, 4)?, number(file, place + 42, 4)?);
            let start = start + 30 + number(file, start + 26, 2)? + number(file, start + 28, 2)?;
            let bytes = file.get(start..start + packed).ok_or("the file ends too soon")?;
            let mut text = String::new();
            let read = match number(file, place + 10, 2)? {
                0 => bytes.take(1 << 24).read_to_string(&mut text),
                8 => DeflateDecoder::new(bytes).take(1 << 24).read_to_string(&mut text),
                other => return Err(format!("unknown compression {other}")),
            };
            return read.map(|_| text).map_err(|error| format!("{name}: {error}"));
        }
        place += 46 + length + number(file, place + 30, 2)? + number(file, place + 32, 2)?;
    }
    Err(format!("`{name}` is missing"))
}

/// What stands between two texts, and the rest behind them.
fn between<'t>(text: &'t str, from: &str, to: &str) -> Option<(&'t str, &'t str)> {
    text.split_once(from)?.1.split_once(to)
}

/// The rows of a sheet, which are numbered from 1 in the order of the file's parts.
pub fn rows(file: &[u8], sheet: usize) -> Result<Vec<Row>, String> {
    let words = member(file, "xl/sharedStrings.xml")?;
    let words: Vec<&str> = words
        .split("<si>")
        .skip(1)
        .map(|own| between(own, "<t", "</t>").and_then(|own| own.0.split_once('>')))
        .map(|own| own.map_or("", |own| own.1.trim()))
        .collect();
    let text = member(file, &format!("xl/worksheets/sheet{sheet}.xml"))?;
    let mut rows = Vec::new();
    for row in text.split("<row ").skip(1) {
        let mut cells = Row::new();
        for cell in row.split("<c ").skip(1) {
            let Some((value, _)) = between(cell, "<v>", "</v>") else { continue };
            let (head, _) = cell.split_once('>').ok_or("a cell does not end")?;
            let (place, _) = between(head, "r=\"", "\"").ok_or("a cell has no place")?;
            let shown = if head.contains("t=\"s\"") {
                let place = value.parse::<usize>().map_err(|error| error.to_string())?;
                words.get(place).ok_or("a text is missing")?
            } else {
                value
            };
            let column = place.trim_end_matches(|own: char| own.is_ascii_digit());
            cells.push((column.to_owned(), shown.to_owned()));
        }
        rows.push(cells);
    }
    if rows.is_empty() { Err("the sheet has no rows".to_owned()) } else { Ok(rows) }
}

#[cfg(test)]
mod tests {
    use super::{member, rows};

    /// A ZIP file without compression. Sizes and checksums that nobody reads are zero.
    fn archive(members: &[(&str, &str)]) -> Vec<u8> {
        let (mut file, mut directory) = (Vec::new(), Vec::new());
        for (name, text) in members {
            let start = u32::try_from(file.len()).unwrap().to_le_bytes();
            let size = u32::try_from(text.len()).unwrap().to_le_bytes();
            let length = [u8::try_from(name.len()).unwrap(), 0];
            file.extend([&b"PK\x03\x04"[..], &[0; 22], &length, &[0; 2]].concat());
            file.extend([name.as_bytes(), text.as_bytes()].concat());
            let head = [&b"PK\x01\x02"[..], &[0; 16], &size, &size, &length, &[0; 12], &start];
            directory.extend([&head.concat(), name.as_bytes()].concat());
        }
        let start = u32::try_from(file.len()).unwrap().to_le_bytes();
        let count = [u8::try_from(members.len()).unwrap(), 0];
        file.extend(directory);
        file.extend(
            [&b"PK\x05\x06"[..], &[0; 4], &count, &count, &[0; 4], &start, &[0; 2]].concat(),
        );
        file
    }

    #[test]
    fn cells_have_their_column_and_their_text() {
        let file = archive(&[
            (
                "xl/sharedStrings.xml",
                "<sst><si><t>J</t></si><si><t xml:space=\"preserve\"> CT </t></si></sst>",
            ),
            (
                "xl/worksheets/sheet2.xml",
                "<row r=\"2\"><c r=\"A2\" t=\"s\"><v>1</v></c><c r=\"B2\" s=\"1\"/><c r=\"C2\"><v>0.5</v></c></row>",
            ),
        ]);
        let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        assert_eq!(rows(&file, 2).unwrap(), [[pair("A", "CT"), pair("C", "0.5")]]);
        assert!(rows(&file, 1).unwrap_err().contains("sheet1.xml"));
        assert!(member(b"no archive", "a").is_err());
    }
}
