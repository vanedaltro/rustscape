//! Zip files, as far as a model needs them: a few texts and CAD files in one file.

use miniz_oxide::inflate::decompress_to_vec_with_limit;

/// The most bytes of all contents, and the most files.
const LARGEST: usize = 48 << 20;
const MOST: usize = 1000;

/// The checksum of the format.
fn sum(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0, |sum, byte| {
        (0..8).fold(sum ^ u32::from(*byte), |sum, _| {
            (sum >> 1) ^ (0xedb8_8320 & (sum & 1).wrapping_neg())
        })
    })
}

/// What the entries at a file and in the list at the end have in common: its
/// version, flags, method, time, sum, sizes and the length of its name.
fn head(name: &str, bytes: &[u8]) -> Option<Vec<u8>> {
    let size = u32::try_from(bytes.len()).ok()?.to_le_bytes();
    let mut head = Vec::new();
    // Version 2.0, names in UTF-8, stored as it is, on the first day of 1980.
    for own in [20_u16, 0x800, 0, 0, 0x21] {
        head.extend(own.to_le_bytes());
    }
    head.extend(sum(bytes).to_le_bytes());
    head.extend(size);
    head.extend(size);
    head.extend(u16::try_from(name.len()).ok()?.to_le_bytes());
    head.extend([0, 0]);
    Some(head)
}

/// Makes a file from pairs of a name and contents, if they are not too large.
pub fn write<'f>(files: impl IntoIterator<Item = (&'f str, &'f [u8])>) -> Option<Vec<u8>> {
    let (mut all, mut list, mut count) = (Vec::new(), Vec::new(), 0_u16);
    for (name, bytes) in files {
        let (at, head) = (u32::try_from(all.len()).ok()?, head(name, bytes)?);
        all.extend(b"PK\x03\x04");
        all.extend(&head);
        all.extend(name.as_bytes());
        all.extend(bytes);
        list.extend(b"PK\x01\x02\x14\x00");
        list.extend(&head);
        list.extend([0; 10]);
        list.extend(at.to_le_bytes());
        list.extend(name.as_bytes());
        count = count.checked_add(1)?;
    }
    let (start, length) = (u32::try_from(all.len()).ok()?, u32::try_from(list.len()).ok()?);
    all.extend(list);
    all.extend(b"PK\x05\x06\0\0\0\0");
    all.extend(count.to_le_bytes());
    all.extend(count.to_le_bytes());
    all.extend(length.to_le_bytes());
    all.extend(start.to_le_bytes());
    all.extend([0, 0]);
    Some(all)
}

fn short(bytes: &[u8], at: usize) -> Option<usize> {
    Some(usize::from(u16::from_le_bytes(bytes.get(at..at.checked_add(2)?)?.try_into().ok()?)))
}

fn long(bytes: &[u8], at: usize) -> Option<usize> {
    usize::try_from(u32::from_le_bytes(bytes.get(at..at.checked_add(4)?)?.try_into().ok()?)).ok()
}

/// Reads the files whose names are wanted. There is no answer if this is no zip
/// file, or if something in it is damaged, too large or packed in a rare way.
pub fn read(bytes: &[u8], is_wanted: impl Fn(&str) -> bool) -> Option<Vec<(String, Vec<u8>)>> {
    // The end can have a comment of at most 64 KiB behind it.
    let last = bytes.len().checked_sub(22)?;
    let first = last.saturating_sub(0xffff);
    let end = (first..=last).rev().find(|at| bytes[*at..].starts_with(b"PK\x05\x06"))?;
    let (count, mut at) = (short(bytes, end + 10)?, long(bytes, end + 16)?);
    let (mut files, mut left) = (Vec::new(), LARGEST);
    for _ in 0..count {
        let entry = bytes.get(at..).filter(|own| own.starts_with(b"PK\x01\x02"))?;
        let (flags, method) = (short(entry, 8)?, short(entry, 10)?);
        let (packed, size) = (long(entry, 20)?, long(entry, 24)?);
        let length = short(entry, 28)?;
        let name = entry.get(46..46 + length)?;
        at += 46 + length + short(entry, 30)? + short(entry, 32)?;
        let Ok(name) = str::from_utf8(name) else { continue };
        if !is_wanted(name) {
            continue;
        }
        let file = bytes.get(long(entry, 42)?..).filter(|own| own.starts_with(b"PK\x03\x04"))?;
        let start = 30 + short(file, 26)? + short(file, 28)?;
        let content = file.get(start..start.checked_add(packed)?)?;
        if flags & 1 != 0 || size > left || files.len() == MOST {
            return None;
        }
        let content = match method {
            0 => content.to_vec(),
            8 => decompress_to_vec_with_limit(content, size).ok()?,
            _ => return None,
        };
        if content.len() != size || u32::try_from(long(entry, 16)?).ok()? != sum(&content) {
            return None;
        }
        left -= size;
        files.push((name.to_owned(), content));
    }
    Some(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_is_read_again() {
        let files = [("a.scape", &b"component a\nend\n"[..]), ("caf\u{e9}/b.scape", b"")];
        let zip = write(files).unwrap();
        let read_all = |bytes: &[u8]| read(bytes, |_| true);
        let own = read_all(&zip).unwrap();
        let own: Vec<_> = own.iter().map(|(name, bytes)| (&**name, &**bytes)).collect();
        assert_eq!(own, files);
        assert_eq!(read(&zip, |own| own == "a.scape").unwrap().len(), 1);
        assert_eq!(sum(b"123456789"), 0xcbf4_3926);
        // Damaged files are refused and never lead outside of their bytes.
        let mut damaged = zip.clone();
        damaged[40] ^= 1;
        assert_eq!(read_all(&damaged), None);
        for length in 0..zip.len() {
            read_all(&zip[..length]);
        }
        for at in 0..zip.len() {
            for value in [0, 0x7f, 0xff] {
                let mut own = zip.clone();
                own[at] = value;
                read_all(&own);
            }
        }
    }

    #[test]
    fn packed_files_are_read() {
        let text = "component a\nend\n".repeat(50);
        let packed = miniz_oxide::deflate::compress_to_vec(text.as_bytes(), 6);
        // The same as a stored one, but for its method and size.
        let mut zip = write([("a.scape", &*packed)]).unwrap();
        let list = 30 + 7 + packed.len();
        zip[list + 10] = 8;
        zip[list + 16..list + 20].copy_from_slice(&sum(text.as_bytes()).to_le_bytes());
        let size = |own: usize| u32::try_from(own).unwrap().to_le_bytes();
        zip[list + 24..list + 28].copy_from_slice(&size(text.len()));
        assert_eq!(read(&zip, |_| true).unwrap()[0].1, text.as_bytes());
        // It cannot be larger than it says.
        zip[list + 24..list + 28].copy_from_slice(&size(text.len() - 1));
        assert_eq!(read(&zip, |_| true), None);
    }
}
