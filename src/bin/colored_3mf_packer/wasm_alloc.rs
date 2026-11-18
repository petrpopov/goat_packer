//! The WASM build's allocator. wasi-libc's malloc broke under concurrent allocation from several
//! threads (out-of-bounds traps in Node and the browsers, 2026-11-18), so the target's `malloc`
//! runs behind one spin lock (`Locked`). That lock alone made 8 threads slower than 2 (U1: 95 vs
//! 66 s), so `Cached` puts a per-thread cache of small blocks in front of it (tcache-like):
//! blocks up to `MAX_CLASS` bytes are taken from and given back to the calling thread's free
//! lists without the lock; the lock is taken once per batch refill or flush. A block freed on
//! another thread joins that thread's list: there is one heap. Measured with it, `+simd128`:
//! U1 at 8 threads 22.0 s in Node against 25.5 s with 4 KiB classes and 94.5 s with the lock alone.
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};

const MIN_SHIFT: u32 = 4; // 16 bytes
const MAX_SHIFT: u32 = 16; // 64 KiB
const MAX_CLASS: usize = 1 << MAX_SHIFT;
const CLASSES: usize = (MAX_SHIFT - MIN_SHIFT + 1) as usize;
const BLOCK_ALIGN: usize = 16;
/// Bytes per class a thread keeps before it hands half of them back (at least `MIN_CAP` blocks).
const LIST_BYTES: usize = 1 << 20;
const MIN_CAP: usize = 8;
const REFILL_BYTES: usize = 64 << 10;

fn list_cap(class: usize) -> usize {
    (LIST_BYTES >> (class as u32 + MIN_SHIFT)).max(MIN_CAP)
}

fn refill(class: usize) -> usize {
    (REFILL_BYTES >> (class as u32 + MIN_SHIFT)).clamp(1, 32)
}

struct Locked(AtomicBool);

impl Locked {
    const fn new() -> Self {
        Self(AtomicBool::new(false))
    }

    fn lock(&self) {
        while self
            .0
            .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            std::hint::spin_loop();
        }
    }

    fn unlock(&self) {
        self.0.store(false, Ordering::Release);
    }
}

unsafe impl GlobalAlloc for Locked {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        self.lock();
        let ptr = unsafe { System.alloc(layout) };
        self.unlock();
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        self.lock();
        unsafe { System.dealloc(ptr, layout) };
        self.unlock();
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        self.lock();
        let out = unsafe { System.realloc(ptr, layout, new_size) };
        self.unlock();
        out
    }
}

thread_local! {
    static HEADS: [Cell<*mut u8>; CLASSES] = const { [const { Cell::new(ptr::null_mut()) }; CLASSES] };
    static COUNTS: [Cell<usize>; CLASSES] = const { [const { Cell::new(0) }; CLASSES] };
}

pub struct Cached {
    global: Locked,
}

impl Cached {
    pub const fn new() -> Self {
        Self {
            global: Locked::new(),
        }
    }

    /// The size class of a layout the cache serves, `None` for large or over-aligned ones.
    fn class(layout: Layout) -> Option<usize> {
        if layout.size() > MAX_CLASS || layout.align() > BLOCK_ALIGN {
            return None;
        }
        let size = layout.size().max(1 << MIN_SHIFT).next_power_of_two();
        Some((size.trailing_zeros() - MIN_SHIFT) as usize)
    }

    fn block_layout(class: usize) -> Layout {
        // Safe: power-of-two size >= 16, alignment 16.
        unsafe { Layout::from_size_align_unchecked(1 << (class as u32 + MIN_SHIFT), BLOCK_ALIGN) }
    }

    unsafe fn pop(head: &Cell<*mut u8>, count: &Cell<usize>) -> *mut u8 {
        let block = head.get();
        head.set(unsafe { *(block as *mut *mut u8) });
        count.set(count.get() - 1);
        block
    }

    unsafe fn push(head: &Cell<*mut u8>, count: &Cell<usize>, block: *mut u8) {
        unsafe { *(block as *mut *mut u8) = head.get() };
        head.set(block);
        count.set(count.get() + 1);
    }
}

unsafe impl GlobalAlloc for Cached {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let Some(class) = Self::class(layout) else {
            return unsafe { self.global.alloc(layout) };
        };
        HEADS.with(|heads| {
            COUNTS.with(|counts| {
                let (head, count) = (&heads[class], &counts[class]);
                if head.get().is_null() {
                    let block_layout = Self::block_layout(class);
                    self.global.lock();
                    for _ in 0..refill(class) {
                        let block = unsafe { System.alloc(block_layout) };
                        if block.is_null() {
                            break;
                        }
                        unsafe { Self::push(head, count, block) };
                    }
                    self.global.unlock();
                    if head.get().is_null() {
                        return ptr::null_mut();
                    }
                }
                unsafe { Self::pop(head, count) }
            })
        })
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        let Some(class) = Self::class(layout) else {
            return unsafe { self.global.dealloc(ptr, layout) };
        };
        HEADS.with(|heads| {
            COUNTS.with(|counts| {
                let (head, count) = (&heads[class], &counts[class]);
                unsafe { Self::push(head, count, ptr) };
                if count.get() > list_cap(class) {
                    let block_layout = Self::block_layout(class);
                    self.global.lock();
                    while count.get() > list_cap(class) / 2 {
                        let block = unsafe { Self::pop(head, count) };
                        unsafe { System.dealloc(block, block_layout) };
                    }
                    self.global.unlock();
                }
            })
        })
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let new_layout = unsafe { Layout::from_size_align_unchecked(new_size, layout.align()) };
        match (Self::class(layout), Self::class(new_layout)) {
            (Some(old), Some(new)) if old == new => ptr,
            (None, None) => unsafe { self.global.realloc(ptr, layout, new_size) },
            _ => {
                let out = unsafe { self.alloc(new_layout) };
                if !out.is_null() {
                    unsafe { ptr::copy_nonoverlapping(ptr, out, layout.size().min(new_size)) };
                    unsafe { self.dealloc(ptr, layout) };
                }
                out
            }
        }
    }
}
