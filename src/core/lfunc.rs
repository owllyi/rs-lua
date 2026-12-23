use crate::core::string_view;
use crate::defs::lopcodes::Instruction;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChunkError {
    Truncated(usize),
    Invalid(usize, &'static str),
    Unsupported(&'static str),
    Opcode { pc: usize, op: u8 },
    InvalidOperand(usize),
    MissingReturn,
    OutOfMemory,
}

use std::sync::Arc;
mod text;
pub(crate) type Bytes = Arc<[u8]>;
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Constant<S = Bytes> {
    Nil,
    Boolean(bool),
    Integer(i64),
    Float(u64),
    String(u8, S),
}
impl Constant {
    pub fn integer(&self) -> Result<i64, ChunkError> {
        if let Self::Integer(i) = self {
            Ok(*i)
        } else {
            Err(ChunkError::Unsupported("integer constant required"))
        }
    }
}
#[derive(Debug, Default)]
pub(crate) struct DebugData {
    pub source: Option<Bytes>,
    pub lines: Vec<u8>,
    pub abs: Vec<[u8; 8]>,
    pub locals: Vec<(Option<Bytes>, usize, usize)>,
    pub names: Vec<Option<Bytes>>,
}

/// Offline prototype. Only the validated execution subset is exposed as
/// Proto. Other chunks can be round-tripped without executing instructions.
#[derive(Debug, Default)]
pub struct Proto {
    pub(crate) first: usize,
    pub(crate) last: usize,
    pub(crate) params: u8,
    pub(crate) flags: u8,
    pub(crate) slots: u8,
    // Stripped snapshots must preserve the presence of the empty writer
    // record without allocating a dummy line vector per prototype.
    pub(crate) stripped_lines: bool,
    pub(crate) code: Vec<Instruction>,
    pub(crate) constants: Vec<Constant>,
    pub(crate) up: Vec<[u8; 3]>,
    pub(crate) children: Vec<Proto>,
    pub(crate) debug: DebugData,
}

#[derive(Debug)]
pub struct BinaryChunk(pub(crate) Proto);

use super::{lmem::Allocator, lstate::lua_State};
use crate::{
    defs::lobject::{GCObject, TValue, Value},
    ffi::lua::*,
};

#[repr(C)]
pub(crate) struct CClosure {
    gc: GCObject,
    pub gray: *mut GCObject,
    pub f: lua_CFunction,
    // Immediately followed by n TValue slots. The complete allocation has
    // a fixed address until the closure becomes unreachable.
}
const _: () = assert!(align_of::<CClosure>() >= align_of::<TValue>());

// The C-visible header is a real zero-upvalue closure. A private marker in
// its GC metadata determines the backing allocation, never the function pointer
// or a Lua-accessible upvalue.
#[cfg(feature = "rust-api")]
#[repr(C)]
struct NativeClosure {
    header: CClosure,
    function: std::rc::Rc<crate::rust_api::Callback>,
}

#[cfg(feature = "rust-api")]
impl lua_State {
    pub(crate) fn new_native_closure(
        &mut self,
        function: std::rc::Rc<crate::rust_api::Callback>,
    ) -> Option<TValue> {
        #[cfg(not(feature = "c-api"))]
        unsafe extern "C" fn rs_native_unbound(_: *mut lua_State) -> i32 {
            -crate::ffi::lua::LUA_ERRRUN
        }
        #[cfg(feature = "c-api")]
        #[allow(
            improper_ctypes,
            reason = "the C fallback receives an opaque lua_State"
        )]
        unsafe extern "C" {
            fn rs_native_unbound(l: *mut lua_State) -> std::ffi::c_int;
        }
        // SAFETY: a private, aligned allocation is completely initialized
        // before it becomes visible to the collector. No upvalue tail exists.
        unsafe {
            let p = self.try_alloc(|s| {
                let p = s.alloc.new_block::<NativeClosure>(LUA_VCCL);
                (!p.is_null()).then_some(p)
            })?;
            p.write(NativeClosure {
                header: CClosure {
                    gc: GCObject::native_closure(),
                    gray: std::ptr::null_mut(),
                    f: rs_native_unbound,
                },
                function,
            });
            Some(self.heap.link(p.cast()))
        }
    }
}

#[cfg(feature = "rust-api")]
impl TValue {
    pub(crate) fn native_callback(self) -> Option<std::rc::Rc<crate::rust_api::Callback>> {
        if self.tt != (LUA_VCCL | 64) {
            return None;
        }
        // SAFETY: only new_native_closure sets this immutable marker on a
        // live C closure. Copy the Rc before hooks can reenter the VM.
        unsafe {
            let p = self.value.p.cast::<CClosure>();
            (*p).gc
                .is_native_closure()
                .then(|| (*p.cast::<NativeClosure>()).function.clone())
        }
    }
}

impl CClosure {
    pub(super) fn gc_bytes(&self) -> usize {
        #[cfg(feature = "rust-api")]
        if self.gc.is_native_closure() {
            return size_of::<NativeClosure>();
        }
        size_of::<Self>() + usize::from(self.count()) * size_of::<TValue>()
    }
    #[inline]
    pub(super) fn count(&self) -> u8 {
        self.gc.closure_count()
    }
    pub unsafe fn slot(p: *mut Self, i: usize) -> *mut TValue {
        unsafe { p.add(1).cast::<TValue>().add(i) }
    }
    pub unsafe fn free(p: *mut Self, alloc: Allocator) {
        unsafe {
            #[cfg(feature = "rust-api")]
            if (*p).gc.is_native_closure() {
                // The collector owns this allocation exclusively. Move the
                // callback out before returning the block to the VM allocator.
                let p = p.cast::<NativeClosure>();
                let callback = std::ptr::addr_of!((*p).function).read();
                alloc.resize(p, 1, 0);
                crate::rust_api::drop_at_boundary(callback);
                return;
            }
            let size = (*p).gc_bytes();
            alloc.resize(p.cast::<u8>(), size, 0);
        }
    }
}
impl lua_State {
    pub fn luaF_newCclosure(&mut self, f: lua_CFunction, n: u8) -> Option<TValue> {
        if n == 0 {
            return Some(TValue {
                value: Value { f },
                tt: LUA_VLCF,
            });
        }
        let start = self.top - usize::from(n);
        let size = size_of::<CClosure>() + usize::from(n) * size_of::<TValue>();
        unsafe {
            let p = self.alloc.object::<CClosure>(LUA_VCCL, size);
            if p.is_null() {
                return None;
            }
            p.write(CClosure {
                gc: GCObject::new_closure(LUA_VCCL, n),
                gray: std::ptr::null_mut(),
                f,
            });
            for i in 0..usize::from(n) {
                CClosure::slot(p, i).write(self.slot(start + i))
            }
            self.top = start;
            Some(self.heap.link(p.cast()))
        }
    }
    pub fn value(&self, idx: i32) -> Option<TValue> {
        if idx > LUA_REGISTRYINDEX {
            return self.stack_value(idx);
        }
        self.pseudo(idx)
    }
    #[inline(never)]
    fn pseudo(&self, idx: i32) -> Option<TValue> {
        if idx == LUA_REGISTRYINDEX {
            return Some(self.registry);
        }
        if idx < LUA_REGISTRYINDEX {
            let pos = self
                .slot(self.base - 1)
                .c_upvalue(LUA_REGISTRYINDEX - idx)?;
            return Some(unsafe { pos.read() });
        }
        None
    }
}
impl TValue {
    pub fn c_upvalue(self, n: i32) -> Option<*mut TValue> {
        if self.tt != (LUA_VCCL | 64) || n <= 0 {
            return None;
        }
        unsafe {
            let p = self.value.p.cast::<CClosure>();
            if n > i32::from((*p).count()) {
                return None;
            }
            Some(CClosure::slot(p, n as usize - 1))
        }
    }
}

