use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

thread_local! {
    static COUNTS: Cell<Option<(usize, usize)>> = const { Cell::new(None) };
}
struct CountingAllocator;
fn record(size: usize) {
    let _ = COUNTS.try_with(|counts| {
        if let Some((calls, bytes)) = counts.get() {
            counts.set(Some((calls + 1, bytes + size)));
        }
    });
}
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record(layout.size());
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        record(layout.size());
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        record(size);
        unsafe { System.realloc(pointer, layout, size) }
    }
    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        unsafe { System.dealloc(pointer, layout) }
    }
}
#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;
fn measure<T>(work: impl FnOnce() -> T) -> (T, (usize, usize)) {
    COUNTS.with(|counts| counts.set(Some((0, 0))));
    let value = work();
    let counts = COUNTS.with(|counts| counts.replace(None).unwrap());
    (value, counts)
}

use potoo_lse_interpreter::constant_index_violations;
#[test]
fn editor_index_locations_do_not_allocate_per_access() {
    let mut source = String::from("10 TABLEAU T[2]\n");
    for line in 20..120 {
        source.push_str(&format!(
            "{line} AFFICHER {}\n",
            vec!["T[3]"; 20].join(", ")
        ));
    }
    let (violations, counts) = measure(|| constant_index_violations(&source));
    assert_eq!(violations.len(), 2000);
    eprintln!("LSE index inspection: {counts:?}");
    assert!(
        counts.0 < 28_500,
        "index inspection allocated {} times",
        counts.0
    );
}
