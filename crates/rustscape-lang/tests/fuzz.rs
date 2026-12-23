//! Tries random input for a given time. Ignored by default.
//!
//! ```text
//! RUSTSCAPE_FUZZ_SECONDS=60 cargo test --release -p rustscape-lang --test fuzz -- --ignored
//! ```
//!
//! The time is shared by all threads, so 3600 is one hour of processor time.
//! `RUSTSCAPE_FUZZ_SEED` selects other inputs. An input that fails is written
//! to `target/fuzz` and named in the message.

mod support;

use std::panic::catch_unwind;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use support::generate::{Random, any_text, valid_file};

/// Time after which one input counts as an endless loop.
const PATIENCE: Duration = Duration::from_secs(20);

fn setting(name: &str, default: u64) -> u64 {
    std::env::var(name).map_or(default, |text| {
        text.parse().unwrap_or_else(|_| panic!("{name} must be a whole number, not `{text}`"))
    })
}

fn save(text: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/fuzz");
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("failure.txt");
    std::fs::write(&path, text).unwrap();
    path
}

#[test]
#[ignore = "runs for as long as RUSTSCAPE_FUZZ_SECONDS says"]
fn fuzz() {
    let threads = std::thread::available_parallelism().map_or(1, usize::from).min(16);
    let seconds = setting("RUSTSCAPE_FUZZ_SECONDS", 60);
    let seed = setting("RUSTSCAPE_FUZZ_SEED", 0);
    let budget = Duration::from_secs(seconds) / u32::try_from(threads).unwrap();
    let corpus = support::corpus_texts();
    let count = AtomicU64::new(0);
    let failed = AtomicBool::new(false);
    let running = AtomicU64::new(threads as u64);
    let current: Vec<Mutex<(Instant, String)>> =
        (0..threads).map(|_| Mutex::new((Instant::now(), String::new()))).collect();
    let end = Instant::now() + budget;

    let work = |slot: &Mutex<(Instant, String)>| {
        while Instant::now() < end && !failed.load(Ordering::Relaxed) {
            let number = count.fetch_add(1, Ordering::Relaxed);
            let mut random = Random(Random(seed).next() ^ number);
            let valid = number.is_multiple_of(4);
            let text = if valid { valid_file(&mut random) } else { any_text(&mut random, &corpus) };
            *slot.lock().unwrap() = (Instant::now(), text.clone());
            let check = if valid { support::check_valid } else { support::check };
            if catch_unwind(|| check(&text)).is_err() {
                failed.store(true, Ordering::Relaxed);
                eprintln!("input {number} with seed {seed} fails: {}", save(&text).display());
            }
        }
        running.fetch_sub(1, Ordering::Relaxed);
    };
    std::thread::scope(|scope| {
        for slot in &current {
            scope.spawn(|| work(slot));
        }
        // A thread in an endless loop cannot be joined, so this one ends the
        // process.
        while running.load(Ordering::Relaxed) > 0 {
            std::thread::sleep(Duration::from_millis(100));
            for slot in &current {
                let (start, text) = &*slot.lock().unwrap();
                if start.elapsed() > PATIENCE && Instant::now() < end + PATIENCE {
                    eprintln!("no result after {PATIENCE:?}: {}", save(text).display());
                    std::process::exit(1);
                }
            }
        }
    });
    println!("{} inputs with seed {seed}", count.load(Ordering::Relaxed));
    assert!(!failed.load(Ordering::Relaxed), "an input failed, see above");
}