use super::{
    lgc::Heap,
    lmem::{ProtoSlice, ProtoVector, Vector},
};

pub(super) const PF_FIXED: u8 = 4;
use std::ptr::null_mut;

// Debug metadata can only contain strings or null. As with TString* in
// Lua 5.5.1, keep one machine word per name, including stripped entries.
#[derive(Copy, Clone, Default)]
#[repr(transparent)]
pub(super) struct DebugString(Option<std::ptr::NonNull<super::lstring::TString>>);
impl From<TValue> for DebugString {
    fn from(v: TValue) -> Self {
        debug_assert!(v.tt == LUA_TNIL || v.string().is_some());
        Self(v.string().and_then(std::ptr::NonNull::new))
    }
}
impl DebugString {
    #[inline]
    pub(super) fn value(self) -> TValue {
        // The owning prototype traces each name before the sweep phase.
        self.0.map_or(TValue::NIL, |p| unsafe {
            TValue::object(p.as_ptr().cast())
        })
    }
}

#[derive(Copy, Clone)]
pub(crate) struct UpDesc {
    pub info: [u8; 3],
    pub(super) name: DebugString,
}
#[derive(Copy, Clone)]
pub(super) struct Local {
    pub(super) name: DebugString,
    pub(super) start: u32,
    pub(super) end: u32,
}

// A partially built prototype uses null child slots until the child is
// ready to link. The immutable type is known from the owning field.
#[derive(Clone, Copy, Default)]
#[repr(transparent)]
pub(crate) struct ChildProto(Option<std::ptr::NonNull<RuntimeProto>>);

impl ChildProto {
    pub(super) fn new(v: TValue) -> Option<Self> {
        Some(Self(Some(std::ptr::NonNull::new(v.proto()?)?)))
    }
    #[cfg(any(test, feature = "c-api", feature = "rust-api"))]
    pub(super) fn proto(self) -> Option<*mut RuntimeProto> {
        self.0.map(std::ptr::NonNull::as_ptr)
    }
    #[inline]
    pub(super) fn value(self) -> TValue {
        self.0.map_or(TValue::NIL, |p| TValue {
            tt: LUA_TPROTO | 64,
            value: Value {
                p: p.as_ptr().cast(),
            },
        })
    }
}

/// Pair hot vector descriptors with four-byte scalars so code, constants
/// and upvalue pointers stay naturally aligned. Debug buffers are cold.
#[repr(C)]
pub(crate) struct RuntimeProto {
    gc: GCObject,
    pub gray: *mut GCObject,
    pub code: ProtoSlice<Instruction>,
    pub(super) first: u32,
    pub constants: ProtoVector<TValue>,
    pub(super) last: u32,
    pub up: ProtoVector<UpDesc>,
    pub params: u8,
    pub flags: u8,
    pub slots: u8,
    pub children: ProtoVector<ChildProto>,
    pub(super) lines: ProtoSlice<u8>,
    pub(super) abs: ProtoSlice<[u8; 8]>,
    pub(super) locals: ProtoVector<Local>,
    pub(super) source: DebugString,
}
#[cfg(target_pointer_width = "64")]
const _: () = {
    assert!(size_of::<RuntimeProto>() == 128);
    assert!(std::mem::offset_of!(RuntimeProto, code) % 8 == 0);
    assert!(std::mem::offset_of!(RuntimeProto, constants) % 8 == 0);
    assert!(std::mem::offset_of!(RuntimeProto, up) % 8 == 0);
};

impl TValue {
    pub fn boolean(b: bool) -> Self {
        Self {
            value: Value { i: 0 },
            tt: if b { LUA_VTRUE } else { LUA_TBOOLEAN },
        }
    }
    pub fn float(n: f64) -> Self {
        Self {
            value: Value { n },
            tt: LUA_VNUMFLT,
        }
    }
    pub fn proto(self) -> Option<*mut RuntimeProto> {
        (self.tt == (LUA_TPROTO | 64)).then(|| unsafe { self.value.p.cast() })
    }
    pub fn bytes(self) -> Option<Bytes> {
        let p = self.string()?;
        unsafe { Some(Arc::from(string_view(p).as_bytes())) }
    }
    pub(crate) fn constant(self) -> Constant {
        match self.tt {
            LUA_TNIL => Constant::Nil,
            LUA_TBOOLEAN | LUA_VTRUE => Constant::Boolean(self.tt == LUA_VTRUE),
            LUA_TNUMBER => Constant::Integer(self.as_integer().expect("integer tag")),
            LUA_VNUMFLT => Constant::Float(self.as_float().expect("float tag").to_bits()),
            _ => Constant::String(self.tt & 63, self.bytes().expect("constant string")),
        }
    }
}

