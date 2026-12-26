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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_as_it_was_left_goes_back() {
        assert_eq!(due("", "Dear Ana", "Dear Ana"), Due::Put);
        assert_eq!(due("", "Dear Ana", "Dear Ana, hello"), Due::Theirs);
        assert_eq!(due("", "Dear Ana", ""), Due::Already);
        assert_eq!(due("Dear Ana", "Dear Ana", "Dear Ana"), Due::Already);
    }
}
