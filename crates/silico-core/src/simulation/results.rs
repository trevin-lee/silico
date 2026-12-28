//! What `ccx` answered, read back (docs/design/simulation.md, section 7.2). It ends its
//! process with 0 for results cut short by a full disk, so its exit is only the first thing
//! asked, and nothing in its file is taken that isn't what one static solve of this deck
//! writes.
//!
//! The file is lines of text, and between them records of 4-byte integers and doubles that
//! nothing ends but a count in the line before. Its form was read in `ccx` 2.24's `frd.c`,
//! `frdheader.c`, and `frdvector.c`.

use super::{Deck, Fault, finite};

/// What a run of `ccx` left, once it ended by itself. An end of another kind (a signal, a
/// timeout, or no memory, for which it has exits of its own) is the caller's to tell apart
/// before this.
#[derive(Debug, Clone, Copy)]
pub struct Answer<'a> {
    pub exit: i32,
    /// What it printed, on both of its streams.
    pub said: &'a str,
    /// Its results file, the `.frd`, if it left one.
    pub results: Option<&'a [u8]>,
}

/// The most of what `ccx` complained that an error repeats, in characters.
const COMPLAINT_SHOWN: usize = 300;

/// How many bytes a node has in the file, at its place or moved: its number and three
/// doubles.
const NODE_BYTES: usize = 4 + 3 * 8;
/// And an element: its number, 6 for ten nodes, 0, its material's number, and its nodes.
const ELEMENT_BYTES: usize = 4 * (4 + 10);

/// The lines before the movements, as `ccx` 2.24 writes them.
const MOVEMENTS: [&str; 5] = [
    " -4  DISP        4    1",
    " -5  D1          1    2    1    0",
    " -5  D2          1    2    2    0",
    " -5  D3          1    2    3    0",
    " -5  ALL         1    2    0    0    1ALL",
];

/// Each node's movement, from what `ccx` answered to `deck`. Refused unless it finished
/// with no error and no warning, its file is whole, the nodes there are the deck's to the
/// bit, and every node's movement is there once and finite.
pub(super) fn movements(deck: &Deck, answer: &Answer<'_>) -> Result<Vec<[f64; 3]>, Fault> {
    let nodes = deck.mesh.nodes();
    let _span = tracing::debug_span!("read_movements", nodes = nodes.len()).entered();
    // What was wrong is often on the lines after, down to a blank one: the card, or the
    // element.
    let complains = |line: &str| line.contains("*ERROR") || line.contains("*WARNING");
    let complaint: Vec<&str> = answer
        .said
        .lines()
        .skip_while(|line| !complains(line))
        .map(str::trim)
        .take_while(|line| !line.is_empty())
        .collect();
    if !complaint.is_empty() {
        let complaint = complaint.join(" ");
        return Err(Fault::Refused {
            complaint: complaint.chars().take(COMPLAINT_SHOWN).collect(),
        });
    }
    let finished = answer.said.contains("Job finished");
    if answer.exit != 0 || !finished {
        return Err(Fault::Unsolved {
            exit: answer.exit,
            finished,
        });
    }
    let Some(results) = answer.results else {
        return Err(unread("it left no results file"));
    };
    let mut file = File { left: results };
    let mut line = file.line("its heading")?;
    while line.starts_with(b"    1") {
        line = file.line("its heading")?;
    }
    if !heads(line, b"    2C", nodes.len(), b'3') {
        return Err(other("its nodes"));
    }
    for (node, at) in nodes.iter().enumerate() {
        let read = file.node("its nodes", node)?;
        if read.map(f64::to_bits) != at.map(f64::to_bits) {
            return Err(unread(format!(
                "its node {} is at {read:?}, and the deck's at {at:?}",
                node + 1
            )));
        }
    }
    let elements = deck.mesh.elements();
    if !heads(file.line("its elements")?, b"    3C", elements.len(), b'2') {
        return Err(other("its elements"));
    }
    for (number, has) in (1_u32..).zip(elements) {
        let numbers = [number, 6, 0, 1]
            .into_iter()
            .chain(has.map(|node| node + 1));
        let expected = numbers.flat_map(u32::to_le_bytes);
        if !file
            .take(ELEMENT_BYTES, "its elements")?
            .iter()
            .copied()
            .eq(expected)
        {
            return Err(unread(format!("its element {number} isn't the deck's")));
        }
    }
    if !file.line("its movements")?.starts_with(b"    1PSTEP") {
        return Err(other("its movements"));
    }
    if !heads(file.line("its movements")?, b"  100CL", nodes.len(), b'3') {
        return Err(other("its movements"));
    }
    for expected in MOVEMENTS {
        if file.line("its movements")? != expected.as_bytes() {
            return Err(other("its movements"));
        }
    }
    let mut movements = Vec::with_capacity(nodes.len());
    for node in 0..nodes.len() {
        let moved = file.node("its movements", node)?;
        if !finite(&moved) {
            return Err(unread(format!("it moves node {} by {moved:?}", node + 1)));
        }
        movements.push(moved);
    }
    // A full disk leaves the end mark out, and `ccx` still exits with 0.
    if file.left != b" 9999\n" {
        return Err(match file.left {
            [] => unread("its results file has no end mark"),
            _ => other("its end mark"),
        });
    }
    Ok(movements)
}