// Each write takes a fresh, short borrow after the allocation on its
// right-hand side. Never hold a vector iterator over a recursive load.
pub(super) struct FillingProto(*mut RuntimeProto);
impl FillingProto {
    #[inline]
    pub(super) fn data(&mut self) -> &mut RuntimeProto {
        // Created only for a newly linked prototype, and the handle never
        // leaves the building() scope that keeps the prototype alive.
        unsafe { &mut *self.0 }
    }
}
impl lua_State {
    #[inline]
    pub(super) fn fill_proto<T>(
        &mut self,
        value: TValue,
        fill: impl FnOnce(&mut Self, &mut FillingProto) -> T,
    ) -> T {
        self.building(value, |s| {
            fill(s, &mut FillingProto(value.proto().unwrap()))
        })
    }
    pub(crate) fn vector<T: Copy>(&mut self, n: usize, init: T) -> Option<Vector<T>> {
        self.try_alloc(|s| Vector::allocate(s.alloc, n, init))
    }
    pub(super) fn proto_vector<T: Copy>(&mut self, n: usize, init: T) -> Option<ProtoVector<T>> {
        self.try_alloc(|s| ProtoVector::allocate(s.alloc, n, init))
    }
    pub(super) fn copy_items<T: Copy>(&mut self, from: &[T]) -> Option<ProtoVector<T>> {
        self.try_alloc(|s| ProtoVector::copy_from(s.alloc, from))
    }
    pub fn constant(&mut self, k: &Constant) -> Option<TValue> {
        Some(match k {
            Constant::Nil => TValue::NIL,
            Constant::Integer(i) => TValue::integer(*i),
            Constant::Boolean(b) => TValue::boolean(*b),
            Constant::Float(n) => TValue::float(f64::from_bits(*n)),
            Constant::String(_, bytes) => self.api_string(bytes)?,
        })
    }
    pub(super) fn empty_proto(
        &mut self,
        first: usize,
        last: usize,
        params: u8,
        flags: u8,
        slots: u8,
    ) -> Option<TValue> {
        // Lua line and PC fields are bounded by INT_MAX at input.
        let first = u32::try_from(first).ok()?;
        let last = u32::try_from(last).ok()?;
        unsafe {
            let ptr = self.try_alloc(|s| {
                let ptr = s.alloc.new_block::<RuntimeProto>(LUA_TPROTO);
                (!ptr.is_null()).then_some(ptr)
            })?;
            ptr.write(RuntimeProto {
                gc: GCObject::new(LUA_TPROTO),
                gray: null_mut(),
                first,
                last,
                params,
                flags,
                slots,
                code: ProtoSlice::default(),
                constants: ProtoVector::default(),
                up: ProtoVector::default(),
                children: ProtoVector::default(),
                source: DebugString::default(),
                lines: ProtoSlice::default(),
                abs: ProtoSlice::default(),
                locals: ProtoVector::default(),
            });
            Some(self.heap.link(ptr.cast()))
        }
    }
    #[cfg(test)]
    fn luaF_newproto(&mut self, p: &Proto) -> Option<TValue> {
        let closure = self.materialize(p, None)?;
        // SAFETY: materialize completed the closure before returning.
        Some(unsafe { (*closure.lua_closure()?).proto_value() })
    }
}

impl RuntimeProto {
    pub fn traverse(&self, h: &mut Heap) {
        h.mark(self.source.value());
        for &v in self.constants.iter() {
            h.mark(v);
        }
        for child in self.children.iter() {
            h.mark(child.value());
        }
        for u in self.up.iter() {
            h.mark(u.name.value())
        }
        for local in self.locals.iter() {
            h.mark(local.name.value())
        }
    }
    // Fixed streams borrow the instructions and line records from the
    // host. Only the remaining vectors belong to the collector.
    pub(super) fn gc_bytes(&self) -> usize {
        let owned = size_of::<Self>()
            + std::mem::size_of_val(&*self.constants)
            + std::mem::size_of_val(&*self.up)
            + std::mem::size_of_val(&*self.children)
            + std::mem::size_of_val(&*self.locals);
        if self.flags & PF_FIXED != 0 {
            return owned;
        }
        owned
            + std::mem::size_of_val(&*self.code)
            + std::mem::size_of_val(&*self.lines)
            + std::mem::size_of_val(&*self.abs)
    }

    pub unsafe fn free(p: *mut Self, a: Allocator) {
        unsafe {
            if (*p).flags & PF_FIXED == 0 {
                (*p).code.release_owned(a);
                (*p).lines.release_owned(a);
                (*p).abs.release_owned(a);
            }
            (*p).constants.release(a);
            (*p).up.release(a);
            (*p).children.release(a);
            (*p).locals.release(a);
            a.resize(p, 1, 0);
        }
    }
    #[cfg(feature = "c-api")]
    pub fn snapshot(&self, strip: bool) -> Proto {
        // An unstripped host dump writes one name per descriptor, even
        // after loading stripped code. Missing names encode as null strings.

        Proto {
            first: self.first as usize,
            last: self.last as usize,
            params: self.params,
            flags: self.flags,
            slots: self.slots,
            stripped_lines: strip && !self.lines.is_empty(),
            code: self.code.to_vec(),
            constants: self
                .constants
                .iter()
                .copied()
                .map(TValue::constant)
                .collect(),
            up: self.up.iter().map(|u| u.info).collect(),
            children: self
                .children
                .iter()
                .map(|v| unsafe { (*v.proto().unwrap()).snapshot(strip) })
                .collect(),
            debug: if strip {
                DebugData::default()
            } else {
                DebugData {
                    source: self.source.value().bytes(),
                    lines: self.lines.to_vec(),
                    abs: self.abs.to_vec(),
                    locals: self
                        .locals
                        .iter()
                        .map(|l| (l.name.value().bytes(), l.start as usize, l.end as usize))
                        .collect(),
                    names: self.up.iter().map(|u| u.name.value().bytes()).collect(),
                }
            },
        }
    }
}

#[repr(C)]
pub(crate) struct UpVal {
    gc: GCObject,
    pub gray: *mut GCObject,
    pub next: *mut UpVal,
    payload: Value,
}
// The low byte stores the tag of the open thread identity or closed
// value. The high 24 bits store an absolute stack index or CLOSED.
// The index survives realloc, even if the old storage has been freed.
const CLOSED: usize = (1 << 24) - 1;
const _: () = assert!(super::lstate::LUAI_MAXSTACK + 1024 < CLOSED);
impl UpVal {
    #[inline]
    pub(super) fn level(&self) -> usize {
        (self.gc.upvalue_aux().get() >> 8) as usize
    }
    #[inline]
    pub(super) fn stored(&self) -> TValue {
        TValue {
            tt: self.gc.upvalue_aux().get() as u8,
            value: self.payload,
        }
    }
    #[inline]
    fn store(&mut self, level: usize, value: TValue) {
        debug_assert!(level <= CLOSED);
        self.payload = value.value;
        self.gc
            .upvalue_aux()
            .set(((level as u32) << 8) | u32::from(value.tt));
    }

    #[cfg(feature = "stack-probe")]
    pub(super) fn local_slot(&self, s: &lua_State) -> Option<usize> {
        std::ptr::eq(self.owner()?.as_thread()?, s).then_some(self.level())
    }

    pub(super) fn owner(&self) -> Option<TValue> {
        (self.level() != CLOSED).then_some(self.stored())
    }
    pub(super) fn detach(&mut self, value: TValue) {
        self.next = std::ptr::null_mut();
        self.store(CLOSED, value);
    }
}

