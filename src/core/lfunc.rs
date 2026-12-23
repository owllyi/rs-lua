mod close;
pub(super) use close::{close, close_upvalues, close_with, mark_close};
mod closure;
pub(crate) use closure::{LClosure, push_closure};
mod cell;
use crate::core::string_view;
use crate::defs::lopcodes::Instruction;
pub(crate) use cell::UpVal;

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
    next: *mut GCObject,
    tt: u8,
    marked: u8,
    nupvalues: u8,
    native: bool,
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
                let p = s.allocator().new_block::<NativeClosure>(LUA_VCCL);
                (!p.is_null()).then_some(p)
            })?;
            p.write(NativeClosure {
                header: CClosure {
                    next: null_mut(),
                    tt: LUA_VCCL,
                    marked: 0,
                    nupvalues: 0,
                    native: true,
                    gray: std::ptr::null_mut(),
                    f: rs_native_unbound,
                },
                function,
            });
            Some(self.link(p.cast()))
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
            (*p).native
                .then(|| (*p.cast::<NativeClosure>()).function.clone())
        }
    }
}

impl CClosure {
    pub(super) fn gc_bytes(&self) -> usize {
        #[cfg(feature = "rust-api")]
        if self.native {
            return size_of::<NativeClosure>();
        }
        size_of::<Self>() + usize::from(self.count()) * size_of::<TValue>()
    }
    #[inline]
    pub(super) fn count(&self) -> u8 {
        self.nupvalues
    }
    pub unsafe fn slot(p: *mut Self, i: usize) -> *mut TValue {
        unsafe { p.add(1).cast::<TValue>().add(i) }
    }
    pub unsafe fn free(p: *mut Self, alloc: Allocator) {
        unsafe {
            #[cfg(feature = "rust-api")]
            if (*p).native {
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
        let start = self.top_index().checked_sub(usize::from(n))?;
        let size = size_of::<CClosure>() + usize::from(n) * size_of::<TValue>();
        unsafe {
            let p = self.allocator().object::<CClosure>(LUA_VCCL, size);
            if p.is_null() {
                return None;
            }
            p.write(CClosure {
                next: null_mut(),
                tt: LUA_VCCL,
                marked: 0,
                nupvalues: n,
                native: false,
                gray: std::ptr::null_mut(),
                f,
            });
            for i in 0..usize::from(n) {
                CClosure::slot(p, i).write(self.slot(start + i))
            }
            self.set_top(start);
            Some(self.link(p.cast()))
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
            return Some(self.registry());
        }
        if idx < LUA_REGISTRYINDEX {
            let pos = self
                .slot(self.base_index() - 1)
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

use super::lmem::{ProtoSlice, ProtoVector, Vector};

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
    // The core bytecode validator walks children even without a host API.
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
    pub(super) publication: super::lvm::validate::Publication,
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
    // An emergency collection may promote the draft before the next
    // child or name is allocated. Publish each edge before allocating again.
    pub(super) fn barrier(&self, l: &mut lua_State, edge: impl FnOnce(&RuntimeProto) -> TValue) {
        // SAFETY: building roots the draft and the newly installed edge.
        // End the prototype borrow before the collector marks the child.
        unsafe {
            let value = edge(&*self.0);
            if value.tt & 64 != 0 {
                super::lgc::object_barrier(l, self.0.cast(), value.value.gc);
            }
        }
    }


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
        self.try_alloc(|s| Vector::allocate(s.allocator(), n, init))
    }
    pub(super) fn proto_vector<T: Copy>(&mut self, n: usize, init: T) -> Option<ProtoVector<T>> {
        self.try_alloc(|s| ProtoVector::allocate(s.allocator(), n, init))
    }
    pub(super) fn copy_items<T: Copy>(&mut self, from: &[T]) -> Option<ProtoVector<T>> {
        self.try_alloc(|s| ProtoVector::copy_from(s.allocator(), from))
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
                let ptr = s.allocator().new_block::<RuntimeProto>(LUA_TPROTO);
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
                publication: Default::default(),
                code: ProtoSlice::default(),
                constants: ProtoVector::default(),
                up: ProtoVector::default(),
                children: ProtoVector::default(),
                source: DebugString::default(),
                lines: ProtoSlice::default(),
                abs: ProtoSlice::default(),
                locals: ProtoVector::default(),
            });
            Some(self.link(ptr.cast()))
        }
    }
    #[cfg(test)]
    fn luaF_newproto(&mut self, p: &Proto) -> Option<TValue> {
        let closure = self.materialize(p, None)?;
        // SAFETY: materialize completed the closure before returning.
        Some(unsafe { TValue::object((*closure.lua_closure()?).prototype.cast()) })
    }
}

impl RuntimeProto {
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
}