/// The part of the file not read yet.
struct File<'a> {
    left: &'a [u8],
}

impl<'a> File<'a> {
    /// The next line, without its end. The file is `cut` in `part` if there's none.
    fn line(&mut self, part: &str) -> Result<&'a [u8], Fault> {
        let end = self.left.iter().position(|&byte| byte == b'\n');
        let (line, rest) = end
            .and_then(|end| Some((self.left.get(..end)?, self.left.get(end + 1..)?)))
            .ok_or_else(|| cut(part))?;
        self.left = rest;
        Ok(line)
    }

    fn take(&mut self, count: usize, part: &str) -> Result<&'a [u8], Fault> {
        let (taken, rest) = self.left.split_at_checked(count).ok_or_else(|| cut(part))?;
        self.left = rest;
        Ok(taken)
    }

    /// The three doubles of `node`, which is the next.
    fn node(&mut self, part: &str, node: usize) -> Result<[f64; 3], Fault> {
        let record = self.take(NODE_BYTES, part)?;
        let (number, values) = record.split_at(4);
        if integer(number).and_then(|n| usize::try_from(n).ok()) != Some(node + 1) {
            return Err(unread(format!(
                "{part} have no node {} where it belongs",
                node + 1
            )));
        }
        let mut read = [0.0; 3];
        for (value, bytes) in read.iter_mut().zip(values.as_chunks().0) {
            *value = f64::from_le_bytes(*bytes);
        }
        Ok(read)
    }
}

/// Whether `line` starts a block of `count` records: `starts`, the count in 12 columns from
/// the 25th, and last the kind they're written in, `3` for doubles and `2` for integers.
fn heads(line: &[u8], starts: &[u8], count: usize, kind: u8) -> bool {
    let counted = line
        .get(24..36)
        .and_then(|text| std::str::from_utf8(text).ok())
        .and_then(|text| text.trim_start().parse().ok());
    line.starts_with(starts) && counted == Some(count) && line.last() == Some(&kind)
}

fn integer(bytes: &[u8]) -> Option<i32> {
    bytes.try_into().ok().map(i32::from_le_bytes)
}

fn unread(cause: impl Into<String>) -> Fault {
    Fault::Unread {
        cause: cause.into(),
    }
}

fn cut(part: &str) -> Fault {
    unread(format!("its results file ends within {part}"))
}

fn other(part: &str) -> Fault {
    unread(format!(
        "its results file has something else where {part} should be"
    ))
}
