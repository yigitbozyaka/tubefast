use std::alloc::{GlobalAlloc, Layout, System};
use std::ptr::null_mut;

const MAPPED_FROM_BYTES: usize = 128 * 1024;
const PAGE_BYTES: usize = 16 * 1024;
const MAX_ALIGN: usize = 4096;

pub struct ReturnsLargeBlocks;

fn mapped(size: usize, align: usize) -> bool {
    size >= MAPPED_FROM_BYTES && align <= MAX_ALIGN
}

fn whole_pages(size: usize) -> usize {
    size.next_multiple_of(PAGE_BYTES)
}

unsafe fn map(size: usize) -> *mut u8 {
    let (access, kind) = (libc::PROT_READ | libc::PROT_WRITE, libc::MAP_PRIVATE | libc::MAP_ANON);
    let start = unsafe { libc::mmap(null_mut(), whole_pages(size), access, kind, -1, 0) };
    if start == libc::MAP_FAILED { null_mut() } else { start.cast() }
}

unsafe impl GlobalAlloc for ReturnsLargeBlocks {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if mapped(layout.size(), layout.align()) {
            unsafe { map(layout.size()) }
        } else {
            unsafe { System.alloc(layout) }
        }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if mapped(layout.size(), layout.align()) {
            unsafe { map(layout.size()) }
        } else {
            unsafe { System.alloc_zeroed(layout) }
        }
    }

    unsafe fn dealloc(&self, start: *mut u8, layout: Layout) {
        if mapped(layout.size(), layout.align()) {
            unsafe { libc::munmap(start.cast(), whole_pages(layout.size())) };
        } else {
            unsafe { System.dealloc(start, layout) }
        }
    }

    unsafe fn realloc(&self, start: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let was_mapped = mapped(layout.size(), layout.align());
        let stays_mapped = mapped(size, layout.align());
        if !was_mapped && !stays_mapped {
            return unsafe { System.realloc(start, layout, size) };
        }
        if was_mapped && stays_mapped && whole_pages(layout.size()) == whole_pages(size) {
            return start;
        }
        let resized = unsafe { self.alloc(Layout::from_size_align_unchecked(size, layout.align())) };
        if !resized.is_null() {
            unsafe {
                start.copy_to_nonoverlapping(resized, layout.size().min(size));
                self.dealloc(start, layout);
            }
        }
        resized
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn growing_and_shrinking_across_the_threshold_keeps_the_bytes() {
        let sizes = [
            1000,
            MAPPED_FROM_BYTES,
            MAPPED_FROM_BYTES + 1,
            5 * MAPPED_FROM_BYTES,
            MAPPED_FROM_BYTES - 1,
            10,
        ];
        unsafe {
            let mut layout = Layout::from_size_align(sizes[0], 8).unwrap();
            let mut start = ReturnsLargeBlocks.alloc(layout);
            for offset in 0..10 {
                start.add(offset).write(offset as u8);
            }
            for size in sizes {
                start = ReturnsLargeBlocks.realloc(start, layout, size);
                layout = Layout::from_size_align(size, 8).unwrap();
                start.add(size - 1).write(9);
                assert!((0..9).all(|offset| start.add(offset).read() == offset as u8));
            }
            ReturnsLargeBlocks.dealloc(start, layout);
        }
    }

    #[test]
    fn zeroed_large_blocks_are_zero_after_reuse() {
        let layout = Layout::from_size_align(3 * MAPPED_FROM_BYTES, 16).unwrap();
        unsafe {
            for _ in 0..3 {
                let start = ReturnsLargeBlocks.alloc_zeroed(layout);
                assert!((0..layout.size()).step_by(997).all(|offset| start.add(offset).read() == 0));
                start.write_bytes(7, layout.size());
                ReturnsLargeBlocks.dealloc(start, layout);
            }
        }
    }
}
