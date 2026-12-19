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
    Leaf,
    PrefixReturn,
    FullFrame,
    Byte,
    Library,
    GeneralC,
    MultiC,
    HookC,
    CallableC,
    StackC,
    OtherC,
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
    NumericAttempt,
    NumericSelfSkip,
    InternMiss,
    ShortLookup,
    ShortProbe,
    ShortLink,
    ShortHit,
    ShortUpdate,
    ShortInsert,
    PrefixCallGuard,
    PrefixCallLua,
    PrefixCallHost,
    PrefixCallOther,
    PrefixTailLua,
    PrefixTailOther,
    PrefixJumpForward,
    PrefixJumpBack
);

const WIDTH: usize = 128;
thread_local! {
    static COUNTS: [Cell<u64>; WIDTH*3+NAMES.len()] = const {
        [const { Cell::new(0) }; WIDTH*3+NAMES.len()]
    };
}

pub(crate) fn add(index: usize, n: u64) {
    COUNTS.with(|c| c[index].set(c[index].get().saturating_add(n)));
}
pub(crate) fn event(e: Event, n: u64) {
    add(WIDTH * 3 + e as usize, n)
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
            let (kind, name) = if i < 3 * WIDTH {
                (
                    ["dispatch", "prefix_attempt", "prefix_stop"][i / WIDTH],
                    crate::opcode_name((i % WIDTH) as u8).unwrap_or("UNKNOWN"),
                )
            } else {
                ("event", NAMES[i - 3 * WIDTH])
            };
            let _ = writeln!(out, "vm,{kind},{name},{n}");
        }
    });
}