#[repr(C)]
pub(crate) struct LClosure {
    gc: GCObject,
    pub gray: *mut GCObject,
    pub prototype: *mut RuntimeProto,
    // The trailing upvalue pointers occupy the same allocation.
}
const _: () = assert!(align_of::<LClosure>() >= align_of::<*mut UpVal>());

// Slots can be joined through the debug API. Read the pointer on demand
// instead of retaining any references to the potentially replaced cell.
pub(crate) struct Captures<'a>(&'a [std::cell::Cell<*mut UpVal>]);
impl Captures<'_> {
    #[inline]
    pub(crate) fn get(&self, i: usize) -> Option<TValue> {
        let p = self.0.get(i)?.get();
        (!p.is_null()).then_some(TValue {
            tt: LUA_TUPVAL | 64,
            value: Value { p: p.cast() },
        })
    }
    #[inline]
    pub(super) fn set(&self, i: usize, v: TValue) -> Option<()> {
        self.0.get(i)?.set(v.upval()?);
        Some(())
    }
    pub(super) fn len(&self) -> usize {
        self.0.len()
    }
    pub(super) fn iter(&self) -> impl Iterator<Item = TValue> + '_ {
        (0..self.len()).filter_map(|i| self.get(i))
    }
}
impl LClosure {
    pub(super) fn gc_bytes(&self) -> usize {
        Self::bytes(self.gc.closure_count())
    }

    #[inline]
    fn bytes(n: u8) -> usize {
        size_of::<Self>() + usize::from(n) * size_of::<*mut UpVal>()
    }
    #[inline]
    pub(super) fn proto_value(&self) -> TValue {
        TValue {
            tt: LUA_TPROTO | 64,
            value: Value {
                p: self.prototype.cast(),
            },
        }
    }
    /// The caller keeps p rooted for the entire lifetime of the result.
    #[inline]
    pub(crate) unsafe fn captures<'a>(p: *mut Self) -> Captures<'a> {
        // SAFETY: the length is fixed before linking. Every slot is a
        // null pointer (still building) or an initialized upvalue pointer.
        // Cell has the layout of its payload and permits debug.upvaluejoin.
        unsafe {
            let n = usize::from((*p).gc.closure_count());
            Captures(std::slice::from_raw_parts(p.add(1).cast(), n))
        }
    }
    pub unsafe fn free(p: *mut Self, alloc: Allocator) {
        unsafe {
            let size = (*p).gc_bytes();
            alloc.resize(p.cast::<u8>(), size, 0);
        }
    }
}
impl TValue {
    pub fn lua_closure(self) -> Option<*mut LClosure> {
        (self.tt == (LUA_VLCL | 64)).then(|| unsafe { self.value.p.cast() })
    }
    pub fn upval(self) -> Option<*mut UpVal> {
        (self.tt == (LUA_TUPVAL | 64)).then(|| unsafe { self.value.p.cast() })
    }
}
impl lua_State {
    fn newupval(&mut self, level: usize, value: TValue) -> Option<TValue> {
        unsafe {
            let p = self.try_alloc(|s| {
                let p = s.alloc.new_block::<UpVal>(LUA_TUPVAL);
                (!p.is_null()).then_some(p)
            })?;
            p.write(UpVal {
                gc: GCObject::new(LUA_TUPVAL),
                gray: null_mut(),
                next: null_mut(),
                payload: value.value,
            });
            (*p).store(level, value);
            Some(self.heap.link(p.cast()))
        }
    }
    /// The identity and absolute level survive a relocating allocation.
    /// Re-resolve the descriptor on access, never retain a stack pointer.
    pub fn luaF_findupval(&mut self, level: usize) -> Option<TValue> {
        if level >= self.top {
            return None;
        }
        // SAFETY: mark_thread traces this state's whole open list, even
        // during an emergency collection in newupval. Its heap nodes do
        // not move. Only the logical level refers to the movable stack.
        unsafe {
            let mut prev: *mut UpVal = null_mut();
            let mut current = self.openupval;
            while !current.is_null() {
                if (*current).level() == level {
                    return Some(TValue::object(current.cast()));
                }
                if (*current).level() < level {
                    break;
                }
                prev = current;
                current = (*current).next;
            }
            let v = self.newupval(level, self.identity())?;
            let p = v.upval()?;
            (*p).next = current;
            if prev.is_null() {
                self.openupval = p
            } else {
                (*prev).next = p
            }
            Some(v)
        }
    }
    pub fn luaF_closeupval(&mut self, level: usize) {
        unsafe {
            while !self.openupval.is_null() && (*self.openupval).level() >= level {
                let p = self.openupval;
                self.openupval = (*p).next;
                let value = self.slot((*p).level());
                (*p).detach(value);
                self.alloc.remember_write(p.cast(), value);
                self.heap.barrier(value);
            }
        }
    }
    #[inline]
    pub fn read_upval(&self, v: TValue) -> Option<TValue> {
        let p = v.upval()?;
        unsafe {
            Some(if (*p).level() == CLOSED {
                (*p).stored()
            } else {
                // While open, the storage doubles as a reference to the
                // stack owner. GC traces the cell and detaches it if orphaned.
                // SAFETY: this cell is live and still open. No stack
                // borrow survives a reentrant call or this value copy.
                (*p).stored().capture_slot((*p).level(), None)?
            })
        }
    }
    #[inline]
    pub fn write_upval(&mut self, v: TValue, value: TValue) -> Option<()> {
        let p = v.upval()?;
        unsafe {
            if (*p).level() == CLOSED {
                (*p).store(CLOSED, value);
                self.alloc.remember_write(p.cast(), value);
                self.heap.barrier(value)
            } else {
                // SAFETY: the VM serializes writes to the open slot.
                // Do not reborrow the whole suspended parent state.
                (*p).stored().capture_slot((*p).level(), Some(value))?;
            }
        }
        Some(())
    }
    // lvm.c pushclosure. The caller has published the full register window.
    // The new closure can capture its own destination (local function f).
    pub(super) fn pushclosure(
        &mut self,
        prototype: TValue,
        parent: TValue,
        base: usize,
        dst: usize,
    ) -> Option<()> {
        if dst < base || dst >= self.top {
            return None;
        }
        let p = prototype.proto()?;
        let enclosing = parent.lua_closure()?;
        // SAFETY: the active frame roots the parent and its immutable child
        // prototype. Neither allocation moves when the stack is relocated.
        let desc = unsafe { &(*p).up };
        let count = u8::try_from(desc.len()).ok()?;
        let closure = self.allocate_lclosure(prototype, count)?;
        self.put(dst, closure);
        let f = closure.lua_closure()?;
        for (i, u) in desc.iter().enumerate() {
            let pos = usize::from(u.info[1]);
            let captured = if u.info[0] != 0 {
                // GC may trim top to dst + 1 after this opcode. A capture
                // must be a live local or the recursive destination.
                if pos > dst - base {
                    return None;
                }
                self.luaF_findupval(base + pos)?
            } else {
                // SAFETY: the parent is live and get bounds-checks its tail.
                unsafe { LClosure::captures(enclosing).get(pos)? }
            };
            // SAFETY: dst roots f through emergency collection. Every cell
            // starts null and GC skips unfilled cells. No stack references
            // or capture slices cross the allocating findupval call.
            unsafe {
                LClosure::captures(f).set(i, captured)?;
                self.alloc.remember_write(f.cast(), captured);
            }
            self.heap.barrier(captured);
        }
        Some(())
    }

