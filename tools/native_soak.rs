//! Linux 64-bit host. Run tests/native_soak.sh with a native-enabled rlib.
//! One persistent VM, plus a fresh VM per segment to exercise shutdown.
use rs_lua::rust_api::*;
use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

fn cpu_ns() -> u64 {
    unsafe extern "C" {
        fn clock_gettime(id: i32, ts: *mut [i64; 2]) -> i32;
    }
    let mut ts = [0; 2];
    // SAFETY: Linux LP64 timespec is two consecutive signed 64-bit fields.
    let status = unsafe { clock_gettime(3, &mut ts) }; // CLOCK_THREAD_CPUTIME_ID
    assert_eq!(status, 0);
    (ts[0] * 1_000_000_000 + ts[1]) as u64
}

fn rss_kib() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    status
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .parse()
        .unwrap()
}

#[derive(Default)]
struct Counts {
    made: Cell<u64>,
    dropped: Cell<u64>,
}
struct Item {
    n: i64,
    counts: Rc<Counts>,
}
impl Item {
    fn new(counts: &Rc<Counts>, n: i64) -> Self {
        counts.made.set(counts.made.get() + 1);
        Self {
            n,
            counts: counts.clone(),
        }
    }
}
impl Drop for Item {
    fn drop(&mut self) {
        self.counts.dropped.set(self.counts.dropped.get() + 1);
    }
}

fn bind(lua: &mut Lua, objects: Rc<Counts>, steps: Rc<Counts>) -> Result<LuaFunction> {
    lua.class::<Item>("Item")?
        .constructor(move |n: i64| Item::new(&objects, n))?
        .field("n", |v| v.n)?
        .method_mut_with("apply", |cx, t, f: LuaFunction| {
            t.n = f.call::<i64>(cx, t.n)?;
            Ok(t.n)
        })?
        .register()?;
    lua.module("bound")?
        .function("add", |x: i64, y: i64| x + y)?
        .resumable_function("pause", move |_, (object, n): (LuaUserData, i64)| {
            let guard = Item::new(&steps, n);
            if n % 4 == 0 {
                let same = object.clone();
                return Ok(Step::yield_with_mut(
                    object,
                    move |_, delta: Option<i64>| {
                        let _held = &guard;
                        if delta == Some(-1) {
                            Ok(Resume::Yielded(same.clone()))
                        } else {
                            Ok(Resume::Returned(delta))
                        }
                    },
                ));
            }
            Ok(Step::yield_with(object, move |_, delta: Option<i64>| {
                drop(guard);
                Ok(Step::done(delta))
            }))
        })?
        .raw_function("partial", |args, out| {
            out.push(17)?;
            if args.get::<bool>(1)? {
                return Err(Error::runtime("partial write"));
            }
            out.push(23)
        })?
        .function_with("reenter", |cx, f: LuaFunction| {
            let current = cx.current_thread();
            assert_eq!(current.status(cx)?, ThreadStatus::Running);
            assert_eq!(
                current.resume::<()>(cx, ()).unwrap_err().kind(),
                ErrorKind::Busy
            );
            assert_eq!(current.cancel(cx).unwrap_err().kind(), ErrorKind::Busy);
            f.call::<i64>(cx, ())
        })?
        .register()?;
    lua.load(
        r#"
        local n, token, cb = ...
        local m = require("bound")
        local obj <close> = Item.new(n)
        local ok, err = pcall(m.reenter, function() error(token) end)
        assert(not ok and err == token)
        local a = table.pack(pcall(m.partial, true))
        assert(a.n == 2 and not a[1] and a[2]:match("partial write"))
        local x,y = m.partial(false)
        assert(m.add(x,y)==40)
        -- An exclusive method cannot recursively read the borrowed object.
        ok, err = pcall(obj.apply, obj, function() return obj.n end)
        assert(not ok and err:match("conflicting") and obj.n == n)
        assert(obj:apply(function(v) return m.add(v,1) end) == n+1)
        local delta
        if n % 2 == 0 then delta = m.pause(obj, n)
        else delta = coroutine.yield(obj) end
        if n % 3 == 2 then error(token) end
        return cb(obj.n) + delta
    "#,
    )
}

fn verify_token(lua: &mut Lua, token: &LuaTable, e: Error) -> Result<()> {
    let Some(Value::Table(t)) = e.object() else {
        panic!("lost Lua error object: {e:?}")
    };
    assert!(t.same(lua, token)?);
    Ok(())
}

