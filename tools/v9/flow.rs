// Non-production model. Bit 7 marks a side exit before executing this opcode.
use std::{env, fs};
fn decode(raw: &[u8]) -> Vec<u8> {
    let mut words = Vec::<u8>::new();
    let mut numeric = false;
    for &op in raw {
        match op {
            255 => {
                if let Some(last) = words.last_mut() {
                    *last |= 128
                }
            }
            252 => (),
            253 => {
                assert!(!numeric);
                numeric = true;
            }
            254 => words.push(127 | 128),
            0..=84 => words.push(op),
            _ => panic!(),
        }
        if numeric && op == 255 {
            let last = words.last_mut().unwrap();
            assert!(matches!(*last&127,57..=59|62..=65));
            // Numeric comparisons still use protect in the current interpreter.
            numeric = false;
        }
    }
    assert!(!numeric);
    words
}
fn classify(raw: &[u8], words: &[u8], policy: &str) -> Vec<u8> {
    let mut result = words.to_vec();
    let mut index = 0;
    for &op in raw {
        if op == 253 && matches!(policy, "numeric" | "no_table" | "bridge" | "lua") {
            result[index - 1] &= 127;
        }
        if op == 252 && policy == "lua" && matches!(result[index - 1] & 127, 68..=72) {
            result[index - 1] &= 127;
        }
        if op < 85 || op == 254 {
            index += 1;
        }
    }
    for item in &mut result {
        let op = *item & 127;
        match policy {
            "seven" if !matches!(op, 0 | 1 | 2 | 5 | 7 | 21 | 34) => *item |= 128,
            "no_table" if matches!(op, 11..=18 | 20) => *item |= 128,
            "bridge" if matches!(op, 68..=72) => *item &= 127,
            "ideal" => *item &= 127,
            _ => (),
        }
    }
    result
}
fn report(name: &str, data: &[u8]) {
    let mut hist = [0usize; 33];
    let mut n = 0;
    let mut cuts = Vec::new();
    for &op in data {
        if op < 128 {
            n += 1;
        }
        if n == 32 || op >= 128 {
            if n > 0 && cuts.len() < 65536 {
                cuts.push(n as u8);
            }
            hist[n] += 1;
            n = 0;
        }
    }
    if n != 0 {
        hist[n] += 1
    }
    if let Ok(prefix) = env::var("CUTS") {
        if matches!(name, "current" | "numeric" | "lua" | "ideal") {
            fs::write(format!("{prefix}.{name}"), cuts).unwrap();
        }
    }
    let inside: usize = (1..=32).map(|i| hist[i] * i).sum();
    let outside = data.iter().filter(|&&op| op >= 128).count();
    assert_eq!(inside + outside, data.len());
    print!("{name} {inside} {outside}");
    for h in hist {
        print!(" {h}")
    }
    println!();
}
fn main() {
    let raw = fs::read(env::args().nth(1).unwrap()).unwrap();
    let words = decode(&raw);
    for p in [
        "seven", "no_table", "current", "numeric", "lua", "bridge", "ideal",
    ] {
        let data = classify(&raw, &words, p);
        report(p, &data);
    }
    let mut count = [0usize; 128];
    for &op in &words {
        if op >= 128 {
            count[(op & 127) as usize] += 1
        }
    }
    print!("exits");
    for c in count {
        print!(" {c}")
    }
    println!();
}
