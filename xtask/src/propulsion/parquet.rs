//! Reads columns of numbers from a Parquet file: as much of the format as the
//! file with the discharges needs, and an error for everything else.

/// A value of the Thrift compact protocol, in which Parquet describes itself.
enum Value {
    Integer(i64),
    Bytes(Vec<u8>),
    List(Vec<Value>),
    Fields(Vec<(i64, Value)>),
}

impl Value {
    fn field(&self, id: i64) -> Result<&Self, String> {
        let Self::Fields(fields) = self else { return Err("a structure is missing".to_owned()) };
        let found = fields.iter().find(|(own, _)| *own == id);
        found.map(|(_, value)| value).ok_or_else(|| format!("field {id} is missing"))
    }

    fn list(&self) -> Result<&[Self], String> {
        if let Self::List(values) = self { Ok(values) } else { Err("a list is missing".to_owned()) }
    }

    fn size(&self) -> Result<usize, String> {
        let Self::Integer(value) = self else { return Err("a number is missing".to_owned()) };
        usize::try_from(*value).map_err(|error| error.to_string())
    }
}

/// Goes through bytes from the front.
struct Cursor<'b> {
    bytes: &'b [u8],
}

impl<'b> Cursor<'b> {
    fn take(&mut self, count: usize) -> Result<&'b [u8], String> {
        let (taken, rest) = self.bytes.split_at_checked(count).ok_or("the file ends too soon")?;
        self.bytes = rest;
        Ok(taken)
    }

    fn byte(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }

    /// A number with seven bits in each byte, the lowest first.
    fn number(&mut self) -> Result<u64, String> {
        let mut value = 0;
        for shift in (0..64).step_by(7) {
            let byte = self.byte()?;
            value |= u64::from(byte & 0x7f) << shift;
            if byte < 0x80 {
                return Ok(value);
            }
        }
        Err("a number is too long".to_owned())
    }

    fn size(&mut self) -> Result<usize, String> {
        usize::try_from(self.number()?).map_err(|error| error.to_string())
    }

    /// A number whose lowest bit is the sign.
    fn signed(&mut self) -> Result<i64, String> {
        let value = self.number()?;
        Ok((value >> 1).cast_signed() ^ -(value & 1).cast_signed())
    }

    fn value(&mut self, kind: u8) -> Result<Value, String> {
        Ok(match kind {
            1 | 2 => Value::Integer(i64::from(kind == 1)),
            3 => Value::Integer(i64::from(self.byte()?.cast_signed())),
            4..=6 => Value::Integer(self.signed()?),
            7 => Value::Bytes(self.take(8)?.to_vec()),
            8 => {
                let count = self.size()?;
                Value::Bytes(self.take(count)?.to_vec())
            }
            9 | 10 => {
                let head = self.byte()?;
                let count = if head >> 4 == 15 { self.size()? } else { usize::from(head >> 4) };
                let own = head & 15;
                // In a list, a truth value takes a byte of its own.
                let own = if own <= 2 { 3 } else { own };
                Value::List((0..count).map(|_| self.value(own)).collect::<Result<_, _>>()?)
            }
            12 => self.fields()?,
            _ => return Err(format!("unknown kind {kind}")),
        })
    }

    fn fields(&mut self) -> Result<Value, String> {
        let (mut fields, mut id) = (Vec::new(), 0);
        loop {
            let head = self.byte()?;
            if head == 0 {
                return Ok(Value::Fields(fields));
            }
            id = if head >> 4 == 0 { self.signed()? } else { id + i64::from(head >> 4) };
            fields.push((id, self.value(head & 15)?));
        }
    }
}

/// Undoes the compression Snappy.
fn unpack(packed: &[u8]) -> Result<Vec<u8>, String> {
    let mut cursor = Cursor { bytes: packed };
    let size = cursor.size()?;
    let mut out: Vec<u8> = Vec::new();
    while !cursor.bytes.is_empty() {
        let tag = cursor.byte()?;
        let high = usize::from(tag >> 2);
        let (length, back) = match tag & 3 {
            0 => {
                // Up to 60 bytes as they are, or a length of its own in 1 to 4 bytes.
                let count = if high < 60 { high } else { little(cursor.take(high - 59)?) };
                out.extend_from_slice(cursor.take(count + 1)?);
                continue;
            }
            1 => ((high & 7) + 4, (high >> 3) << 8 | usize::from(cursor.byte()?)),
            2 => (high + 1, little(cursor.take(2)?)),
            _ => (high + 1, little(cursor.take(4)?)),
        };
        let from = out.len().checked_sub(back).filter(|_| back > 0).ok_or("a wrong copy")?;
        for place in from..from + length {
            out.push(out[place]);
        }
    }
    if out.len() == size { Ok(out) } else { Err("a page has the wrong size".to_owned()) }
}

fn little(bytes: &[u8]) -> usize {
    bytes.iter().rev().fold(0, |value, byte| value << 8 | usize::from(*byte))
}

