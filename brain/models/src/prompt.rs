//! A conversation in the shapes the services want it.

use std::rc::Rc;

use dardo_kernel::{Frame, Message, Role};

/// The instructions: every system message.
pub fn system(messages: &[Message]) -> String {
    joined(
        messages
            .iter()
            .filter(|m| m.role == Role::System)
            .map(|m| m.content.as_str()),
    )
}

/// What was said, for a service that takes the instructions apart.
pub fn said(messages: &[Message]) -> impl Iterator<Item = &Message> {
    messages.iter().filter(|m| m.role != Role::System)
}

/// Each message as `write` makes it from its role, its text and its images.
pub fn written<'a, M>(
    messages: impl IntoIterator<Item = &'a Message>,
    write: impl Fn(Role, &'a str, &'a [Rc<Frame>]) -> M,
) -> Vec<M> {
    let messages = messages.into_iter();
    messages.map(|m| write(m.role, &m.content, &m.images)).collect()
}

/// The images of all of them, the oldest first.
pub fn images(messages: &[Message]) -> impl Iterator<Item = &Rc<Frame>> {
    messages.iter().flat_map(|m| &m.images)
}

/// Messages as text, each under its role, for a program that takes one user
/// message at a time and keeps nothing between requests.
pub fn transcript<'a>(messages: impl IntoIterator<Item = &'a Message>) -> String {
    joined(
        messages
            .into_iter()
            .map(|m| format!("[{}]\n{}", m.role.as_str(), m.content)),
    )
}

fn joined(parts: impl Iterator<Item = impl AsRef<str>>) -> String {
    let mut out = String::new();
    for part in parts.filter(|p| !p.as_ref().is_empty()) {
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        out.push_str(part.as_ref());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::frame;
    use Role::*;

    #[test]
    fn every_message_of_the_system_is_an_instruction_and_none_was_said() {
        let messages =
            [(System, "a"), (User, "b"), (System, ""), (System, "c")].map(|(role, text)| Message::new(role, text));
        assert_eq!(system(&messages), "a\n\nc");
        let said: Vec<&str> = said(&messages).map(|m| m.content.as_str()).collect();
        assert_eq!(said, ["b"]);
    }

    #[test]
    fn each_message_goes_with_its_own_images() {
        let [one, two, three] = [(); 3].map(|()| frame(1, 1));
        let messages = [
            Message::new(User, "a").showing(std::slice::from_ref(&one)),
            Message::new(Assistant, "b"),
            Message::new(User, "c").showing(&[two.clone(), three.clone()]),
        ];
        let written = written(&messages, |role, text, images| {
            format!("{} {text} {}", role.as_str(), images.len())
        });
        assert_eq!(written, ["user a 1", "assistant b 0", "user c 2"]);
        let all: Vec<_> = images(&messages).collect();
        let is_same = |(image, other)| Rc::ptr_eq(image, other);
        assert!(all.len() == 3 && all.into_iter().zip([&one, &two, &three]).all(is_same));
    }
}
