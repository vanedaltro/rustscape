//! The part of the format HDF5 that files of WEC-Sim and Capytaine need.
//!
//! It follows the public specification of the format, version 3. Supported are
//! superblocks 0 to 3, both kinds of object headers and of groups, attributes,
//! data in one piece or in chunks with the filters gzip and shuffle, numbers
//! with 32 or 64 bits, whole numbers, and texts. All else ends in an error that
//! names it.
//!
//! Sizes in a file are not trusted: what is read has to lie in the file, no part
//! is visited twice, and all that is unpacked shares a [budget](File::left).

use std::cell::Cell;
use std::collections::{BTreeMap, HashSet};
use std::io::Read as _;

use rustscape_ir::Diagnostic;

use super::bytes::{Cursor, size};
use super::{Array, Named, Texts};
use crate::coefficients::damaged;

const SIGNATURE: &[u8; 8] = b"\x89HDF\r\n\x1a\n";
/// An address that says that there is nothing.
const NOWHERE: u64 = u64::MAX;
/// The most messages of one object, and the most members of a group.
const MESSAGES: usize = 100_000;

/// What to do about something that this reader does not know.
const ADVICE: &str = "write the file again with other settings, such as \
                      `h5repack --low=0 --high=0 --filter=GZIP=4 OLD NEW` of the HDF5 tools";

fn unsupported(what: &str) -> Diagnostic {
    damaged(format!("{what} is not supported in HDF5 files")).help(ADVICE)
}

/// A file with its groups.
pub(crate) struct File<'a> {
    bytes: &'a [u8],
    /// Bytes of an address and of a length.
    wide: usize,
    long: usize,
    root: u64,
    /// The bytes that may still be unpacked.
    left: Cell<usize>,
}

struct Message<'a> {
    kind: u8,
    flags: u8,
    data: &'a [u8],
}

/// The kinds of values that can be read.
#[derive(Debug, Clone, PartialEq)]
enum Type {
    Float {
        bytes: usize,
        big: bool,
    },
    Whole {
        bytes: usize,
        big: bool,
        signed: bool,
    },
    /// Text with a fixed number of bytes.
    Text(usize),
    /// Text of any length in a global heap.
    LongText,
    /// Lists of references to objects in a global heap.
    References,
    Other(&'static str),
}

impl Type {
    fn bytes(&self, wide: usize) -> usize {
        match self {
            Self::Float { bytes, .. } | Self::Whole { bytes, .. } | Self::Text(bytes) => *bytes,
            _ => 8 + wide,
        }
    }
}

/// How many values each dimension has, and their type.
struct Space {
    shape: Vec<usize>,
    kind: Type,
}

/// Where a list of links or attributes is that does not fit into a header.
struct Dense {
    heap: u64,
    tree: u64,
}

impl<'a> File<'a> {
    pub fn is(bytes: &[u8]) -> bool {
        start(bytes).is_some()
    }

    pub fn open(bytes: &'a [u8]) -> Result<Self, Diagnostic> {
        let start = start(bytes).ok_or_else(|| damaged("this is not an HDF5 file"))?;
        // Addresses count from here.
        let bytes = &bytes[start..];
        let mut at = Cursor::at(bytes, 8)?;
        let version = at.byte()?;
        let (wide, long, root);
        match version {
            0 | 1 => {
                at.skip(4)?;
                (wide, long) = (usize::from(at.byte()?), usize::from(at.byte()?));
                at.skip(1 + 4 + 4 + if version == 1 { 4 } else { 0 })?;
                check_widths(wide, long)?;
                // Base, free space, end and driver, and then the entry of the root.
                at.skip(4 * wide + wide)?;
                root = at.little(wide)?;
            }
            2 | 3 => {
                (wide, long) = (usize::from(at.byte()?), usize::from(at.byte()?));
                check_widths(wide, long)?;
                at.skip(1 + 3 * wide)?;
                root = at.little(wide)?;
            }
            _ => return Err(unsupported(&format!("a superblock of version {version}"))),
        }
        let left = Cell::new((64 << 20).max(bytes.len().saturating_mul(8)));
        Ok(Self { bytes, wide, long, root, left })
    }

    fn at(&self, address: u64) -> Result<Cursor<'a>, Diagnostic> {
        Cursor::at(self.bytes, address)
    }

    /// Takes bytes from the budget.
    fn spend(&self, count: usize) -> Result<(), Diagnostic> {
        let left = self.left.get().checked_sub(count);
        self.left.set(left.ok_or_else(|| damaged("the file unpacks to more than is sensible"))?);
        Ok(())
    }

    /// The address of the object with a path such as `/body1/properties/cg`.
    fn find(&self, path: &str) -> Result<Option<u64>, Diagnostic> {
        let mut own = self.root;
        for name in path.split('/').filter(|own| !own.is_empty()) {
            match self.members(own)?.get(name) {
                Some(address) => own = *address,
                None => return Ok(None),
            }
        }
        Ok(Some(own))
    }

