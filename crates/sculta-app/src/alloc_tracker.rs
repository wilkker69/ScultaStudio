use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicU64, Ordering};

pub struct CountingAllocator;

static FRAME_ALLOC_COUNT: AtomicU64 = AtomicU64::new(0);
static FRAME_ALLOC_BYTES: AtomicU64 = AtomicU64::new(0);

unsafe impl GlobalAlloc for CountingAllocator {
    #[inline]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        FRAME_ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        FRAME_ALLOC_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
        System.alloc(layout)
    }

    #[inline]
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        System.dealloc(ptr, layout)
    }

    #[inline]
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        FRAME_ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        FRAME_ALLOC_BYTES.fetch_add(new_size as u64, Ordering::Relaxed);
        System.realloc(ptr, layout, new_size)
    }
}

pub fn reset_and_take_frame_allocs() -> (u64, u64) {
    let c = FRAME_ALLOC_COUNT.swap(0, Ordering::Relaxed);
    let b = FRAME_ALLOC_BYTES.swap(0, Ordering::Relaxed);
    (c, b)
}