    #[cfg(test)]
    fn test_root(&mut self, prototype: TValue) -> Option<TValue> {
        // SAFETY: the fixture just materialized this prototype.
        let count = u8::try_from(unsafe { &*prototype.proto()? }.up.len()).ok()?;
        let closure = self.allocate_lclosure(prototype, count)?;
        self.init_lclosure(closure)
    }

    // A binary main chunk declares its capture count before its prototype
    // vectors. Publish only a real prototype and fully zeroed capture slots.
    pub(super) fn allocate_lclosure(&mut self, prototype: TValue, count: u8) -> Option<TValue> {
        unsafe {
            let p = prototype.proto()?;
            let f = self.building(prototype, |s| {
                s.try_alloc(|s| {
                    let f = s.alloc.object::<LClosure>(LUA_VLCL, LClosure::bytes(count));
                    (!f.is_null()).then_some(f)
                })
            })?;
            f.write(LClosure {
                gc: GCObject::new_closure(LUA_VLCL, count),
                gray: null_mut(),
                prototype: p,
            });
            // The first capture may allocate and run an emergency GC.
            // Initialize the complete tail before exposing the closure.
            f.add(1)
                .cast::<*mut UpVal>()
                .write_bytes(0, usize::from(count));
            Some(self.heap.link(f.cast()))
        }
    }

    // Main chunks get fresh closed cells. Until the loader publishes
    // the closure it needs its own temporary root, unlike pushclosure.
    pub(super) fn init_lclosure(&mut self, result: TValue) -> Option<TValue> {
        let f = result.lua_closure()?;
        self.building(result, |s| {
            // SAFETY: the loader initialized the prototype and zeroed the
            // capture tail. The temporary root survives allocation retries.
            let slots = unsafe { LClosure::captures(f) };
            if slots.len() != unsafe { &*(*f).prototype }.up.len() {
                return None;
            }
            for i in 0..slots.len() {
                let v = if i == 0 {
                    // SAFETY: the registry is a permanent root of this state.
                    unsafe { (*s.registry.table()?).luaH_getint(2) }
                } else {
                    TValue::NIL
                };
                let cell = s.newupval(CLOSED, v)?;
                slots.set(i, cell)?;
            }
            Some(result)
        })
    }
}

#[cfg(test)]
mod captures {
    use super::*;
    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    use crate::core::lgc::{NEW, OLD, OLD0, OLD1, SURVIVAL, TOUCHED1, TOUCHED2};
    use crate::core::lstate::{close_state, new_state};
    use std::ffi::c_void;
    #[cfg(feature = "stack-probe")]
    #[test]
    fn graph_probe_rejects_inconsistent_metadata() {
        with_test_state(lua_State::test_memory_diagnostics);
    }