    fn members(&self, address: u64) -> Result<BTreeMap<String, u64>, Diagnostic> {
        let mut own = BTreeMap::new();
        for message in self.messages(address)? {
            let mut at = Cursor::at(message.data, 0)?;
            match message.kind {
                // A table of symbols, as old groups have it.
                0x11 => {
                    let (tree, heap) = (at.little(self.wide)?, at.little(self.wide)?);
                    self.symbols(tree, heap, &mut own)?;
                }
                0x06 => {
                    let (name, address) = self.link(message.data)?;
                    own.extend(address.map(|address| (name, address)));
                }
                0x02 => {
                    at.skip(1)?;
                    let flags = at.byte()?;
                    at.skip(if flags & 1 == 1 { 8 } else { 0 })?;
                    let dense = Dense { heap: at.little(self.wide)?, tree: at.little(self.wide)? };
                    for data in self.dense(&dense)? {
                        let (name, address) = self.link(data)?;
                        own.extend(address.map(|address| (name, address)));
                    }
                }
                _ => {}
            }
        }
        Ok(own)
    }

    /// The name of a link and the address of its object. Links into other files
    /// and by name have none.
    fn link(&self, data: &[u8]) -> Result<(String, Option<u64>), Diagnostic> {
        let mut at = Cursor::at(data, 0)?;
        at.skip(1)?;
        let flags = at.byte()?;
        let kind = if flags & 8 == 0 { 0 } else { at.byte()? };
        at.skip(if flags & 4 == 0 { 0 } else { 8 })?;
        at.skip(usize::from(flags & 16 != 0))?;
        let count = size(at.little(1 << (flags & 3))?)?;
        self.spend(count)?;
        let name = String::from_utf8_lossy(at.take(count)?).into_owned();
        Ok((name, if kind == 0 { Some(at.little(self.wide)?) } else { None }))
    }

