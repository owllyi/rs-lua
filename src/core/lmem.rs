use crate::ffi::lua::lua_Alloc;
use std::ffi::c_void;
use std::ptr::null_mut;

// One control block per Lua universe. A coroutine, buffer, collector or
// pending frame can copy this handle, never a stale callback/ud pair.
pub(crate) struct AllocControl {
    pub f: lua_Alloc,
    pub ud: *mut c_void,
    pub live: usize,
    // The allocator handle is available even in raw table updates.
    pub(super) universe: std::cell::Cell<*mut super::lstate::SharedState>,
}
#[derive(Clone, Copy)]
pub(crate) struct Allocator(pub(super) *mut AllocControl);
impl std::ops::Deref for Allocator {
    type Target = AllocControl;
    #[inline]
    fn deref(&self) -> &AllocControl {
        unsafe { &*self.0 }
    }
}
impl Allocator {
    #[inline]
    pub fn bytes(self) -> usize {
        self.live
    }
    unsafe fn update(self, old: usize, new: usize) {
        unsafe {
            (*self.0).live = self.bytes() - old + new;
            #[cfg(feature = "vm-profile")]
            crate::profile::allocation(old, new);
        }
    }
    #[cfg(any(feature = "c-api", not(feature = "rust-api")))]
    pub unsafe fn install(self, f: lua_Alloc, ud: *mut c_void) {
        unsafe {
            (*self.0).f = f;
            (*self.0).ud = ud;
        }
    }
    pub unsafe fn object<T>(self, kind: u8, size: usize) -> *mut T {
        if size > isize::MAX as usize {
            return null_mut();
        }
        unsafe {
            let p = (self.f)(self.ud, null_mut(), (kind & 15) as usize, size);
            if !p.is_null() {
                self.update(0, size)
            }
            p.cast()
        }
    }
    /// The host allocator follows lua_Alloc, including malloc alignment and
    /// leaving the original block valid on a failed grow.
    pub unsafe fn new_block<T>(self, kind: u8) -> *mut T {
        unsafe { self.object(kind, size_of::<T>()) }
    }
    pub unsafe fn resize<T>(self, p: *mut T, old: usize, new: usize) -> *mut T {
        let Some(bytes) = new
            .checked_mul(size_of::<T>())
            .filter(|&n| n <= isize::MAX as usize)
        else {
            return null_mut();
        };
        let old = old * size_of::<T>();
        // Account frees before calling the host, including the final release
        // of the main block which also contains the accounting word.
        unsafe {
            if bytes == 0 {
                self.update(old, 0)
            }
            let out = (self.f)(self.ud, p.cast(), old, bytes);
            if bytes != 0 && !out.is_null() {
                self.update(old, bytes)
            }
            out.cast()
        }
    }
}

/// Fixed-size, host-allocated storage owned by one GC object. The owner
/// releases it from its sweep routine, including partially built prototypes.
pub(crate) struct Vector<T> {
    p: std::ptr::NonNull<T>,
    len: usize,
}
impl<T> Default for Vector<T> {
    fn default() -> Self {
        Self {
            p: std::ptr::NonNull::dangling(),
            len: 0,
        }
    }
}
impl<T: Copy> Vector<T> {
    pub fn allocate(alloc: Allocator, n: usize, init: T) -> Option<Self> {
        if n == 0 {
            return Some(Self::default());
        }
        let p = std::ptr::NonNull::new(unsafe { alloc.resize::<T>(null_mut(), 0, n) })?;
        for i in 0..n {
            unsafe { p.as_ptr().add(i).write(init) }
        }
        Some(Self { p, len: n })
    }
    pub fn copy_from(alloc: Allocator, items: &[T]) -> Option<Self> {
        if items.is_empty() {
            return Some(Self::default());
        }
        let p = std::ptr::NonNull::new(unsafe { alloc.resize::<T>(null_mut(), 0, items.len()) })?;
        unsafe {
            p.as_ptr()
                .copy_from_nonoverlapping(items.as_ptr(), items.len())
        }
        Some(Self {
            p,
            len: items.len(),
        })
    }
    pub fn release(&mut self, alloc: Allocator) {
        if self.len > 0 {
            unsafe { alloc.resize(self.p.as_ptr(), self.len, 0) };
            *self = Self::default();
        }
    }
}
impl<T> std::ops::Deref for Vector<T> {
    type Target = [T];
    fn deref(&self) -> &[T] {
        unsafe { std::slice::from_raw_parts(self.p.as_ptr(), self.len) }
    }
}
impl<T> std::ops::DerefMut for Vector<T> {
    fn deref_mut(&mut self) -> &mut [T] {
        unsafe { std::slice::from_raw_parts_mut(self.p.as_ptr(), self.len) }
    }
}

