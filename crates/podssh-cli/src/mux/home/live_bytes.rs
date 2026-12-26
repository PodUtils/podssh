//! The bytes that this process holds, in a build for tests alone: what a
//! resting connection keeps is told apart from what the allocator keeps. With
//! `PODSSH_TEST_LIVE_BYTES` each large piece is kept with the place that
//! asked for it.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;

struct Counting;

#[global_allocator]
static COUNTING: Counting = Counting;

static LIVE: AtomicUsize = AtomicUsize::new(0);
static PLACES: AtomicBool = AtomicBool::new(false);
static LARGE: Mutex<Option<HashMap<usize, (usize, String)>>> = Mutex::new(None);
/// From this size on a piece is large.
const FROM: usize = 32 * 1024;

thread_local! {
    /// The note of a piece makes pieces of its own.
    static INSIDE: Cell<bool> = const { Cell::new(false) };
}

fn noted(act: impl FnOnce(&mut HashMap<usize, (usize, String)>)) {
    if INSIDE.try_with(|inside| inside.replace(true)) != Ok(false) {
        return;
    }
    act(LARGE.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default());
    let _ = INSIDE.try_with(|inside| inside.set(false));
}

fn came(at: *mut u8, size: usize) {
    LIVE.fetch_add(size, Ordering::Relaxed);
    if size >= FROM && PLACES.load(Ordering::Relaxed) {
        noted(|all| {
            all.insert(at as usize, (size, std::backtrace::Backtrace::force_capture().to_string()));
        });
    }
}

fn went(at: *mut u8, size: usize) {
    LIVE.fetch_sub(size, Ordering::Relaxed);
    if size >= FROM && PLACES.load(Ordering::Relaxed) {
        noted(|all| {
            all.remove(&(at as usize));
        });
    }
}

// SAFETY: each call goes to the system's allocator as it came.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let at = unsafe { System.alloc(layout) };
        came(at, layout.size());
        at
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        went(at, layout.size());
        unsafe { System.dealloc(at, layout) };
    }

    unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        went(at, layout.size());
        let at = unsafe { System.realloc(at, layout, size) };
        came(at, size);
        at
    }
}

/// Keep the place of each large piece from now on, where the variable asks.
pub fn start() {
    PLACES.store(std::env::var_os(super::names_tests::LIVE_BYTES).is_some(), Ordering::Relaxed);
}

pub fn live() -> usize {
    LIVE.load(Ordering::Relaxed)
}

/// The large pieces by the place that asked for them: how many, the bytes,
/// and the calls of podssh and of its libraries.
pub fn large() -> Vec<(usize, usize, String)> {
    let mut by: HashMap<String, (usize, usize)> = HashMap::new();
    noted(|all| {
        for (size, place) in all.values() {
            let calls = place.lines().map(str::trim).filter(|l| !l.starts_with("at "));
            let ours = calls.filter(|l| ["russh", "podssh", "tokio", "bytes", "pod_"].iter().any(|w| l.contains(w)));
            let ours: Vec<&str> = ours.filter(|l| !l.contains("live_bytes")).take(9).collect();
            let sum = by.entry(ours.join(" < ")).or_default();
            (sum.0, sum.1) = (sum.0 + 1, sum.1 + size);
        }
    });
    let mut all: Vec<_> = by.into_iter().map(|(place, (n, bytes))| (n, bytes, place)).collect();
    all.sort_by_key(|(_, bytes, _)| std::cmp::Reverse(*bytes));
    all
}
