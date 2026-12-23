//! Convert a text compiler result to the VM graph. Keep the scanner's
//! shared strings, per-function cache, and draft vectors on the host
//! allocator until the closure is ready or a diagnostic has been built.
use super::{
    ChildProto, Constant, DebugString, FillingProto, Instruction, Local, PF_FIXED, Proto, TValue,
    UpDesc, Vector, lua_State,
};
use crate::{SyntaxError, ffi::lua::*};

#[derive(Clone, Copy)]
struct Active {
    name: TValue,
    start: u32,
    end: u32,
}
const EMPTY: Active = Active {
    name: TValue::NIL,
    start: 0,
    end: 0,
};
struct Scanner {
    anchor: TValue,
    buffer: Vector<u8>,
    active: Vector<Active>,
}

fn capacity(n: usize) -> Option<usize> {
    if n == 0 {
        Some(0)
    } else {
        n.max(4).checked_next_power_of_two()
    }
}

// The anchor and all cache tables are strong. No Lua code runs here.
fn store(s: &mut lua_State, table: TValue, key: TValue, value: TValue) -> Option<()> {
    // SAFETY: the owner is reachable from the caller's stack and api_set
    // roots both operands across a possible emergency collection.
    let ptr = table.table()?;
    unsafe { s.api_set(ptr, key, value) }?;
    Some(())
}

fn lookup(table: TValue, key: TValue) -> Option<TValue> {
    // SAFETY: these private tables are rooted for the entire conversion.
    let v = unsafe { (*table.table()?).luaH_get(key) };
    (v.tt != LUA_TNIL).then_some(v)
}

impl lua_State {
    pub(crate) fn materialize(
        &mut self,
        p: &Proto,
        error: Option<(&SyntaxError, &[u8])>,
    ) -> Option<TValue> {
        if !self.api_reserve(5) {
            return None;
        }
        let top = self.top_index();
        // Every function contributes one cache, the main closure needs a
        // slot, and each distinct root string constant needs its own key.
        let strings = p
            .constants
            .iter()
            .filter(|k| matches!(k, Constant::String(..)))
            .count();
        let records = 2 + p.children.len() + strings.max(usize::from(!p.debug.locals.is_empty()));
        let anchor = self.create_table::<true>(0, records)?;
        self.push(anchor);
        let mut scan = Scanner {
            anchor,
            buffer: Vector::default(),
            active: Vector::default(),
        };
        let result = (|| {
            let proto =
                self.empty_proto(p.first, p.last, p.params, p.flags & !PF_FIXED, p.slots)?;
            self.fill_proto(proto, |s, draft| {
                let closure = s.allocate_lclosure(proto, u8::try_from(p.up.len()).ok()?)?;
                s.building(closure, |s| {
                    store(s, anchor, closure, closure)?;
                    let source = match &p.debug.source {
                        Some(name) => DebugString::from(s.api_string(name)?),
                        None => DebugString::default(),
                    };
                    draft.data().source = source;
                    draft.barrier(s, |p| p.source.value());
                    scan.buffer = s.vector(32, 0)?;
                    scan.lower(s, p, draft, 0, error.is_none())?;
                    if let Some((e, name)) = error {
                        let mut message = e.source_location(name);
                        if !e.is_runtime() && e.near.is_some() {
                            let prefix = s.api_string(&message)?;
                            s.push(prefix);
                            e.append_near(&mut message)
                        }
                        return s.api_string(&message);
                    }
                    s.init_lclosure(closure)
                })
            })
        })();
        scan.buffer.release(self.allocator());
        scan.active.release(self.allocator());
        self.set_top(top);
        result
    }
}

impl Scanner {
    fn name(&mut self, s: &mut lua_State, bytes: &[u8]) -> Option<TValue> {
        let n = bytes.len().checked_add(1)?;
        if self.buffer.len() < n {
            let next = s.vector(n.checked_next_power_of_two()?, 0)?;
            self.buffer.release(s.allocator());
            self.buffer = next;
        }
        self.buffer[..bytes.len()].copy_from_slice(bytes);
        self.buffer[bytes.len()] = 0;
        let value = s.api_string(&self.buffer[..bytes.len()])?;
        if bytes.len() > crate::core::lstring::MAXSHORTLEN
            && let Some(existing) = lookup(self.anchor, value)
        {
            return Some(existing);
        }
        store(s, self.anchor, value, value)?;
        Some(value)
    }

