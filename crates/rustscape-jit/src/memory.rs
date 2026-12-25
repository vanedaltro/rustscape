//! Memory for native code. This is the only place with unsafe code.
//!
//! Pages can be written first and executed afterwards, never both at once.
#![allow(unsafe_code)]

use std::collections::HashSet;

use region::{Allocation, Protection};
use rustscape_ir::Table;

use crate::emit::Function;
use crate::schedule::{LISTS, Rooms};

/// Starts of functions are multiples of this, which suits all processors.
const ALIGNMENT: usize = 32;

/// Machine code that is ready to run.
pub(crate) struct Code {
    pages: Allocation,
    /// Where each function begins.
    starts: Vec<usize>,
    /// How many numbers the functions may read and write.
    rooms: Rooms,
    /// The functions contain addresses of numbers in these tables.
    tables: Vec<Table>,
}

// SAFETY: `Code` owns its pages. After `new` nobody writes to them, so it does not
// matter which threads run them or free them.
unsafe impl Send for Code {}
// SAFETY: as above; `run` only reads what belongs to `Code`.
unsafe impl Sync for Code {}

/// The memory that functions take up, in whole pages.
pub(crate) fn pages(functions: &[Function]) -> usize {
    let length: usize =
        functions.iter().map(|function| function.bytes().len().next_multiple_of(ALIGNMENT)).sum();
    length.next_multiple_of(region::page::size())
}

/// New pages that can be written now and executed later.
#[cfg(not(target_vendor = "apple"))]
fn writable(length: usize) -> Result<Allocation, region::Error> {
    region::alloc(length, Protection::READ_WRITE)
}

/// New pages that can be written now and executed later.
///
/// A signed program with the hardened runtime may make any page executable, but
/// is killed when it runs code there, unless it has a permission. Only a request
/// with `MAP_JIT` fails at once without the permission, so that the bytecode can
/// be used. The flag does not make the pages executable.
#[cfg(target_vendor = "apple")]
fn writable(length: usize) -> Result<Allocation, region::Error> {
    let length = length.next_multiple_of(region::page::size());
    let access = libc::PROT_READ | libc::PROT_WRITE;
    let flags = libc::MAP_PRIVATE | libc::MAP_ANON | libc::MAP_JIT;
    // SAFETY: this asks for new pages at any address, so nothing else is affected.
    let pages = unsafe { libc::mmap(std::ptr::null_mut(), length, access, flags, -1, 0) };
    if pages == libc::MAP_FAILED {
        let code = std::io::Error::last_os_error().raw_os_error();
        return Err(region::Error::SystemCall(code.unwrap_or(0)));
    }
    // SAFETY: the pages come from `mmap` with this length and have no other owner,
    // and `Allocation` returns them with `munmap`.
    Ok(unsafe { Allocation::from_raw_parts(pages, length) })
}

