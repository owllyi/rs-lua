//! Direct encoding for a rooted function when no host writer can reenter.
//! A failed allocation may run emergency GC, but cannot call Lua, move the
//! prototype arrays or change the function. The C writer still uses the
//! owned snapshot because a callback may change the stack or close a frame.
use super::{Sink, View, emit};
use crate::core::{
    lfunc::{ChildProto, Constant, Local, RuntimeProto, UpDesc},
    lstate::lua_State,
    string_view,
};
use crate::defs::{lobject::TValue, lopcodes::Instruction};
use crate::ffi::lua::*;

// Only separately allocated, immutable data is borrowed across GC, never
// the header of a runtime prototype (the collector writes its gray link).
#[derive(Clone, Copy)]
struct Function<'a> {
    header: (usize, usize, u8, u8, u8),
    code: &'a [Instruction],
    constants: &'a [TValue],
    up: &'a [UpDesc],
    children: &'a [ChildProto],
    source: TValue,
    lines: &'a [u8],
    abs: &'a [[u8; 8]],
    locals: &'a [Local],
}
impl Function<'_> {
    // SAFETY: p and its entire initialized graph must remain rooted for
    // the view lifetime. Loaded prototypes never resize their vectors.
    unsafe fn view(p: *const RuntimeProto) -> Self {
        unsafe {
            Self {
                header: (
                    (*p).first as usize,
                    (*p).last as usize,
                    (*p).params,
                    (*p).flags,
                    (*p).slots,
                ),
                code: &(*p).code,
                constants: &(*p).constants,
                up: &(*p).up,
                children: &(*p).children,
                source: (*p).source.value(),
                lines: &(*p).lines,
                abs: &(*p).abs,
                locals: &(*p).locals,
            }
        }
    }
}

impl<'a> View<'a> for Function<'a> {
    type Text = TValue;
    fn header(self) -> (usize, usize, u8, u8, u8) {
        self.header
    }
    fn code(self) -> &'a [Instruction] {
        self.code
    }
    fn constants(self) -> impl ExactSizeIterator<Item = Constant<TValue>> {
        self.constants.iter().map(|&v| match v.tt {
            LUA_TNIL => Constant::Nil,
            LUA_TBOOLEAN | LUA_VTRUE => Constant::Boolean(v.tt == LUA_VTRUE),
            LUA_TNUMBER => Constant::Integer(v.as_integer().expect("integer tag")),
            LUA_VNUMFLT => Constant::Float(v.as_float().expect("float tag").to_bits()),
            _ => Constant::String(v.tt & 63, v),
        })
    }
    fn upvalues(self) -> impl ExactSizeIterator<Item = [u8; 3]> {
        self.up.iter().map(|u| u.info)
    }
    fn children(self) -> impl ExactSizeIterator<Item = Self> {
        self.children.iter().map(|c| {
            // SAFETY: the parent retains all children, including fixed chunks.
            unsafe { Function::view(c.proto().expect("complete function")) }
        })
    }
    fn source(self) -> Option<Self::Text> {
        name(self.source)
    }
    fn lines(self) -> &'a [u8] {
        self.lines
    }
    fn absolute(self) -> &'a [[u8; 8]] {
        self.abs
    }
    fn locals(self) -> impl ExactSizeIterator<Item = (Option<Self::Text>, usize, usize)> {
        self.locals
            .iter()
            .map(|x| (name(x.name.value()), x.start as usize, x.end as usize))
    }
    fn names(self) -> impl ExactSizeIterator<Item = Option<Self::Text>> {
        self.up.iter().map(|u| name(u.name.value()))
    }
}

fn name(v: TValue) -> Option<TValue> {
    (v.tt != LUA_TNIL).then_some(v)
}

struct Image<'a> {
    l: &'a mut lua_State,
    anchor: TValue,
    count: i64,
    bytes: &'a mut Vec<u8>,
}
impl Sink for Image<'_> {
    type Text = TValue;
    fn block(&mut self, b: &[u8], _: bool) -> Option<()> {
        self.bytes.try_reserve(b.len()).ok()?;
        self.bytes.extend_from_slice(b);
        Some(())
    }
    fn string(&mut self, key: TValue, insert: bool) -> Option<usize> {
        let table = self.anchor.table()?;
        // SAFETY: encode_live holds the dictionary on the stack. Both the key
        // and its owning function remain rooted even during an emergency retry.
        if !insert {
            let id = unsafe { (*table).luaH_get(key) };
            return usize::try_from(id.as_integer().unwrap_or(0)).ok();
        }
        self.count = self.count.checked_add(1)?;
        unsafe { self.l.api_set(table, key, TValue::integer(self.count)) }?;
        self.l.heap.barrier(key);
        Some(0)
    }
    fn terminated<'a>(key: &'a TValue, _: &'a mut Vec<u8>) -> Option<&'a [u8]> {
        // SAFETY: the graph retains these strings. Lua requires one NUL
        // beyond the data, including for fixed chunks and embedded zeroes.
        let view = unsafe { string_view(key.string()?) };
        Some(unsafe { std::slice::from_raw_parts(view.as_ptr(), view.len() + 1) })
    }
}

pub(crate) fn encode_live(l: &mut lua_State, function: TValue, strip: bool) -> Option<Vec<u8>> {
    if !l.reserve(5) {
        return None;
    }
    let top = l.top;
    l.push(function);
    let mut bytes = Vec::new();
    let status = (|| {
        let anchor = l.create_table::<true>(0, 0)?;
        l.push(anchor);
        // SAFETY: a typed closure is fully initialized, on the stack until
        // emit returns, and the output cannot invoke a reentrant callback.
        let p = unsafe { Function::view((*function.lua_closure()?).prototype) };
        emit(
            p,
            strip,
            Image {
                l,
                anchor,
                count: 0,
                bytes: &mut bytes,
            },
        )
    })();
    l.top = top;
    status?;
    Some(bytes)
}
