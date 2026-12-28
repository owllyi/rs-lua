//! Diagnostic counters for one CLI thread. No VM objects or pointers retained.
use std::cell::Cell;
use std::io::{self, Write};

macro_rules! events {
    ($($name:ident),*) => {
        pub(crate) enum Event { $($name),* }
        const NAMES: &[&str] = &[$(stringify!($name)),*];
    }
}
events!(
    GetHit,
    GetMiss,
    SetHit,
    SetMiss,
    StringIndex,
    TableIndex,
    FunctionIndex,
    StackGrow,
    StackShrink,
    NilSlots,
    GcStep,
    TableCreate,
    TableScan,
    TableScanSlots,
    WriteArrayProbe,
    WriteHashLookup,
    WriteHashProbe,
    RememberWrite,
    BackBarrier,
    LuaFrame,
    ReturnCommit,
    AllocCreate,
    AllocResize,
    AllocFree,
    AllocGrowth,
    AllocReleased,
    PeakGrowth,
    InternHit,
    InternMiss,
    ShortLookup,
    ShortProbe,
    ShortLink,
    ShortHit,
    ShortUpdate,
    ShortInsert
);

const WIDTH: usize = 128;
thread_local! {
    static COUNTS: [Cell<u64>; WIDTH+NAMES.len()] = const {
        [const { Cell::new(0) }; WIDTH+NAMES.len()]
    };
}

pub(crate) fn add(index: usize, n: u64) {
    COUNTS.with(|c| c[index].set(c[index].get().saturating_add(n)));
}
pub(crate) fn event(e: Event, n: u64) {
    add(WIDTH + e as usize, n)
}

#[doc(hidden)]
pub fn report() {
    let mut out = io::stderr().lock();
    COUNTS.with(|counts| {
        for (i, c) in counts.iter().enumerate() {
            let n = c.get();
            if n == 0 {
                continue;
            }
            let (kind, name) = if i < WIDTH {
                ("dispatch", crate::opcode_name(i as u8).unwrap_or("UNKNOWN"))
            } else {
                ("event", NAMES[i - WIDTH])
            };
            let _ = writeln!(out, "vm,{kind},{name},{n}");
        }
    });
}

/// Start a fresh measurement on this thread.
#[doc(hidden)]
pub fn reset() {
    COUNTS.with(|counts| {
        for c in counts {
            c.set(0);
        }
    });
}

/// Positive high water mark relative to the window's initial live byte count.
pub(crate) fn allocation(old: usize, new: usize) {
    use Event::*;
    let kind = match (old, new) {
        (0, 0) => return,
        (0, _) => AllocCreate,
        (_, 0) => AllocFree,
        _ => AllocResize,
    };
    event(kind, 1);
    if new < old {
        event(AllocReleased, (old - new) as u64);
        return;
    }
    event(AllocGrowth, (new - old) as u64);
    COUNTS.with(|c| {
        let peak = &c[WIDTH + PeakGrowth as usize];
        let delta = c[WIDTH + AllocGrowth as usize]
            .get()
            .saturating_sub(c[WIDTH + AllocReleased as usize].get());
        peak.set(peak.get().max(delta));
    });
}

#[test]
fn window_peak() {
    use Event::*;
    reset();
    allocation(9, 0);
    allocation(0, 12);
    allocation(12, 17);
    allocation(17, 3);
    COUNTS.with(|c| {
        assert_eq!(c[WIDTH + PeakGrowth as usize].get(), 8);
        assert_eq!(c[WIDTH + AllocReleased as usize].get(), 23);
    });
    reset();
    COUNTS.with(|c| assert!(c.iter().all(|n| n.get() == 0)));
}
