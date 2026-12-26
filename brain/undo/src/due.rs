//! Whether a thing is still as it was left. Only then it is put back: what the
//! user has changed since is theirs.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Due {
    /// It is as it was before.
    Already,
    /// It is as it was left, so it goes back.
    Put,
    /// It is neither: somebody has changed it since.
    Theirs,
}

pub fn due<T: PartialEq + ?Sized>(before: &T, as_left: &T, now: &T) -> Due {
    match now {
        now if now == before => Due::Already,
        now if now == as_left => Due::Put,
        _ => Due::Theirs,
    }
}
