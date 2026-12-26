//! Measure what opening editors costs: time and heap memory.
//! usage: editor_load DICTIONARY_DIR USER_DATA_DIR_COPY [COUNT] [--trace]
//! Opens COUNT (default 3) editors the way an input method host does, keeps them alive, and
//! prints the time and the heap growth of each. The first one loads the dictionaries; later
//! ones share them. USER_DATA_DIR_COPY must be a copy: user files may be created in it.
use std::{
    alloc::{GlobalAlloc, Layout, System},
    env,
    error::Error,
    sync::atomic::{AtomicUsize, Ordering},
    time::Instant,
};

use chewing::editor::Editor;

struct Counting;
static LIVE: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        LIVE.fetch_add(layout.size(), Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        LIVE.fetch_add(new_size, Ordering::Relaxed);
        LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOC: Counting = Counting;

/// `--trace`: print the library's log lines with the time since the previous one.
struct Trace(std::sync::Mutex<Instant>);
impl log::Log for Trace {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, r: &log::Record) {
        let mut last = self.0.lock().unwrap();
        eprintln!("  +{:7.3} ms {}", last.elapsed().as_secs_f64() * 1000.0, r.args());
        *last = Instant::now();
    }
    fn flush(&self) {}
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args: Vec<String> = env::args().collect();
    if let Some(pos) = args.iter().position(|a| a == "--trace") {
        args.remove(pos);
        let trace: &'static Trace = Box::leak(Box::new(Trace(std::sync::Mutex::new(Instant::now()))));
        let _ = log::set_logger(trace).map(|()| log::set_max_level(log::LevelFilter::Debug));
    }
    if args.len() < 3 {
        return Err("usage: editor_load DICTIONARY_DIR USER_DATA_DIR_COPY [COUNT]".into());
    }
    let count: usize = args.get(3).map(|n| n.parse()).transpose()?.unwrap_or(3);
    let mut editors = Vec::new();
    for i in 1..=count {
        let before = LIVE.load(Ordering::Relaxed);
        let start = Instant::now();
        let editor = Editor::chewing(Some(args[1].clone()), Some(args[2].clone()))?;
        let elapsed = start.elapsed();
        let grown = LIVE.load(Ordering::Relaxed).saturating_sub(before);
        println!(
            "editor {i}: {:.2} ms, heap +{:.2} MB",
            elapsed.as_secs_f64() * 1000.0,
            grown as f64 / 1048576.0
        );
        editors.push(editor);
    }
    println!(
        "total heap with {count} editors alive: {:.2} MB",
        LIVE.load(Ordering::Relaxed) as f64 / 1048576.0
    );
    Ok(())
}