    /// All messages of an object header.
    fn messages(&self, address: u64) -> Result<Vec<Message<'a>>, Diagnostic> {
        let mut at = self.at(address)?;
        let mut own = Vec::new();
        let mut seen = HashSet::from([address]);
        if at.take(4)? == b"OHDR" {
            at.skip(1)?;
            let flags = at.byte()?;
            at.skip(
                if flags & 0x20 == 0 { 0 } else { 16 } + if flags & 0x10 == 0 { 0 } else { 4 },
            )?;
            let count = size(at.little(1 << (flags & 3))?)?;
            let mut parts = vec![at.take(count)?];
            while let Some(part) = parts.pop() {
                let mut at = Cursor::at(part, 0)?;
                let head = if flags & 4 == 0 { 4 } else { 6 };
                while at.rest() >= head {
                    let kind = at.byte()?;
                    let count = size(at.little(2)?)?;
                    let own_flags = at.byte()?;
                    at.skip(head - 4)?;
                    let message = Message { kind, flags: own_flags, data: at.take(count)? };
                    if let Some((mut at, count)) = self.next_part(&message, &mut seen)? {
                        at.expect(b"OCHK")?;
                        let count = count.checked_sub(8);
                        parts.push(at.take(count.ok_or_else(|| damaged("a part is too short"))?)?);
                    }
                    add(&mut own, message)?;
                }
            }
        } else {
            let mut at = self.at(address)?;
            if at.byte()? != 1 {
                return Err(damaged("an object of the HDF5 file has no header"));
            }
            at.skip(7)?;
            let count = size(at.little(4)?)?;
            at.skip(4)?;
            let mut parts = vec![at.take(count)?];
            while let Some(part) = parts.pop() {
                let mut at = Cursor::at(part, 0)?;
                while at.rest() >= 8 {
                    let kind = u8::try_from(at.little(2)?).unwrap_or(u8::MAX);
                    let count = size(at.little(2)?)?;
                    let flags = at.byte()?;
                    at.skip(3)?;
                    let message = Message { kind, flags, data: at.take(count)? };
                    if let Some((mut at, count)) = self.next_part(&message, &mut seen)? {
                        parts.push(at.take(count)?);
                    }
                    add(&mut own, message)?;
                }
            }
        }
        Ok(own)
    }

    /// Where the header goes on, if this message says so.
    fn next_part(
        &self,
        message: &Message<'a>,
        seen: &mut HashSet<u64>,
    ) -> Result<Option<(Cursor<'a>, usize)>, Diagnostic> {
        if message.kind != 0x10 {
            return Ok(None);
        }
        let mut at = Cursor::at(message.data, 0)?;
        let address = at.little(self.wide)?;
        if !seen.insert(address) {
            return Err(damaged("the parts of an object of the HDF5 file go round in a circle"));
        }
        Ok(Some((self.at(address)?, size(at.little(self.long)?)?)))
    }

    /// The members of an old group.
    fn symbols(
        &self,
        tree: u64,
        heap: u64,
        own: &mut BTreeMap<String, u64>,
    ) -> Result<(), Diagnostic> {
        let mut at = self.at(heap)?;
        at.expect(b"HEAP")?;
        at.skip(4 + 2 * self.long)?;
        let names = at.little(self.wide)?;
        self.walk(tree, 0, self.long, &mut |_, child| {
            let mut at = self.at(child)?;
            at.expect(b"SNOD")?;
            at.skip(2)?;
            for _ in 0..at.little(2)? {
                let name = at.little(self.wide)?;
                let address = at.little(self.wide)?;
                at.skip(24)?;
                let from = names.checked_add(name).unwrap_or(NOWHERE);
                let mut text = self.at(from)?;
                let rest = text.take(text.rest())?;
                let end = rest.iter().take(4096).position(|own| *own == 0);
                let end = end.ok_or_else(|| damaged("a name in the HDF5 file does not end"))?;
                self.spend(end)?;
                own.insert(String::from_utf8_lossy(&rest[..end]).into_owned(), address);
                if own.len() > MESSAGES {
                    return Err(damaged("a group of the HDF5 file has too many members"));
                }
            }
            Ok(())
        })
    }

    /// Visits what the leaves of a tree of version 1 point to, each with its key.
    fn walk(
        &self,
        root: u64,
        kind: u8,
        key: usize,
        visit: &mut dyn FnMut(&'a [u8], u64) -> Result<(), Diagnostic>,
    ) -> Result<(), Diagnostic> {
        let mut open = vec![root];
        let mut seen = HashSet::new();
        while let Some(address) = open.pop() {
            if !seen.insert(address) {
                return Err(damaged("a tree of the HDF5 file goes round in a circle"));
            }
            let mut at = self.at(address)?;
            at.expect(b"TREE")?;
            if at.byte()? != kind {
                return Err(damaged("a tree of the HDF5 file has the wrong kind"));
            }
            let level = at.byte()?;
            let count = at.little(2)?;
            at.skip(2 * self.wide)?;
            for _ in 0..count {
                let key = at.take(key)?;
                let child = at.little(self.wide)?;
                self.spend(self.wide)?;
                if level > 0 {
                    open.push(child);
                } else if seen.insert(child) {
                    visit(key, child)?;
                } else {
                    return Err(damaged("two parts of the HDF5 file are at the same place"));
                }
            }
        }
        Ok(())
    }

    /// The entries of a list that lies in a heap, in the order of its tree.
    fn dense(&self, dense: &Dense) -> Result<Vec<&'a [u8]>, Diagnostic> {
        if dense.heap == NOWHERE || dense.tree == NOWHERE || dense.heap == self.none() {
            return Ok(Vec::new());
        }
        let heap = Heap::read(self, dense.heap)?;
        let mut own = Vec::new();
        for record in self.records(dense.tree)? {
            // Links begin with a hash, attributes with their place.
            let place = match record.kind {
                5 => record.data.get(4..4 + heap.name),
                8 => record.data.get(..heap.name),
                _ => return Err(damaged("a list of the HDF5 file has the wrong kind")),
            };
            own.push(heap.get(self, place.ok_or_else(|| damaged("a record is too short"))?)?);
        }
        Ok(own)
    }

    /// The address that means nothing, in the width of the file.
    fn none(&self) -> u64 {
        if self.wide == 8 { NOWHERE } else { (1 << (8 * self.wide)) - 1 }
    }

    /// The records of a tree of version 2.
    fn records(&self, address: u64) -> Result<Vec<Record<'a>>, Diagnostic> {
        let mut at = self.at(address)?;
        at.expect(b"BTHD")?;
        at.skip(1)?;
        let kind = at.byte()?;
        let node = size(at.little(4)?)?;
        let width = size(at.little(2)?)?;
        let depth = size(at.little(2)?)?;
        at.skip(2)?;
        let root = at.little(self.wide)?;
        let count = size(at.little(2)?)?;
        if width == 0 || node < 10 + width || depth > 8 {
            return Err(damaged("a tree of the HDF5 file has impossible sizes"));
        }
        // How many records a node of each level can have, and all below it.
        let most = (node - 10) / width;
        let widest = bytes_for(most);
        let mut all = vec![(most, 0)];
        for level in 1..=depth {
            let (below, bytes) = all[level - 1];
            let pointer = self.wide + widest + bytes;
            let own = (node - 10).saturating_sub(pointer) / (width + pointer);
            let sum = (own + 1).saturating_mul(below).saturating_add(own);
            all.push((sum, bytes_for(sum)));
        }
        let mut own = Vec::new();
        let mut open = vec![(root, count, depth)];
        let mut seen = HashSet::new();
        while let Some((address, count, level)) = open.pop() {
            if count == 0 {
                continue;
            }
            if !seen.insert(address) {
                return Err(damaged("a tree of the HDF5 file goes round in a circle"));
            }
            if count > MESSAGES {
                return Err(damaged("a list of the HDF5 file is too long"));
            }
            let mut at = self.at(address)?;
            at.expect(if level == 0 { b"BTLF" } else { b"BTIN" })?;
            at.skip(2)?;
            for _ in 0..count {
                own.push(Record { kind, data: at.take(width)? });
            }
            if level > 0 {
                for _ in 0..=count {
                    let child = at.little(self.wide)?;
                    let records = size(at.little(widest)?)?;
                    at.skip(if level > 1 { all[level - 1].1 } else { 0 })?;
                    open.push((child, records, level - 1));
                }
            }
            if own.len() > MESSAGES {
                return Err(damaged("a list of the HDF5 file is too long"));
            }
        }
        Ok(own)
    }

    /// The type and the shape in the messages of a data set or attribute.
    fn space(&self, kind: &[u8], shape: &[u8]) -> Result<Space, Diagnostic> {
        let mut at = Cursor::at(shape, 0)?;
        let version = at.byte()?;
        let rank = usize::from(at.byte()?);
        at.skip(match version {
            1 => 6,
            2 => 2,
            _ => return Err(unsupported(&format!("a shape of version {version}"))),
        })?;
        let shape = (0..rank).map(|_| size(at.little(self.long)?)).collect::<Result<_, _>>()?;
        Ok(Space { shape, kind: self.kind(kind)? })
    }

    fn kind(&self, data: &[u8]) -> Result<Type, Diagnostic> {
        let mut at = Cursor::at(data, 0)?;
        let class = at.byte()? & 15;
        let bits = at.little(3)?;
        let bytes = size(at.little(4)?)?;
        let big = bits & 1 == 1;
        Ok(match class {
            0 if matches!(bytes, 1 | 2 | 4 | 8) => {
                Type::Whole { bytes, big, signed: bits & 8 != 0 }
            }
            1 if matches!(bytes, 4 | 8) && bits & 0x40 == 0 => Type::Float { bytes, big },
            3 if bytes > 0 => Type::Text(bytes),
            9 if bits & 15 == 1 && bytes == 8 + self.wide => Type::LongText,
            9 if bytes == 8 + self.wide => {
                // The type of the entries. It could be such a list again, and so on.
                let inner = at.byte()? & 15;
                at.skip(3)?;
                if inner == 7 && size(at.little(4)?)? == self.wide {
                    Type::References
                } else {
                    Type::Other("a list of varying length")
                }
            }
            0 | 1 => Type::Other("a number with an unusual size"),
            6 => Type::Other("a value with several fields"),
            7 if bytes == self.wide => Type::Other("a reference"),
            _ => Type::Other("a value of an unusual type"),
        })
    }

    /// All values of a data set as they lie in the file.
    fn data(&self, path: &str) -> Result<Option<(Space, Vec<u8>)>, Diagnostic> {
        let Some(address) = self.find(path)? else { return Ok(None) };
        let messages = self.messages(address)?;
        let get = |kind: u8| messages.iter().find(|own| own.kind == kind);
        let (Some(kind), Some(shape), Some(layout)) = (get(3), get(1), get(8)) else {
            return Err(damaged(format!("`{path}` of the HDF5 file has no data")));
        };
        if kind.flags & 2 != 0 {
            return Err(unsupported("a type that data sets share"));
        }
        let space = self.space(kind.data, shape.data)?;
        let width = space.kind.bytes(self.wide);
        let bytes = space.shape.iter().try_fold(width, |all, own| all.checked_mul(*own));
        let bytes = bytes.ok_or_else(|| damaged(format!("`{path}` is too large")))?;
        self.spend(bytes)?;
        let filters = get(11).map(|own| Self::filters(own.data)).transpose()?.unwrap_or_default();
        let mut at = Cursor::at(layout.data, 0)?;
        let version = at.byte()?;
        if version != 3 {
            return Err(unsupported(&format!("a layout of version {version}")));
        }
        let data = match at.byte()? {
            0 => {
                let count = size(at.little(2)?)?;
                at.take(count)?.get(..bytes).map(<[u8]>::to_vec)
            }
            1 => {
                let address = at.little(self.wide)?;
                if address == self.none() {
                    // Nothing was written, so all values are the usual ones.
                    Some(filled(&messages, bytes, width))
                } else {
                    Some(self.at(address)?.take(bytes)?.to_vec())
                }
            }
            2 => {
                let mut data = filled(&messages, bytes, width);
                let rank = usize::from(at.byte()?);
                let tree = at.little(self.wide)?;
                let chunk =
                    (0..rank).map(|_| size(at.little(4)?)).collect::<Result<Vec<_>, _>>()?;
                if rank != space.shape.len() + 1 || chunk.contains(&0) || chunk[rank - 1] != width {
                    return Err(damaged(format!("the chunks of `{path}` do not fit")));
                }
                if tree != self.none() {
                    self.chunks(tree, &chunk, &space.shape, &filters, &mut data)?;
                }
                Some(data)
            }
            own => return Err(unsupported(&format!("a layout of class {own}"))),
        };
        let data = data.ok_or_else(|| damaged(format!("`{path}` is not complete")))?;
        Ok(Some((space, data)))
    }

    /// The filters of a data set: their numbers and first settings.
    fn filters(data: &[u8]) -> Result<Vec<(u64, u64)>, Diagnostic> {
        let mut at = Cursor::at(data, 0)?;
        let version = at.byte()?;
        let count = at.byte()?;
        if !matches!(version, 1 | 2) {
            return Err(unsupported(&format!("a list of filters of version {version}")));
        }
        at.skip(if version == 1 { 6 } else { 0 })?;
        let mut own = Vec::new();
        for _ in 0..count {
            let filter = at.little(2)?;
            let name = if version == 1 || filter >= 256 { size(at.little(2)?)? } else { 0 };
            at.skip(2)?;
            let values = size(at.little(2)?)?;
            at.skip(if version == 1 { name.next_multiple_of(8) } else { name })?;
            let first = if values > 0 { at.little(4)? } else { 0 };
            at.skip(4 * values.saturating_sub(1))?;
            at.skip(if version == 1 && values % 2 == 1 { 4 } else { 0 })?;
            match filter {
                1 | 2 => own.push((filter, first)),
                3 => return Err(unsupported("the filter fletcher32")),
                4 => return Err(unsupported("the filter szip")),
                _ => return Err(unsupported(&format!("the filter with the number {filter}"))),
            }
        }
        Ok(own)
    }

    fn chunks(
        &self,
        tree: u64,
        chunk: &[usize],
        shape: &[usize],
        filters: &[(u64, u64)],
        data: &mut [u8],
    ) -> Result<(), Diagnostic> {
        let full = chunk.iter().try_fold(1_usize, |all, own| all.checked_mul(*own));
        let full = full.ok_or_else(|| damaged("a chunk of the HDF5 file is too large"))?;
        let rank = shape.len();
        self.walk(tree, 1, 8 + 8 * (rank + 1), &mut |key, address| {
            let mut key = Cursor::at(key, 0)?;
            let stored = size(key.little(4)?)?;
            let skipped = key.little(4)?;
            let from = (0..rank).map(|_| size(key.little(8)?)).collect::<Result<Vec<_>, _>>()?;
            if from.iter().zip(shape).any(|(from, most)| from >= most) {
                return Err(damaged("a chunk of the HDF5 file lies outside its data"));
            }
            self.spend(full)?;
            // Data that does not get smaller grows by some bytes only.
            if stored > full.saturating_mul(2).saturating_add(1024) {
                return Err(damaged("a chunk of the HDF5 file is larger than its data"));
            }
            let mut own = self.at(address)?.take(stored)?.to_vec();
            for (index, (filter, setting)) in filters.iter().enumerate().rev() {
                if index < 32 && skipped >> index & 1 == 1 {
                    continue;
                }
                own = match filter {
                    1 => inflate(&own, full)?,
                    _ => unshuffle(&own, size(*setting)?),
                };
            }
            if own.len() < full {
                return Err(damaged("a chunk of the HDF5 file is not complete"));
            }
            place(&own, &from, chunk, shape, data);
            Ok(())
        })
    }

    /// The object that a place in a global heap names.
    fn shared(&self, at: &mut Cursor) -> Result<&'a [u8], Diagnostic> {
        let address = at.little(self.wide)?;
        let wanted = at.little(4)?;
        if address == 0 || wanted == 0 {
            return Ok(&[]);
        }
        let mut heap = self.at(address)?;
        heap.expect(b"GCOL")?;
        heap.skip(4)?;
        let whole = size(heap.little(self.long)?)?;
        let start = 8 + self.long;
        let mut heap = Cursor::at(heap.take(whole.saturating_sub(start).min(heap.rest()))?, 0)?;
        while heap.rest() >= start {
            // Each text looks through the heap again.
            self.spend(8)?;
            let index = heap.little(2)?;
            heap.skip(6)?;
            let count = size(heap.little(self.long)?)?;
            if index == 0 {
                break;
            }
            let data = heap.take(count)?;
            if index == wanted {
                return Ok(data);
            }
            heap.skip((count.next_multiple_of(8) - count).min(heap.rest()))?;
        }
        Err(damaged("a text of the HDF5 file is missing"))
    }

    fn texts_in(&self, space: &Space, data: &[u8]) -> Result<Vec<String>, Diagnostic> {
        let clean = |own: &[u8]| {
            let text = String::from_utf8_lossy(own);
            text.trim_end_matches(['\0', ' ']).to_owned()
        };
        match &space.kind {
            Type::Text(width) => Ok(data.chunks(*width).map(clean).collect()),
            Type::LongText => {
                let mut own = Vec::new();
                for part in data.chunks(8 + self.wide) {
                    let mut at = Cursor::at(part, 0)?;
                    let count = size(at.little(4)?)?;
                    let text = self.shared(&mut at)?;
                    self.spend(text.len())?;
                    own.push(clean(text.get(..count).unwrap_or(text)));
                }
                Ok(own)
            }
            _ => Err(damaged("a text should be here in the HDF5 file")),
        }
    }

    /// The names of the dimensions of a data set, by the scales that the
    /// attribute `DIMENSION_LIST` names, as `NetCDF` 4 writes them.
    fn scales(&self, path: &str, names: &BTreeMap<u64, String>) -> Result<Vec<String>, Diagnostic> {
        let Some(address) = self.find(path)? else { return Ok(Vec::new()) };
        for data in self.attributes(address)? {
            let Some((space, data)) = self.attribute(data, "DIMENSION_LIST")? else { continue };
            if space.kind != Type::References {
                break;
            }
            let mut own = Vec::new();
            for part in data.chunks(8 + self.wide) {
                let mut at = Cursor::at(part, 0)?;
                at.skip(4)?;
                let scale = Cursor::at(self.shared(&mut at)?, 0)?.little(self.wide)?;
                own.push(names.get(&scale).cloned().unwrap_or_default());
            }
            return Ok(own);
        }
        // A scale is its own dimension.
        Ok(vec![path.to_owned()])
    }

    fn attributes(&self, address: u64) -> Result<Vec<&'a [u8]>, Diagnostic> {
        let mut own = Vec::new();
        for message in self.messages(address)? {
            match message.kind {
                0x0c => own.push(message.data),
                0x15 => {
                    let mut at = Cursor::at(message.data, 0)?;
                    at.skip(1)?;
                    let flags = at.byte()?;
                    at.skip(if flags & 1 == 1 { 2 } else { 0 })?;
                    let dense = Dense { heap: at.little(self.wide)?, tree: at.little(self.wide)? };
                    own.extend(self.dense(&dense)?);
                }
                _ => {}
            }
        }
        Ok(own)
    }

    /// The attribute if it has this name.
    fn attribute(
        &self,
        data: &'a [u8],
        wanted: &str,
    ) -> Result<Option<(Space, &'a [u8])>, Diagnostic> {
        let mut at = Cursor::at(data, 0)?;
        let version = at.byte()?;
        let shared = at.byte()?;
        let mut length = || size(at.little(2)?);
        let (name, kind, shape) = (length()?, length()?, length()?);
        at.skip(usize::from(version == 3))?;
        let padded = |own: usize| if version == 1 { own.next_multiple_of(8) } else { own };
        let name = at.take(padded(name))?;
        if String::from_utf8_lossy(name).trim_end_matches('\0') != wanted {
            return Ok(None);
        }
        if version > 1 && shared != 0 {
            return Err(unsupported("a type that attributes share"));
        }
        let (kind, shape) = (at.take(padded(kind))?, at.take(padded(shape))?);
        let space = self.space(kind, shape)?;
        let width = space.kind.bytes(self.wide);
        let bytes = space.shape.iter().try_fold(width, |all, own| all.checked_mul(*own));
        let bytes = bytes.ok_or_else(|| damaged("an attribute is too large"))?;
        Ok(Some((space, at.take(bytes)?)))
    }
}