impl Code {
    /// Puts functions into memory that can be executed. They must have been made
    /// for these `rooms`.
    pub fn new(functions: &[Function], rooms: &Rooms) -> Result<Self, region::Error> {
        let mut pages = writable(pages(functions).max(1))?;
        let mut starts = Vec::with_capacity(functions.len());
        let mut start = 0;
        for function in functions {
            let bytes = function.bytes();
            assert!(function.rooms() == rooms && start + bytes.len() <= pages.len());
            // SAFETY: the target lies within the pages, as was just checked. They can
            // be written, nothing else refers to them, and `bytes` is elsewhere.
            unsafe {
                let target = pages.as_mut_ptr::<u8>().add(start);
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), target, bytes.len());
            }
            starts.push(start);
            start += bytes.len().next_multiple_of(ALIGNMENT);
        }
        // SAFETY: these are whole pages that belong to this allocation alone, and no
        // reference to their content exists.
        unsafe { region::protect(pages.as_ptr::<u8>(), pages.len(), Protection::READ_EXECUTE)? };
        // The processor may have old content of these addresses in mind.
        // SAFETY: the range is the allocation from above.
        let flushed = unsafe {
            wasmtime_internal_jit_icache_coherence::clear_cache(pages.as_ptr(), pages.len())
        };
        let flushed =
            flushed.and_then(|()| wasmtime_internal_jit_icache_coherence::pipeline_flush_mt());
        flushed.map_err(|_| region::Error::UnmappedRegion)?;
        // Functions of one program often read the same tables.
        let mut known = HashSet::new();
        let tables = functions.iter().flat_map(Function::tables);
        let tables = tables.filter(|table| known.insert(table.axes().as_ptr())).cloned().collect();
        Ok(Self { pages, starts, rooms: rooms.clone(), tables })
    }

    /// Runs one of the functions.
    pub fn run(&self, function: usize, given: &[&[f64]], memory: &mut [f64]) {
        // Missing lists are empty. Usually all are there, which needs no loop.
        let given: [&[f64]; LISTS] = match given {
            [a, b, c, d] => [a, b, c, d],
            _ => std::array::from_fn(|k| given.get(k).copied().unwrap_or_default()),
        };
        assert!(self.rooms.fit(&given, memory), "a list is too short");
        let addresses = given.map(<[f64]>::as_ptr);
        let start = self.starts[function];
        // SAFETY: at `start` begins the code of a `Function`, which has this
        // signature and follows the C convention of the platform. It reads only the
        // first numbers of `memory` and of the lists behind `addresses`, and writes
        // only the first ones of `memory`, as many as `rooms` says. All of these
        // exist. It also reads numbers of the tables that `tables` keeps and nobody
        // can change; the search in `grid.rs` ends in a cell of the table for every
        // coordinate. It calls only functions of `functions.rs`, which do not panic.
        // The code stays in place and unchanged as long as `self` lives.
        unsafe {
            let address = self.pages.as_ptr::<u8>().add(start);
            let code = std::mem::transmute::<*const u8, extern "C" fn(*const *const f64, *mut f64)>(
                address,
            );
            code(addresses.as_ptr(), memory.as_mut_ptr());
        }
    }
}

impl std::fmt::Debug for Code {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} functions in {} bytes that read {} tables",
            self.starts.len(),
            self.pages.len(),
            self.tables.len()
        )
    }
}

#[cfg(test)]
mod tests {
    use rustscape_compile::native::{Accelerator, Listing, Operand, Step};
    use rustscape_ir::{Extrapolation, Interpolation, Library, Partial, UnaryOp};

    use crate::Jit;

    /// Asks the operating system about the pages.
    #[test]
    fn pages_with_code_cannot_be_written() {
        let step = Step::Unary(UnaryOp::Negate, Operand::Given(0, 0));
        let results = vec![(Operand::Step(0), 0)];
        let listing = Listing { steps: vec![step], results, scratch: 1, ..Listing::default() };
        let program = Jit::new().translate(&listing).unwrap();
        let pages = &program.code.as_ref().unwrap().pages;
        let (start, page) = (pages.as_ptr::<u8>(), region::page::size());
        for offset in (0..pages.len()).step_by(page) {
            let state = region::query(start.wrapping_add(offset)).unwrap();
            assert!(state.is_readable() && state.is_executable() && !state.is_writable());
        }
        // And there it works.
        let native = Jit::new().compile(&listing).unwrap();
        let mut memory = [0.0];
        native.run(&[&[2.0]], &mut memory, None);
        assert_eq!(memory, [-2.0]);
    }

    /// Otherwise a program with many tables takes long to translate, because each of
    /// its many functions would list all of them.
    #[test]
    fn code_keeps_each_table_that_it_reads_once() {
        let make = |value: f64| {
            let (axis, values) = ([0.0, 1.0, 2.0], [value, 1.0, 5.0]);
            let (kind, outside) = (Interpolation::Smooth, Extrapolation::Linear);
            Library::new().gridded_table(&[(&axis, "1")], (&values, "1"), kind, outside).unwrap()
        };
        let tables: Vec<_> = (0..300).map(|k| make(f64::from(k))).collect();
        // The last table is not read, and the first one in every function.
        let step = |k: u32| {
            let table = if k.is_multiple_of(2) { 0 } else { k / 2 };
            Step::Lookup(table, Partial::VALUE, vec![Operand::Given(0, k)])
        };
        let steps: Vec<Step> = (0..598).map(step).collect();
        let results = (0..598).map(|k| (Operand::Step(k), k)).collect();
        let program = Jit::new().translate(&Listing { tables, steps, results, scratch: 598 });
        let code = program.unwrap().code.unwrap();
        assert!(code.starts.len() > 1, "one function would show nothing");
        assert_eq!(code.tables.len(), 299);
    }
}
