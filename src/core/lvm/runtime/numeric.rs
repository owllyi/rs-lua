// lvm.c forlimit, forprep and floatforloop. The caller owns the checked
// three-slot window. No slot reference crosses a conversion or callback.
use crate::defs::lobject::TValue;

pub(in crate::core) enum ForError {
    ZeroStep,
    Conversion(&'static str, TValue),
    InvalidControl,
}

fn numeric(v: TValue, role: &'static str) -> Result<f64, ForError> {
    v.numeric()
        .and_then(TValue::number)
        .ok_or(ForError::Conversion(role, v))
}

fn bound(v: TValue, step: i64) -> Result<Option<i64>, ForError> {
    if let Some(i) = v.as_integer() {
        return Ok(Some(i));
    }
    let f = numeric(v, "limit")?;
    let rounded = if step > 0 { f.floor() } else { f.ceil() };
    // i64::MAX as f64 rounds up to 2^63. The upper endpoint is excluded.
    let hi = 9223372036854775808.0;
    if (-hi..hi).contains(&rounded) {
        return Ok(Some(rounded as i64));
    }
    Ok(if f > 0.0 {
        (step > 0).then_some(i64::MAX)
    } else {
        (step < 0).then_some(i64::MIN)
    })
}

pub(super) fn prepare([start, limit, step]: [TValue; 3]) -> Result<Option<[TValue; 3]>, ForError> {
    if let (Some(x), Some(d)) = (start.as_integer(), step.as_integer()) {
        if d == 0 {
            return Err(ForError::ZeroStep);
        }
        let Some(stop) = bound(limit, d)? else {
            return Ok(None);
        };
        if if d > 0 { x > stop } else { x < stop } {
            return Ok(None);
        }
        let remaining = x.abs_diff(stop) / d.unsigned_abs();
        return Ok(Some([TValue::integer(remaining as i64), step, start]));
    }
    let stop = numeric(limit, "limit")?;
    let d = numeric(step, "step")?;
    let x = numeric(start, "initial value")?;
    if d == 0.0 {
        return Err(ForError::ZeroStep);
    }
    if if d > 0.0 { stop < x } else { x < stop } {
        return Ok(None);
    }
    Ok(Some([stop, d, x].map(TValue::float)))
}

pub(super) fn advance(
    [counter, step, index]: [TValue; 3],
) -> Result<Option<[TValue; 3]>, ForError> {
    // A debug hook can have replaced any of the three slots.
    if let Some(d) = step.as_integer() {
        let remaining = counter.as_integer().ok_or(ForError::InvalidControl)? as u64;
        if remaining == 0 {
            return Ok(None);
        }
        let x = index.as_integer().ok_or(ForError::InvalidControl)?;
        return Ok(Some([
            TValue::integer((remaining - 1) as i64),
            step,
            TValue::integer(x.wrapping_add(d)),
        ]));
    }
    let stop = counter.as_float().ok_or(ForError::InvalidControl)?;
    let d = step.as_float().ok_or(ForError::InvalidControl)?;
    let x = index.as_float().ok_or(ForError::InvalidControl)? + d;
    let more = if d > 0.0 { x <= stop } else { stop <= x };
    Ok(more.then(|| [counter, step, TValue::float(x)]))
}