impl Named for File<'_> {
    fn numbers(&self, path: &str) -> Result<Option<Array>, Diagnostic> {
        let Some((space, data)) = self.data(path)? else { return Ok(None) };
        let values = match space.kind {
            Type::Float { bytes, big } => {
                self.spend(data.len())?;
                data.chunks(bytes).map(|own| float(own, big)).collect()
            }
            Type::Whole { bytes, big, signed } => {
                self.spend(8 * (data.len() / bytes))?;
                data.chunks(bytes).map(|own| integer(own, big, signed)).collect()
            }
            Type::Other(what) => return Err(unsupported(what)),
            _ => return Err(damaged(format!("`{path}` should have numbers"))),
        };
        Ok(Some(Array { shape: space.shape, values }))
    }

    fn texts(&self, path: &str) -> Result<Option<Texts>, Diagnostic> {
        let Some((space, data)) = self.data(path)? else { return Ok(None) };
        let list = self.texts_in(&space, &data)?;
        Ok(Some(Texts { shape: space.shape, list }))
    }

    fn dimensions(&self, path: &str) -> Result<Vec<String>, Diagnostic> {
        let names = self.members(self.root)?.into_iter().map(|(name, own)| (own, name)).collect();
        self.scales(path, &names)
    }

    fn list(&self) -> Result<Vec<String>, Diagnostic> {
        Ok(self.members(self.root)?.into_keys().collect())
    }
}