#[cfg(test)]
mod captures {
    use super::*;
    use crate::core::GcRequest::*;
    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    use crate::core::lgc::{NEW, OLD, OLD0, OLD1, SURVIVAL, TOUCHED1, TOUCHED2};
    impl lua_State {
        fn gc_request(&mut self, r: crate::core::GcRequest) -> i32 {
            unsafe { Self::gc_control(self, r) }
        }
        fn test_root(&mut self, p: TValue) -> Option<TValue> {
            self.building(p, |s| {
                let n = unsafe { (&(*p.proto()?).up).len() };
                let f = s.allocate_lclosure(p, n.try_into().ok()?)?;
                s.init_lclosure(f)
            })
        }
        fn check_generation(&self, v: TValue, age: u8, scans: u8) {
            unsafe {
                let obj = v.gc_object().unwrap();
                let mut cursor = (*self.global).allgc;
                while cursor != obj {
                    assert!(!cursor.is_null(), "collected a live object");
                    cursor = (*cursor).next;
                }
                let actual = (*obj).marked & 7;
                assert_eq!(actual, age);
                // In V5 the age field itself encodes future visits.
                assert_eq!(
                    match actual {
                        5 => 2,
                        3 | 6 => 1,
                        _ => 0,
                    },
                    scans
                );
            }
        }
    }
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
            s.gc_request(Generational);
            let owner = s.luaH_new(0, 0).unwrap();
            s.push(owner);
            s.gc_request(Collect);
            s.gc_request(Stop);
            for _ in 0..128 {
                s.gc_request(Collect);
                let mt = s.luaH_new(0, 0).unwrap();
                s.set_metatable(owner, mt);
                // A metatable is promoted by a forward barrier. The old
                // owner does not have to stay on the remembered list.
                for age in [OLD0, OLD1, OLD] {
                    if age != OLD0 {
                        s.gc_request(Step(0));
                    }
                    s.check_generation(owner, OLD, 0);
                    s.check_generation(mt, age, u8::from(age == OLD1));
                    assert_eq!(s.metatable(owner).gc_object(), mt.gc_object());
                }
            }
        });
    }
    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    #[test]
    fn forwarded_metatable_outlives_replacement_and_mode_switches() {
        with_test_state(|s| {
            s.gc_request(Generational);
            let owner = s.luaH_new(0, 0).unwrap();
            s.push(owner);
            s.gc_request(Collect);
            s.gc_request(Stop);
            for _ in 0..16 {
                let mt = s.luaH_new(0, 0).unwrap();
                let inner = s.luaH_new(0, 0).unwrap();
                s.set_metatable(owner, mt);
                s.set_metatable(owner, mt); // no double link
                s.set_metatable(mt, inner);
                s.set_metatable(owner, TValue::NIL);
                // Lua 5.5.1 luaC_barrier_ grays the first table. Its new
                // metatable is not marked until the parent is traversed.
                for (step, (outer_age, inner_age)) in
                    [(OLD0, NEW), (OLD1, SURVIVAL), (OLD, OLD1), (OLD, OLD)]
                        .into_iter()
                        .enumerate()
                {
                    if step > 0 {
                        s.gc_request(Step(0));
                    }
                    s.check_generation(mt, outer_age, u8::from(outer_age == OLD1));
                    s.check_generation(inner, inner_age, u8::from(inner_age == OLD1));
                }
                let pending = s.luaH_new(0, 0).unwrap();
                s.set_metatable(owner, pending);
                s.check_generation(pending, OLD0, 0);
                s.gc_request(Incremental);
                s.gc_request(Collect);
                s.gc_request(Generational);
                s.check_generation(pending, OLD, 0);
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
            s.gc_request(Generational);
            let owner = s.luaS_newudata(0, 2).unwrap();
            s.push(owner);
            for round in 0..256 {
                s.gc_request(Stop);
                if round % 2 == 0 {
                    s.gc_request(Collect);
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
                    assert_eq!(s.gc_request(IsRunning), 0);
                    s.check_generation(pending, OLD, 0);
                }
                s.check_generation(owner, OLD, 0);
                let child = s.luaH_new(1, 0).unwrap();
                s.push(child);
                assert_eq!(set_user_value(s, 1, 1), 1);
                s.check_generation(owner, TOUCHED1, 2);
                s.check_generation(child, NEW, 0);
                s.gc_request(Step(0));
                s.check_generation(owner, TOUCHED2, 1);
                s.check_generation(child, SURVIVAL, 0);
                let second = s.luaH_new(0, 0).unwrap();
                s.push(second);
                assert_eq!(set_user_value(s, 1, 2), 1);
                for (phase, first, latest, scans) in [
                    (TOUCHED1, SURVIVAL, NEW, 2),
                    (TOUCHED2, OLD1, SURVIVAL, 1),
                    (OLD, OLD, OLD1, 0),
                ] {
                    if latest != NEW {
                        s.gc_request(Step(0));
                    }
                    s.check_generation(owner, phase, scans);
                    s.check_generation(second, latest, u8::from(latest == OLD1));
                    s.check_generation(child, first, u8::from(first == OLD1));
                }
                s.gc_request(Restart);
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
            s.gc_request(Stop);
            s.push(TValue::integer(39402719));
            let owner = s.luaF_newCclosure(unused, 1).unwrap();
            s.push(owner);
            (*s.ci).func.ptr = s.top.ptr.sub(1);
            s.gc_request(Generational);
            let idx = LUA_REGISTRYINDEX - 1;
            let n = s.value(idx).unwrap();
            let v = crate::core::lapi::number_string(s, idx, n).unwrap();
            assert_eq!(s.value(idx).unwrap().string(), v.string());
            s.check_generation(v, OLD0, 0);
            for _ in 0..3 {
                s.gc_request(Step(0));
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
            s.gc_request(Collect);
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
                s.gc_request(Collect);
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
            s.gc_request(Collect);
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
            s.gc_request(Collect);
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
            let root = s
                .luaF_newproto(&Proto {
                    slots: 4,
                    ..Proto::default()
                })
                .unwrap();
            let parent = s.test_root(root).unwrap();
            s.push(parent);
            (*s.ci).func.ptr = s.top.ptr.sub(1);
            let dst = s.top_index();
            s.push(TValue::NIL);
            let proto = s
                .luaF_newproto(&Proto {
                    up: vec![[1, 0, 0]],
                    ..Proto::default()
                })
                .unwrap();
            probe.deny = true;
            assert!(
                push_closure(s, proto.proto().unwrap(), parent.lua_closure().unwrap(), 0).is_err()
            );
            probe.deny = false;
            assert_eq!(probe.refusals, 2);
            s.gc_request(Collect);
            let f = s.slot(dst).lua_closure().unwrap();
            assert_eq!((*f).prototype, proto.proto().unwrap());
            assert!(LClosure::capture(f, 0).is_none());
            push_closure(s, proto.proto().unwrap(), parent.lua_closure().unwrap(), 0).unwrap();
            let complete = s.slot(dst);
            let cell = LClosure::capture(complete.lua_closure().unwrap(), 0).unwrap();
            assert!(UpVal::read(cell).raw_equal(complete));
            close_upvalues(s, s.stack.ptr.add(dst));
            s.gc_request(Collect);
            assert!(UpVal::read(cell).raw_equal(complete));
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
            let root = s
                .luaF_newproto(&Proto {
                    slots: 4,
                    ..Proto::default()
                })
                .unwrap();
            let parent = s.test_root(root).unwrap();
            s.push(parent);
            (*s.ci).func.ptr = s.top.ptr.sub(1);
            let level = s.top_index();
            s.push(TValue::integer(10));
            let proto = s
                .luaF_newproto(&Proto {
                    up: vec![[1, 0, 0]],
                    ..Proto::default()
                })
                .unwrap();
            let mut closures = vec![];
            for _ in 0..2 {
                let dst = s.top_index();
                s.push(TValue::NIL);
                push_closure(
                    s,
                    proto.proto().unwrap(),
                    parent.lua_closure().unwrap(),
                    dst - level,
                )
                .unwrap();
                closures.push(s.slot(dst));
            }
            let a = LClosure::capture(closures[0].lua_closure().unwrap(), 0).unwrap();
            let b = LClosure::capture(closures[1].lua_closure().unwrap(), 0).unwrap();
            assert_eq!(a, b);
            for extra in [100, 1000, 10000] {
                assert!(s.api_reserve(extra));
                s.gc_request(Collect);
                UpVal::set(a, TValue::integer(extra as i64));
                assert_eq!(s.slot(level).as_integer(), Some(extra as i64));
                assert_eq!(UpVal::read(b).as_integer(), Some(extra as i64));
            }
            close_upvalues(s, s.stack.ptr.add(level));
            s.put(level, TValue::NIL);
            s.gc_request(Collect);
            assert_eq!(UpVal::read(a).as_integer(), Some(10000));
            UpVal::set(b, TValue::integer(42));
            assert_eq!(UpVal::read(a).as_integer(), Some(42));
            close_state(l);
            assert_eq!(bytes, 0);
        }
    }
}

pub(crate) enum CloseMode {
    KeepTop,
}
pub(crate) unsafe fn luaF_close(
    l: *mut lua_State,
    index: usize,
    _mode: CloseMode,
) -> super::ldo::VmResult<()> {
    unsafe {
        if index > (*l).top_index() {
            return Err(LUA_ERRRUN);
        }
        close_with(l, (*l).stack.ptr.add(index), true, LUA_OK, false)
    }
}
impl lua_State {
    pub(crate) fn tbclist(&self) -> usize {
        unsafe { self.tbclist.ptr.offset_from_unsigned(self.stack.ptr) }
    }
    pub(crate) fn luaF_newtbcupval(
        &mut self,
        index: usize,
        _name: Option<&[u8]>,
    ) -> super::ldo::VmResult<()> {
        unsafe {
            if index >= self.top_index() {
                return Err(LUA_ERRRUN);
            }
            let slot = self.stack.ptr.add(index);
            mark_close(self, slot)?;
            (*self.ci).status |= super::lstate::CallInfo::TBC;
            Ok(())
        }
    }
}
