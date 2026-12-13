//! Step-and-repeat copies allocate only what each copy owns (#3769,
//! gerber-3d-mcad-7 and -8): no throwaway clone of the original's shapes,
//! and the file name shared by every object of the file, not copied.
//!
//! The allocator counts per thread, so tests running beside this one on
//! other threads do not change the count.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use signex_gerber::{Image, ReadFile, read_file};

struct Counting;

thread_local! {
    static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
}

fn count_one() {
    ALLOCATIONS.try_with(|n| n.set(n.get() + 1)).ok();
}

// SAFETY: every call is passed straight to `System`, which upholds the
// `GlobalAlloc` contract; the thread-local counter never allocates.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count_one();
        // SAFETY: the caller's contract is forwarded unchanged.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        count_one();
        // SAFETY: the caller's contract is forwarded unchanged.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        count_one();
        // SAFETY: the caller's contract is forwarded unchanged.
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: the caller's contract is forwarded unchanged.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

fn allocations() -> usize {
    ALLOCATIONS.with(Cell::get)
}

/// One round flash stepped `copies` times along x. The two counts the
/// allocation test compares have the same number of digits, so only the
/// copies differ between its two reads.
fn stepped_flash(copies: u32) -> String {
    format!(
        "%TF.FileFunction,Copper,L1,Top*%\n%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,1*%\nD10*\n%SRX{copies}Y1I1.0J0*%\nX0Y0D03*\n%SR*%\nM02*\n"
    )
}

fn read(text: &str) -> Image {
    match read_file("panel.gbr", text.as_bytes()) {
        ReadFile::Image(image) => image,
        other => panic!("not an image: {other:?}"),
    }
}

/// Allocations made while reading `copies` copies, and the image.
fn counted_read(copies: u32) -> (usize, Image) {
    let text = stepped_flash(copies);
    let before = allocations();
    let image = read(&text);
    (allocations() - before, image)
}

#[test]
fn every_object_of_a_file_shares_one_file_name() {
    let image = read(&stepped_flash(3));
    assert_eq!(image.objects.len(), 3, "{:?}", image.problems);
    let first = image.objects[0].at.file.as_ptr();
    assert!(
        image
            .objects
            .iter()
            .all(|o| std::ptr::eq(o.at.file.as_ptr(), first)),
        "each object holds its own copy of the file name"
    );
}

#[test]
fn a_stepped_copy_allocates_only_its_own_shapes() {
    let (small, small_image) = counted_read(1000);
    let (large, large_image) = counted_read(3000);
    assert_eq!(
        small_image.objects.len(),
        1000,
        "{:?}",
        small_image.problems
    );
    assert_eq!(
        large_image.objects.len(),
        3000,
        "{:?}",
        large_image.problems
    );
    assert!(
        small_image.problems.is_empty(),
        "{:?}",
        small_image.problems
    );
    // Each copy owns one allocation, its list of shapes; the image's object
    // list grows by doubling, a handful more. 1.5 per copy leaves room for
    // that and fails a copy that clones anything it then throws away.
    let extra = large - small;
    assert!(
        extra * 2 <= 2000 * 3,
        "{extra} allocations for 2000 more copies"
    );
}
