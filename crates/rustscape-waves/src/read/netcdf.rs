//! `NetCDF` files of the classic format, versions 1, 2 and 5.

use rustscape_ir::Diagnostic;

use super::bytes::{Cursor, size};
use super::{Array, Named, Texts};
use crate::coefficients::damaged;

/// A file with its variables.
pub(crate) struct File<'a> {
    bytes: &'a [u8],
    /// The names and lengths of all dimensions.
    dimensions: Vec<(String, usize)>,
    variables: Vec<Variable>,
}

struct Variable {
    name: String,
    /// Its dimensions, as places in the list of the file.
    dimensions: Vec<usize>,
    kind: u64,
    begin: u64,
}

struct Head<'a> {
    at: Cursor<'a>,
    /// Bytes of a count and of a place in the file.
    count: usize,
    place: usize,
}

impl Head<'_> {
    fn number(&mut self) -> Result<usize, Diagnostic> {
        size(self.at.big(self.count)?)
    }

    /// The number of entries of a list, which begins with a tag.
    fn list(&mut self) -> Result<usize, Diagnostic> {
        self.at.skip(4)?;
        let count = self.number()?;
        // Each entry takes at least eight bytes.
        if count > self.at.rest() / 8 {
            return Err(damaged("a list of the NetCDF file is not complete"));
        }
        Ok(count)
    }

    fn padded(&mut self, count: usize) -> Result<&[u8], Diagnostic> {
        let own = self.at.take(count)?;
        self.at.skip(count.next_multiple_of(4) - count)?;
        Ok(own)
    }

    fn name(&mut self) -> Result<String, Diagnostic> {
        let count = self.number()?;
        Ok(String::from_utf8_lossy(self.padded(count)?).into_owned())
    }

    fn skip_attributes(&mut self) -> Result<(), Diagnostic> {
        for _ in 0..self.list()? {
            self.name()?;
            let kind = self.at.big(4)?;
            let count = self.number()?.checked_mul(width(kind)?);
            self.padded(count.ok_or_else(|| damaged("an attribute is too large"))?)?;
        }
        Ok(())
    }
}

/// The bytes of a value of a type.
fn width(kind: u64) -> Result<usize, Diagnostic> {
    Ok(match kind {
        1 | 2 | 7 => 1,
        3 | 8 => 2,
        4 | 5 | 9 => 4,
        6 | 10 | 11 => 8,
        _ => return Err(damaged("a type of the NetCDF file is unknown")),
    })
}

impl<'a> File<'a> {
    pub fn is(bytes: &[u8]) -> bool {
        bytes.starts_with(b"CDF")
    }

    pub fn open(bytes: &'a [u8]) -> Result<Self, Diagnostic> {
        let mut at = Cursor::at(bytes, 3)?;
        let (count, place) = match at.byte()? {
            1 => (4, 4),
            2 => (4, 8),
            5 => (8, 8),
            own => return Err(damaged(format!("NetCDF files of version {own} are not supported"))),
        };
        let mut head = Head { at, count, place };
        head.number()?;
        let mut dimensions = Vec::new();
        for _ in 0..head.list()? {
            dimensions.push((head.name()?, head.number()?));
        }
        head.skip_attributes()?;
        let mut variables = Vec::new();
        for _ in 0..head.list()? {
            let name = head.name()?;
            let rank = head.number()?;
            if rank > 32 {
                return Err(damaged("a variable of the NetCDF file has too many dimensions"));
            }
            let mut own = Vec::new();
            for _ in 0..rank {
                let place = head.number()?;
                if place >= dimensions.len() {
                    return Err(damaged("a dimension is missing"));
                }
                own.push(place);
            }
            head.skip_attributes()?;
            let kind = head.at.big(4)?;
            head.number()?;
            let begin = head.at.big(head.place)?;
            variables.push(Variable { name, dimensions: own, kind, begin });
        }
        Ok(Self { bytes, dimensions, variables })
    }

    fn find(&self, name: &str) -> Option<&Variable> {
        self.variables.iter().find(|own| own.name == name)
    }

    /// The bytes of a variable with the bytes of each value.
    fn data(&self, own: &Variable) -> Result<(Vec<usize>, &'a [u8], usize), Diagnostic> {
        let shape: Vec<usize> = own.dimensions.iter().map(|own| self.dimensions[*own].1).collect();
        if shape.contains(&0) {
            return Err(damaged(format!("`{}` has a dimension without a limit", own.name))
                .help("write the NetCDF file again without an unlimited dimension"));
        }
        let width = width(own.kind)?;
        let bytes = shape.iter().try_fold(width, |all, own| all.checked_mul(*own));
        let bytes = bytes.ok_or_else(|| damaged(format!("`{}` is too large", own.name)))?;
        Ok((shape, Cursor::at(self.bytes, own.begin)?.take(bytes)?, width))
    }
}

impl Named for File<'_> {
    fn numbers(&self, name: &str) -> Result<Option<Array>, Diagnostic> {
        let Some(own) = self.find(name) else { return Ok(None) };
        let (shape, data, width) = self.data(own)?;
        let value = |bytes: &[u8]| {
            let bits = bytes.iter().fold(0_u64, |sum, own| (sum << 8) | u64::from(*own));
            let free = 64 - 8 * bytes.len();
            #[allow(clippy::cast_precision_loss)]
            match own.kind {
                5 => f64::from(f32::from_bits(u32::try_from(bits).unwrap_or(0))),
                6 => f64::from_bits(bits),
                7..=9 | 11 => bits as f64,
                _ => ((bits << free).cast_signed() >> free) as f64,
            }
        };
        if own.kind == 2 {
            return Err(damaged(format!("`{name}` should have numbers")));
        }
        Ok(Some(Array { shape, values: data.chunks(width).map(value).collect() }))
    }

    fn texts(&self, name: &str) -> Result<Option<Texts>, Diagnostic> {
        let Some(own) = self.find(name) else { return Ok(None) };
        let (mut shape, data, _) = self.data(own)?;
        if own.kind != 2 {
            return Err(damaged(format!("`{name}` should have texts")));
        }
        let length = shape.pop().unwrap_or(1);
        let text =
            |own: &[u8]| String::from_utf8_lossy(own).trim_end_matches(['\0', ' ']).to_owned();
        Ok(Some(Texts { shape, list: data.chunks(length).map(text).collect() }))
    }

    fn dimensions(&self, name: &str) -> Result<Vec<String>, Diagnostic> {
        let own = self.find(name).into_iter().flat_map(|own| &own.dimensions);
        Ok(own.map(|own| self.dimensions[*own].0.clone()).collect())
    }

    fn list(&self) -> Result<Vec<String>, Diagnostic> {
        Ok(self.variables.iter().map(|own| own.name.clone()).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_names_are_stored_once() {
        // One long name, and many variables with 32 dimensions of this name each. A
        // copy for each of them would take four gigabytes.
        let mut own = b"CDF\x01\0\0\0\0".to_vec();
        let mut add = |list: &[u32]| own.extend(list.iter().flat_map(|own| own.to_be_bytes()));
        add(&[10, 1, 1 << 16]);
        add(&vec![0x6161_6161; 1 << 14]);
        add(&[1, 0, 0, 11, 2000]);
        for _ in 0..2000 {
            add(&[4, 0x6e61_6d65, 32]);
            add(&[0; 32]);
            add(&[0, 0, 6, 8, 0]);
        }
        let file = File::open(&own).unwrap();
        assert_eq!(file.variables.len(), 2000);
        let names = file.dimensions("name").unwrap();
        assert!(names.len() == 32 && names[31].len() == 1 << 16);
    }
}
