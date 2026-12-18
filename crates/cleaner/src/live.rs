//! What a running tool prints, ready to be shown while it runs (0.4.2).
//!
//! The text comes from an external program, so it is treated as untrusted: escape sequences and
//! control characters are dropped, and only the last [`MAX_LINES`] lines of at most
//! [`MAX_LINE_CHARS`] characters are kept. Nothing here is written to the log.

use std::collections::VecDeque;

/// Lines kept.
pub const MAX_LINES: usize = 60;
/// Characters kept of each line.
pub const MAX_LINE_CHARS: usize = 240;
/// A control string (title, hyperlink) longer than this is not one: text is shown again.
const MAX_CONTROL_STRING: usize = 4096;

/// What an observer of a running tool receives.
#[derive(Debug, Clone, Copy)]
pub struct LiveUpdate<'a> {
    /// The last lines, oldest first; the whole tail each time, so a lost update leaves no gap.
    pub lines: &'a [String],
}

/// Hears a tool while it runs: when it starts, when it prints, and about once a second if it
/// works in silence. Called on the thread that launched the tool.
pub type LiveSink<'a> = dyn Fn(&LiveUpdate<'_>) + 'a;

/// Which pipe the bytes come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stream {
    /// `stdout`.
    Out,
    /// `stderr`.
    Err,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Escape {
    #[default]
    None,
    /// After `ESC`.
    Start,
    /// `ESC (` and the like: one more character.
    One,
    /// `ESC [` up to its final byte.
    Csi,
    /// `ESC ]`, `ESC P`... up to `BEL` or `ESC \`, with the characters dropped so far.
    Text(usize),
}

#[derive(Debug, Default)]
struct Line {
    /// Bytes of a character split between two reads.
    pending: Vec<u8>,
    escape: Escape,
    text: String,
    chars: usize,
    /// A `\r` was read: the next text replaces the line.
    rewind: bool,
}

/// The tail of both streams, in the order it was read.
#[derive(Debug, Default)]
pub struct LiveText {
    done: VecDeque<String>,
    out: Line,
    err: Line,
    fresh: bool,
}

impl LiveText {
    /// Adds what was read from one stream.
    pub fn push(&mut self, stream: Stream, bytes: &[u8]) {
        let line = match stream {
            Stream::Out => &mut self.out,
            Stream::Err => &mut self.err,
        };
        line.pending.extend_from_slice(bytes);
        let pending = std::mem::take(&mut line.pending);
        let mut rest = pending.as_slice();
        loop {
            match std::str::from_utf8(rest) {
                Ok(text) => {
                    line.add(text, &mut self.done);
                    break;
                }
                Err(e) => {
                    let (good, bad) = rest.split_at(e.valid_up_to());
                    line.add(&String::from_utf8_lossy(good), &mut self.done);
                    let Some(len) = e.error_len() else {
                        line.pending = bad.to_vec();
                        break;
                    };
                    line.add("\u{fffd}", &mut self.done);
                    rest = &bad[len..];
                }
            }
        }
        self.fresh = true;
    }

    /// The lines to show when there is something new since the last call.
    pub fn take_fresh(&mut self) -> Option<Vec<String>> {
        std::mem::take(&mut self.fresh).then(|| self.lines())
    }

    /// The last lines, with the ones not ended yet.
    #[must_use]
    pub fn lines(&self) -> Vec<String> {
        let open = [&self.out, &self.err]
            .into_iter()
            .filter(|l| !l.text.trim().is_empty())
            .map(|l| l.text.clone());
        let mut all: Vec<String> = self.done.iter().cloned().chain(open).collect();
        all.drain(..all.len().saturating_sub(MAX_LINES));
        all
    }
}