struct Record<'a> {
    kind: u8,
    data: &'a [u8],
}

/// A heap whose blocks double their size from row to row.
struct Heap {
    /// Bytes of the name of an entry.
    name: usize,
    offset: usize,
    length: usize,
    width: usize,
    /// The size of the first block and of the largest one with entries.
    start: u64,
    most: u64,
    root: u64,
    rows: usize,
}

impl Heap {
    fn read(file: &File, address: u64) -> Result<Self, Diagnostic> {
        let mut at = file.at(address)?;
        at.expect(b"FRHP")?;
        at.skip(1)?;
        let name = size(at.little(2)?)?;
        if at.little(2)? != 0 {
            return Err(unsupported("a packed list of names"));
        }
        at.skip(1)?;
        let largest = at.little(4)?;
        at.skip(2 * file.long + 2 * file.wide + 8 * file.long)?;
        let width = size(at.little(2)?)?;
        let start = at.little(file.long)?;
        let most = at.little(file.long)?;
        let bits = size(at.little(2)?)?;
        at.skip(2)?;
        let root = at.little(file.wide)?;
        let rows = size(at.little(2)?)?;
        let sensible = start.is_power_of_two() && most.is_power_of_two() && start <= most;
        if !sensible || width == 0 || bits > 64 || rows > 64 {
            return Err(damaged("a heap of the HDF5 file has impossible sizes"));
        }
        let length = bytes_for(size(most)?).min(bytes_for(size(largest)?));
        Ok(Self { name, offset: bits.div_ceil(8), length, width, start, most, root, rows })
    }

