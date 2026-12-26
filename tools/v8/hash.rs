use std::{env, hint::black_box, time::Instant};
const NAMES: [&[u8]; 9] = [
    b"nil",
    b"boolean",
    b"userdata",
    b"number",
    b"string",
    b"table",
    b"function",
    b"userdata",
    b"thread",
];
fn hash(s: &[u8], seed: u32) -> u32 {
    let mut h = seed ^ s.len() as u32;
    for &b in s.iter().rev() {
        h ^= (h << 5).wrapping_add(h >> 2).wrapping_add(b as u32);
    }
    h
}
#[cfg_attr(scalar, inline(never))]
#[cfg_attr(not(scalar), inline(always))]
fn one<const CACHE: bool>(t: u8, seed: u32, keys: &[u32; 9]) -> u32 {
    let i = t as usize;
    if CACHE && i < 9 {
        keys[i]
    } else {
        hash(NAMES.get(i).copied().unwrap_or(b"unknown"), seed)
    }
}
#[inline(never)]
fn kernel<const CACHE: bool>(tags: &[u8], seed: u32, keys: &[u32; 9]) -> u64 {
    let mut sum = 0u64;
    for &t in tags {
        let h = one::<CACHE>(t, seed, keys);
        sum = sum.wrapping_add(h as u64);
    }
    sum
}
fn main() {
    let args = env::args().collect::<Vec<_>>();
    let seed = args[1].parse::<u32>().unwrap();
    let mut x = seed;
    let tags = (0..4096)
        .map(|_| {
            x = x.wrapping_mul(1664525).wrapping_add(1013904223);
            match args[2].as_str() {
                "fixed" => 3,
                "all" => (x >> 24) as u8,
                _ => ((x >> 16) % 9) as u8,
            }
        })
        .collect::<Vec<_>>();
    let keys = black_box(NAMES.map(|s| hash(s, seed)));
    let n = args[3].parse::<usize>().unwrap();
    let cached = args[4] == "cached";
    let start = Instant::now();
    let mut sum = 0u64;
    for _ in 0..n {
        let data = black_box(tags.as_slice());
        sum = sum.wrapping_add(if cached {
            kernel::<true>(data, seed, &keys)
        } else {
            kernel::<false>(data, seed, &keys)
        });
    }
    println!("{sum} {}", start.elapsed().as_nanos());
}

#[test]
fn all_tags() {
    for seed in [0, 1, 0xdeadbeef, u32::MAX] {
        let keys = NAMES.map(|s| hash(s, seed));
        for t in 0..=255 {
            assert_eq!(one::<true>(t, seed, &keys), one::<false>(t, seed, &keys));
        }
    }
}
