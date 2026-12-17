//! Compiled by tools/native_bench.py; never install the meter in an application.
use rs_lua::rust_api::*;
use std::ffi::{CString, c_char};

unsafe extern "C" {
    fn bench_clock() -> u64;
    fn bench_c(src: *const c_char, kind: i32, n: i32, warm: i32, module: *const c_char);
}

#[cfg(allocation_pass)]
mod accounting {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::sync::atomic::{AtomicIsize as Counter, Ordering::Relaxed};
    struct Meter;
    #[global_allocator]
    static ALLOCATOR: Meter = Meter;
    static ALLOCS: Counter = Counter::new(0);
    static RESIZES: Counter = Counter::new(0);
    static LIVE: Counter = Counter::new(0);

    // Single-threaded process. Count successful requests, recording changes
    // in requested bytes. Lua allocator traffic is a separate measurement.
    unsafe impl GlobalAlloc for Meter {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            let p = unsafe { System.alloc(layout) };
            if !p.is_null() {
                ALLOCS.fetch_add(1, Relaxed);
                LIVE.fetch_add(layout.size() as isize, Relaxed);
            }
            p
        }
        unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
            LIVE.fetch_sub(layout.size() as isize, Relaxed);
            unsafe { System.dealloc(p, layout) };
        }
        unsafe fn realloc(&self, p: *mut u8, old: Layout, n: usize) -> *mut u8 {
            let p = unsafe { System.realloc(p, old, n) };
            if !p.is_null() {
                RESIZES.fetch_add(1, Relaxed);
                LIVE.fetch_add(n as isize - old.size() as isize, Relaxed);
            }
            p
        }
    }
    pub fn snapshot(start: bool, key: &str) {
        if start {
            for c in [&ALLOCS, &RESIZES, &LIVE] {
                c.store(0, Relaxed);
            }
        } else {
            let (a, r, b) = (
                ALLOCS.load(Relaxed),
                RESIZES.load(Relaxed),
                LIVE.load(Relaxed),
            );
            println!("alloc {key} {a} {r} {b}");
        }
    }
}

#[cfg(not(allocation_pass))]
mod accounting {
    pub fn snapshot(_: bool, _: &str) {}
}

#[unsafe(no_mangle)]
extern "C" fn meter(start: i32) {
    accounting::snapshot(start != 0, "rs_c_host");
}

fn measure(
    lua: &mut Lua,
    key: &str,
    n: i32,
    warm: i32,
    mut batch: impl FnMut(&mut Lua, i32) -> Result<i64>,
) -> Result<()> {
    batch(lua, warm)?;
    let before = lua.used_memory();
    accounting::snapshot(true, key);
    // SAFETY: CLOCK_THREAD_CPUTIME_ID reads only this thread's clock.
    let start = unsafe { bench_clock() };
    let checksum = batch(lua, n)?;
    let elapsed = unsafe { bench_clock() } - start;
    accounting::snapshot(false, key);
    let net = lua.used_memory() as i64 - before as i64;
    println!("{key} {elapsed} {checksum} {net}");
    Ok(())
}

fn callback(lua: &mut Lua, k: i32, raw: bool) -> Result<LuaFunction> {
    match (k, raw) {
        (0, false) => lua.create_function(|_, ()| Ok(())),
        (1, false) => lua.create_function(|_, x: i64| Ok(x + 1)),
        (2, false) => lua.create_function(|_, x: i64| Ok((x, x + 1, x + 2))),
        (3, false) => lua.create_function(|_, s: LuaBytes| Ok(s)),
        (4, false) => lua.create_function(|_, t: LuaTable| Ok(t)),
        (0, true) => lua.create_raw_function(|_, _| Ok(())),
        (1, true) => lua.create_raw_function(|a, r| r.push_integer(a.integer(1)? + 1)),
        (2, true) => lua.create_raw_function(|a, r| {
            let x = a.integer(1)?;
            r.push_integer(x)?;
            r.push_integer(x + 1)?;
            r.push_integer(x + 2)
        }),
        (3, true) => lua.create_raw_function(|a, r| a.with_bytes(1, |s| r.push_bytes(s))?),
        (4, true) => lua.create_raw_function(|a, r| {
            assert!(a.is_table(1)?);
            r.push_argument(a, 1)
        }),
        _ => unreachable!(),
    }
}

