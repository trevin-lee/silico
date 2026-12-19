//! The canonical text (section 3.3): each expression's spelling one way, never its
//! structure. One space each side of a binary operator, none after a unary minus or inside
//! parentheses or before a function's `(`, `, ` between arguments, one space before a unit
//! word, every parenthesis as written, and each number as its plain decimal.

use std::fmt::Write as _;

use super::parse::{Form, Node, Suffix};

/// `node` as the printer writes it, without the `=`.
pub(crate) fn print(node: &Node) -> String {
    let mut text = String::new();
    write(node, &mut text);
    text
}

fn write(node: &Node, text: &mut String) {
    match &node.kind {
        Form::Number { plain, unit, .. } => {
            text.push_str(plain);
            suffix(*unit, text);
        }
        Form::Pi => text.push_str("pi"),
        Form::Name(name) => text.push_str(name),
        Form::Group { inner, unit } => {
            text.push('(');
            write(inner, text);
            text.push(')');
            suffix(*unit, text);
        }
        Form::Call {
            function,
            arguments,
            unit,
        } => {
            text.push_str(function.name());
            text.push('(');
            for (i, argument) in arguments.iter().enumerate() {
                if i > 0 {
                    text.push_str(", ");
                }
                write(argument, text);
            }
            text.push(')');
            suffix(*unit, text);
        }
        Form::Negate(inner) => {
            text.push('-');
            write(inner, text);
        }
        Form::Binary { op, left, right } => {
            write(left, text);
            let _ = write!(text, " {} ", op.symbol());
            write(right, text);
        }
    }
}

fn suffix(unit: Option<Suffix>, text: &mut String) {
    if let Some(unit) = unit {
        text.push(' ');
        text.push_str(unit.word.word());
    }
}
