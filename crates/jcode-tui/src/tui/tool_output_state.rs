//! Runtime toggle for expanded tool output.
//!
//! Droid renders tool results as "first N lines, then `... M more, Ctrl+O to
//! view`". The toggle is process-wide UI state rather than config: it only
//! changes how the transcript is drawn, and toggling it must invalidate the
//! message cache so the next frame re-renders.
use std::sync::atomic::{AtomicBool, Ordering};

static EXPANDED: AtomicBool = AtomicBool::new(false);

/// True when every tool result is drawn in full.
pub fn expanded() -> bool {
    EXPANDED.load(Ordering::Relaxed)
}

/// Flip the mode and return the new value. Callers clear the message cache.
pub fn toggle() -> bool {
    let next = !expanded();
    EXPANDED.store(next, Ordering::Relaxed);
    next
}
