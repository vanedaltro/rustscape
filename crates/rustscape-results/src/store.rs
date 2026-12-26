//! Columns of numbers that move to a file when they need too much memory.

use std::fs::{File, OpenOptions};
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

/// Bytes of one number.
const SIZE: usize = 8;

/// Rows that are always kept in memory, however low the limit is.
const FEWEST: usize = 16;

/// Whether there are files at all. In a browser there are none, and asking for a
/// directory would end the program.
const HAS_FILES: bool = !cfg!(all(target_family = "wasm", target_os = "unknown"));

/// Where the system keeps temporary files.
pub(crate) fn temporary_directory() -> PathBuf {
    if HAS_FILES { std::env::temp_dir() } else { PathBuf::new() }
}

/// A temporary file that is removed when it is no longer needed.
#[derive(Debug)]
struct Spill {
    file: Mutex<File>,
    path: PathBuf,
}

impl Spill {
    fn create(directory: &Path) -> io::Result<Self> {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        if !HAS_FILES {
            return Err(io::ErrorKind::Unsupported.into());
        }
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
        loop {
            let number = COUNT.fetch_add(1, Ordering::Relaxed);
            let name = format!("rustscape-{}-{now:x}-{number}.tmp", std::process::id());
            let path = directory.join(name);
            // Never opens a file that someone else prepared.
            match OpenOptions::new().read(true).write(true).create_new(true).open(&path) {
                Ok(file) => return Ok(Self { file: Mutex::new(file), path }),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
    }
}

impl Drop for Spill {
    fn drop(&mut self) {
        // Nothing can be done about a failure here.
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Rows of numbers, stored column by column.
#[derive(Debug)]
pub(crate) struct Store {
    /// The newest rows.
    columns: Vec<Vec<f64>>,
    /// Rows to keep in memory at most.
    most: usize,
    directory: PathBuf,
    spill: Option<Spill>,
    /// Rows in the file. They form blocks of `most` rows, and a block holds one
    /// column after another.
    spilled: usize,
}

impl Store {
    /// Room for some columns, using at most `limit` bytes of memory, except
    /// that a few rows always stay there.
    pub fn new(count: usize, limit: usize, directory: PathBuf) -> Self {
        let most = (limit / SIZE / count.max(1)).max(FEWEST);
        Self { columns: vec![Vec::new(); count], most, directory, spill: None, spilled: 0 }
    }

    pub fn rows(&self) -> usize {
        self.spilled + self.columns.first().map_or(0, Vec::len)
    }

    /// Bytes of memory in use.
    pub fn memory(&self) -> usize {
        self.columns.iter().map(|column| column.capacity() * SIZE).sum()
    }

    /// The file that holds the older rows, if there is one.
    pub fn file(&self) -> Option<&Path> {
        self.spill.as_ref().map(|spill| spill.path.as_path())
    }

    pub fn push(&mut self, row: impl Iterator<Item = f64>) -> io::Result<()> {
        if self.columns.first().is_some_and(|column| column.len() >= self.most) {
            self.spill()?;
        }
        for (column, value) in self.columns.iter_mut().zip(row) {
            if column.len() == column.capacity() {
                // Grows like a list does, but never beyond the limit.
                let more = column.len().max(FEWEST).min(self.most - column.len());
                column.reserve_exact(more);
            }
            column.push(value);
        }
        Ok(())
    }

    /// Forgets all rows from a number on.
    pub fn truncate(&mut self, rows: usize) -> io::Result<()> {
        if rows < self.spilled {
            // The block that contains the end returns to memory.
            let start = rows - rows % self.most;
            let count = 0..self.columns.len();
            self.columns = count.map(|k| self.read(k, start..rows)).collect::<io::Result<_>>()?;
            self.spilled = start;
        }
        let kept = rows - self.spilled;
        self.columns.iter_mut().for_each(|column| column.truncate(kept));
        Ok(())
    }

    /// A column, if all of it is in memory.
    pub fn whole(&self, column: usize) -> Option<&[f64]> {
        (self.spilled == 0).then(|| self.columns.get(column)).flatten().map(Vec::as_slice)
    }

    /// A copy with a file of its own.
    pub fn duplicate(&self) -> io::Result<Self> {
        let spill = match &self.spill {
            Some(spill) if self.spilled > 0 => {
                let copy = Spill::create(&self.directory)?;
                let mut from = spill.file.lock().unwrap_or_else(PoisonError::into_inner);
                from.seek(SeekFrom::Start(0))?;
                let mut part = (&mut *from).take(self.start(self.spilled));
                let mut to = copy.file.lock().unwrap_or_else(PoisonError::into_inner);
                io::copy(&mut part, &mut *to)?;
                drop(to);
                Some(copy)
            }
            _ => None,
        };
        Ok(Self {
            columns: self.columns.clone(),
            most: self.most,
            directory: self.directory.clone(),
            spill,
            spilled: self.spilled,
        })
    }

    /// Writes the rows in memory to the file.
    fn spill(&mut self) -> io::Result<()> {
        if self.spill.is_none() {
            self.spill = Some(Spill::create(&self.directory)?);
        }
        let Some(spill) = &self.spill else { return Ok(()) };
        let file = spill.file.lock().unwrap_or_else(PoisonError::into_inner);
        // Not simply the end: an earlier attempt may have failed half-way.
        (&*file).seek(SeekFrom::Start(self.start(self.spilled)))?;
        let mut writer = BufWriter::with_capacity(1 << 16, &*file);
        for value in self.columns.iter().flatten() {
            writer.write_all(&value.to_le_bytes())?;
        }
        writer.flush()?;
        drop(writer);
        drop(file);
        self.spilled += self.columns[0].len();
        self.columns.iter_mut().for_each(Vec::clear);
        Ok(())
    }

    /// Where the block that begins with a row is in the file.
    fn start(&self, row: usize) -> u64 {
        row as u64 * (self.columns.len() * SIZE) as u64
    }

    /// Some rows of a column.
    pub fn read(&self, column: usize, rows: Range<usize>) -> io::Result<Vec<f64>> {
        let mut values = Vec::with_capacity(rows.len());
        if let Some(spill) = &self.spill {
            let mut file = spill.file.lock().unwrap_or_else(PoisonError::into_inner);
            let mut from = rows.start;
            while from < rows.end.min(self.spilled) {
                let first = from - from % self.most;
                let to = rows.end.min(first + self.most);
                let place = column * self.most + (from - first);
                let mut bytes = vec![0; (to - from) * SIZE];
                file.seek(SeekFrom::Start(self.start(first) + (place * SIZE) as u64))?;
                file.read_exact(&mut bytes)?;
                let numbers = bytes.as_chunks::<SIZE>().0;
                values.extend(numbers.iter().map(|number| f64::from_le_bytes(*number)));
                from = to;
            }
        }
        let recent = &self.columns[column];
        let place = |row: usize| row.saturating_sub(self.spilled).min(recent.len());
        values.extend_from_slice(&recent[place(rows.start)..place(rows.end)]);
        Ok(values)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_survive_the_way_through_the_file() {
        let mut store = Store::new(2, 0, std::env::temp_dir());
        for k in 0..100 {
            store.push([f64::from(k), -f64::from(k)].into_iter()).unwrap();
        }
        let path = store.file().unwrap().to_owned();
        assert_eq!(std::fs::metadata(&path).unwrap().len(), 96 * 16);
        assert_eq!((store.rows(), store.memory()), (100, 2 * 16 * 8));
        let all: Vec<f64> = (0..100).map(f64::from).collect();
        for range in [0..100, 5..6, 15..17, 90..100, 97..98, 0..0, 10..99] {
            assert_eq!(store.read(0, range.clone()).unwrap(), all[range]);
        }
        assert_eq!(store.read(1, 31..33).unwrap(), [-31.0, -32.0]);
        drop(store);
        assert!(!path.exists());
    }

    #[test]
    fn rows_can_be_taken_back_and_copied() {
        let fill = |store: &mut Store, rows: Range<i32>| {
            rows.for_each(|k| store.push([f64::from(k), -f64::from(k)].into_iter()).unwrap());
        };
        let expected = |rows: i32| (0..rows).map(|k| -f64::from(k)).collect::<Vec<f64>>();
        for rows in [100, 97, 96, 95, 40, 16, 3, 0] {
            let mut store = Store::new(2, 0, std::env::temp_dir());
            fill(&mut store, 0..100);
            assert!(store.whole(0).is_none());
            let copy = store.duplicate().unwrap();
            let count = usize::try_from(rows).unwrap();
            store.truncate(count).unwrap();
            assert_eq!(store.rows(), count);
            assert_eq!(store.read(1, 0..count).unwrap(), expected(rows));
            fill(&mut store, rows..120);
            assert_eq!(store.read(1, 0..120).unwrap(), expected(120));
            let copied = copy.file().unwrap().to_owned();
            assert_ne!(Some(copied.as_path()), store.file());
            drop(store);
            assert_eq!(copy.read(1, 0..100).unwrap(), expected(100));
        }
        let mut store = Store::new(2, usize::MAX, std::env::temp_dir());
        fill(&mut store, 0..100);
        assert_eq!(store.whole(1).unwrap(), expected(100));
    }

    #[test]
    fn a_missing_directory_is_reported() {
        let mut store = Store::new(1, 0, std::env::temp_dir().join("not/there"));
        let result = (0..100).try_for_each(|_| store.push(std::iter::once(0.0)));
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::NotFound);
    }
}
