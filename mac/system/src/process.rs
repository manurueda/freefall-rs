//! One run of a program.

#[cfg(target_os = "macos")]
mod this_mac;

/// A process id alone can come back as another program once the first one
/// has ended; together with the moment it started it cannot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Process {
    pub pid: i32,
    /// Microseconds of the wall clock.
    pub started: u64,
}