    fn get<'a>(&self, file: &File<'a>, name: &[u8]) -> Result<&'a [u8], Diagnostic> {
        let mut at = Cursor::at(name, 0)?;
        if at.byte()? & 0x30 != 0 {
            return Err(unsupported("a list with a very long or a very short name"));
        }
        let offset = at.little(self.offset)?;
        let length = size(at.little(self.length)?)?;
        let (block, from) = self.block(file, offset)?;
        let mut at = file.at(block)?;
        at.expect(b"FHDB")?;
        let place = block.checked_add(offset - from);
        file.at(place.ok_or_else(|| damaged("a place in the HDF5 file is wrong"))?)?.take(length)
    }

    /// The bytes of a block in a row.
    fn size(&self, row: usize) -> u64 {
        let doubled = u32::try_from(row.saturating_sub(1)).unwrap_or(u32::MAX);
        self.start.checked_shl(doubled).filter(|own| *own >= self.start).unwrap_or(u64::MAX)
    }

    /// The address of the block with entries for a place, and where it begins.
    fn block(&self, file: &File, offset: u64) -> Result<(u64, u64), Diagnostic> {
        let lost = || damaged("an entry of a heap of the HDF5 file is missing");
        let (mut block, mut rows, mut from) = (self.root, self.rows, 0_u64);
        if rows == 0 {
            return if offset < self.start.max(self.most) { Ok((block, 0)) } else { Err(lost()) };
        }
        // Each step goes to a smaller block.
        loop {
            let mut at = file.at(block)?;
            at.expect(b"FHIB")?;
            at.skip(1 + file.wide + self.offset)?;
            let mut found = None;
            for row in 0..rows {
                let size = self.size(row);
                for _ in 0..self.width {
                    let child = at.little(file.wide)?;
                    file.spend(file.wide)?;
                    let end = from.checked_add(size).ok_or_else(lost)?;
                    if offset >= from && offset < end {
                        found = Some((child, size));
                        break;
                    }
                    from = end;
                }
                if found.is_some() {
                    break;
                }
            }
            let (child, size) = found.ok_or_else(lost)?;
            if size <= self.most {
                return Ok((child, from));
            }
            let first = self.start.saturating_mul(self.width as u64);
            let below = (size / first.max(1)).max(1).ilog2() as usize + 1;
            if below >= rows {
                return Err(lost());
            }
            (block, rows) = (child, below);
        }
    }
}

