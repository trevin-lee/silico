//! Every use of a shape a STEP file states, and what became of it (docs/ports/step-import.md,
//! *Every use is accounted for*). **The rule the reader keeps to, wherever it makes a choice:**
//!
//! A use is what a file says of where a shape goes: a part used in another, an item that maps a
//! shape, a map of one that no item goes by, a relationship of two, or a transformation from
//! frame to frame. Each is one of these, or the file is refused:
//!
//! - **placed** ([`Fate::Placed`]): the solids under it stand by it, where the file's own frames
//!   put them ([`super::places`]);
//! - **shown** ([`Fate::Shown`]): only a drawing or a style makes it, or it says something else
//!   of two parts, and it puts nothing anywhere;
//! - **bare** ([`Fate::Bare`]): nothing under it has a solid OCCT knows, and one it doesn't is
//!   named itself ([`Stated::items`]);
//! - **left out** ([`Fate::Left`]), and named in [`StepRead::left_out`](silico_protocol::StepRead):
//!   OCCT passes it by, or it isn't written as its kind is, so that what it says isn't known.
//!
//! None is passed by, or stood at a default, in silence.
//!
//! [`stated`] finds the uses by a plain scan of the file's text, with none of what OCCT made of
//! it: a use is known by how it's spelled or by what it refers to, so one that's misspelt, or of
//! a kind OCCT passes by, is found too. The reader's own account of them comes from OCCT's model
//! and the walk that places them. [`account`] holds the two to be the same. What OCCT reads as
//! something else and says nothing of, so that the two would hold to one wrong reading, refuses
//! the file first ([`misread`]).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::iter::zip;

use silico_protocol::StepUses;

/// What became of a use. Of two for one use the later here is its: one that stands by one way
/// and is lost by another is left out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Fate {
    Bare,
    Shown,
    /// Under a use that's left out, and left out with it if it stands nowhere else.
    Under,
    Placed,
    Left,
}

/// What became of each use, by its entity.
#[derive(Debug, Default)]
pub(super) struct Uses(BTreeMap<u32, Fate>);

impl Uses {
    /// That `fate` became of `entity`, or none for 0, which is no entity.
    pub(super) fn say(&mut self, entity: u32, fate: Fate) {
        if entity != 0 {
            let said = self.0.entry(entity).or_insert(fate);
            *said = fate.max(*said);
        }
    }

    pub(super) fn of(&self, entity: u32) -> Option<Fate> {
        self.0.get(&entity).copied()
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = (u32, Fate)> {
        self.0.iter().map(|(&entity, &fate)| (entity, fate))
    }
}

/// How many of the uses `stated` were placed, shown, bare, and left out, by the reader's own
/// account of each (`accounted`), and those left out; or the first the reader has no account of,
/// or that it placed or left out and isn't stated. (What it says is shown or bare and isn't
/// stated puts nothing anywhere: a relationship of two drawings.) Each is by its number in the
/// file.
pub(super) fn account(
    stated: &BTreeSet<u32>,
    accounted: &BTreeMap<u32, Fate>,
) -> Result<(StepUses, BTreeSet<u32>), u32> {
    let mut uses = StepUses::default();
    let mut left = BTreeSet::new();
    for &entity in stated {
        match accounted.get(&entity).ok_or(entity)? {
            Fate::Bare => uses.bare += 1,
            Fate::Shown => uses.shown += 1,
            Fate::Placed => uses.placed += 1,
            Fate::Under | Fate::Left => {
                uses.left += 1;
                left.insert(entity);
            }
        }
    }
    let goes_by = |fate: &Fate| !matches!(fate, Fate::Bare | Fate::Shown);
    let unstated = accounted
        .iter()
        .find(|&(entity, fate)| goes_by(fate) && !stated.contains(entity));
    match unstated {
        Some((&entity, _)) => Err(entity),
        None => Ok((uses, left)),
    }
}

/// One of the file's statements, `#12=KIND(…);`: its number, its kind, or each of its kinds
/// where it's of several at once (`#12=(ONE(…) TWO(…));`), the entities it refers to itself, those
/// it lists, and the first thing OCCT would misread in it.
#[derive(Debug, Default, PartialEq, Eq)]
struct Statement<'a> {
    number: u32,
    kinds: Vec<&'a str>,
    refers_to: Vec<u32>,
    lists: Vec<u32>,
    misread: Option<Misread<'a>>,
}

/// What OCCT reads as something else, and says nothing of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Misread<'a> {
    /// A number no entity can have, a statement's own or one it refers to: 0, whose statement it
    /// passes by, or one past 2³¹ − 1, which it takes for another, the remainder in 32 bits.
    Number(&'a str),
    /// A scope: where a file has one, it lets two entities have one number.
    Scope,
    /// A text that it ends elsewhere than ISO 10303-21 does ([`past_the_text`]), so that what's
    /// between is lost, or is read as what it isn't.
    Text,
}