// Compare live member lookup with explicitly fetching the function. A
// pre-fetched handle is useful only when the field can be treated as fixed.
fn members(n: i32, warm: i32, reverse: bool) -> Result<()> {
    let mut lua = Lua::new()?;
    let t: LuaTable = lua
        .eval("return {one=1, f=function(x) return x+1 end, m=function(t,x) return x+t.one end}")?;
    let f = t.get::<LuaFunction>(&mut lua, "f")?;
    let mut roles = [
        "cached",
        "get_call",
        "call_function",
        "get_method",
        "call_method",
    ];
    if reverse {
        roles.reverse();
    }
    for key in roles {
        measure(&mut lua, key, n, warm, |lua, count| {
            let mut sum = 0;
            match key {
                "cached" => {
                    for i in 1..=count {
                        sum += f.call::<i64>(lua, i)?;
                    }
                }
                "get_call" => {
                    for i in 1..=count {
                        sum += t.get::<LuaFunction>(lua, "f")?.call::<i64>(lua, i)?;
                    }
                }
                "call_function" => {
                    for i in 1..=count {
                        sum += t.call_function::<i64>(lua, "f", i)?;
                    }
                }
                "get_method" => {
                    for i in 1..=count {
                        sum += t.get::<LuaFunction>(lua, "m")?.call::<i64>(lua, (&t, i))?;
                    }
                }
                "call_method" => {
                    for i in 1..=count {
                        sum += t.call_method::<i64>(lua, "m", i)?;
                    }
                }
                _ => unreachable!(),
            }
            Ok(sum)
        })?;
    }
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    let k: i32 = args[1].parse().unwrap();
    let n: i32 = args[2].parse().unwrap();
    let warm: i32 = args[3].parse().unwrap();
    if k == 5 {
        return members(n, warm, args[4] == "1");
    }
    let reverse = args[7] == "1";
    let src = CString::new(args[5].as_str()).unwrap();
    assert!((0..5).contains(&k) && n > 0 && warm > 0);
    // SAFETY: src is a live C string. A null module requests only host calls.
    let c_host = || unsafe { bench_c(src.as_ptr(), k, n, warm, std::ptr::null()) };
    let mut lua = Lua::new()?;
    let case = ["empty", "integer", "multi", "text", "table"][k as usize];
    let c: LuaFunction = lua.eval_with(
        "local p,k=...;return assert(package.loadlib(p,'luaopen_bench'))()[k]",
        (args[6].as_str(), case),
    )?;
    let typed = callback(&mut lua, k, false)?;
    let raw = callback(&mut lua, k, true)?;
    let runner = lua.load(&args[4])?;
    let f = lua.load(&args[5])?;
    let table = lua.create_table()?;
    let mut roles = [
        "rs_c_cb",
        "typed",
        "raw",
        "rs_c_host",
        "rust_host",
        "scoped_host",
    ];
    if reverse {
        roles.reverse();
    }
    for key in roles {
        if key == "rs_c_host" {
            c_host();
        } else if key == "rust_host" || key == "scoped_host" {
            let scoped = key == "scoped_host";
            measure(&mut lua, key, n, warm, |lua, count| {
                let mut sum = 0;
                match k {
                    0 if scoped => {
                        for _ in 1..=count {
                            f.call_scoped(lua, |_| Ok(()), |_| Ok(()))?;
                            sum += 1;
                        }
                    }
                    1 if scoped => {
                        for i in 1..=count {
                            sum +=
                                f.call_scoped(lua, |r| r.push_integer(i.into()), |a| a.integer(1))?;
                        }
                    }
                    2 if scoped => {
                        for i in 1..=count {
                            sum += f.call_scoped(
                                lua,
                                |r| r.push_integer(i.into()),
                                |a| Ok(a.integer(1)? + a.integer(2)? + a.integer(3)?),
                            )?;
                        }
                    }
                    0 => {
                        for _ in 1..=count {
                            f.call::<()>(lua, ())?;
                            sum += 1;
                        }
                    }
                    1 => {
                        for i in 1..=count {
                            sum += f.call::<i64>(lua, i)?;
                        }
                    }
                    2 => {
                        for i in 1..=count {
                            let (a, b, c) = f.call::<(i64, i64, i64)>(lua, i)?;
                            sum += a + b + c;
                        }
                    }
                    3 if scoped => {
                        for _ in 1..=count {
                            sum += f.call_scoped(
                                lua,
                                |r| r.push_bytes(b"hello native"),
                                |a| {
                                    a.with_bytes(1, |s| {
                                        assert_eq!(s, b"hello native");
                                        s.len() as i64
                                    })
                                },
                            )?;
                        }
                    }
                    4 if scoped => {
                        for _ in 1..=count {
                            sum += i64::from(f.call_scoped(
                                lua,
                                |r| r.push(&table),
                                |a| a.same_table(1, &table),
                            )?);
                        }
                    }
                    3 => {
                        for _ in 1..=count {
                            let s = f.call::<LuaBytes>(lua, "hello native")?;
                            assert_eq!(s.0, b"hello native");
                            sum += s.0.len() as i64;
                        }
                    }
                    4 => {
                        for _ in 1..=count {
                            let t = f.call::<LuaTable>(lua, &table)?;
                            sum += i64::from(t.same(lua, &table)?);
                        }
                    }
                    _ => unreachable!(),
                }
                Ok(sum)
            })?;
        } else {
            let func = match key {
                "rs_c_cb" => &c,
                "typed" => &typed,
                "raw" => &raw,
                _ => unreachable!(),
            };
            measure(&mut lua, key, n, warm, |lua, count| {
                runner.call(lua, (func, count, &table))
            })?;
        }
    }
    Ok(())
}
