//! Why an expression's text doesn't read (section 4.1), as the core's errors, each naming
//! the expression as given.

use crate::command;
use crate::document::json::unseen;
use crate::{Error, ErrorCode};

use super::lex::{PLAIN_CHARACTERS, SIGNIFICANT_DIGITS};
use super::words::{Function, Reserved};
use super::{MAX_BYTES, MAX_DEPTH};

/// A refusal of the text, before any value: what [`super::Expression::parse`] returns,
/// worded once the expression's text is known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// A character the language hasn't, at its column in characters.
    Character { character: char, column: usize },
    /// A token where none can be, and what it is there.
    Token { column: usize, what: String },
    /// A parenthesis opened at `column` and never closed.
    Unclosed { column: usize },
    /// A reserved word where it can't be, as written, and which it is.
    Reserved {
        word: String,
        column: usize,
        reserved: Reserved,
    },
    /// A name read as a function's, before `(`, that no function has.
    NoFunction { name: String, column: usize },
    /// A literal of more than [`SIGNIFICANT_DIGITS`] significant digits.
    Digits { spelled: String, column: usize },
    /// A literal whose plain decimal passes [`PLAIN_CHARACTERS`].
    Plain { spelled: String, column: usize },
    /// The text as given, past [`MAX_BYTES`].
    Bytes { bytes: usize },
    /// The text as the printer writes it, past [`MAX_BYTES`].
    Printed { bytes: usize },
    /// Nested past [`MAX_DEPTH`].
    Depth { depth: usize },
    /// A string that isn't an expression at all.
    NoEquals,
}

/// The most of an expression a refusal for its length quotes, in characters.
const QUOTED: usize = 40;

impl Refusal {
    /// The refusal as an error about `source`, the expression as given (with its `=`).
    pub fn error(self, source: &str) -> Error {
        let quoted = command::quoted(source);
        let (message, suggestion) = match self {
            Refusal::Character { character, column } => {
                // A character drawn as nothing, or one a terminal acts on, by its code point
                // alone, as the JSON reader names one (Fable, 2026-12-17).
                let hex = u32::from(character);
                let named = if unseen(character) {
                    format!("the character U+{hex:04X}")
                } else {
                    format!("{character} (U+{hex:04X})")
                };
                let message = format!(
                    "{quoted} has {named} at column {column}, which no expression may hold"
                );
                let suggestion = match character {
                    '\u{2212}' => Some("write - (U+002D)".to_owned()),
                    '\u{00D7}' => Some("write * (U+002A)".to_owned()),
                    '\u{00F7}' => Some("write / (U+002F)".to_owned()),
                    c if c.is_whitespace() => {
                        Some("write a space (U+0020) where a space goes".to_owned())
                    }
                    _ => None,
                };
                (message, suggestion)
            }
            Refusal::Token { column, what } => (
                format!("{quoted} can't be read at column {column}: {what}"),
                None,
            ),
            Refusal::Unclosed { column } => (
                format!("{quoted} can't be read at column {column}: an unclosed parenthesis"),
                Some(format!("close the parenthesis at column {column}")),
            ),
            Refusal::Reserved {
                word,
                column,
                reserved,
            } => (
                format!(
                    "{quoted} reads {word} at column {column}, which is reserved ({})",
                    reserved.what()
                ),
                reserved.suggestion(&word),
            ),
            Refusal::NoFunction { name, column } => {
                let functions = crate::listed(&Function::ALL.map(|f| f.name().to_owned()));
                (
                    format!("{quoted} calls {name} at column {column}, which no function is named"),
                    Some(format!(
                        "the functions are {functions}; to multiply {name} by what follows, \
                         write * between them"
                    )),
                )
            }
            Refusal::Digits { spelled, .. } => (too_many_digits(&quoted, &spelled), None),
            Refusal::Plain { spelled, .. } => (too_long_plain(&quoted, &spelled), None),
            Refusal::Bytes { bytes } => (
                format!(
                    "{} is {bytes} bytes, more than the {MAX_BYTES} an expression may be",
                    cut(source)
                ),
                None,
            ),
            Refusal::Printed { bytes } => (
                format!(
                    "{quoted} would be written in {bytes} bytes, more than the {MAX_BYTES} an \
                     expression may be"
                ),
                None,
            ),
            Refusal::Depth { depth } => (
                format!("{quoted} nests {depth} deep, more than the {MAX_DEPTH} an expression may"),
                None,
            ),
            Refusal::NoEquals => (
                format!("{} isn't an expression, which starts with =", cut(source)),
                None,
            ),
        };
        let error = Error::new(ErrorCode::InvalidInput, message);
        match suggestion {
            Some(suggestion) => error.with_suggestion(suggestion),
            None => error,
        }
    }
}

/// The refusal of `spelled`, a number with more significant digits than any may have, written
/// where `what` says: an expression's number or a parameter's value, alike.
pub(crate) fn too_many_digits(what: &str, spelled: &str) -> String {
    format!(
        "{what} writes {spelled}, with more than the {SIGNIFICANT_DIGITS} significant digits a \
         number may have"
    )
}

/// The refusal of `spelled`, a number whose plain decimal is longer than any may be, written
/// where `what` says: an expression's number or a parameter's value, alike.
pub(crate) fn too_long_plain(what: &str, spelled: &str) -> String {
    format!(
        "{what} writes {spelled}, whose plain decimal is longer than the {PLAIN_CHARACTERS} \
         characters a number may be"
    )
}

/// `source` quoted, cut to its first [`QUOTED`] characters and an ellipsis after the closing
/// quote if it's longer, as the reader shows a document's strings (`json::shown`):
/// a refusal of a text before its length is known, which may be as long as a request,
/// doesn't give the whole of it back (Fable, 2026-12-17). Every other refusal quotes the text
/// whole, at most [`MAX_BYTES`] as given.
fn cut(source: &str) -> String {
    match source.char_indices().nth(QUOTED) {
        Some((at, _)) => format!("{}…", command::quoted(source.get(..at).unwrap_or(source))),
        None => command::quoted(source),
    }
}