impl fmt::Display for Misread<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Misread::Number(number) => write!(f, "no entity's number is {number}"),
            Misread::Scope => write!(f, "it has a &SCOPE, which STEP no longer does"),
            Misread::Text => write!(f, "OCCT ends a text in it where STEP doesn't"),
        }
    }
}

impl Statement<'_> {
    fn is_any(&self, kinds: &[&str]) -> bool {
        self.kinds.iter().any(|kind| kinds.contains(kind))
    }

    /// Whether it's a representation of a shape, and no drawing.
    fn is_a_shape(&self) -> bool {
        let is_one = |kind: &&str| {
            kind.ends_with("SHAPE_REPRESENTATION")
                && *kind != "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION"
                || kind.contains("SHAPE_REPRESENTATION_WITH_")
        };
        self.kinds.iter().any(is_one) && !self.is_any(&["DRAUGHTING_MODEL"])
    }

    /// Whether, an item, it's of a kind that's no solid, or triangles, which are counted by
    /// themselves.
    fn is_no_solid(&self) -> bool {
        let ends = ["_CURVE", "_SURFACE"];
        let is_one = |kind: &&str| {
            ends.iter().any(|end| kind.ends_with(end)) || kind.starts_with("TESSELLATED_")
        };
        self.is_any(&NO_SOLIDS) || self.kinds.iter().any(is_one)
    }
}

/// The kinds of item, but those [`Statement::is_no_solid`] knows by how they begin or end, that
/// are no solid: frames, points, curves, surfaces, what's made of those and encloses nothing, and
/// measures. An item of any other kind may be one, a closed shell among them.
const NO_SOLIDS: [&str; 41] = [
    "ADVANCED_FACE",
    "AXIS1_PLACEMENT",
    "AXIS2_PLACEMENT_2D",
    "AXIS2_PLACEMENT_3D",
    "BOOLEAN_REPRESENTATION_ITEM",
    "B_SPLINE_CURVE_WITH_KNOTS",
    "B_SPLINE_SURFACE_WITH_KNOTS",
    "CARTESIAN_POINT",
    "CIRCLE",
    "COMPLEX_TRIANGULATED_FACE",
    "COMPLEX_TRIANGULATED_SURFACE_SET",
    "CONNECTED_EDGE_SET",
    "CONNECTED_FACE_SET",
    "COORDINATES_LIST",
    "DESCRIPTIVE_REPRESENTATION_ITEM",
    "DIRECTION",
    "EDGE_BASED_WIREFRAME_MODEL",
    "ELLIPSE",
    "FACE_BASED_SURFACE_MODEL",
    "GEOMETRIC_CURVE_SET",
    "GEOMETRIC_SET",
    "HYPERBOLA",
    "INTEGER_REPRESENTATION_ITEM",
    "LINE",
    "MEASURE_REPRESENTATION_ITEM",
    "OFFSET_CURVE_3D",
    "OPEN_SHELL",
    "ORIENTED_OPEN_SHELL",
    "PARABOLA",
    "PLANE",
    "POLYLINE",
    "REAL_REPRESENTATION_ITEM",
    "SHELL_BASED_SURFACE_MODEL",
    "SHELL_BASED_WIREFRAME_MODEL",
    "SURFACE_OF_LINEAR_EXTRUSION",
    "SURFACE_OF_REVOLUTION",
    "TRIANGULATED_FACE",
    "TRIANGULATED_SURFACE_SET",
    "VALUE_REPRESENTATION_ITEM",
    "VECTOR",
    "VERTEX_POINT",
];

/// The kinds of statement that are a use of a shape by what they're called: of a part in
/// another (a `PRODUCT_DEFINITION_RELATIONSHIP` and all it's the general kind of), of a shape an
/// item maps, and of one a relationship ties to another, in one place or moved; and what moves
/// one.
const USES: [&str; 13] = [
    "ASSEMBLY_COMPONENT_USAGE",
    "ITEM_DEFINED_TRANSFORMATION",
    "MAKE_FROM_USAGE_OPTION",
    "MAPPED_ITEM",
    "NEXT_ASSEMBLY_USAGE_OCCURRENCE",
    "PRODUCT_DEFINITION_RELATIONSHIP",
    "PRODUCT_DEFINITION_USAGE",
    "PROMISSORY_USAGE_OCCURRENCE",
    "QUANTIFIED_ASSEMBLY_COMPONENT_USAGE",
    "REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION",
    "SHAPE_REPRESENTATION_RELATIONSHIP",
    "SPECIFIED_HIGHER_USAGE_OCCURRENCE",
    "SUPPLIED_PART_RELATIONSHIP",
];

/// The first thing in `file`, if it begins as a STEP file does, that OCCT would read as something
/// else and say nothing of.
pub(super) fn misread(file: &[u8]) -> Option<String> {
    let mut first = None;
    if is_step(file) {
        statements(file, |one| {
            first = first.take().or(one.misread);
        });
    }
    first.map(|one| one.to_string())
}