    unsafe extern "C" fn moving(
        ud: *mut c_void,
        p: *mut c_void,
        old: usize,
        n: usize,
    ) -> *mut c_void {
        unsafe extern "C" {
            fn malloc(n: usize) -> *mut c_void;
            fn free(p: *mut c_void);
        }
        unsafe {
            let bytes = &mut *ud.cast::<usize>();
            let new = if n > 0 { malloc(n) } else { null_mut() };
            if !p.is_null() {
                if n > 0 {
                    std::ptr::copy_nonoverlapping(p.cast::<u8>(), new.cast(), n.min(old))
                }
                *bytes -= old;
                free(p);
            }
            *bytes += n;
            new
        }
    }
    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    fn with_test_state(check: impl FnOnce(&mut lua_State)) {
        let mut bytes = 0usize;
        // SAFETY: the allocator ledger outlives the state and the exclusive
        // borrow passed to the test ends before the state is closed.
        unsafe {
            let l = new_state(Some(moving), &raw mut bytes as *mut c_void, 51);
            assert!(!l.is_null());
            check(&mut *l);
            close_state(l);
        }
        assert_eq!(bytes, 0);
    }

    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    #[test]
    fn p0_sweep_weak_values() {
        with_test_state(lua_State::check_sweep_weak_values);
    }
    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    #[test]
    fn p0_userdata_phases() {
        with_test_state(lua_State::check_userdata_phases);
    }
    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    #[test]
    fn sweep_preserves_order_when_the_last_survivor_is_registered() {
        with_test_state(lua_State::check_sweep_order);
    }
    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    #[test]
    fn p0_finalizer_ownership_phases() {
        with_test_state(lua_State::check_finalizer_ownership);
    }
    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    #[test]
    fn p0_incremental_edges() {
        with_test_state(lua_State::check_incremental_edges);
    }
    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    #[test]
    fn p0_metatable_promotion() {
        with_test_state(|s| {
            s.luaC_changemode(true);
            let owner = s.luaH_new(0, 0).unwrap();
            s.push(owner);
            s.luaC_fullgc();
            s.heap.running = false;
            for _ in 0..128 {
                s.luaC_fullgc();
                let mt = s.luaH_new(0, 0).unwrap();
                s.set_metatable(owner, mt);
                // A metatable is promoted by a forward barrier. The old
                // owner does not have to stay on the remembered list.
                for age in [OLD0, OLD1, OLD] {
                    if age != OLD0 {
                        s.luaC_step(0);
                    }
                    s.heap.check_generation(owner, OLD, 0);
                    s.heap.check_generation(mt, age, u8::from(age == OLD1));
                    assert_eq!(s.metatable(owner).gc_object(), mt.gc_object());
                }
            }
        });
    }
    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    #[test]
    fn forwarded_metatable_outlives_replacement_and_mode_switches() {
        with_test_state(|s| {
            s.luaC_changemode(true);
            let owner = s.luaH_new(0, 0).unwrap();
            s.push(owner);
            s.luaC_fullgc();
            s.heap.running = false;
            for _ in 0..16 {
                let mt = s.luaH_new(0, 0).unwrap();
                let inner = s.luaH_new(0, 0).unwrap();
                s.set_metatable(owner, mt);
                s.set_metatable(owner, mt); // no double link
                s.set_metatable(mt, inner);
                s.set_metatable(owner, TValue::NIL);
                for t in [mt, inner] {
                    s.heap.check_generation(t, OLD0, 0);
                }
                s.luaC_step(0);
                for t in [mt, inner] {
                    s.heap.check_generation(t, OLD1, 1);
                }
                s.luaC_step(0);
                for t in [mt, inner] {
                    s.heap.check_generation(t, OLD, 0);
                }
                let pending = s.luaH_new(0, 0).unwrap();
                s.set_metatable(owner, pending);
                s.heap.check_generation(pending, OLD0, 0);
                s.luaC_changemode(false);
                s.luaC_fullgc();
                s.luaC_changemode(true);
                s.heap.check_generation(pending, OLD, 0);
                assert_eq!(s.metatable(owner).gc_object(), pending.gc_object());
            }
        });
    }
    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    #[test]
    fn userdata_barrier_ages() {
        use crate::core::luserdata::set_user_value;
        let mut bytes = 0usize;
        // SAFETY: the state owns the rooted userdata, and the child is
        // on the stack until the store. Only inspect it after verifying
        // membership in the live heap after each minor collection.
        unsafe {
            let l = new_state(Some(moving), &raw mut bytes as *mut c_void, 51);
            assert!(!l.is_null());
            let s = &mut *l;
            s.luaC_changemode(true);
            let owner = s.luaS_newudata(0, 2).unwrap();
            s.push(owner);
            for round in 0..256 {
                s.heap.running = false;
                if round % 2 == 0 {
                    s.luaC_fullgc();
                } else {
                    // Force the retry path with a young object reachable
                    // only via slot 1. The next store must re-arm the barrier.
                    let pending = s.luaH_new(0, 0).unwrap();
                    s.push(pending);
                    assert_eq!(set_user_value(s, 1, 1), 1);
                    let mut attempts = 0;
                    let result = s.try_alloc(|_| {
                        attempts += 1;
                        (attempts == 2).then_some(())
                    });
                    assert_eq!(result, Some(()));
                    assert!(!s.heap.running);
                    s.heap.check_generation(pending, OLD, 0);
                }
                s.heap.check_generation(owner, OLD, 0);
                let child = s.luaH_new(1, 0).unwrap();
                s.push(child);
                assert_eq!(set_user_value(s, 1, 1), 1);
                s.heap.check_generation(owner, TOUCHED1, 2);
                s.heap.check_generation(child, NEW, 0);
                s.luaC_step(0);
                s.heap.check_generation(owner, TOUCHED2, 1);
                s.heap.check_generation(child, SURVIVAL, 0);
                let second = s.luaH_new(0, 0).unwrap();
                s.push(second);
                assert_eq!(set_user_value(s, 1, 2), 1);
                for (phase, first, latest, scans) in [
                    (TOUCHED1, SURVIVAL, NEW, 2),
                    (TOUCHED2, OLD1, SURVIVAL, 1),
                    (OLD, OLD, OLD1, 0),
                ] {
                    if latest != NEW {
                        s.luaC_step(0);
                    }
                    s.heap.check_generation(owner, phase, scans);
                    s.heap
                        .check_generation(second, latest, u8::from(latest == OLD1));
                    s.heap
                        .check_generation(child, first, u8::from(first == OLD1));
                }
                s.heap.running = true;
            }
            close_state(l);
        }
        assert_eq!(bytes, 0);
    }

    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    #[test]
    fn number_conversion_stores_a_young_string_in_an_old_c_closure() {
        unsafe extern "C" fn unused(_: *mut lua_State) -> i32 {
            0
        }
        let mut bytes = 0usize;
        unsafe {
            let l = new_state(Some(moving), (&raw mut bytes).cast(), 42);
            assert!(!l.is_null());
            let s = &mut *l;
            s.heap.running = false;
            s.push(TValue::integer(39402719));
            let owner = s.luaF_newCclosure(unused, 1).unwrap();
            s.push(owner);
            s.base = s.top;
            s.luaC_changemode(true);
            let idx = LUA_REGISTRYINDEX - 1;
            let n = s.value(idx).unwrap();
            let v = crate::core::lapi::number_string(s, idx, n).unwrap();
            assert_eq!(s.value(idx).unwrap().string(), v.string());
            assert!((*owner.gc_object().unwrap()).visits() > 0);
            for _ in 0..3 {
                s.luaC_step(0);
            }
            assert_eq!(&*s.value(idx).unwrap().bytes().unwrap(), b"39402719");
            close_state(l);
            assert_eq!(bytes, 0);
        }
    }

    #[test]
    fn long_literal_identity_is_local_to_one_text_load() {
        let text = "1234567890".repeat(5);
        let src = format!(
            "local x<const> = '{text}'\nreturn x, function() return x end, function() return '{text}' end"
        );
        let p = BinaryChunk::compile(src.as_bytes(), b"=identity")
            .unwrap()
            .0;
        let mut bytes = 0usize;
        unsafe {
            let l = new_state(Some(moving), (&raw mut bytes).cast(), 42);
            assert!(!l.is_null());
            let s = &mut *l;
            let root = s.luaF_newproto(&p).unwrap();
            let closure = s.test_root(root).unwrap();
            s.push(closure);
            s.luaC_fullgc();
            let proto = &*root.proto().unwrap();
            let literal = proto.constants[0].string().unwrap();
            assert_eq!(proto.children.len(), 2);
            for child in proto.children.iter() {
                let nested = &*child.proto().unwrap();
                assert_eq!(nested.constants[0].string().unwrap(), literal);
            }
            let other = s.luaF_newproto(&p).unwrap();
            let other = &*other.proto().unwrap();
            assert_ne!(other.constants[0].string().unwrap(), literal);
            assert_ne!(
                s.luaS_newlstr(text.as_bytes()).unwrap().string().unwrap(),
                literal
            );
            close_state(l);
            assert_eq!(bytes, 0);
        }
    }
    #[test]
    fn long_identifiers_share_text_literals_but_not_the_source_name() {
        let name = "a_named_capture_longer_than_the_short_string_limit";
        let mut bytes = 0usize;
        unsafe {
            let l = new_state(Some(moving), (&raw mut bytes).cast(), 42);
            assert!(!l.is_null());
            let s = &mut *l;
            for extra in ["", ", function() return CAPTURE end"] {
                let extra = extra.replace("CAPTURE", name);
                let source = format!("local {name}=42; return '{name}', {name}{extra}");
                let p = BinaryChunk::compile(source.as_bytes(), name.as_bytes())
                    .unwrap()
                    .0;
                let root = s.luaF_newproto(&p).unwrap();
                let closure = s.test_root(root).unwrap();
                s.push(closure);
                s.luaC_fullgc();
                let root = &*root.proto().unwrap();
                let literal = root.constants[0].string();
                assert!(literal.is_some());
                assert_eq!(root.locals[0].name.value().string(), literal);
                assert_ne!(root.source.value().string(), literal);
                for child in root.children.iter() {
                    let child = &*child.proto().unwrap();
                    assert_eq!(child.up[0].name.value().string(), literal);
                }
            }
            close_state(l);
            assert_eq!(bytes, 0);
        }
    }