/// Numbers of some bits each, as runs of equal ones or packed in groups of eight.
fn small_numbers(bytes: &[u8], width: usize, count: usize) -> Result<Vec<usize>, String> {
    let mut cursor = Cursor { bytes };
    let mut out = Vec::new();
    while out.len() < count {
        let head = cursor.size()?;
        if head & 1 == 0 {
            let value = little(cursor.take(width.div_ceil(8))?);
            out.extend(std::iter::repeat_n(value, (head >> 1).min(count - out.len())));
        } else {
            // The last group may be cut off behind the last number.
            let packed = cursor.take(((head >> 1) * width).min(cursor.bytes.len()))?;
            let bit = |place: usize| {
                packed.get(place / 8).map_or(0, |byte| usize::from(byte >> (place % 8) & 1))
            };
            for k in 0..((head >> 1) * 8).min(count - out.len()) {
                out.push((0..width).fold(0, |value, own| value | bit(k * width + own) << own));
            }
        }
    }
    Ok(out)
}

/// Eight bytes for each value.
fn plain(bytes: &[u8]) -> Vec<[u8; 8]> {
    bytes.as_chunks().0.to_vec()
}

/// A column of numbers with eight bytes, none of which is missing.
fn column(file: &[u8], about: &Value) -> Result<Vec<[u8; 8]>, String> {
    if about.field(4)?.size()? != 1 {
        return Err("the compression is not Snappy".to_owned());
    }
    let count = about.field(5)?.size()?;
    let data = about.field(9)?.size()?;
    let start = about.field(11).and_then(Value::size).unwrap_or(data).min(data);
    let mut cursor = Cursor { bytes: file.get(start..).ok_or("a column is missing")? };
    let (mut words, mut out) = (Vec::new(), Vec::new());
    while out.len() < count {
        let head = cursor.fields()?;
        let page = unpack(cursor.take(head.field(3)?.size()?)?)?;
        match head.field(1)?.size()? {
            2 => words = plain(&page),
            0 => {
                let about = head.field(5)?;
                let own = about.field(1)?.size()?;
                // First a one for each value that is there.
                let mut page = Cursor { bytes: &page };
                let length = little(page.take(4)?);
                let there = small_numbers(page.take(length)?, 1, own)?;
                if there.contains(&0) {
                    return Err("a value is missing".to_owned());
                }
                match about.field(2)?.size()? {
                    0 => out.extend(plain(page.bytes)),
                    2 | 8 => {
                        let width = usize::from(page.byte()?);
                        for place in small_numbers(page.bytes, width, own)? {
                            out.push(*words.get(place).ok_or("a wrong place in the dictionary")?);
                        }
                    }
                    other => return Err(format!("unknown encoding {other}")),
                }
            }
            other => return Err(format!("unknown page {other}")),
        }
    }
    if out.len() == count { Ok(out) } else { Err("a column has too many values".to_owned()) }
}

/// The values of the columns with these names, each with its eight bytes.
pub fn columns<const N: usize>(file: &[u8], names: [&str; N]) -> Result<[Vec<[u8; 8]>; N], String> {
    let end = file.len().checked_sub(8).filter(|_| file.ends_with(b"PAR1"));
    let end = end.ok_or("this is no Parquet file")?;
    let length = little(&file[end..end + 4]);
    let start = end.checked_sub(length).ok_or("the description is too long")?;
    let about = Cursor { bytes: &file[start..end] }.fields()?;
    let mut out = names.map(|_| Vec::new());
    for group in about.field(4)?.list()? {
        for chunk in group.field(1)?.list()? {
            let chunk = chunk.field(3)?;
            let [Value::Bytes(name)] = chunk.field(3)?.list()? else { continue };
            if let Some(place) = names.iter().position(|own| own.as_bytes() == name) {
                out[place].extend(column(file, chunk)?);
            }
        }
    }
    match out.iter().position(Vec::is_empty) {
        Some(place) => Err(format!("`{}` is missing", names[place])),
        None => Ok(out),
    }
}

#[cfg(test)]
mod tests {
    use super::{columns, small_numbers, unpack};

    #[test]
    fn copies_may_overlap_what_they_write() {
        // "ab" as it is, and then six bytes from two places before.
        assert_eq!(unpack(&[8, 4, b'a', b'b', 2 << 2 | 1, 2]).unwrap(), b"abababab");
        assert_eq!(unpack(&[5, 0, b'x', 3 << 2 | 2, 1, 0]).unwrap(), b"xxxxx");
        assert!(unpack(&[5, 0, b'x', 3 << 2 | 2, 2, 0]).is_err());
        assert!(unpack(&[3, 0, b'x']).is_err());
    }

    #[test]
    fn runs_and_groups_give_their_numbers() {
        // Three times 5, and then 0 to 7 with three bits each.
        let bytes = [3 << 1, 5, 1 << 1 | 1, 0b1000_1000, 0b1100_0110, 0b1111_1010];
        assert_eq!(small_numbers(&bytes, 3, 11).unwrap(), [5, 5, 5, 0, 1, 2, 3, 4, 5, 6, 7]);
        assert!(small_numbers(&bytes, 3, 12).is_err());
    }

    #[test]
    fn other_files_are_refused() {
        assert!(columns(b"time,voltage", ["time"]).is_err());
        assert!(columns(b"\xff\xff\xff\x7fPAR1", ["time"]).is_err());
    }
}
