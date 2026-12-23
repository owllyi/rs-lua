// Lua 5.5.1 lstate.c. The allocator control block, global state and main
// thread have one stationary allocation and are torn down in reverse order.
use super::*;
use crate::core::{lgc, lmem::AllocControl, lresume, ltm};
use crate::ffi::lua::*;
use std::ptr;

#[repr(C)]
struct Universe {
    control: AllocControl,
    shared: SharedState,
    main: ThreadBlock,
}

unsafe fn open(l: *mut lua_State) -> Option<()> {
    unsafe {
        lua_State::init_stack(l).ok()?;
        (*l).init_registry(l)?;
        let g = (*l).global;
        let message = (*l).luaS_newlstr(b"not enough memory")?;
        (*g).memerrmsg = message.string()?;
        lgc::fix(l, message.value.gc);
        (*g).strings.cache = [[(*g).memerrmsg; 2]; 53];
        ltm::init(l).ok()?;
        crate::core::lstring::init_reserved(l)?;
        (*g).gcstp = 0;
        (*g).complete = true;
        Some(())
    }
}

pub(crate) unsafe fn new_state(f: Option<lua_Alloc>, ud: *mut c_void, seed: u32) -> *mut lua_State {
    let Some(f) = f else { return null_mut() };
    unsafe {
        let bytes = size_of::<Universe>();
        let block = f(ud, null_mut(), LUA_TTHREAD as usize, bytes).cast::<Universe>();
        if block.is_null() {
            return null_mut();
        }
        let control = &raw mut (*block).control;
        control.write(AllocControl {
            f,
            ud,
            live: bytes,
            universe: Cell::new(null_mut()),
        });
        let g = &raw mut (*block).shared;
        g.write(SharedState::new(Allocator(control), seed));
        let l = &raw mut (*block).main.thread;
        (*block).main.extra = std::mem::MaybeUninit::new(0);
        lua_State::preinit(l, g);
        (*g).mainthread = l;
        (*g).allgc = l.cast();
        (*l).ncalls = 1 << 16;
        if open(l).is_none() {
            close_state(l);
            return null_mut();
        }
        l
    }
}

pub(crate) unsafe fn close_state(thread: *mut lua_State) {
    unsafe {
        let g = (*thread).global;
        let l = (*g).mainthread;
        let block = (*g).alloc.0.cast::<Universe>();
        if (*g).complete {
            (*l).ci = &raw mut (*l).base_ci;
            (*l).errfunc = 0;
            lresume::protected(l, || crate::core::ldo::close_protected(l, 1, LUA_OK));
        }
        lgc::shutdown(l);
        let alloc = (*g).alloc;
        (*g).strings.close(alloc);
        #[cfg(feature = "c-api")]
        (*g).libraries.close(alloc);
        lua_State::free_stack(l);
        let (f, ud) = (alloc.f, alloc.ud);
        ptr::drop_in_place(block);
        f(ud, block.cast(), size_of::<Universe>(), 0);
    }
}

pub(crate) unsafe fn new_thread(l: *mut lua_State) -> *mut lua_State {
    unsafe {
        lua_State::check_gc(l);
        let g = (*l).global;
        let Some(block) = (*l).try_alloc(|s| {
            let p = s.allocator().new_block::<ThreadBlock>(LUA_TTHREAD);
            (!p.is_null()).then_some(p)
        }) else {
            crate::core::lapi::oom(&mut *l);
            return null_mut();
        };
        let t = &raw mut (*block).thread;
        lua_State::preinit(t, g);
        (*t).hookmask = (*l).hookmask;
        (*t).basehookcount = (*l).basehookcount;
        (*t).hookcount = (*t).basehookcount;
        (*t).hook = (*l).hook;
        let main = (*g)
            .mainthread
            .byte_sub(size_of::<usize>())
            .cast::<ThreadBlock>();
        (*block).extra = (*main).extra;
        let v = (*l).link(t.cast());
        (*l).push(v);
        if (*l).try_alloc(|_| lua_State::init_stack(t).ok()).is_none() {
            (*l).top.ptr = (*l).top.ptr.sub(1);
            crate::core::lapi::oom(&mut *l);
            return null_mut();
        }
        t
    }
}

impl lua_State {
    pub(crate) fn identity(&self) -> TValue {
        TValue {
            tt: LUA_TTHREAD | 64,
            value: crate::defs::lobject::Value {
                p: ptr::from_ref(self).cast_mut().cast(),
            },
        }
    }
    pub(crate) fn main_thread(&self) -> *mut Self {
        unsafe { (*self.global).mainthread }
    }
    pub(crate) fn status_code(&self) -> i32 {
        self.status.into()
    }
    pub(crate) fn running(&self) -> bool {
        self.ci != ptr::from_ref(&self.base_ci).cast_mut()
    }
    pub(crate) fn set_warning(&mut self, f: Option<lua_WarnFunction>, ud: *mut c_void) {
        unsafe {
            (*self.global).warnf = f;
            (*self.global).ud_warn = ud
        }
    }
    pub(crate) fn warning(&self) -> (Option<lua_WarnFunction>, *mut c_void) {
        unsafe { ((*self.global).warnf, (*self.global).ud_warn) }
    }
    pub(crate) fn panic_handler(&self) -> Option<lua_CFunction> {
        unsafe { (*self.global).panic }
    }
    pub(crate) fn set_panic(&mut self, f: Option<lua_CFunction>) -> Option<lua_CFunction> {
        unsafe { std::mem::replace(&mut (*self.global).panic, f) }
    }
    #[cfg(feature = "rust-api")]
    pub(crate) fn init_roots(&mut self) {
        unsafe { (*self.global).roots = Some(std::rc::Rc::default()) }
    }
    #[cfg(feature = "rust-api")]
    pub(crate) fn roots(&self) -> &std::rc::Rc<crate::rust_api::Roots> {
        unsafe { (*self.global).roots.as_ref().expect("native VM") }
    }
}
impl TValue {
    pub(crate) fn as_thread(self) -> Option<*mut lua_State> {
        (self.tt == (LUA_TTHREAD | 64)).then(|| unsafe { self.value.gc.cast() })
    }
}
#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_newthread(l: *mut lua_State) -> *mut lua_State {
    unsafe { new_thread(l) }
}
