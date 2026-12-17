//! Run with cargo run --locked --features rust-api --example native_stream.
use rs_lua::rust_api::{Lua, Result, Resume, Step, ThreadStatus};

#[derive(Default)]
struct Meter {
    count: usize,
    total: i64,
}

impl Meter {
    fn add(&mut self, reading: i64) {
        self.count += 1;
        self.total = self.total.saturating_add(reading);
    }
}

fn main() -> Result<()> {
    let mut lua = Lua::new()?;
    lua.class::<Meter>("Meter")?
        .constructor(Meter::default)?
        .field("count", |m| m.count)?
        .field("total", |m| m.total)?
        .method_mut("add", Meter::add)?
        .register()?;
    lua.module("sensor")?
        .constant("MAX", 100_i64)?
        .function("bounded", |x: i64, max: i64| (x.min(max), x > max))?
        .resumable_function("read", |_, station: String| {
            // Return the station to the host. Its next resume supplies
            // the integer that the Lua call to read() will return.
            Ok(Step::yield_with(station, |_, x: i64| Ok(Step::done(x))))
        })?
        .register()?;

    let script = lua.load_named("@station.lua", include_str!("native_stream.lua"))?;
    let task = script.thread(&mut lua)?;
    let stations = vec!["east", "west", "north"];
    assert_eq!(
        task.resume::<String>(&mut lua, stations)?,
        Resume::Yielded("east".into())
    );
    for (reading, next) in [(12, "west"), (150, "north")] {
        // A suspended continuation owns its inputs even across a GC cycle.
        lua.collect_garbage();
        assert_eq!(
            task.resume::<String>(&mut lua, reading)?,
            Resume::Yielded(next.into())
        );
    }
    let result = task.resume::<(usize, i64, usize)>(&mut lua, 9)?;
    assert_eq!(result, Resume::Returned((3, 121, 1)));
    assert_eq!(task.status(&mut lua)?, ThreadStatus::Dead);
    println!("{result:?}");
    Ok(())
}
