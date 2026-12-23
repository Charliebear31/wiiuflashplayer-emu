//! Small blocks from ready lists, in front of wasi-libc's dlmalloc. In AS1/2 games malloc and free were about a
//! sixth of the frame on the Wii U: nearly all of it small, short-lived strings and lists. A freed small block goes
//! on the list for its size and is handed out again as it is. Lists never give memory back (every game starts with
//! a fresh instance, so nothing carries over between games).
//! Single-threaded: a wasm instance without threads.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::UnsafeCell;
use std::ptr::null_mut;

const STEP: usize = 16; // block sizes, and their alignment
const CLASSES: usize = 32; // up to 512 bytes
const SLAB: usize = 16 * 1024;

struct Lists {
    free: [*mut u8; CLASSES], // each block holds the next one's address
    next: *mut u8,            // the unused part of the current slab
    left: usize,
}

struct SmallFirst(UnsafeCell<Lists>);

// SAFETY: only ever used from the instance's one thread.
unsafe impl Sync for SmallFirst {}

#[global_allocator]
static ALLOCATOR: SmallFirst = SmallFirst(UnsafeCell::new(Lists {
    free: [null_mut(); CLASSES],
    next: null_mut(),
    left: 0,
}));

/// The list a layout belongs to, if it is a small one.
#[inline]
fn class(size: usize, align: usize) -> Option<usize> {
    (size <= STEP * CLASSES && align <= STEP && size != 0).then(|| (size - 1) / STEP)
}

impl SmallFirst {
    #[inline]
    unsafe fn take(&self, class: usize) -> *mut u8 {
        let lists = unsafe { &mut *self.0.get() };
        let head = lists.free[class];
        if !head.is_null() {
            lists.free[class] = unsafe { *head.cast::<*mut u8>() };
            return head;
        }
        let bytes = (class + 1) * STEP;
        if lists.left < bytes {
            let slab = unsafe { System.alloc(Layout::from_size_align_unchecked(SLAB, STEP)) };
            if slab.is_null() {
                return slab;
            }
            lists.next = slab; // (what was left of the old slab is under one block of the largest size)
            lists.left = SLAB;
        }
        let block = lists.next;
        lists.next = unsafe { block.add(bytes) };
        lists.left -= bytes;
        block
    }

    #[inline]
    unsafe fn give(&self, class: usize, block: *mut u8) {
        let lists = unsafe { &mut *self.0.get() };
        unsafe { block.cast::<*mut u8>().write(lists.free[class]) };
        lists.free[class] = block;
    }
}

unsafe impl GlobalAlloc for SmallFirst {
    #[inline]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        match class(layout.size(), layout.align()) {
            Some(c) => unsafe { self.take(c) },
            None => unsafe { System.alloc(layout) },
        }
    }

    #[inline]
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        match class(layout.size(), layout.align()) {
            Some(c) => unsafe { self.give(c, ptr) },
            None => unsafe { System.dealloc(ptr, layout) },
        }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let old = class(layout.size(), layout.align());
        let new = class(new_size, layout.align());
        match (old, new) {
            (None, None) => unsafe { System.realloc(ptr, layout, new_size) },
            (Some(a), Some(b)) if a == b => ptr,
            _ => unsafe {
                let out = self.alloc(Layout::from_size_align_unchecked(new_size, layout.align()));
                if !out.is_null() {
                    std::ptr::copy_nonoverlapping(ptr, out, layout.size().min(new_size));
                    self.dealloc(ptr, layout);
                }
                out
            },
        }
    }
}
