//! Counterpart of tests/c/bench_y.c mode 0 using the public Rust API.
use rs_lua::rust_api::*;

struct Packet(Option<i64>);
impl IntoLuaMulti for Packet {
    fn write(self, out: &mut Results<'_>) -> Result<()> {
        if let Some(n) = self.0 {
            out.push_integer(n)?;
        }
        Ok(())
    }
}

fn tick(left: i64, packet: Packet) -> Step<Packet, i64> {
    Step::yield_with(packet, move |_, input: i64| {
        Ok(if left == 1 {
            Step::done(input + 1)
        } else {
            tick(left - 1, Packet(Some(input + 1)))
        })
    })
}

fn batch(lua: &mut Lua, f: &LuaFunction, n: i64) -> Result<i64> {
    let t = f.thread(lua)?;
    let Resume::Yielded(first) = t.resume::<MultiValue>(lua, n)? else {
        panic!("missing initial suspension");
    };
    assert!(first.0.is_empty());
    let mut sum = 0;
    for i in 0..n {
        let step = t.resume::<i64>(lua, i)?;
        sum += match step {
            Resume::Yielded(x) if i + 1 < n => x,
            Resume::Returned(x) if i + 1 == n => x,
            _ => panic!("wrong suspension or return"),
        };
    }
    Ok(sum)
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    let n: i64 = args[2].parse().unwrap();
    assert!((1..=10_000_000).contains(&n));
    let mut lua = Lua::new()?;
    let clock = lua.load("return os.clock()")?;
    let f = match &*args[1] {
        "native" => lua.create_resumable(|_, n| Ok(tick(n, Packet(None))))?,
        "repeated" => lua.create_resumable(|_, mut left: i64| {
            Ok(Step::yield_with_mut(Packet(None), move |_, x: i64| {
                left -= 1;
                Ok(if left == 0 {
                    Resume::Returned(x + 1)
                } else {
                    Resume::Yielded(Packet(Some(x + 1)))
                })
            }))
        })?,
        "module" => lua.eval_with::<LuaFunction>(
            "return assert(package.loadlib(...,'luaopen_bench'))().steps",
            args[3].as_str(),
        )?,
        _ => panic!("choose native, repeated or module"),
    };
    batch(&mut lua, &f, (n / 20).max(1))?;
    let start = clock.call::<f64>(&mut lua, ())?;
    let sum = batch(&mut lua, &f, n)?;
    let ns = ((clock.call::<f64>(&mut lua, ())? - start) * 1e9).round() as u64;
    assert_eq!(sum, n * (n + 1) / 2);
    println!("{sum} {ns}");
    Ok(())
}