fn cycle(lua: &mut Lua, job: &LuaFunction, n: i64, callbacks: &Rc<Counts>) -> Result<()> {
    let co = job.thread(lua)?;
    let marker = lua.create_table()?;
    let item = Item::new(callbacks, n);
    // Capture the complete drop-tracked item in this callback.
    let cb = lua.create_function(move |_, value: i64| {
        let item = &item;
        Ok(value + item.n)
    })?;
    let weak = cb.downgrade();
    let Resume::Yielded(obj) = co.resume::<LuaUserData>(lua, (n, &marker, cb))? else {
        panic!("no yield")
    };
    assert!(weak.upgrade().is_none()); // Rust handle gone, coroutine owns the closure.
    assert_eq!(co.status(lua)?, ThreadStatus::Suspended);
    if n % 16 == 0 {
        let drops = callbacks.dropped.get();
        lua.collect_garbage();
        // Previously completed callbacks may die, this one must survive.
        assert!(callbacks.dropped.get() >= drops && callbacks.dropped.get() < callbacks.made.get());
    }
    assert_eq!(obj.with::<Item, _>(lua, |v| v.n)?, n + 1);
    if n % 4 == 0 {
        let Resume::Yielded(same) = co.resume::<LuaUserData>(lua, -1)? else {
            panic!("missing repeated Rust suspension")
        };
        assert!(obj.same(lua, &same)?);
    }
    match n % 3 {
        0 => assert_eq!(co.resume::<i64>(lua, 2)?, Resume::Returned(n * 2 + 3)),
        1 => co.cancel(lua)?,
        _ => {
            let err = co.resume::<()>(lua, ()).unwrap_err();
            verify_token(lua, &marker, err)?;
            assert_eq!(co.status(lua)?, ThreadStatus::Error);
            let err = co.close(lua).unwrap_err();
            verify_token(lua, &marker, err)?;
        }
    }
    assert_eq!(co.status(lua)?, ThreadStatus::Dead);
    assert!(obj.is_closed(lua)?);
    assert!(!obj.close(lua)?);
    co.close(lua)?;
    assert_eq!(
        co.resume::<()>(lua, ()).unwrap_err().kind(),
        ErrorKind::Closed
    );
    Ok(())
}

fn pressure(lua: &mut Lua, job: &LuaFunction) -> Result<()> {
    let co = job.thread(lua)?;
    let args = MultiValue((0..1024).map(Value::Integer).collect());
    assert!(lua.set_memory_limit(Some(1)).is_none());
    let create = job.thread(lua);
    let resume = co.resume::<()>(lua, args);
    assert_eq!(lua.set_memory_limit(None), Some(1));
    assert_eq!(create.unwrap_err().kind(), ErrorKind::Memory);
    assert_eq!(resume.unwrap_err().kind(), ErrorKind::Memory);
    assert_eq!(co.status(lua)?, ThreadStatus::New);
    co.close(lua)?;
    assert_eq!(lua.eval::<i64>("return require('bound').add(20,22)")?, 42);
    Ok(())
}

fn shutdown(objects: &Rc<Counts>) -> Result<()> {
    let mut other = Lua::new()?;
    let held = other.create_userdata(Item::new(objects, 0))?;
    let weak = held.downgrade();
    assert!(weak.upgrade().is_some());
    drop(other);
    assert!(weak.upgrade().is_none());
    Ok(())
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let duration = Duration::from_secs(args.next().unwrap().parse().unwrap());
    let interval = Duration::from_secs(args.next().unwrap().parse().unwrap());
    assert!(!duration.is_zero() && !interval.is_zero() && args.next().is_none());
    let objects = Rc::new(Counts::default());
    let callbacks = Rc::new(Counts::default());
    let mut lua = Lua::new()?;
    let steps = Rc::new(Counts::default());
    let job = bind(&mut lua, objects.clone(), steps.clone())?;
    let mut n = 0;
    let mut recoveries = 0;
    let start = Instant::now();
    let mut prev = cpu_ns();
    let mut segment = 0;
    println!(
        "segment,wall_s,segment_cpu_s,mode,cycles,oom_recoveries,vm_before_gc,vm_after_gc,rss_kib,items_created,items_dropped,callbacks_created,callbacks_dropped,steps_created,steps_dropped"
    );
    loop {
        let mode = ["incremental", "generational"][segment % 2];
        lua.eval_with::<()>("collectgarbage(...)", mode)?;
        let stop = (start.elapsed() + interval).min(duration);
        loop {
            if n % 64 == 0 {
                pressure(&mut lua, &job)?;
                recoveries += 1;
                // Reclaimed by GC alone, without an explicit __close.
                drop(lua.create_userdata(Item::new(&objects, n))?);
            }
            cycle(&mut lua, &job, n, &callbacks)?;
            n += 1;
            if n % 16 == 0 && start.elapsed() >= stop {
                break;
            }
        }
        let before = lua.used_memory();
        lua.collect_garbage();
        lua.collect_garbage();
        shutdown(&objects)?;
        let now = cpu_ns();
        segment += 1;
        println!(
            "{segment},{:.3},{:.6},{mode},{n},{recoveries},{before},{},{},{},{},{},{},{},{}",
            start.elapsed().as_secs_f64(),
            (now - prev) as f64 / 1e9,
            lua.used_memory(),
            rss_kib(),
            objects.made.get(),
            objects.dropped.get(),
            callbacks.made.get(),
            callbacks.dropped.get(),
            steps.made.get(),
            steps.dropped.get()
        );
        assert_eq!(callbacks.made.get(), n as u64);
        assert_eq!(steps.made.get(), n as u64 / 2);
        assert_eq!(objects.made.get(), n as u64 + recoveries + segment as u64);
        for c in [&objects, &callbacks, &steps] {
            assert_eq!(c.made.get(), c.dropped.get());
        }
        prev = now;
        if start.elapsed() >= duration {
            break;
        }
    }
    drop(lua);
    assert!(job.downgrade().upgrade().is_none());
    for c in [&objects, &callbacks, &steps] {
        assert_eq!(c.made.get(), c.dropped.get());
    }
    Ok(())
}