    fn lower(
        &mut self,
        s: &mut lua_State,
        p: &Proto,
        draft: &mut FillingProto,
        base: usize,
        complete: bool,
    ) -> Option<()> {
        let cache = s.create_table::<true>(0, p.constants.len())?;
        store(s, self.anchor, cache, cache)?;
        let mut code = s.proto_vector(capacity(p.code.len())?, Instruction(0))?;
        code[..p.code.len()].copy_from_slice(&p.code);
        draft.data().code = code.into();
        let mut lines = s.proto_vector(capacity(p.debug.lines.len())?, 0)?;
        lines[..p.debug.lines.len()].copy_from_slice(&p.debug.lines);
        draft.data().lines = lines.into();
        draft.data().abs = s.copy_items(&p.debug.abs)?.into();
        draft.data().up = s.proto_vector(
            capacity(p.up.len())?,
            UpDesc {
                info: [0; 3],
                name: DebugString::default(),
            },
        )?;
        for (i, &info) in p.up.iter().enumerate() {
            let name = match p.debug.names.get(i).and_then(Option::as_ref) {
                None => DebugString::default(),
                Some(bytes) if bytes.as_ref() == b"_ENV" => s.api_string(bytes)?.into(),
                Some(bytes) => self.name(s, bytes)?.into(),
            };
            draft.data().up[i] = UpDesc { info, name };
            draft.barrier(s, |p| p.up[i].name.value());
        }
        draft.data().constants = s.proto_vector(capacity(p.constants.len())?, TValue::NIL)?;
        for (i, k) in p.constants.iter().enumerate() {
            let value = match k {
                Constant::String(_, bytes) => self.name(s, bytes)?,
                _ => s.constant(k)?,
            };
            draft.data().constants[i] = value;
            draft.barrier(s, |p| p.constants[i]);
            // Index scanner constants so local debug names can use the
            // exact same runtime string without searching the whole vector.
            let key = if value.tt == LUA_TNIL { cache } else { value };
            if !matches!(value.as_float(),Some(n) if n.is_nan()) {
                store(s, cache, key, TValue::integer(i as i64))?;
            }
        }
        let end = base.checked_add(p.debug.locals.len())?;
        if end > self.active.len() {
            let mut next = s.vector(capacity(end)?, EMPTY)?;
            next[..base].copy_from_slice(&self.active[..base]);
            self.active.release(s.allocator());
            self.active = next;
        }
        for (i, (name, start, finish)) in p.debug.locals.iter().enumerate() {
            let name = match name {
                Some(bytes) => {
                    let value = self.name(s, bytes)?;
                    if let Some(slot) = lookup(cache, value).and_then(TValue::as_integer) {
                        draft.data().constants[usize::try_from(slot).ok()?]
                    } else {
                        value
                    }
                }
                None => TValue::NIL,
            };
            self.active[base + i] = Active {
                name,
                start: u32::try_from(*start).ok()?,
                end: u32::try_from(*finish).ok()?,
            };
        }
        draft.data().locals = s.proto_vector(
            capacity(p.debug.locals.len())?,
            Local {
                name: DebugString::default(),
                start: 0,
                end: 0,
            },
        )?;
        draft.data().children =
            s.proto_vector(capacity(p.children.len())?, ChildProto::default())?;
        let source = draft.data().source;
        for (i, c) in p.children.iter().enumerate() {
            let child = s.empty_proto(c.first, c.last, c.params, c.flags & !PF_FIXED, c.slots)?;
            s.fill_proto(child, |s, r| {
                r.data().source = match (&p.debug.source, &c.debug.source) {
                    (Some(a), Some(b)) if std::sync::Arc::ptr_eq(a, b) => source,
                    (_, Some(name)) => s.api_string(name)?.into(),
                    (_, None) => DebugString::default(),
                };
                r.barrier(s, |p| p.source.value());
                self.lower(s, c, r, end, true)
            })?;
            draft.data().children[i] = ChildProto::new(child)?;
            draft.barrier(s, |p| p.children[i].value());
        }
        for (i, src) in self.active[base..end].iter().enumerate() {
            draft.data().locals[i] = Local {
                name: src.name.into(),
                start: src.start,
                end: src.end,
            };
            draft.barrier(s, |p| p.locals[i].name.value());
        }
        if !complete {
            return Some(());
        }
        // The owners remain in the construction chain for every shrink.
        // SAFETY: these two slices always own their storage, never ROM.
        s.try_alloc(|s| unsafe { draft.data().code.trim_owned(s.allocator(), p.code.len()) })?;
        s.try_alloc(|s| unsafe {
            draft
                .data()
                .lines
                .trim_owned(s.allocator(), p.debug.lines.len())
        })?;
        s.try_alloc(|s| {
            draft
                .data()
                .constants
                .trim(s.allocator(), p.constants.len())
        })?;
        s.try_alloc(|s| draft.data().children.trim(s.allocator(), p.children.len()))?;
        s.try_alloc(|s| {
            draft
                .data()
                .locals
                .trim(s.allocator(), p.debug.locals.len())
        })?;
        s.try_alloc(|s| draft.data().up.trim(s.allocator(), p.up.len()))?;
        // Like close_func, stop retaining this cache when the last field
        // has been transferred. No later function consults its indices.
        // No scanner callback can observe this private table. Release the
        // index before dropping its root so the caller need not pay for a
        // whole collection merely to reclaim completed function caches.
        // SAFETY: cache is still anchored, and release_hash resets both
        // the address and capacity before any GC traversal can resume.
        unsafe { (*cache.table()?).release_hash(s.allocator()) };
        store(s, self.anchor, cache, TValue::NIL)
    }
}