impl Line {
    fn add(&mut self, text: &str, done: &mut VecDeque<String>) {
        for c in text.chars() {
            if self.in_escape(c) {
                continue;
            }
            match c {
                '\u{1b}' => self.escape = Escape::Start,
                '\n' => {
                    let line = std::mem::take(&mut self.text);
                    self.chars = 0;
                    self.rewind = false;
                    if !line.trim().is_empty() {
                        done.push_back(line);
                        if done.len() > MAX_LINES {
                            done.pop_front();
                        }
                    }
                }
                '\r' => self.rewind = true,
                _ => {
                    let c = if c == '\t' { ' ' } else { c };
                    if c.is_control() {
                        continue;
                    }
                    if std::mem::take(&mut self.rewind) {
                        self.text.clear();
                        self.chars = 0;
                    }
                    if self.chars < MAX_LINE_CHARS {
                        self.text.push(c);
                        self.chars += 1;
                    }
                }
            }
        }
    }

    /// Whether `c` belongs to an escape sequence, and so is not shown.
    fn in_escape(&mut self, c: char) -> bool {
        self.escape = match self.escape {
            Escape::None => return false,
            Escape::Start => match c {
                '[' => Escape::Csi,
                ']' | 'P' | 'X' | '^' | '_' => Escape::Text(0),
                '(' | ')' | '*' | '+' | '#' | '%' => Escape::One,
                _ => Escape::None,
            },
            Escape::One => Escape::None,
            // A line end is never part of a sequence: a broken one does not eat the next line.
            Escape::Csi | Escape::Text(_) if c == '\n' => {
                self.escape = Escape::None;
                return false;
            }
            Escape::Csi if ('\u{40}'..='\u{7e}').contains(&c) => Escape::None,
            Escape::Csi => Escape::Csi,
            Escape::Text(_) if c == '\u{7}' => Escape::None,
            // `ESC \` ends it; the `\` is dropped by `Start`.
            Escape::Text(_) if c == '\u{1b}' => Escape::Start,
            Escape::Text(n) if n >= MAX_CONTROL_STRING => Escape::None,
            Escape::Text(n) => Escape::Text(n + 1),
        };
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(parts: &[&[u8]]) -> Vec<String> {
        let mut live = LiveText::default();
        for p in parts {
            live.push(Stream::Out, p);
        }
        live.lines()
    }

    #[test]
    fn escape_sequences_and_control_characters_are_not_shown() {
        assert_eq!(
            shown(&[b"\x1b[32mRemoved\x1b[0m 3\x07 files\x08\n\x1b]0;title\x07next\x1b(B"]),
            ["Removed 3 files", "next"]
        );
        assert_eq!(shown(&[b"\x1b]8;;http://x\x1b\\link\n"]), ["link"]);
    }

    #[test]
    fn a_sequence_or_a_character_split_between_reads_is_put_together() {
        assert_eq!(shown(&[b"a\x1b[3", b"2mb"]), ["ab"]);
        assert_eq!(shown(&[b"cach\xc3", b"\xa9"]), ["cach\u{e9}"]);
        assert_eq!(shown(&[b"a\xffb"]), ["a\u{fffd}b"]);
    }

    #[test]
    fn a_carriage_return_rewrites_the_line_and_windows_line_ends_do_not() {
        assert_eq!(shown(&[b"10%\r20%\r", b"30%"]), ["30%"]);
        assert_eq!(shown(&[b"one\r\ntwo\r\n"]), ["one", "two"]);
    }

    #[test]
    fn a_broken_sequence_does_not_hide_the_next_line() {
        assert_eq!(shown(&[b"\x1b]0;never ends\nvisible"]), ["visible"]);
    }

    #[test]
    fn lines_and_their_length_are_capped() {
        let mut live = LiveText::default();
        for i in 0..500 {
            live.push(Stream::Err, format!("{i}\n").as_bytes());
        }
        live.push(Stream::Out, "x".repeat(10_000).as_bytes());
        let lines = live.lines();
        assert_eq!(lines.len(), MAX_LINES);
        assert_eq!(lines[MAX_LINES - 2], "499");
        assert_eq!(lines[MAX_LINES - 1].len(), MAX_LINE_CHARS);
    }

    #[test]
    fn it_says_once_that_there_is_something_new() {
        let mut live = LiveText::default();
        assert!(live.take_fresh().is_none());
        live.push(Stream::Out, b"a");
        assert!(live.take_fresh().is_some());
        assert!(live.take_fresh().is_none());
    }
}