    #[test]
    fn nested_text_sources_follow_the_compilers_shared_name() {
        let name = b"@a-long-source-name-that-is-not-interned-by-the-runtime.lua";
        let mut p = BinaryChunk::compile(
            b"return function() return function() end end, function() end, function() end",
            name,
        )
        .unwrap()
        .0;
        // Explicitly distinct and stripped debug names must stay distinct.
        p.children[1].debug.source = Some(Arc::from(&b"=other"[..]));
        p.children[2].debug.source = None;
        let mut bytes = 0usize;
        unsafe {
            let l = new_state(Some(moving), (&raw mut bytes).cast(), 42);
            assert!(!l.is_null());
            let s = &mut *l;
            let root = s.luaF_newproto(&p).unwrap();
            let closure = s.test_root(root).unwrap();
            s.push(closure);
            s.luaC_fullgc();
            let root = &*root.proto().unwrap();
            let child = &*root.children[0].proto().unwrap();
            let grandchild = &*child.children[0].proto().unwrap();
            assert_eq!(
                root.source.value().bytes().as_deref(),
                Some(name.as_slice())
            );
            assert_eq!(root.source.0, child.source.0);
            assert_eq!(root.source.0, grandchild.source.0);
            let other = &*root.children[1].proto().unwrap();
            assert_eq!(
                other.source.value().bytes().as_deref(),
                Some(&b"=other"[..])
            );
            assert!((*root.children[2].proto().unwrap()).source.0.is_none());
            close_state(l);
            assert_eq!(bytes, 0);
        }
    }

    #[cfg(target_endian = "little")]
    #[test]
    fn fixed_proto_borrows_all_three_tables() {
        use crate::core::lundump::{FixedChunk, load_runtime};
        let source = format!("local x=0\n{}return x", "x=x+1\n".repeat(100));
        let dump = BinaryChunk::compile(source.as_bytes(), b"=fixed")
            .unwrap()
            .encode(false);
        #[repr(align(4))]
        struct Aligned([u8; 4096]);
        let mut storage = Aligned([0; 4096]);
        storage.0[..dump.len()].copy_from_slice(&dump);
        let input = &storage.0[..dump.len()];
        let range = input.as_ptr_range();
        let mut misaligned = Aligned([0; 4096]);
        misaligned.0[1..=dump.len()].copy_from_slice(&dump);
        let shifted = &misaligned.0[1..=dump.len()];
        let mut bytes = 0usize;
        unsafe {
            let l = new_state(Some(moving), (&raw mut bytes).cast(), 42);
            assert!(!l.is_null());
            let s = &mut *l;
            assert!(matches!(
                FixedChunk::new(shifted).load(s),
                Err(ChunkError::Invalid(_, "unaligned fixed buffer"))
            ));
            let owned = load_runtime(s, shifted).unwrap();
            s.push(owned);
            let borrowed = FixedChunk::new(input).load(s).unwrap();
            s.push(borrowed);
            s.luaC_fullgc();
            let p = &*(*borrowed.lua_closure().unwrap()).prototype;
            let copy = &*(*owned.lua_closure().unwrap()).prototype;
            assert_eq!(p.flags, copy.flags | PF_FIXED);
            assert!(!p.code.is_empty() && !p.lines.is_empty() && !p.abs.is_empty());
            assert!(range.contains(&p.code.as_ptr().cast()));
            assert!(range.contains(&p.lines.as_ptr()));
            assert!(range.contains(&p.abs.as_ptr().cast()));
            assert_eq!(p.code[0].0, copy.code[0].0);
            assert_eq!(&*p.lines, &*copy.lines);
            assert_eq!(&*p.abs, &*copy.abs);
            // Check the physical address at each region, even if the
            // logical offset and every earlier region are aligned.
            let cut = p.abs.as_ptr().addr() - input.as_ptr().addr();
            let mut tail = Some(&shifted[cut..]);
            let pieces = FixedChunk::read(&input[..cut], || tail.take().unwrap_or_default());
            assert!(matches!(
                pieces.load(s),
                Err(ChunkError::Invalid(_, "unaligned fixed buffer"))
            ));
            close_state(l);
            assert_eq!(bytes, 0);
        }
    }

    #[test]
    fn recursive_destination_roots_an_unfinished_closure_through_retry() {
        #[derive(Default)]
        struct Probe {
            bytes: usize,
            deny: bool,
            refusals: usize,
        }
        unsafe extern "C" fn deny_cells(
            ud: *mut c_void,
            p: *mut c_void,
            old: usize,
            n: usize,
        ) -> *mut c_void {
            // SAFETY: the test owns the probe until close_state returns.
            let probe = unsafe { &mut *ud.cast::<Probe>() };
            if probe.deny && p.is_null() && old == LUA_TUPVAL as usize && n != 0 {
                probe.refusals += 1;
                return null_mut();
            }
            // SAFETY: delegate all other requests with the original layout.
            unsafe { moving((&raw mut probe.bytes).cast(), p, old, n) }
        }

        let mut probe = Probe::default();
        // SAFETY: the state and all inspected cells are live until close.
        // The test only reads the incomplete closure, never executes it.
        unsafe {
            let l = new_state(Some(deny_cells), (&raw mut probe).cast(), 42);
            assert!(!l.is_null());
            let s = &mut *l;
            let root = s.luaF_newproto(&Proto::default()).unwrap();
            let parent = s.test_root(root).unwrap();
            s.push(parent);
            let dst = s.top;
            s.push(TValue::NIL);
            let proto = s
                .luaF_newproto(&Proto {
                    up: vec![[1, 0, 0]],
                    ..Proto::default()
                })
                .unwrap();
            probe.deny = true;
            assert!(s.pushclosure(proto, parent, dst, dst).is_none());
            probe.deny = false;
            assert_eq!(probe.refusals, 2);
            s.luaC_fullgc();
            let f = s.slot(dst).lua_closure().unwrap();
            assert_eq!((*f).prototype, proto.proto().unwrap());
            assert!(LClosure::captures(f).get(0).is_none());
            s.pushclosure(proto, parent, dst, dst).unwrap();
            let complete = s.slot(dst);
            let cell = LClosure::captures(complete.lua_closure().unwrap())
                .get(0)
                .unwrap();
            assert!(s.read_upval(cell).unwrap().raw_equal(complete));
            s.luaF_closeupval(dst);
            s.luaC_fullgc();
            assert!(s.read_upval(cell).unwrap().raw_equal(complete));
            close_state(l);
        }
        assert_eq!(probe.bytes, 0);
    }

