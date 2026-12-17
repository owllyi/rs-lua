//! Native Linux x86-64 comparison against tests/c/bench_vm.c
use rs_lua::{Dispatch, luaU_undump};

#[cfg(windows)]
fn ns() -> i64 {
    use std::ffi::c_void;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn GetProcessTimes(
            process: *mut c_void,
            created: *mut u64,
            exited: *mut u64,
            kernel: *mut u64,
            user: *mut u64,
        ) -> i32;
    }
    let (mut created, mut exited, mut kernel, mut user) = (0, 0, 0, 0);
    // FILETIME counts 100 ns intervals.
    let ok = unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut created,
            &mut exited,
            &mut kernel,
            &mut user,
        )
    };
    assert_ne!(ok, 0);
    ((kernel + user) * 100) as i64
}

#[cfg(not(windows))]
fn ns() -> i64 {
    unsafe extern "C" {
        fn clock_gettime(clock: i32, out: *mut [i64; 2]) -> i32;
    }
    let mut time = [0; 2];
    // CLOCK_PROCESS_CPUTIME_ID and struct timespec on the baseline system.
    assert_eq!(unsafe { clock_gettime(2, &mut time) }, 0);
    time[0] * 1_000_000_000 + time[1]
}

fn main() {
    let mut args = std::env::args().skip(1);
    let bytes = std::fs::read(args.next().unwrap()).unwrap();
    let mode = args.next().unwrap();
    let proto = luaU_undump(&bytes).unwrap();
    let start = ns();
    let result = match mode.as_str() {
        "compact" => proto.execute_integer().unwrap(),
        "decoded" => proto.execute_with(Dispatch::Decoded).unwrap(),
        "predict" => proto.execute_with(Dispatch::Predict).unwrap(),
        "both" => proto.execute_with(Dispatch::DecodedPredict).unwrap(),
        "cached" => proto.execute_with(Dispatch::CachedLoop).unwrap(),
        _ => panic!("unknown mode"),
    };
    let elapsed = ns() - start;
    println!("{result} {elapsed}");
}
