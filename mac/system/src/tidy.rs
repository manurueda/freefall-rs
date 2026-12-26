//! What macOS makes for whoever asks it something stays until somebody throws it
//! away. The main thread does that by itself, and a thread of ours never does.

/// Does the work, and then throws away what the system left behind in it.
#[cfg(target_os = "macos")]
pub fn tidy_after<T>(work: impl FnOnce() -> T) -> T {
    objc2::rc::autoreleasepool(|_| work())
}

/// No other system leaves anything behind.
#[cfg(not(target_os = "macos"))]
pub fn tidy_after<T>(work: impl FnOnce() -> T) -> T {
    work()
}