    #[test]
    fn shared_open_slot_moves_and_then_closes() {
        let mut bytes = 0usize;
        unsafe {
            let l = new_state(Some(moving), (&raw mut bytes).cast(), 42);
            assert!(!l.is_null());
            let s = &mut *l;
            let root = s.luaF_newproto(&Proto::default()).unwrap();
            let parent = s.test_root(root).unwrap();
            s.push(parent);
            let level = s.top;
            s.push(TValue::integer(10));
            let proto = s
                .luaF_newproto(&Proto {
                    up: vec![[1, 0, 0]],
                    ..Proto::default()
                })
                .unwrap();
            let mut closures = vec![];
            for _ in 0..2 {
                let dst = s.top;
                s.push(TValue::NIL);
                s.pushclosure(proto, parent, level, dst).unwrap();
                closures.push(s.slot(dst));
            }
            let a = LClosure::captures(closures[0].lua_closure().unwrap())
                .get(0)
                .unwrap();
            let b = LClosure::captures(closures[1].lua_closure().unwrap())
                .get(0)
                .unwrap();
            assert_eq!(a.upval(), b.upval());
            for extra in [100, 1000, 10000] {
                assert!(s.reserve(extra));
                s.luaC_fullgc();
                s.write_upval(a, TValue::integer(extra as i64)).unwrap();
                assert_eq!(s.slot(level).as_integer(), Some(extra as i64));
                assert_eq!(s.read_upval(b).unwrap().as_integer(), Some(extra as i64));
            }
            s.luaF_closeupval(level);
            s.put(level, TValue::NIL);
            s.luaC_fullgc();
            assert_eq!(s.read_upval(a).unwrap().as_integer(), Some(10000));
            s.write_upval(b, TValue::integer(42)).unwrap();
            assert_eq!(s.read_upval(a).unwrap().as_integer(), Some(42));
            close_state(l);
            assert_eq!(bytes, 0);
        }
    }
}
mod closing {
    use super::*;
    use crate::core::{
        ltm::{TM_CLOSE, luaT_callTM},
        lvm::runtime::error,
    };
    use std::ffi::c_int;

    impl RuntimeProto {
        pub fn local_name(&self, pc: usize, register: usize) -> Option<TValue> {
            self.locals
                .iter()
                .filter(|v| v.start as usize <= pc && pc < v.end as usize)
                .nth(register)
                .map(|v| v.name.value())
        }
    }
    impl lua_State {
        pub fn luaF_newtbcupval(
            &mut self,
            level: usize,
            name: Option<TValue>,
        ) -> Result<(), c_int> {
            let value = self.slot(level);
            if !value.truth() {
                return Ok(());
            }
            if self.luaT_gettmbyobj(value, TM_CLOSE).is_none() {
                // Match luaG_findlocal for unnamed but valid stack slots.
                // A zero frame limit denotes a C frame, including the host.
                let fallback: &[u8] = if level < self.base || level >= self.top {
                    b"?"
                } else if self.calls.frame().limit() == 0 {
                    b"(C temporary)"
                } else {
                    b"(temporary)"
                };
                let name = name.and_then(TValue::bytes);
                let name = String::from_utf8_lossy(name.as_deref().unwrap_or(fallback));
                return Err(error(
                    self,
                    format!("variable '{name}' got a non-closable value").as_bytes(),
                ));
            }
            if level <= self.tbclist() || level >= self.top {
                return Err(error(self, b"invalid closing slot"));
            }
            self.mark_close(level);
            Ok(())
        }
    }

    /// lfunc.c prepcallclosemth. Return values and API temporaries need
    /// CLOSEKTOP. A scope exit can discard the slots above each variable.
    /// Only an unwind boundary may recover and run another failing closer.
    #[derive(Clone, Copy)]
    pub(crate) enum CloseMode {
        Scope,
        KeepTop,
        Protected(c_int),
    }

    pub(crate) unsafe fn luaF_close(
        l: *mut lua_State,
        level: usize,
        mode: CloseMode,
    ) -> Result<(), c_int> {
        let s = unsafe { &mut *l };
        s.luaF_closeupval(level);
        let mut status = match mode {
            CloseMode::Protected(code) => code,
            _ => LUA_OK,
        };
        while unsafe { (*l).tbclist() >= level } {
            let s = unsafe { &mut *l };
            // Unlink before any reentry. No stack address crosses the call.
            let at = s.pop_close();
            let object = s.slot(at);
            let method = s.luaT_gettmbyobj(object, TM_CLOSE).unwrap_or(TValue::NIL);
            let rc = if status == LUA_OK {
                if !matches!(mode, CloseMode::KeepTop) {
                    s.top = at + 1;
                }
                // SAFETY: the variable and its method remain rooted.
                unsafe { luaT_callTM(l, method, &[object], false) }
            } else {
                // luaD_seterrorobj leaves a root beside the closing slot.
                // It survives a yield even if the original frame was popped.
                let previous = s.slot(s.top - 1);
                s.put(at + 1, previous);
                s.top = at + 2;
                // SAFETY: both arguments remain rooted through stack growth.
                unsafe { luaT_callTM(l, method, &[object, previous], false) }
            };
            if let Err(code) = rc {
                if matches!(
                    code,
                    crate::ffi::lua::LUA_YIELD
                        | crate::core::lresume::SELF_CLOSE
                        | crate::core::lresume::FORWARD
                ) {
                    return Err(code);
                }
                let s = unsafe { &mut *l };
                // A failed resume keeps the error frame intact. Folding its
                // result into this frame would put top below the active base.
                // Remaining variables belong to a later close_statethread.
                if s.co.unprotected() {
                    return Err(code);
                }
                // Ordinary errors first unwind the abandoned activation.
                // finish_call resumes at the protected boundary with the
                // newest error object still at the top of the stack.
                if !matches!(mode, CloseMode::Protected(_)) {
                    return Err(code);
                }
                status = code;
            }
        }
        if status == LUA_OK {
            Ok(())
        } else {
            Err(status)
        }
    }
}
pub(crate) use closing::{CloseMode, luaF_close};
