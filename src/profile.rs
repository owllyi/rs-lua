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
