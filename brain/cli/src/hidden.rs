//! A line that the user types and nobody sees: a key.

use std::io::{self, BufRead, IsTerminal, Read, Write};

/// So much is read of what comes through a pipe. A key has some hundred letters.
const LONGEST: u64 = 8192;

const CTRL_C: char = '\u{3}';
const CTRL_D: char = '\u{4}';
const CTRL_U: char = '\u{15}';
const BACKSPACE: [char; 2] = ['\u{8}', '\u{7f}'];

/// What they typed after `prompt`, or the first line of what another program says.
/// `None`: they gave up.
pub fn line(prompt: &str) -> io::Result<Option<String>> {
    let stdin = io::stdin();
    if !stdin.is_terminal() {
        let mut line = String::new();
        stdin.lock().take(LONGEST).read_line(&mut line)?;
        return Ok(Some(line));
    }
    let mut keys = keyboard::open()?;
    let mut screen = io::stderr();
    let _ = write!(screen, "{prompt} ").and_then(|()| screen.flush());
    let line = typed(|| keys.letter());
    let _ = writeln!(screen);
    line
}

/// `next`: the next letter; `None`: there will be no more.
fn typed(mut next: impl FnMut() -> io::Result<Option<char>>) -> io::Result<Option<String>> {
    let mut line = String::new();
    loop {
        match next()? {
            None | Some('\r' | '\n') => return Ok(Some(line)),
            Some(CTRL_C) => return Ok(None),
            Some(CTRL_D) if line.is_empty() => return Ok(None),
            Some(CTRL_U) => line.clear(),
            Some(letter) if BACKSPACE.contains(&letter) => {
                line.pop();
            }
            Some(letter) => line.push(letter),
        }
    }
}

#[cfg(unix)]
mod keyboard {
    use std::mem::MaybeUninit;

    use super::*;

    /// As long as it lives, the terminal shows nothing that is typed.
    pub struct Keyboard {
        before: libc::termios,
    }

    pub fn open() -> io::Result<Keyboard> {
        let mut now = MaybeUninit::uninit();
        // SAFETY: it writes them there, or says that it did not.
        let before: libc::termios = unsafe {
            if libc::tcgetattr(libc::STDIN_FILENO, now.as_mut_ptr()) != 0 {
                return Err(io::Error::last_os_error());
            }
            now.assume_init()
        };
        let mut hidden = before;
        // Letter by letter: macOS cuts a line at 1024 of them. And Ctrl-C is a letter,
        // for after a signal nobody would let the terminal show anything again.
        hidden.c_lflag &= !(libc::ECHO | libc::ICANON | libc::ISIG);
        hidden.c_cc[libc::VMIN] = 1;
        hidden.c_cc[libc::VTIME] = 0;
        set(&hidden)?;
        Ok(Keyboard { before })
    }

    /// What was typed and not read is gone: nobody else gets it.
    fn set(settings: &libc::termios) -> io::Result<()> {
        // SAFETY: they are whole, and it only reads them.
        match unsafe { libc::tcsetattr(libc::STDIN_FILENO, libc::TCSAFLUSH, settings) } {
            0 => Ok(()),
            _ => Err(io::Error::last_os_error()),
        }
    }

    impl Keyboard {
        /// A key has none of more than one byte.
        pub fn letter(&mut self) -> io::Result<Option<char>> {
            let byte = io::stdin().lock().bytes().next().transpose()?;
            Ok(byte.map(char::from))
        }
    }

    impl Drop for Keyboard {
        fn drop(&mut self) {
            let _ = set(&self.before);
        }
    }
}

#[cfg(windows)]
mod keyboard {
    use std::io::ErrorKind;

    use super::*;

    unsafe extern "C" {
        /// The next key of the console, which does not show it. Ctrl-C is one, too.
        safe fn _getwch() -> u16;
    }

    pub struct Keyboard;

    pub fn open() -> io::Result<Keyboard> {
        // SAFETY: it only looks at the number.
        if unsafe { libc::isatty(0) } == 0 {
            // Such as Git Bash, whose keys come through a pipe.
            let why = "this window cannot hide what you type: use PowerShell or the Command Prompt for this";
            return Err(io::Error::new(ErrorKind::Unsupported, why));
        }
        Ok(Keyboard)
    }

    impl Keyboard {
        pub fn letter(&mut self) -> io::Result<Option<char>> {
            loop {
                match _getwch() {
                    // An arrow or F1: which one comes next.
                    0 | 0xE0 => _getwch(),
                    0xFFFF => return Ok(None),
                    letter => {
                        return Ok(Some(
                            char::from_u32(letter.into()).unwrap_or(char::REPLACEMENT_CHARACTER),
                        ));
                    }
                };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(keys: &str) -> Option<String> {
        let mut keys = keys.chars();
        typed(|| Ok(keys.next())).unwrap()
    }

    #[test]
    fn a_line_ends_with_return_and_can_be_corrected() {
        for (keys, line) in [
            ("sk-abc\rmore", Some("sk-abc")),
            ("sk-abc\n", Some("sk-abc")),
            ("sk-abx\u{7f}c\r", Some("sk-abc")),
            ("sk-abx\u{8}c\r", Some("sk-abc")),
            ("wrong\u{15}sk-abc\r", Some("sk-abc")),
            ("sk-abc", Some("sk-abc")),
            ("sk-abc\u{3}", None),
            ("\u{4}", None),
            ("\r", Some("")),
        ] {
            assert_eq!(read(keys).as_deref(), line, "{keys:?}");
        }
    }
}