/// Whether `file` begins as OCCT takes a STEP file to: past its comments, by `ISO`, digits, and
/// hyphens, or by `STEP`, in any case.
fn is_step(file: &[u8]) -> bool {
    let mut rest = file.trim_ascii_start();
    while let Some(comment) = rest.strip_prefix(b"/*") {
        rest = comment.get(past_the_comment(comment)..).unwrap_or_default();
        rest = rest.trim_ascii_start();
    }
    let Some(end) = rest.iter().position(|&byte| byte == b';') else {
        return false;
    };
    let name = rest.get(..end).unwrap_or_default().to_ascii_uppercase();
    let is_of_a_number = |byte: &u8| byte.is_ascii_digit() || *byte == b'-';
    let iso = name.strip_prefix(b"ISO");
    name == b"STEP" || iso.is_some_and(|number| number.iter().all(is_of_a_number))
}

/// What `file` states, by its text alone, each by its number.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Stated {
    /// Its statements, in order.
    pub(super) statements: Vec<u32>,
    /// The uses of a shape: a statement of one of [`USES`]; one of any other kind that refers to
    /// what only a use does, a map, a transformation between frames, two parts, or two shapes; and
    /// a map nothing refers to, whose item is gone.
    pub(super) uses: BTreeSet<u32>,
    /// The items of its shapes that are a solid, or may be one: what's neither a use nor of a kind
    /// that's no solid. Those are more than the solids OCCT knows. It passes by an item of a kind
    /// it doesn't know, as `SWEPT_DISK_SOLID` is, or one misspelt, and says nothing of one it
    /// knows and makes nothing of, as `BLOCK` is. And what a definition gives for a shape that's
    /// a drawing's, or of another kind that isn't one's: OCCT makes nothing of it, whatever it
    /// holds.
    pub(super) items: BTreeSet<u32>,
}

impl Stated {
    /// Where the statements OCCT `read`, in the file's order, aren't these: one that it passed
    /// by, ran into another, or made of what isn't one. Whatever in the file led it to, the two
    /// counts of uses would be of two files.
    pub(super) fn unlike(&self, read: &[u32]) -> Option<String> {
        let alike = zip(&self.statements, read).take_while(|(stated, read)| stated == read);
        let at = alike.count();
        let number = self.statements.get(at).or(read.get(at))?;
        Some(format!(
            "OCCT doesn't read the statements that are in it, from #{number} on"
        ))
    }
}

/// What `file` states ([`Stated`]).
pub(super) fn stated(file: &[u8]) -> Stated {
    let [mut maps, mut moves, mut parts, mut shapes] = [const { BTreeSet::new() }; 4];
    let [mut listed, mut defined] = [const { BTreeSet::<u32>::new() }; 2];
    statements(file, |one| {
        if one.is_a_shape() {
            listed.extend(&one.lists);
        } else if one.is_any(&["SHAPE_DEFINITION_REPRESENTATION"]) {
            // What it defines the shape of, and by what.
            defined.extend(one.refers_to.get(1));
        }
        let of = if one.is_any(&["REPRESENTATION_MAP", "CAMERA_USAGE"]) {
            &mut maps
        } else if one.is_any(&["ITEM_DEFINED_TRANSFORMATION"]) {
            &mut moves
        } else if one.is_any(&[
            "PRODUCT_DEFINITION",
            "PRODUCT_DEFINITION_WITH_ASSOCIATED_DOCUMENTS",
        ]) {
            &mut parts
        } else if one.is_a_shape() {
            &mut shapes
        } else {
            return;
        };
        of.insert(one.number);
    });
    let mut all = Stated::default();
    let mut gone_by = BTreeSet::new();
    statements(file, |one| {
        all.statements.push(one.number);
        let to = |some: &BTreeSet<u32>| one.refers_to.iter().filter(|at| some.contains(at)).count();
        gone_by.extend(one.refers_to.iter().filter(|at| maps.contains(at)));
        if one.is_any(&USES) || to(&maps) > 0 || to(&moves) > 0 || to(&parts) > 1 || to(&shapes) > 1
        {
            all.uses.insert(one.number);
        } else if listed.contains(&one.number) && !one.is_no_solid() {
            all.items.insert(one.number);
        }
    });
    all.uses.extend(maps.difference(&gone_by));
    all.items.extend(defined.difference(&shapes));
    all
}

