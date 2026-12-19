//! An expression's tokens as a tree, by section 2.2's grammar:
//!
//! ```text
//! sum     = product { ("+" | "-") product }
//! product = unary { ("*" | "/") unary }
//! unary   = "-" unary | power
//! power   = atom [ "^" unary ]
//! atom    = number [unit] | "(" sum ")" [unit] | function "(" sum { "," sum } ")" [unit]
//!         | "pi" | name
//! ```
//!
//! An atom ending in a unit word is no `^`'s base, and a name is never followed by `(`.
//!
//! Each refusal is at its column (section 4.1). The tree keeps every parenthesis as
//! written, so the printer writes it back as it was read.

use super::MAX_DEPTH;
use super::lex::{Kind, Token};
use super::refuse::Refusal;
use super::words::{Function, Reserved, UnitWord};

/// A node of the tree, and the column it's at: an operator's, a function's name, a
/// parenthesis', a number's, or a name's.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Node {
    pub kind: Form,
    pub column: usize,
}

/// A unit word after a number or a closing parenthesis, and its column.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Suffix {
    pub word: UnitWord,
    pub column: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Form {
    Number {
        plain: String,
        value: f64,
        unit: Option<Suffix>,
    },
    Pi,
    Name(String),
    Group {
        inner: Box<Node>,
        unit: Option<Suffix>,
    },
    Call {
        function: Function,
        arguments: Vec<Node>,
        unit: Option<Suffix>,
    },
    Negate(Box<Node>),
    Binary {
        op: Op,
        left: Box<Node>,
        right: Box<Node>,
    },
}

/// A binary operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Op {
    Add,
    Subtract,
    Multiply,
    Divide,
    Power,
}

impl Op {
    pub fn symbol(self) -> &'static str {
        match self {
            Op::Add => "+",
            Op::Subtract => "-",
            Op::Multiply => "*",
            Op::Divide => "/",
            Op::Power => "^",
        }
    }
}

impl Node {
    /// The unit word the node ends with, a number's, a group's, or a call's, if it has one.
    pub fn suffix(&self) -> Option<Suffix> {
        match &self.kind {
            Form::Number { unit, .. } | Form::Group { unit, .. } | Form::Call { unit, .. } => *unit,
            _ => None,
        }
    }

    /// Whether the node is a bare literal (section 2.3): a number with no unit word, or
    /// unary minus on one.
    pub fn is_bare(&self) -> bool {
        match &self.kind {
            Form::Number { unit: None, .. } => true,
            Form::Negate(inner) => inner.is_bare(),
            _ => false,
        }
    }
}

/// The last atom read, so a unit word after it is refused in its own words.
#[derive(Debug, Clone, PartialEq)]
enum Last {
    Name(String),
    Pi,
    Unit,
    Other,
}

struct Parser<'t, 'a> {
    tokens: &'t [Token<'a>],
    at: usize,
    last: Last,
}

