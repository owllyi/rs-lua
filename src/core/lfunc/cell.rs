// Lua 5.5.1 lobject.h UpVal and lfunc.c open-list operations.
// The internal closed slot uses StackValue layout to avoid overlaying a
// TValue reference on stack storage with live close-chain metadata.
use super::{GCObject, TValue};
use crate::core::lstate::{StkId, StkIdRel};
use crate::defs::lobject::StackValue;
use std::mem::ManuallyDrop;

#[repr(C)]
#[derive(Clone, Copy)]
struct Links {
    next: *mut UpVal,
    previous: *mut *mut UpVal,
}

#[repr(C)]
union Storage {
    open: Links,
    closed: ManuallyDrop<StackValue>,
}

#[repr(C)]
pub(crate) struct UpVal {
    gc: GCObject,
    location: StkIdRel,
    storage: Storage,
}

impl UpVal {
    /// Final address of a live cell. Not valid during a stack relocation.
    #[inline]
    pub(in crate::core) unsafe fn is_open(p: *const Self) -> bool {
        unsafe { (*p).location.ptr.cast_const() != (&raw const (*p).storage).cast::<StackValue>() }
    }

    /// The cell and its owning stack are rooted. No stack or GC mutation.
    #[inline]
    pub(in crate::core) unsafe fn read(p: *const Self) -> TValue {
        unsafe { (*(*p).location.ptr).get() }
    }

    /// Caller owns the slot exclusively and must apply the write barrier
    /// before the next collection or reentrant action.
    #[inline]
    pub(in crate::core) unsafe fn set(p: *mut Self, v: TValue) {
        unsafe { (*(*p).location.ptr).set(v) }
    }

    /// 'head' points into a live thread and all open slots belong to that
    /// same stack. Re-run after any allocation before using a vacant link.
    pub(in crate::core) unsafe fn find(
        mut head: *mut *mut Self,
        slot: StkId,
    ) -> Result<*mut Self, *mut *mut Self> {
        unsafe {
            loop {
                let node = *head;
                if node.is_null() || (*node).location.ptr < slot {
                    return Err(head);
                }
                if (*node).location.ptr == slot {
                    return Ok(node);
                }
                head = &raw mut (*node).storage.open.next;
            }
        }
    }

    /// New stationary allocation with header initialized. 'link' is the
    /// current vacant insertion point. Publish twups before any safepoint.
    pub(in crate::core) unsafe fn insert(p: *mut Self, link: *mut *mut Self, slot: StkId) {
        unsafe {
            let next = *link;
            (*p).location = StkIdRel { ptr: slot };
            (*p).storage = Storage {
                open: Links {
                    next,
                    previous: link,
                },
            };
            if !next.is_null() {
                (*next).storage.open.previous = &raw mut (*p).storage.open.next;
            }
            *link = p;
        }
    }

    /// Called only for a linked open cell. Without a safepoint, the caller
    /// must either destroy the cell or install its closed representation.
    pub(in crate::core) unsafe fn unlink(p: *mut Self) {
        unsafe {
            let links = (*p).storage.open;
            *links.previous = links.next;
            if !links.next.is_null() {
                (*links.next).storage.open.previous = links.previous;
            }
        }
    }

    /// Stable address; initialized GC header. The open list cannot refer
    /// to this node. Never move the object after installing its self link.
    pub(in crate::core) unsafe fn init_closed(p: *mut Self, v: TValue) {
        let mut slot = StackValue::EMPTY;
        slot.set(v);
        unsafe {
            (*p).storage = Storage {
                closed: ManuallyDrop::new(slot),
            };
            (*p).location = StkIdRel {
                ptr: (&raw mut (*p).storage).cast::<StackValue>(),
            };
        }
    }

    /// Open cell in the live list. Non-white cells require blackening
    /// and a barrier with the returned value before leaving this operation.
    pub(in crate::core) unsafe fn close(p: *mut Self) -> TValue {
        unsafe {
            let v = Self::read(p);
            Self::unlink(p);
            Self::init_closed(p, v);
            v
        }
    }

    /// All entries belong to this stack; no callbacks or list mutations
    /// during either pass. Closed cells are never in this list.
    pub(in crate::core) unsafe fn relocate<const SAVE: bool>(mut p: *mut Self, base: StkId) {
        unsafe {
            while !p.is_null() {
                if SAVE {
                    (*p).location.save(base);
                } else {
                    (*p).location.restore(base);
                }
                p = (*p).storage.open.next;
            }
        }
    }
}

#[cfg(target_pointer_width = "64")]
const _: () = {
    assert!(size_of::<UpVal>() == 40);
    assert!(std::mem::offset_of!(UpVal, location) == 16);
    assert!(std::mem::offset_of!(UpVal, storage) == 24);
};

impl UpVal {
    // The list is sorted by decreasing slot address. Read the location
    // only after relocation has rebound every open cell.
    #[inline]
    pub(in crate::core) unsafe fn highest(head: *mut Self) -> usize {
        if head.is_null() {
            0
        } else {
            unsafe { (*head).location.ptr.addr() }
        }
    }

    /// The head is either null or the highest initialized captured slot.
    pub(in crate::core) unsafe fn fits(head: *mut Self, end: StkId) -> bool {
        head.is_null() || unsafe { (*head).location.ptr < end }
    }
}
impl UpVal {
    /// Only valid while traversing a linked, open cell without reentry.
    pub(in crate::core) unsafe fn next_open(p: *mut Self) -> *mut Self {
        unsafe { (*p).storage.open.next }
    }
}

#[cfg(feature = "stack-probe")]
impl UpVal {
    pub(in crate::core) unsafe fn inspect_open(
        p: *mut Self,
        link: *const *mut Self,
    ) -> Option<StkId> {
        unsafe {
            if !Self::is_open(p) || !std::ptr::eq((*p).storage.open.previous, link) {
                return None;
            }
            Some((*p).location.ptr)
        }
    }
    pub(in crate::core) unsafe fn next_link(p: *mut Self) -> *const *mut Self {
        unsafe { &raw const (*p).storage.open.next }
    }
}
