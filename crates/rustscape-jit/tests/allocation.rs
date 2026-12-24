//! Steps with native code allocate nothing. This file has one test, so that
//! nothing else allocates at the same time.
#![allow(clippy::unwrap_used)]

mod common;

use std::alloc::System;
use std::sync::Arc;

use rustscape_jit::Jit;
use rustscape_realtime::{Initial, Settings, Stepper, prepare};
use stats_alloc::{INSTRUMENTED_SYSTEM, Region, StatsAlloc};

#[global_allocator]
static ALLOCATOR: &StatsAlloc<System> = &INSTRUMENTED_SYSTEM;

#[test]
fn steps_allocate_nothing() {
    for (name, step, model) in common::networks::networks() {
        let plan = prepare(&model, &Settings::new(step), &Initial::default()).unwrap();
        let mut run = Stepper::new(Arc::new(plan));
        assert!(run.accelerate(&Jit::new()).programs > 0);
        let region = Region::new(ALLOCATOR);
        let start = run.work().operations;
        run.step();
        let first = run.work().operations - start;
        (0..20).for_each(|_| {
            run.step();
        });
        assert_eq!(region.change(), stats_alloc::Stats::default(), "{name}");
        assert_eq!(run.work().operations - start, 21 * first, "{name}");
    }
}