/// The tree `tokens` make. Reading stops where it would nest past [`MAX_DEPTH`], so it never
/// recurses deeper than that, whatever the text; the refusal gives the depth the whole text
/// nests to ([`depth`]).
pub(crate) fn parse(tokens: &[Token<'_>]) -> Result<Node, Refusal> {
    let mut parser = Parser {
        tokens,
        at: 0,
        last: Last::Other,
    };
    if matches!(parser.peek().kind, Kind::End) {
        return Err(Refusal::Token {
            column: 1,
            what: "nothing after =".to_owned(),
        });
    }
    let node = parser.sum(0)?;
    match parser.peek().kind {
        Kind::End => Ok(node),
        _ => Err(parser.unexpected()),
    }
}

/// How deep `tokens` nest (section 2.6), counted without reading them into a tree: each
/// `(` (a group's or a call's) opens a level its `)` closes; each unary minus and each `^`
/// opens one that closes where the operand after it ends, at an atom not followed by `^`.
/// For a text the grammar reads, the depth its tree has.
pub(crate) fn depth(tokens: &[Token<'_>]) -> usize {
    // Each open level: a parenthesis' (true), or a unary minus's or a `^`'s (false).
    let mut open: Vec<bool> = Vec::new();
    let mut deepest = 0;
    let mut operand = true;
    let close_chains = |open: &mut Vec<bool>| {
        while open.last() == Some(&false) {
            open.pop();
        }
    };
    for (at, token) in tokens.iter().enumerate() {
        match token.kind {
            Kind::Minus if operand => open.push(false),
            Kind::Plus | Kind::Minus | Kind::Star | Kind::Slash | Kind::Comma => operand = true,
            Kind::Caret => {
                open.push(false);
                operand = true;
            }
            Kind::Open => {
                open.push(true);
                operand = true;
            }
            Kind::Close | Kind::Number(_) | Kind::Word(_) => {
                if matches!(token.kind, Kind::Close) {
                    close_chains(&mut open);
                    open.pop();
                }
                let next = tokens.get(at + 1).map(|t| &t.kind);
                let ends = match token.kind {
                    // A function's name: its `(` opens its level.
                    Kind::Word(_) if operand => !matches!(next, Some(Kind::Open)),
                    // A unit word after a number or a `)` ends the atom it binds to.
                    Kind::Word(_) => true,
                    // A number or a `)` ends its atom unless a unit word follows to end it.
                    _ => !matches!(next, Some(Kind::Word(w)) if UnitWord::from_word(w).is_some()),
                };
                if ends {
                    operand = false;
                    if !matches!(next, Some(Kind::Caret)) {
                        close_chains(&mut open);
                    }
                }
            }
            Kind::End => {}
        }
        deepest = deepest.max(open.len());
    }
    deepest
}

/// The end, where the tokens run out (the lexer always ends them with one).
const END: Token<'static> = Token {
    kind: Kind::End,
    column: 0,
};

impl<'a> Parser<'_, 'a> {
    fn peek(&self) -> &Token<'a> {
        self.tokens.get(self.at).unwrap_or(&END)
    }

    fn next(&mut self) -> Token<'a> {
        let token = self.peek().clone();
        self.at += 1;
        token
    }

    /// The level one deeper than `depth`, or the refusal of a text nesting past
    /// [`MAX_DEPTH`], with the depth it nests to.
    fn deeper(&self, depth: usize) -> Result<usize, Refusal> {
        if depth >= MAX_DEPTH {
            return Err(Refusal::Depth {
                depth: self::depth(self.tokens),
            });
        }
        Ok(depth + 1)
    }

    fn sum(&mut self, depth: usize) -> Result<Node, Refusal> {
        let mut left = self.product(depth)?;
        loop {
            let op = match self.peek().kind {
                Kind::Plus => Op::Add,
                Kind::Minus => Op::Subtract,
                _ => return Ok(left),
            };
            let column = self.next().column;
            let right = self.product(depth)?;
            left = binary(op, left, right, column);
        }
    }

    fn product(&mut self, depth: usize) -> Result<Node, Refusal> {
        let mut left = self.unary(depth)?;
        loop {
            let op = match self.peek().kind {
                Kind::Star => Op::Multiply,
                Kind::Slash => Op::Divide,
                _ => return Ok(left),
            };
            let column = self.next().column;
            let right = self.unary(depth)?;
            left = binary(op, left, right, column);
        }
    }

    fn unary(&mut self, depth: usize) -> Result<Node, Refusal> {
        if matches!(self.peek().kind, Kind::Minus) {
            let column = self.next().column;
            let inner_depth = self.deeper(depth)?;
            let inner = self.unary(inner_depth)?;
            return Ok(Node {
                kind: Form::Negate(Box::new(inner)),
                column,
            });
        }
        self.power(depth)
    }

    fn power(&mut self, depth: usize) -> Result<Node, Refusal> {
        let base = self.atom(depth)?;
        if !matches!(self.peek().kind, Kind::Caret) {
            return Ok(base);
        }
        let column = self.next().column;
        // `5 mm^2` reads two ways, (5 mm)^2 here and 5 mm^2 in FreeCAD, so neither is taken
        // (Fable, 2026-12-17).
        if let Some(Suffix { word, .. }) = base.suffix() {
            let word = word.word();
            return Err(Refusal::Token {
                column,
                what: format!(
                    "^ after the unit {word} reads two ways: put the value and its unit in \
                     parentheses to raise both, as in (5 {word}) ^ 2, or raise the unit alone, \
                     as in 5 * (1 {word}) ^ 2"
                ),
            });
        }
        let exponent_depth = self.deeper(depth)?;
        let exponent = self.unary(exponent_depth)?;
        Ok(binary(Op::Power, base, exponent, column))
    }

    fn atom(&mut self, depth: usize) -> Result<Node, Refusal> {
        let token = self.next();
        let column = token.column;
        let kind = match token.kind {
            Kind::Number(number) => {
                let unit = self.suffix();
                Form::Number {
                    plain: number.plain,
                    value: number.value,
                    unit,
                }
            }
            Kind::Open => {
                let inner_depth = self.deeper(depth)?;
                let inner = self.sum(inner_depth)?;
                self.close(column)?;
                let unit = self.suffix();
                Form::Group {
                    inner: Box::new(inner),
                    unit,
                }
            }
            Kind::Word("pi") => {
                self.last = Last::Pi;
                Form::Pi
            }
            Kind::Word(word) => match Function::from_name(word) {
                Some(function) if matches!(self.peek().kind, Kind::Open) => {
                    self.call(function, column, depth)?
                }
                _ => match Reserved::of(word) {
                    // A function's name, as the grammar writes it, with no `(` after it
                    // (Fable, 2026-12-19).
                    Some(Reserved::Function(function)) if word == function.name() => {
                        return Err(Refusal::Token {
                            column,
                            what: format!("{word} without its arguments: write {word}(…)"),
                        });
                    }
                    // A kept word, a word the grammar takes in another case, or a unit word
                    // where a value should be (Fable, 2026-12-19).
                    Some(reserved) => {
                        return Err(Refusal::Reserved {
                            word: word.to_owned(),
                            column,
                            reserved,
                        });
                    }
                    // With no product unwritten, a name before `(` is a call of a
                    // function there's none of, or a product missing its `*` (Fable,
                    // 2026-12-17).
                    None if matches!(self.peek().kind, Kind::Open) => {
                        return Err(Refusal::NoFunction {
                            name: word.to_owned(),
                            column,
                        });
                    }
                    None => {
                        self.last = Last::Name(word.to_owned());
                        Form::Name(word.to_owned())
                    }
                },
            },
            Kind::End => {
                // The token before the end: the text has one, or it would have been refused
                // as nothing after `=`.
                let before = self
                    .at
                    .checked_sub(2)
                    .and_then(|at| self.tokens.get(at))
                    .map_or_else(|| "=".to_owned(), |token| token.kind.described());
                return Err(Refusal::Token {
                    column,
                    what: format!("nothing after {before}"),
                });
            }
            other => {
                return Err(Refusal::Token {
                    column,
                    what: format!("{} where a value should be", other.described()),
                });
            }
        };
        Ok(Node { kind, column })
    }

    /// A function's call, its name read, its `(` next.
    fn call(&mut self, function: Function, column: usize, depth: usize) -> Result<Form, Refusal> {
        let open = self.next().column;
        let inner_depth = self.deeper(depth)?;
        let mut arguments = Vec::new();
        if matches!(self.peek().kind, Kind::Close) {
            self.next();
        } else {
            loop {
                arguments.push(self.sum(inner_depth)?);
                match self.peek().kind {
                    Kind::Comma => {
                        self.next();
                    }
                    Kind::Close => {
                        self.next();
                        break;
                    }
                    Kind::End => return Err(Refusal::Unclosed { column: open }),
                    _ => return Err(self.unexpected()),
                }
            }
        }
        if !function.arity().takes(arguments.len()) {
            return Err(Refusal::Token {
                column,
                what: format!(
                    "{} takes {}, and has {}",
                    function.name(),
                    function.arity(),
                    arguments.len()
                ),
            });
        }
        let unit = self.suffix();
        Ok(Form::Call {
            function,
            arguments,
            unit,
        })
    }

    /// The `)` closing the parenthesis opened at `open`.
    fn close(&mut self, open: usize) -> Result<(), Refusal> {
        match self.peek().kind {
            Kind::Close => {
                self.next();
                Ok(())
            }
            Kind::End => Err(Refusal::Unclosed { column: open }),
            _ => Err(self.unexpected()),
        }
    }

    /// A unit word after a number or a `)`, if one follows: it binds there (section 2.2).
    fn suffix(&mut self) -> Option<Suffix> {
        let suffix = match self.peek().kind {
            Kind::Word(word) => UnitWord::from_word(word).map(|word| Suffix {
                word,
                column: self.peek().column,
            }),
            _ => None,
        };
        self.last = match suffix {
            Some(_) => {
                self.next();
                Last::Unit
            }
            None => Last::Other,
        };
        suffix
    }

    /// The token next, where an operator, a `)`, a `,`, or the end must be.
    fn unexpected(&self) -> Refusal {
        let token = self.peek();
        let column = token.column;
        let what = match &token.kind {
            Kind::Close => "a ) with nothing open".to_owned(),
            Kind::Comma => "a comma outside a function's arguments".to_owned(),
            Kind::Word(word) => {
                if let Some(unit) = UnitWord::from_word(word) {
                    let unit = unit.word();
                    match &self.last {
                        Last::Unit => "a unit after a unit".to_owned(),
                        Last::Name(name) => format!(
                            "a unit after a name: write {name} * 1 {unit}, or give the \
                             parameter the unit"
                        ),
                        Last::Pi => format!("a unit after pi: write pi * 1 {unit}"),
                        Last::Other => format!("{unit} where an operator should be"),
                    }
                } else if let Some(reserved) = Reserved::of(word)
                    .filter(|r| *word != r.word() || matches!(r, Reserved::Kept(..)))
                {
                    return Refusal::Reserved {
                        word: (*word).to_owned(),
                        column,
                        reserved,
                    };
                } else {
                    format!("{word} where an operator should be")
                }
            }
            other => format!("{} where an operator should be", other.described()),
        };
        Refusal::Token { column, what }
    }
}

fn binary(op: Op, left: Node, right: Node, column: usize) -> Node {
    Node {
        kind: Form::Binary {
            op,
            left: Box::new(left),
            right: Box::new(right),
        },
        column,
    }
}