/// Gives `each` of the statements of `file`, an exchange structure of ISO 10303-21, in order, its
/// texts, comments, and brackets as the standard's grammar has them. Text and comments say
/// nothing, and what no number names is passed by.
fn statements<'a>(file: &'a [u8], mut each: impl FnMut(&Statement<'a>)) {
    let mut at = 0;
    let mut one = Statement::default();
    let (mut depth, mut several) = (0usize, false);
    // Past the run of bytes from `from` that `is` takes.
    let run = |from: usize, is: fn(&u8) -> bool| {
        let rest = file.get(from..).unwrap_or_default();
        from + rest.iter().take_while(|&byte| is(byte)).count()
    };
    while let Some(&byte) = file.get(at) {
        at += 1;
        match byte {
            b'\'' => {
                let is_misread;
                (at, is_misread) = past_the_text(file, at);
                if is_misread {
                    one.misread = one.misread.or(Some(Misread::Text));
                }
            }
            b'/' if file.get(at) == Some(&b'*') => {
                at += 1 + past_the_comment(file.get(at + 1..).unwrap_or_default());
            }
            b'#' => {
                let end = run(at, u8::is_ascii_digit);
                let digits = file.get(at..end).unwrap_or_default();
                let number = digits.iter().fold(0u32, |number, digit| {
                    number
                        .saturating_mul(10)
                        .saturating_add(u32::from(digit - b'0'))
                });
                at = end;
                let itself = if several { 2 } else { 1 };
                if depth == 0 {
                    // One not ended yet is a scope's, and this one the first in it.
                    one = Statement {
                        number,
                        misread: one.misread,
                        ..Statement::default()
                    };
                    several = false;
                } else if depth == itself {
                    one.refers_to.push(number);
                } else if depth == itself + 1 {
                    one.lists.push(number);
                }
                if !digits.is_empty() && !(1..=i32::MAX as u32).contains(&number) {
                    let digits = std::str::from_utf8(digits).ok();
                    one.misread = one.misread.or(digits.map(Misread::Number));
                }
            }
            b'&' => {
                let word = file.get(at..run(at, is_of_a_word)).unwrap_or_default();
                if word.to_ascii_uppercase().starts_with(b"SCOPE") {
                    one.misread = one.misread.or(Some(Misread::Scope));
                }
            }
            b'(' => {
                several |= depth == 0 && one.kinds.is_empty();
                depth += 1;
            }
            b')' => depth = depth.saturating_sub(1),
            b';' => {
                if one.number != 0 || one.misread.is_some() {
                    each(&one);
                }
                one = Statement::default();
                (depth, several) = (0, false);
            }
            _ if is_of_a_word(&byte) => {
                let end = run(at, is_of_a_word);
                if depth == usize::from(several) {
                    let word = file.get(at - 1..end).unwrap_or_default();
                    one.kinds.extend(std::str::from_utf8(word));
                }
                at = end;
            }
            _ => {}
        }
    }
    // One that the file ends in is none, but for what's wrong with it.
    if one.misread.is_some() {
        each(&one);
    }
}

/// How far a comment goes on in `rest`, what's after its start: past its end, or all of it.
fn past_the_comment(rest: &[u8]) -> usize {
    let end = rest.windows(2).position(|two| two == b"*/");
    end.map_or(rest.len(), |end| end + 2)
}

/// Past the text that `from` is in, as ISO 10303-21 has it: past the first apostrophe by itself,
/// two together being one in the text. And whether OCCT ends it elsewhere. OCCT ends one at the
/// first apostrophe, of two or not, with a comma or a closing parenthesis after it and nothing but
/// spaces, line ends, and quotation marks between: so it goes on past the end where a comment, a
/// tab, or anything else is there, and stops short of it at two before a comma.
fn past_the_text(file: &[u8], from: usize) -> (usize, bool) {
    let ends_for_occt = |at: usize| {
        let mut rest = file.get(at..).unwrap_or_default().iter();
        let next = rest.find(|byte| !matches!(byte, b' ' | b'\r' | b'\n' | b'"'));
        matches!(next, Some(b',' | b')'))
    };
    let mut at = from;
    while let Some(&byte) = file.get(at) {
        at += 1;
        if byte != b'\'' {
            continue;
        }
        if file.get(at) != Some(&b'\'') {
            return (at, !ends_for_occt(at));
        }
        at += 1;
        if ends_for_occt(at) {
            return (at, true);
        }
    }
    (at, false)
}