/// Where the format begins: at the start, or after a block of the user.
fn start(bytes: &[u8]) -> Option<usize> {
    let places = std::iter::once(0).chain((9..24).map(|power| 1 << power));
    places.take_while(|at| *at < bytes.len()).find(|at| bytes[*at..].starts_with(SIGNATURE))
}

fn check_widths(wide: usize, long: usize) -> Result<(), Diagnostic> {
    let good = |own| matches!(own, 4 | 8);
    if good(wide) && good(long) {
        Ok(())
    } else {
        Err(unsupported("an address of an unusual width"))
    }
}

fn add<'a>(own: &mut Vec<Message<'a>>, message: Message<'a>) -> Result<(), Diagnostic> {
    if own.len() >= MESSAGES {
        return Err(damaged("an object of the HDF5 file has too many messages"));
    }
    own.push(message);
    Ok(())
}

/// How many bytes a number up to this one needs.
fn bytes_for(most: usize) -> usize {
    most.max(1).ilog2() as usize / 8 + 1
}

/// Values that were never written.
fn filled(messages: &[Message], bytes: usize, width: usize) -> Vec<u8> {
    let own = messages.iter().find(|own| own.kind == 5).map_or(&[][..], |own| own.data);
    // Version 3 has flags, versions 1 and 2 say whether there is a value.
    let value = match own.first() {
        Some(3) if own.get(1).is_some_and(|flags| flags & 0x20 != 0) => own.get(6..6 + width),
        Some(1 | 2) if own.get(3) == Some(&1) => own.get(8..8 + width),
        _ => None,
    };
    match value {
        Some(value) if value.iter().any(|own| *own != 0) => {
            value.iter().copied().cycle().take(bytes).collect()
        }
        _ => vec![0; bytes],
    }
}

fn inflate(data: &[u8], most: usize) -> Result<Vec<u8>, Diagnostic> {
    let mut own = Vec::new();
    let mut packed = flate2::read::ZlibDecoder::new(data).take(most as u64);
    packed.read_to_end(&mut own).map_err(|_| damaged("a packed part of the file is damaged"))?;
    Ok(own)
}

