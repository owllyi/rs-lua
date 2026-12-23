// Standalone codegen probe. Never run as a VM or linked to the runtime.
// rustc --edition=2021 -O --crate-type lib --emit=obj tools/v6_bounds_probe.rs
// objdump -dr -Mintel v6_bounds_probe.o
#![forbid(unsafe_code)]

/// An arbitrary byte is not a proof of membership in a variable-size window.
#[inline(never)]
pub fn dynamic(words: &[u64], index: u8) -> u64 {
    words[usize::from(index)]
}

/// A finite domain entirely contained in the array has no failure case.
#[inline(never)]
pub fn fixed(words: &[u64; 256], index: u8) -> u64 {
    words[usize::from(index)]
}

/// Single checked borrow. The sum includes all three members of this span.
#[inline(never)]
pub fn span(words: &[u64]) -> u64 {
    let Some([a, b, c]) = words.first_chunk::<3>() else {
        return 0;
    };
    a.wrapping_add(*b).wrapping_add(*c)
}

/// One range proof for two independent operands. No padding or forged references.
#[inline(never)]
pub fn pair(words: &[u64], a: u8, b: u8) -> u64 {
    let (a, b) = (usize::from(a), usize::from(b));
    if a.max(b) >= words.len() {
        return 0;
    }
    words[a].wrapping_add(words[b])
}