/// Runtime prototype counts fit in u32. Keep the bounds next to their
/// typed pointers and load fields by value (never reference a packed
/// pointer). T itself lives in a separate, naturally aligned allocation.
#[repr(C, packed(4))]
pub(crate) struct ProtoVector<T> {
    p: std::ptr::NonNull<T>,
    len: u32,
}

impl<T> Default for ProtoVector<T> {
    fn default() -> Self {
        Self {
            p: std::ptr::NonNull::dangling(),
            len: 0,
        }
    }
}
impl<T: Copy> ProtoVector<T> {
    pub(super) fn allocate(alloc: Allocator, n: usize, init: T) -> Option<Self> {
        let len = u32::try_from(n).ok()?;
        Some(Self {
            p: Vector::allocate(alloc, n, init)?.p,
            len,
        })
    }
    pub(super) fn copy_from(alloc: Allocator, items: &[T]) -> Option<Self> {
        let len = u32::try_from(items.len()).ok()?;
        Some(Self {
            p: Vector::copy_from(alloc, items)?.p,
            len,
        })
    }
    /// Commit the final size of a compiler-owned vector. A refusal
    /// leaves both the address and the initialized length intact for GC.
    pub(super) fn trim(&mut self, alloc: Allocator, n: usize) -> Option<()> {
        let old = self.len as usize;
        if old == n {
            return Some(());
        }
        if n > old {
            return None;
        }
        if n == 0 {
            self.release(alloc);
            return Some(());
        }
        // SAFETY: this is an owned block, and n is a nonempty prefix.
        let p = unsafe { alloc.resize(self.p.as_ptr(), old, n) };
        self.p = std::ptr::NonNull::new(p)?;
        self.len = n as u32;
        Some(())
    }
    pub(super) fn release(&mut self, alloc: Allocator) {
        let mut owned = Vector {
            p: self.p,
            len: self.len as usize,
        };
        *self = Self::default();
        owned.release(alloc);
    }
}
impl<T> std::ops::Deref for ProtoVector<T> {
    type Target = [T];
    #[inline]
    fn deref(&self) -> &[T] {
        // SAFETY: all constructors check len and keep p aligned for T.
        unsafe { std::slice::from_raw_parts(self.p.as_ptr(), self.len as usize) }
    }
}
impl<T> std::ops::DerefMut for ProtoVector<T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut [T] {
        // SAFETY: this unique borrow cannot be formed for fixed ProtoSlice.
        unsafe { std::slice::from_raw_parts_mut(self.p.as_ptr(), self.len as usize) }
    }
}

/// A prototype owns all three code and line buffers or borrows all three
/// (PF_FIXED). This wrapper never lends mutable access to host-owned ROM.
#[repr(transparent)]
pub(crate) struct ProtoSlice<T>(ProtoVector<T>);

impl<T> Default for ProtoSlice<T> {
    fn default() -> Self {
        Self(ProtoVector::default())
    }
}

impl<T> From<ProtoVector<T>> for ProtoSlice<T> {
    fn from(items: ProtoVector<T>) -> Self {
        Self(items)
    }
}

impl<T> std::ops::Deref for ProtoSlice<T> {
    type Target = [T];
    #[inline]
    fn deref(&self) -> &[T] {
        &self.0
    }
}

impl<T: Copy> ProtoSlice<T> {
    /// The host keeps the data immutable and live while the prototype exists.
    pub(super) unsafe fn fixed(items: &[T]) -> Option<Self> {
        Some(Self(ProtoVector {
            p: std::ptr::NonNull::from(items).cast(),
            len: u32::try_from(items.len()).ok()?,
        }))
    }
    /// Only for an owned prototype created by the text compiler.
    pub(super) unsafe fn trim_owned(&mut self, alloc: Allocator, n: usize) -> Option<()> {
        self.0.trim(alloc, n)
    }
    /// Only for a non-fixed prototype, including partially built ones.
    pub(super) unsafe fn release_owned(&mut self, alloc: Allocator) {
        self.0.release(alloc)
    }
}