/// Puts the bytes of each value together again, of which the file has first all
/// first ones, then all second ones and so on.
fn unshuffle(data: &[u8], width: usize) -> Vec<u8> {
    if width < 2 || data.len() < width {
        return data.to_vec();
    }
    let count = data.len() / width;
    let mut own = data.to_vec();
    for value in 0..count {
        for byte in 0..width {
            own[value * width + byte] = data[byte * count + value];
        }
    }
    own
}

/// Copies a chunk to its place, without what lies outside.
fn place(own: &[u8], from: &[usize], chunk: &[usize], shape: &[usize], data: &mut [u8]) {
    let rank = shape.len();
    let width = chunk[rank];
    if rank == 0 {
        data.copy_from_slice(&own[..width]);
        return;
    }
    let inside: Vec<usize> = (0..rank).map(|k| chunk[k].min(shape[k] - from[k])).collect();
    let line = inside[rank - 1] * width;
    let mut index = vec![0; rank - 1];
    loop {
        let (mut source, mut target) = (0, 0);
        for k in 0..rank {
            let step = index.get(k).copied().unwrap_or(0);
            source = source * chunk[k] + step;
            target = target * shape[k] + from[k] + step;
        }
        let (source, target) = (source * width, target * width);
        data[target..target + line].copy_from_slice(&own[source..source + line]);
        let Some(next) = (0..rank - 1).rev().find(|k| index[*k] + 1 < inside[*k]) else { return };
        index[next] += 1;
        index[next + 1..].fill(0);
    }
}

fn float(own: &[u8], big: bool) -> f64 {
    let bits = whole(own, big);
    if own.len() == 4 {
        f64::from(f32::from_bits(u32::try_from(bits).unwrap_or(0)))
    } else {
        f64::from_bits(bits)
    }
}

fn whole(own: &[u8], big: bool) -> u64 {
    let add = |sum: u64, own: &u8| (sum << 8) | u64::from(*own);
    if big { own.iter().fold(0, add) } else { own.iter().rev().fold(0, add) }
}

#[allow(clippy::cast_precision_loss)]
fn integer(own: &[u8], big: bool, signed: bool) -> f64 {
    let bits = whole(own, big);
    let free = 64 - 8 * u32::try_from(own.len()).unwrap_or(8);
    if signed { ((bits << free).cast_signed() >> free) as f64 } else { bits as f64 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(bytes: &[u8]) -> File<'_> {
        File { bytes, wide: 8, long: 8, root: 0, left: Cell::new(64 << 20) }
    }

    fn put(own: &mut [u8], at: usize, value: u64) {
        own[at..at + 8].copy_from_slice(&value.to_le_bytes());
    }

    /// The error of something that would take much memory.
    fn stops<T>(own: Result<T, Diagnostic>) {
        let text = own.err().map_or_default(|own| own.to_string());
        assert!(text.contains("more than is sensible"), "{text}");
    }

    #[test]
    fn lists_of_lists_do_not_fill_the_stack() {
        // Lists of lists of lists and so on, as deep as a message can be.
        let kind = [9, 0, 0, 0, 16, 0, 0, 0].repeat(8000);
        assert_eq!(file(&[]).kind(&kind).unwrap(), Type::Other("a list of varying length"));
        let mut kind = vec![9, 0, 0, 0, 16, 0, 0, 0];
        kind.extend([7, 0, 0, 0, 8, 0, 0, 0]);
        assert_eq!(file(&[]).kind(&kind).unwrap(), Type::References);
    }

    #[test]
    fn trees_in_each_other_use_little_memory() {
        // Each node says that it has 65535 children, which lie over each other, and
        // the last one is the next node.
        let (count, step) = (2000, 32);
        let mut own = vec![0; count * step + 24 + 16 * 65535];
        for k in 0..count {
            own[k * step..k * step + 8].copy_from_slice(b"TREE\x01\x01\xff\xff");
            put(&mut own, k * step + 24 + 16 * 65534 + 8, ((k + 1) * step) as u64);
        }
        stops(file(&own).walk(0, 1, 8, &mut |_, _| Ok(())));
    }

    #[test]
    fn names_in_each_other_use_little_memory() {
        // A group whose names are the ends of one long text.
        let count = 65535;
        let names = 4096;
        let mut own = vec![0; 200 + names];
        own[..8].copy_from_slice(b"HEAP\0\0\0\0");
        put(&mut own, 24, 200);
        own[40..48].copy_from_slice(b"TREE\0\0\x01\0");
        put(&mut own, 72, 200 + names as u64);
        own[200..200 + names - 1].fill(b'a');
        own.extend(b"SNOD\x01\0\xff\xff");
        for k in 0..count {
            let mut entry = [0; 40];
            put(&mut entry, 0, k % 1024);
            own.extend(entry);
        }
        stops(file(&own).symbols(40, 0, &mut BTreeMap::new()));
    }
}