fn is_of_a_word(byte: &u8) -> bool {
    byte.is_ascii_alphanumeric() || *byte == b'_'
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each of the statements of `file`: its number, its kinds, and what it refers to.
    fn read(file: &str) -> Vec<(u32, Vec<String>, Vec<u32>)> {
        let mut all = Vec::new();
        statements(file.as_bytes(), |one| {
            let kinds = one.kinds.iter().map(|&kind| kind.to_owned());
            all.push((one.number, kinds.collect(), one.refers_to.clone()));
        });
        all
    }

    fn one(number: u32, kinds: &[&str], refers_to: &[u32]) -> (u32, Vec<String>, Vec<u32>) {
        let kinds = kinds.iter().map(|&kind| kind.to_owned()).collect();
        (number, kinds, refers_to.to_vec())
    }

    #[test]
    fn a_statement_is_its_number_its_kinds_and_what_it_refers_to_itself() {
        for (file, is) in [
            ("#12=PLANE('',#3);", one(12, &["PLANE"], &[3])),
            // Not in a list, nor in a value of a kind of its own, and each time it does.
            (
                "#1 = X(#2,(#3,(#4)),LENGTH(#5),$,*,.T.,-1.E5,\"0F\",#6,#2) ;",
                one(1, &["X"], &[2, 6, 2]),
            ),
            // Of several kinds at once.
            (
                "#1=( ONE('',#2) TWO() THREE_3((#4),#5) );",
                one(1, &["ONE", "TWO", "THREE_3"], &[2, 5]),
            ),
            // Its text, with an apostrophe in it, which is written twice, and what's text no more.
            (
                "#1=X('a;b(#2','','it''s','5''',')(',\n '#3' ,#4,'' );",
                one(1, &["X"], &[4]),
            ),
            // What's commented out, in the midst of it too, and text that isn't.
            (
                "/* #9=X(#8); */ #1/**/=/*#7*/X(#2/* ' */,'/*',#3,'*/',/* * / */#4);",
                one(1, &["X"], &[2, 3, 4]),
            ),
            // Across lines, and with no line of its own.
            ("\r\n#1\r\n=\tX\n(\n#2\n)\n;#", one(1, &["X"], &[2])),
            // Of a writer's own kind, and of a number past any.
            ("#99999999999=!MINE(#2);", one(u32::MAX, &["MINE"], &[2])),
            (
                "#4294967295=X(#4294967294);",
                one(u32::MAX, &["X"], &[u32::MAX - 1]),
            ),
        ] {
            assert_eq!(read(file), [is], "{file}");
        }
        // In order, but the header's, and one cut short, which never ends.
        let file = "ISO-10303-21;HEADER;FILE_NAME('#1=X(#2);',#5);ENDSEC;DATA;\
                    #7=A();#3=B(#7);;ENDSEC;END-ISO-10303-21;#4=C(#3";
        assert_eq!(read(file), [one(7, &["A"], &[]), one(3, &["B"], &[7])]);
        for file in [
            "",
            "'",
            "/*",
            "#",
            "#;",
            "#1=X('",
            "#1=X(')",
            "/*#1=X();",
            ")))(((",
        ] {
            assert!(read(file).is_empty(), "{file}");
        }
        // One too deep never ends where it closes once too few, and one closed once too many is
        // whole.
        assert_eq!(
            read("#1=X((#2);#3=Y(#4));"),
            [one(1, &["X"], &[]), one(3, &["Y"], &[4])]
        );
    }

    /// Each of the statements of `file`: its number, and the entities it lists.
    fn lists(file: &str) -> Vec<(u32, Vec<u32>)> {
        let mut all = Vec::new();
        statements(file.as_bytes(), |one| {
            all.push((one.number, one.lists.clone()))
        });
        all
    }

    #[test]
    fn what_a_statement_lists_is_what_it_holds_in_a_list_of_its_own() {
        for (file, lists_it) in [
            ("#1=X('',(#2,#3),#4);", &[2, 3][..]),
            ("#1=X((#2),#3,(#4,(#5)));", &[2, 4]),
            ("#1=( ONE('',(#2),#3) TWO() THREE((#4,(#5)),#6) );", &[2, 4]),
            ("#1=X(#2);", &[]),
            ("#1=( ONE(#2) );", &[]),
        ] {
            assert_eq!(lists(file), [(1, lists_it.to_vec())], "{file}");
        }
    }

    #[test]
    fn what_occt_would_misread_is_found_wherever_it_is_and_only_in_a_step_file() {
        let wrong = |data: &str| misread(format!(" \nISO-10303-21;DATA;{data}").as_bytes());
        for (data, number) in [
            ("#0=X();", "0"),
            ("#1=X();#00=X();#0=X();", "00"),
            ("#1=X(#0);", "0"),
            ("#1=X('',((#2,#2147483648)));", "2147483648"),
            ("#1=X(LENGTH(#4294967396));", "4294967396"),
            ("#99999999999999999999=X(#0);", "99999999999999999999"),
        ] {
            let says = format!("no entity's number is {number}");
            assert_eq!(wrong(data), Some(says), "{data}");
        }
        // A scope, whatever's in it, and with what's in it, the first of the two.
        for data in [
            "#1=&SCOPE #2=X();ENDSCOPE Y();",
            "#1 = &scope\n#2=X(#0);\nENDSCOPE Y();",
            "#1=&SCOPE\n#0=X();ENDSCOPE Y();",
            "#3=X();#1=& SCOPE Y();#2=&SCOPE/**/#4=X();ENDSCOPE Y();",
        ] {
            let says = "it has a &SCOPE, which STEP no longer does";
            assert_eq!(wrong(data).as_deref(), Some(says), "{data}");
        }
        // A text that ends before more than spaces, or before anything else that ends none; and
        // one that goes on after two apostrophes.
        for data in [
            "#1=X('a'/*b*/,#2);#2=X('c');",
            "#1=X('a' \n /**/ );#2=X('b');",
            "#1=X(('a','b'/* ' */),'c');",
            "#1=X('a'\t,#2);#2=X('c');",
            "#1=X('a' \r\n\x0c)\n;#2=X('c');",
            "#1=X('a'\"\0,#2);#2=X('c');",
            "#1=X('a'\\N\\,#2);#2=X('c');",
            "#1=X('a' \\F\\);#2=X('c');",
            "#1=X('5' wide',#2);",
            "#1=X('5' wide',#2);#2=X('c');",
            "#1=X('a' #2,'b');",
            "#1=X('a'',#2);#3=X(',#4);",
            "#1=X('5''' ,'(5'' \r\n\")');",
        ] {
            let says = "OCCT ends a text in it where STEP doesn't";
            assert_eq!(wrong(data).as_deref(), Some(says), "{data}");
        }
        for data in [
            "#1=X(#2147483647);#002147483647=X();",
            "#1=X('#0');/*#0=X();*/",
            "#=X(#);",
            "",
            "#1=X('&SCOPE','a/*b*/',/*c*/'d',/*&SCOPE*/#2)/*e*/;/*f*/",
            "#1=SCOPE(&X,ENDSCOPE);",
            "#1=X('a' \r\n\" ,'b'\n);",
            "#1=X('a\t,b','5''\t,','\\N\\',\t'c','''','d''');",
        ] {
            assert_eq!(wrong(data), None, "{data}");
        }
        // However it begins that OCCT takes for a STEP file, and no other.
        for (begins, is_step) in [
            ("ISO-10303-21;", true),
            ("iso-10303-21;", true),
            ("STEP;", true),
            ("/* #1 */ /***/\nStep;", true),
            ("/* ISO-10303-21;", false),
            ("ISO-10303-22;", true),
            ("ISO 10303-21;", false),
            ("ISO-10303-21", false),
            ("STEPS;", false),
            ("", false),
        ] {
            let wrong = misread(format!("{begins}#0=X();").as_bytes());
            assert_eq!(wrong.is_some(), is_step, "{begins}");
        }
    }

    /// A map, a frame to frame, two parts, and two shapes, each of its kinds; a camera's map; and
    /// what's none of those.
    const HELD: &str = "#1=REPRESENTATION_MAP(#90,#7);#2=CAMERA_USAGE(#90,#7);\
        #3=ITEM_DEFINED_TRANSFORMATION('','',#90,#91);\
        #4=PRODUCT_DEFINITION('','',#92,#93);\
        #5=PRODUCT_DEFINITION_WITH_ASSOCIATED_DOCUMENTS('','',#92,#93,(#94));\
        #6=SHAPE_REPRESENTATION('',(#90),#95);#7=ADVANCED_BREP_SHAPE_REPRESENTATION('',(#96),#95);\
        #8=SHAPE_REPRESENTATION_WITH_PARAMETERS('',(#90),#95);\
        #9=( REPRESENTATION('',(#90),#95) SHAPE_REPRESENTATION() TESSELLATED_SHAPE_REPRESENTATION() );\
        #10=( DRAUGHTING_MODEL() REPRESENTATION('',(#90),#95) SHAPE_REPRESENTATION() );\
        #11=REPRESENTATION('',(#90),#95);#12=PRODUCT_DEFINITION_SHAPE('','',#4);\
        #13=CONTEXT_DEPENDENT_SHAPE_REPRESENTATION(#97,#12);";

    #[test]
    fn a_use_is_known_by_its_kind_or_by_what_it_refers_to() {
        let used_by = |more: &str| {
            // Each map gone by, so that neither is a use of its own, and the transformation,
            // which is one whatever goes by it.
            let gone_by = "#50=MAPPED_ITEM('',#1,#90);#51=MAPPED_ITEM('',#2,#90);";
            let mut uses = stated(format!("{HELD}{gone_by}{more}").as_bytes()).uses;
            assert!(uses.remove(&3) && uses.remove(&50) && uses.remove(&51));
            uses.into_iter().collect::<Vec<_>>()
        };
        assert_eq!(used_by(""), [0; 0]);
        for is_one in [
            // By its kind, whatever it refers to.
            "MAPPED_ITEM('',$,$)",
            "ITEM_DEFINED_TRANSFORMATION('','',$,$)",
            "NEXT_ASSEMBLY_USAGE_OCCURRENCE('','','',$,#98,$)",
            "SPECIFIED_HIGHER_USAGE_OCCURRENCE('','','',$,$,$,$,$)",
            "SUPPLIED_PART_RELATIONSHIP('','','',$,$)",
            "SHAPE_REPRESENTATION_RELATIONSHIP('','',$,$)",
            "( REPRESENTATION_RELATIONSHIP('','',$,$) \
             REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION($) SHAPE_REPRESENTATION_RELATIONSHIP() )",
            "( X() PRODUCT_DEFINITION_RELATIONSHIP('','','',$,$) )",
            // Of no kind that is one, by what it's between: a map, a transformation, two parts,
            // or two shapes, or the one twice.
            "XMAPPED_ITEM('',#1,$)",
            "TACTILE_CAMERA_IMAGE('',#2,#90)",
            "X('',#3)",
            "X(#4,#5)",
            "X(#5,'',#5)",
            "( X(#4) Y(#4) )",
            "REPRESENTATION_RELATIONSHIP('','',#6,#7)",
            "X(#8,#9)",
        ] {
            assert_eq!(used_by(&format!("#60={is_one};")), [60], "{is_one}");
        }
        for is_none in [
            "X('')",
            "PRODUCT_DEFINITION_SHAPE('','',#5)",
            "SHAPE_DEFINITION_REPRESENTATION(#12,#7)",
            "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION(#60,#12)",
            "MECHANICAL_DESIGN_AND_DRAUGHTING_RELATIONSHIP('','',#10,#7)",
            "REPRESENTATION_RELATIONSHIP('','',#11,#7)",
            "X(#4,#7)",
            "X(#4,(#5))",
            "X((#1),(#3),'#1')",
            "mapped_item('',#90)",
        ] {
            assert_eq!(used_by(&format!("#60={is_none};")), [0; 0], "{is_none}");
        }
    }

    #[test]
    fn a_map_nothing_goes_by_is_a_use_itself() {
        assert_eq!(stated(HELD.as_bytes()).uses, BTreeSet::from([1, 2, 3]));
        // It's gone by where it's referred to itself, by whatever does, and not in a list.
        for (more, uses) in [
            ("#60=MAPPED_ITEM('',#1,#90);", &[2, 3, 60][..]),
            ("#60=X(#1);", &[2, 3, 60]),
            ("#60=X((#1));", &[1, 2, 3]),
            ("#60=XCAMERA_IMAGE('',#2,#90);", &[1, 3, 60]),
        ] {
            let uses = uses.iter().copied().collect();
            let stated = stated(format!("{HELD}{more}").as_bytes());
            assert_eq!(stated.uses, uses, "{more}");
        }
    }

    #[test]
    fn the_statements_occt_read_are_those_the_file_has_each_in_its_place() {
        let stated = stated(b"FILE_NAME('');#7=X();#5=X(#7);/*#6=X();*/#30=(A()B());");
        assert_eq!(stated.statements, [7, 5, 30]);
        for (read, from) in [
            (&[7, 5, 30][..], None),
            (&[7, 5], Some(30)),
            (&[5, 30], Some(7)),
            (&[7, 5, 31], Some(30)),
            (&[7, 5, 30, 31], Some(31)),
            (&[], Some(7)),
        ] {
            let says = from.map(|number| {
                format!("OCCT doesn't read the statements that are in it, from #{number} on")
            });
            assert_eq!(stated.unlike(read), says, "{read:?}");
        }
        assert_eq!(Stated::default().unlike(&[]), None);
    }

    #[test]
    fn what_a_part_has_for_its_shape_is_named_if_its_kind_isnt_one() {
        for (kind, is_named) in [
            ("SHAPE_REPRESENTATION('',(),#9)", false),
            ("( REPRESENTATION('',(),#9) SHAPE_REPRESENTATION() )", false),
            ("REPRESENTATION('',(),#9)", true),
            ("DRAUGHTING_MODEL('',(),#9)", true),
            (
                "( DRAUGHTING_MODEL() REPRESENTATION('',(),#9) SHAPE_REPRESENTATION() )",
                true,
            ),
        ] {
            for of in [
                "SHAPE_DEFINITION_REPRESENTATION(#1,#2)",
                "( PROPERTY_DEFINITION_REPRESENTATION(#1,#2) SHAPE_DEFINITION_REPRESENTATION() )",
            ] {
                let file = format!("#1=PRODUCT_DEFINITION_SHAPE('','',#8);#2={kind};#3={of};");
                let named = if is_named { &[2][..] } else { &[] };
                let items = stated(file.as_bytes()).items;
                assert_eq!(items, named.iter().copied().collect(), "{kind}, {of}");
            }
            // Another property's may be of any kind.
            let of = "PROPERTY_DEFINITION_REPRESENTATION(#1,#2)";
            let file = format!("#1=PROPERTY_DEFINITION('','',#8);#2={kind};#3={of};");
            assert_eq!(stated(file.as_bytes()).items, BTreeSet::new(), "{kind}");
        }
    }

    #[test]
    fn an_item_of_a_shape_is_a_solid_unless_its_a_use_or_of_a_kind_that_isnt_one() {
        let items = |file: &str| {
            stated(file.as_bytes())
                .items
                .into_iter()
                .collect::<Vec<_>>()
        };
        for may_be_one in [
            "MANIFOLD_SOLID_BREP('',#9)",
            "SWEPT_DISK_SOLID('',#9,5.,$,0.,100.)",
            "BLOCK('',#9,1.,2.,3.)",
            "XBLOCK('',#9,1.,2.,3.)",
            "CLOSED_SHELL('',(#9))",
            "ORIENTED_CLOSED_SHELL('',*,#9,.T.)",
            "( BLOCK(#9,1.,2.,3.) GEOMETRIC_REPRESENTATION_ITEM() REPRESENTATION_ITEM('') )",
            "TACTILE_ITEM('')",
        ] {
            let is = |shape: &str| items(&format!("#1={may_be_one};#2={shape};"));
            for shape in [
                "SHAPE_REPRESENTATION('',(#1),#9)",
                "XSHAPE_REPRESENTATION('',(#8,#1),#9)",
                "( REPRESENTATION('',(#1),#9) SHAPE_REPRESENTATION() )",
                "TESSELLATED_SHAPE_REPRESENTATION_WITH_ACCURACY_PARAMETERS('',(#1),#9,(1.))",
            ] {
                assert_eq!(is(shape), [1], "{may_be_one}, {shape}");
            }
            for no_shape in [
                "DRAUGHTING_MODEL('',(#1),#9)",
                "( DRAUGHTING_MODEL() REPRESENTATION('',(#1),#9) SHAPE_REPRESENTATION() )",
                "REPRESENTATION('',(#1),#9)",
                "SHAPE_REPRESENTATION('',(),#1)",
            ] {
                assert_eq!(is(no_shape), [0; 0], "{may_be_one}, {no_shape}");
            }
        }
        for is_none in [
            "MAPPED_ITEM('',#8,#9)",
            "XMAPPED_ITEM('',#3,#9)",
            "AXIS2_PLACEMENT_3D('',#9,$,$)",
            "TRIMMED_CURVE('',#9,(),(),.T.,.PARAMETER.)",
            "( BOUNDED_CURVE() B_SPLINE_CURVE(3,(#9),.U.,.F.,.F.) CURVE() )",
            "OPEN_SHELL('',(#9))",
            "TRIANGULATED_FACE('',#9,3,(),$,(),((1,2,3)))",
            "TESSELLATED_SOLID('',(#9),$)",
            "( MEASURE_REPRESENTATION_ITEM() REPRESENTATION_ITEM('') )",
        ] {
            let map = "#3=REPRESENTATION_MAP(#9,#7);";
            let file = format!("#1={is_none};#2=SHAPE_REPRESENTATION('',(#1),#9);{map}");
            assert_eq!(items(&file), [0; 0], "{is_none}");
        }
    }

    #[test]
    fn every_use_stated_has_an_account_and_every_one_gone_by_is_stated() {
        let all = [
            (1, Fate::Placed),
            (2, Fate::Shown),
            (3, Fate::Bare),
            (4, Fate::Left),
            (5, Fate::Under),
            (6, Fate::Placed),
        ];
        let accounted = BTreeMap::from(all);
        let stated = BTreeSet::from([1, 2, 3, 4, 5, 6]);
        let uses = StepUses {
            placed: 2,
            shown: 1,
            bare: 1,
            left: 2,
        };
        assert_eq!(
            account(&stated, &accounted),
            Ok((uses, BTreeSet::from([4, 5])))
        );
        // The first of those stated with no account.
        for missing in 1..=6 {
            let mut fewer = accounted.clone();
            fewer.remove(&missing);
            assert_eq!(account(&stated, &fewer), Err(missing));
        }
        assert_eq!(account(&stated, &BTreeMap::new()), Err(1));
        // And of those gone by, or said to be left out, that aren't; not of the rest.
        for (more, fate) in all {
            let mut fewer = stated.clone();
            fewer.remove(&more);
            let account = account(&fewer, &accounted).map(|(uses, _)| uses.placed);
            match fate {
                Fate::Shown | Fate::Bare => assert_eq!(account, Ok(2)),
                _ => assert_eq!(account, Err(more)),
            }
        }
    }

    #[test]
    fn what_became_of_a_use_twice_over_is_the_worse_of_the_two_and_placed_over_nothing() {
        let order = [
            Fate::Bare,
            Fate::Shown,
            Fate::Under,
            Fate::Placed,
            Fate::Left,
        ];
        for (k, &one) in order.iter().enumerate() {
            for (n, &other) in order.iter().enumerate() {
                let mut uses = Uses::default();
                uses.say(7, one);
                uses.say(7, other);
                assert_eq!(uses.of(7), Some(order[k.max(n)]));
                assert_eq!(uses.iter().collect::<Vec<_>>(), [(7, order[k.max(n)])]);
            }
        }
        // None of no entity.
        let mut uses = Uses::default();
        uses.say(0, Fate::Left);
        assert_eq!((uses.of(0), uses.iter().count()), (None, 0));
    }
}
