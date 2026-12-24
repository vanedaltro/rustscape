//! What a step asks of the allocator of the system.
//!
//! Threads can wait for each other in it. That of Linux lets only one at a time
//! enlarge memory that the same thread provided at the beginning, which made
//! four runs in threads hardly faster than two.

#![allow(unsafe_code, reason = "an allocator that counts is the only way to see this")]

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use rustscape::session::{CompileOptions, Options, Project};

thread_local! {
    /// How often this thread asked for memory, and to enlarge it.
    static ASKED: Cell<(usize, usize)> = const { Cell::new((0, 0)) };
}

struct Counting;

// SAFETY: everything is left to the allocator of the system.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = ASKED.try_with(|asked| asked.set((asked.get().0 + 1, asked.get().1)));
        // SAFETY: the caller promises what the system needs.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        // SAFETY: the caller promises what the system needs.
        unsafe { System.dealloc(pointer, layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let _ = ASKED.try_with(|asked| asked.set((asked.get().0, asked.get().1 + 1)));
        // SAFETY: the caller promises what the system needs.
        unsafe { System.realloc(pointer, layout, size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// Masses on springs in a row.
fn chain(count: usize) -> String {
    let (mut variables, mut equations) = (String::new(), String::new());
    for k in 0..count {
        variables.extend([format!("x{k} = {{{}, 'm'}};\nv{k} = {{0, 'm/s'}};\n", k % 3)]);
        let left = if k > 0 { format!("x{}", k - 1) } else { "{0, 'm'}".to_owned() };
        let right = if k + 1 < count { format!("x{}", k + 1) } else { "{0, 'm'}".to_owned() };
        equations.extend([format!("der(x{k}) == v{k};\n")]);
        equations.extend([format!("der(v{k}) == ({left} - 2*x{k} + {right})*{{100, '1/s^2'}};\n")]);
    }
    format!("component chain\nvariables\n{variables}end\nequations\n{equations}end\nend\n")
}

#[test]
fn steps_rarely_ask_for_memory() {
    let project = Project::from_text("chain.scape", &chain(20));
    let compiled = project.model(None, &[]).unwrap().compile(&CompileOptions::default()).unwrap();
    let mut run = compiled.simulate(&Options::until(100.0)).unwrap();
    run.advance_to(10.0).unwrap();
    let before = run.results().times().unwrap().len();
    ASKED.set((0, 0));
    run.advance_to(20.0).unwrap();
    let (new, enlarged) = ASKED.get();
    let steps = run.results().times().unwrap().len() - before;
    println!("{steps} steps, {new} times new memory, {enlarged} times more of it");
    assert!(steps > 100);
    // The lists of results grow now and then, each by doubling.
    assert!(5 * enlarged < steps, "{enlarged} in {steps} steps");
    assert!(new < 35 * steps, "{new} in {steps} steps");
}
