//! How requests to a unit and its answers become bytes for another process.

use std::path::PathBuf;

/// Something that can be sent.
pub trait Pack: Sized {
    fn pack(&self, to: &mut Writer);
    /// Returns nothing for bytes that make no sense.
    fn unpack(from: &mut Reader<'_>) -> Option<Self>;
}

#[derive(Debug, Default)]
pub struct Writer(Vec<u8>);

#[derive(Debug)]
pub struct Reader<'a>(&'a [u8]);

impl Writer {
    pub fn put<T: Pack>(&mut self, value: &T) {
        value.pack(self);
    }
}

impl Reader<'_> {
    pub fn get<T: Pack>(&mut self) -> Option<T> {
        T::unpack(self)
    }

    fn take(&mut self, count: usize) -> Option<&[u8]> {
        let (own, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(own)
    }
}

pub fn pack<T: Pack>(value: &T) -> Vec<u8> {
    let mut writer = Writer::default();
    writer.put(value);
    writer.0
}

/// Reads a value from exactly these bytes.
pub fn unpack<T: Pack>(bytes: &[u8]) -> Option<T> {
    let mut reader = Reader(bytes);
    let value = reader.get()?;
    reader.0.is_empty().then_some(value)
}

macro_rules! numbers {
    ($($type:ty),*) => {$(
        impl Pack for $type {
            fn pack(&self, to: &mut Writer) {
                to.0.extend(self.to_le_bytes());
            }

            fn unpack(from: &mut Reader<'_>) -> Option<Self> {
                from.take(size_of::<Self>())?.try_into().ok().map(Self::from_le_bytes)
            }
        }
    )*};
}

numbers!(u8, u32, u64, f64);

impl Pack for usize {
    fn pack(&self, to: &mut Writer) {
        to.put(&(*self as u64));
    }

    fn unpack(from: &mut Reader<'_>) -> Option<Self> {
        from.get::<u64>()?.try_into().ok()
    }
}

impl Pack for bool {
    fn pack(&self, to: &mut Writer) {
        to.put(&u8::from(*self));
    }

    fn unpack(from: &mut Reader<'_>) -> Option<Self> {
        match from.get::<u8>()? {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }
}

impl<T: Pack> Pack for Vec<T> {
    fn pack(&self, to: &mut Writer) {
        to.put(&self.len());
        for item in self {
            to.put(item);
        }
    }

    fn unpack(from: &mut Reader<'_>) -> Option<Self> {
        let count: usize = from.get()?;
        // Every item has a byte at least, so a wrong number cannot ask for
        // much memory.
        if count > from.0.len() {
            return None;
        }
        (0..count).map(|_| from.get()).collect()
    }
}

impl<T: Pack> Pack for Option<T> {
    fn pack(&self, to: &mut Writer) {
        to.put(&self.is_some());
        if let Some(value) = self {
            to.put(value);
        }
    }

    fn unpack(from: &mut Reader<'_>) -> Option<Self> {
        if from.get()? { from.get().map(Some) } else { Some(None) }
    }
}

impl Pack for String {
    fn pack(&self, to: &mut Writer) {
        to.put(&self.len());
        to.0.extend(self.as_bytes());
    }

    fn unpack(from: &mut Reader<'_>) -> Option<Self> {
        let count = from.get()?;
        Self::from_utf8(from.take(count)?.to_vec()).ok()
    }
}

impl Pack for PathBuf {
    fn pack(&self, to: &mut Writer) {
        to.put(&self.as_os_str().as_encoded_bytes().to_vec());
    }

    fn unpack(from: &mut Reader<'_>) -> Option<Self> {
        let bytes: Vec<u8> = from.get()?;
        #[cfg(unix)]
        return Some(Self::from(
            <std::ffi::OsString as std::os::unix::ffi::OsStringExt>::from_vec(bytes),
        ));
        #[cfg(not(unix))]
        String::from_utf8(bytes).ok().map(Self::from)
    }
}

/// Implements `Pack` for a structure whose fields all have it.
macro_rules! structure {
    ($type:ty { $($field:ident),* $(,)? }) => {
        impl $crate::import::wire::Pack for $type {
            fn pack(&self, to: &mut $crate::import::wire::Writer) {
                $(to.put(&self.$field);)*
            }

            fn unpack(from: &mut $crate::import::wire::Reader<'_>) -> Option<Self> {
                Some(Self { $($field: from.get()?),* })
            }
        }
    };
}
pub(crate) use structure;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_come_back() {
        let value = vec![Some("text".to_owned()), None, Some(String::new())];
        assert_eq!(unpack::<Vec<Option<String>>>(&pack(&value)), Some(value.clone()));
        let numbers = vec![1.5, f64::NEG_INFINITY, -0.0];
        let back: Vec<f64> = unpack(&pack(&numbers)).unwrap();
        assert_eq!(back[2].to_bits(), (-0.0_f64).to_bits());
        assert_eq!(back, numbers);
        let path = PathBuf::from("/a b/ü");
        assert_eq!(unpack(&pack(&path)), Some(path));
        assert_eq!(unpack::<bool>(&[2]), None);
        // Every shorter message is refused, and so is a longer one.
        let bytes = pack(&value);
        for length in 0..bytes.len() {
            assert_eq!(unpack::<Vec<Option<String>>>(&bytes[..length]), None);
        }
        assert_eq!(unpack::<Vec<Option<String>>>(&[bytes, vec![0]].concat()), None);
        // A list that says it is endless.
        assert_eq!(unpack::<Vec<u64>>(&u64::MAX.to_le_bytes()), None);
    }
}
