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
//!   of two parts, or ties a shape to what isn't one, and it puts nothing anywhere;
//! - **bare** ([`Fate::Bare`]): nothing that OCCT goes through under it is a solid;
//! - **left out** ([`Fate::Left`]), and named in [`StepRead::left_out`](silico_protocol::StepRead):
//!   OCCT passes it by, or it isn't written as its kind is, so that what it says isn't known.
//!
//! None is passed by, or stood at a default, in silence. **And every place that refers to a solid
//! OCCT knows brought one in or is named,** a use or what a shape lists, but for four that no
//! exporter is known to write (docs/ports/step-import.md, *Places it says nothing of*): what
//! refers to one, however far, and OCCT doesn't go through is found by a walk up from the solids
//! ([`Stated::over`]), and named where a shape lists it or a use is of it.
//!
//! **And every solid a file states comes in, is counted among the triangles, or is named**, be it
//! under a use or not, whatever holds it. A statement states one if it writes the kind of one
//! anywhere in it ([`Stated::owed`]): nothing is worked out of where it stands. A kind OCCT has no
//! name for that is none of those, as a misspelt one is, is reported with how many statements have
//! it ([`StepRead::unknown`](silico_protocol::StepRead)): only a reader can say what it is.
//!
//! [`stated`] finds the uses by a plain scan of the file's text, with none of what OCCT made of
//! it: a use is known by how it's spelled or by what it refers to, so one that's misspelt, or of
//! a kind OCCT passes by, is found too. The reader's own account of them comes from OCCT's model
//! and the walk that places them. [`account`] holds the two to be the same. What OCCT reads as
//! something else and says nothing of, so that the two would hold to one wrong reading, refuses
//! the file first ([`Misread`], [`Stated::unlike`]).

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
/// where it's of several at once (`#12=(ONE(…) TWO(…));`), those written further in, as a value's
/// is, the entities it refers to itself, those in a list of its, however deep, and the first thing
/// OCCT misreads in it.
#[derive(Debug, Default, PartialEq, Eq)]
struct Statement<'a> {
    number: u32,
    kinds: Vec<&'a str>,
    within: Vec<&'a str>,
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
    /// between is lost, or is read as what it isn't, in the statement of this number, or, 0, in
    /// none.
    Text(u32),
    /// A comment that it goes on past the end of ([`past_the_comment`]).
    Comment,
}

impl fmt::Display for Misread<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            // However long it is.
            Misread::Number(number) => {
                let more = if number.len() > 20 { "…" } else { "" };
                write!(f, "no entity's number is {number:.20}{more}")
            }
            Misread::Scope => write!(f, "it has a &SCOPE, which STEP no longer does"),
            Misread::Text(0) => write!(f, "OCCT ends a text in its header where STEP doesn't"),
            Misread::Text(number) => {
                write!(f, "OCCT ends a text in #{number} where STEP doesn't")
            }
            Misread::Comment => write!(
                f,
                "it has a comment that ends with a line end between its * and its /"
            ),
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

    /// Whether it writes one of `kinds`, which are in order, anywhere in it.
    fn writes(&self, kinds: &[&str]) -> bool {
        let mut all = self.kinds.iter().chain(&self.within);
        all.any(|kind| kinds.binary_search(kind).is_ok())
    }
}

/// The kinds of solid that ISO 10303-42 has, as the schemas of AP203, AP214, and AP242 have it:
/// `solid_model`, `volume`, what a boolean is of and a CSG solid's primitives, and every kind
/// under each, but AP242's flat ones (docs/ports/step-import.md, *Every use is accounted for*).
const SOLIDS: [&str; 97] = [
    "BEZIER_VOLUME",
    "BLOCK",
    "BLOCK_VOLUME",
    "BOOLEAN_RESULT",
    "BOXED_HALF_SPACE",
    "BREP_WITH_VOIDS",
    "B_SPLINE_VOLUME",
    "B_SPLINE_VOLUME_WITH_KNOTS",
    "COMPLEX_SHELLED_SOLID",
    "CONVEX_HEXAHEDRON",
    "CSG_SOLID",
    "CYCLIDE_SEGMENT_SOLID",
    "CYLINDRICAL_VOLUME",
    "DOUBLE_OFFSET_SHELLED_SOLID",
    "ECCENTRIC_CONE",
    "ECCENTRIC_CONICAL_VOLUME",
    "EDGE_BLENDED_SOLID",
    "ELLIPSOID",
    "ELLIPSOID_VOLUME",
    "EXTRUDED_AREA_SOLID",
    "EXTRUDED_FACE_SOLID",
    "EXTRUDED_FACE_SOLID_WITH_DRAFT_ANGLE",
    "EXTRUDED_FACE_SOLID_WITH_MULTIPLE_DRAFT_ANGLES",
    "EXTRUDED_FACE_SOLID_WITH_TRIM_CONDITIONS",
    "FACETED_BREP",
    "FACETED_PRIMITIVE",
    "HALF_SPACE_SOLID",
    "HEXAHEDRON_VOLUME",
    "LOCALLY_REFINED_SPLINE_VOLUME",
    "MANIFOLD_SOLID_BREP",
    "MODIFIED_SOLID",
    "MODIFIED_SOLID_WITH_PLACED_CONFIGURATION",
    "PYRAMID_VOLUME",
    "QUASI_UNIFORM_VOLUME",
    "RATIONAL_B_SPLINE_VOLUME",
    "RATIONAL_LOCALLY_REFINED_SPLINE_VOLUME",
    "RECTANGULAR_PYRAMID",
    "REVOLVED_AREA_SOLID",
    "REVOLVED_FACE_SOLID",
    "REVOLVED_FACE_SOLID_WITH_TRIM_CONDITIONS",
    "RIGHT_ANGULAR_WEDGE",
    "RIGHT_CIRCULAR_CONE",
    "RIGHT_CIRCULAR_CYLINDER",
    "RULED_SURFACE_SWEPT_AREA_SOLID",
    "SCULPTURED_SOLID",
    "SHELLED_SOLID",
    "SOLID_MODEL",
    "SOLID_REPLICA",
    "SOLID_WITH_ANGLE_BASED_CHAMFER",
    "SOLID_WITH_CHAMFERED_EDGES",
    "SOLID_WITH_CIRCULAR_PATTERN",
    "SOLID_WITH_CIRCULAR_POCKET",
    "SOLID_WITH_CIRCULAR_PROTRUSION",
    "SOLID_WITH_CONICAL_BOTTOM_ROUND_HOLE",
    "SOLID_WITH_CONSTANT_RADIUS_EDGE_BLEND",
    "SOLID_WITH_CURVED_SLOT",
    "SOLID_WITH_DEPRESSION",
    "SOLID_WITH_DOUBLE_OFFSET_CHAMFER",
    "SOLID_WITH_FLAT_BOTTOM_ROUND_HOLE",
    "SOLID_WITH_GENERAL_POCKET",
    "SOLID_WITH_GENERAL_PROTRUSION",
    "SOLID_WITH_GROOVE",
    "SOLID_WITH_HOLE",
    "SOLID_WITH_INCOMPLETE_CIRCULAR_PATTERN",
    "SOLID_WITH_INCOMPLETE_RECTANGULAR_PATTERN",
    "SOLID_WITH_POCKET",
    "SOLID_WITH_PROTRUSION",
    "SOLID_WITH_RECTANGULAR_PATTERN",
    "SOLID_WITH_RECTANGULAR_POCKET",
    "SOLID_WITH_RECTANGULAR_PROTRUSION",
    "SOLID_WITH_SHAPE_ELEMENT_PATTERN",
    "SOLID_WITH_SINGLE_OFFSET_CHAMFER",
    "SOLID_WITH_SLOT",
    "SOLID_WITH_SPHERICAL_BOTTOM_ROUND_HOLE",
    "SOLID_WITH_STEPPED_ROUND_HOLE",
    "SOLID_WITH_STEPPED_ROUND_HOLE_AND_CONICAL_TRANSITIONS",
    "SOLID_WITH_STRAIGHT_SLOT",
    "SOLID_WITH_TEE_SECTION_SLOT",
    "SOLID_WITH_THROUGH_DEPRESSION",
    "SOLID_WITH_TRAPEZOIDAL_SECTION_SLOT",
    "SOLID_WITH_VARIABLE_RADIUS_EDGE_BLEND",
    "SPHERE",
    "SPHERICAL_VOLUME",
    "SURFACE_CURVE_SWEPT_AREA_SOLID",
    "SWEPT_AREA_SOLID",
    "SWEPT_DISK_SOLID",
    "SWEPT_FACE_SOLID",
    "TETRAHEDRON",
    "TETRAHEDRON_VOLUME",
    "THICKENED_FACE_SOLID",
    "TOROIDAL_VOLUME",
    "TORUS",
    "TRACK_BLENDED_SOLID",
    "TRACK_BLENDED_SOLID_WITH_END_CONDITIONS",
    "UNIFORM_VOLUME",
    "VOLUME",
    "WEDGE_VOLUME",
];

/// What's held as triangles, which are counted and never read.
const TRIANGLES: [&str; 2] = ["TESSELLATED_SHELL", "TESSELLATED_SOLID"];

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

/// What `file` states, by its text alone, each by its number.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Stated<'a> {
    /// Its statements, in order.
    pub(super) statements: Vec<u32>,
    /// What it calls their kinds, and how many are of each.
    pub(super) kinds: BTreeMap<&'a str, u32>,
    /// The first thing in it that OCCT reads as something else, and says nothing of.
    pub(super) misread: Option<String>,
    /// The uses of a shape: a statement of one of [`USES`]; one of any other kind that refers to
    /// what only a use does, a map, a transformation between frames, two parts, or two shapes; and
    /// a map nothing refers to, whose item is gone.
    pub(super) uses: BTreeSet<u32>,
    /// What comes in or is named: what writes one of [`SOLIDS`], whatever it is besides and
    /// whatever holds it; a closed shell that a shape lists by itself; and what a definition gives
    /// for a shape that's a drawing's, or of another kind that isn't one's, of which OCCT makes
    /// nothing. OCCT passes by a solid of a kind it doesn't know, as `SWEPT_DISK_SOLID` is, and
    /// says nothing of one it knows and makes nothing of, as `BLOCK` is.
    pub(super) owed: BTreeSet<u32>,
    /// How many write one of [`TRIANGLES`].
    pub(super) triangulated: u32,
    /// What its shapes list.
    listed: BTreeSet<u32>,
    /// What each refers to, and that one, in order; but none of one that's counted among the
    /// triangles, which may name the solid they're of.
    references: Vec<(u32, u32)>,
}

impl Stated<'_> {
    /// What refers to one of `solids`, however far: a walk up from those, on which each statement
    /// is gone through once.
    pub(super) fn over(&self, solids: &BTreeSet<u32>) -> BTreeSet<u32> {
        let mut over = BTreeSet::new();
        let mut next: Vec<u32> = solids.iter().copied().collect();
        while let Some(one) = next.pop() {
            let first = self.references.partition_point(|&(to, _)| to < one);
            let by = self.references.get(first..).unwrap_or_default().iter();
            for &(_, by) in by.take_while(|&&(to, _)| to == one) {
                if over.insert(by) {
                    next.push(by);
                }
            }
        }
        over
    }

    /// What a shape lists that's `over` a solid and that OCCT doesn't go through: neither one of
    /// the `solids` nor a use, whose account says what became of it.
    pub(super) fn passed_by(
        &self,
        over: &BTreeSet<u32>,
        solids: &BTreeSet<u32>,
    ) -> impl Iterator<Item = u32> {
        let is_passed_by = move |one: &u32| {
            over.contains(one) && !solids.contains(one) && !self.uses.contains(one)
        };
        self.listed.iter().copied().filter(is_passed_by)
    }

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

/// Whether `file` begins as OCCT has a STEP file begin (`step.lex`): with `ISO-10303-21;`, any
/// number for its number, or `STEP;`, past what says nothing to OCCT. It reads no other.
pub(super) fn begins_as_step(file: &[u8]) -> bool {
    let mut rest = file;
    loop {
        rest = match rest {
            [0 | b' ' | b'\t' | b'\r' | b'\n', more @ ..] => more,
            [b'/', b'*', more @ ..] => {
                let Some(end) = more.windows(2).position(|two| two == b"*/") else {
                    return false;
                };
                more.get(end + 2..).unwrap_or_default()
            }
            _ => break,
        };
    }
    let end = rest.iter().position(|&byte| byte == b';');
    let word = end.and_then(|end| rest.get(..end)).unwrap_or_default();
    let is_a_number = |byte: &u8| byte.is_ascii_digit() || *byte == b'-';
    match word.split_at_checked(3) {
        Some((iso, number)) if iso.eq_ignore_ascii_case(b"ISO") => number.iter().all(is_a_number),
        _ => word.eq_ignore_ascii_case(b"STEP"),
    }
}

/// What `file` states ([`Stated`]).
pub(super) fn stated(file: &[u8]) -> Stated<'_> {
    let [mut maps, mut moves, mut parts, mut shapes] = [const { BTreeSet::new() }; 4];
    let [mut listed, mut defined] = [const { BTreeSet::<u32>::new() }; 2];
    let mut misread = None;
    statements(file, |one| {
        misread = misread.or(one.misread);
        if one.is_any(&["SHAPE_DEFINITION_REPRESENTATION"]) {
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
            listed.extend(&one.lists);
            &mut shapes
        } else {
            return;
        };
        of.insert(one.number);
    });
    let mut all = Stated {
        misread: misread.map(|one| one.to_string()),
        ..Stated::default()
    };
    let mut gone_by = BTreeSet::new();
    statements(file, |one| {
        all.statements.push(one.number);
        for kind in one.kinds.iter().copied().collect::<BTreeSet<_>>() {
            *all.kinds.entry(kind).or_default() += 1;
        }
        let to = |some: &BTreeSet<u32>| one.refers_to.iter().filter(|at| some.contains(at)).count();
        gone_by.extend(one.refers_to.iter().filter(|at| maps.contains(at)));
        if one.is_any(&USES) || to(&maps) > 0 || to(&moves) > 0 || to(&parts) > 1 || to(&shapes) > 1
        {
            all.uses.insert(one.number);
        }
        let is_a_shell = one.is_any(&["CLOSED_SHELL", "ORIENTED_CLOSED_SHELL"]);
        if one.writes(&SOLIDS) || (is_a_shell && listed.contains(&one.number)) {
            all.owed.insert(one.number);
        }
        if one.writes(&TRIANGLES) {
            all.triangulated += 1;
        } else {
            let to = one.refers_to.iter().chain(&one.lists);
            all.references.extend(to.map(|&to| (to, one.number)));
        }
    });
    all.references.sort_unstable();
    all.uses.extend(maps.difference(&gone_by));
    all.owed.extend(defined.difference(&shapes));
    all.listed = listed;
    all
}

/// Gives `each` of the statements of `file`, an exchange structure of ISO 10303-21, in order, its
/// texts, comments, and brackets as the standard's grammar has them. Text and comments say
/// nothing, and what no number names is passed by. A kind is a word with a parenthesis after it:
/// `.BLOCK.` is none, but a value.
fn statements<'a>(file: &'a [u8], mut each: impl FnMut(&Statement<'a>)) {
    let mut at = 0;
    let mut one = Statement::default();
    let (mut depth, mut several) = (0usize, false);
    // The word that nothing but blanks and comments has followed, a kind's if a parenthesis does.
    let mut word: Option<&str> = None;
    // Past the run of bytes from `from` that `is` takes.
    let run = |from: usize, is: fn(&u8) -> bool| {
        let rest = file.get(from..).unwrap_or_default();
        from + rest.iter().take_while(|&byte| is(byte)).count()
    };
    while let Some(&byte) = file.get(at) {
        at += 1;
        let before = word.take();
        match byte {
            b'\'' => {
                let is_misread;
                (at, is_misread) = past_the_text(file, at);
                if is_misread {
                    one.misread = one.misread.or(Some(Misread::Text(one.number)));
                }
            }
            b'/' if file.get(at) == Some(&b'*') => {
                let is_misread;
                (at, is_misread) = past_the_comment(file, at + 1);
                if is_misread {
                    one.misread = one.misread.or(Some(Misread::Comment));
                }
                word = before;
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
                } else {
                    one.lists.push(number);
                }
                if !digits.is_empty() && !(1..=i32::MAX as u32).contains(&number) {
                    let digits = std::str::from_utf8(digits).ok();
                    one.misread = one.misread.or(digits.map(Misread::Number));
                }
            }
            b'&' => {
                let name = file.get(at..run(at, is_of_a_word)).unwrap_or_default();
                if name.to_ascii_uppercase().starts_with(b"SCOPE") {
                    one.misread = one.misread.or(Some(Misread::Scope));
                }
            }
            b'(' => {
                let of = if depth == usize::from(several) {
                    &mut one.kinds
                } else {
                    &mut one.within
                };
                of.extend(before);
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
                word = file
                    .get(at - 1..end)
                    .and_then(|word| std::str::from_utf8(word).ok());
                at = end;
            }
            _ if byte == b' ' || byte.is_ascii_control() => word = before,
            _ => {}
        }
    }
    // One that the file ends in is none, but for what's wrong with it.
    if one.misread.is_some() {
        each(&one);
    }
}

/// Past the comment that `from` is in, or past all of `file`; and whether its end is one that OCCT
/// doesn't see. By ISO 10303-21 a control character says nothing, wherever it is, and a line end
/// is one; but OCCT ends a comment only where its `*` and its `/` are side by side, and goes on
/// past any other end to a later one's, through the statements between.
fn past_the_comment(file: &[u8], from: usize) -> (usize, bool) {
    // Past the last `*`, with nothing but control characters after it.
    let mut starred = None;
    for (past, &byte) in zip(from + 1.., file.get(from..).unwrap_or_default()) {
        match (byte, starred) {
            (b'*', _) => starred = Some(past),
            (b'/', Some(star)) => return (past, star + 1 != past),
            _ if byte.is_ascii_control() => {}
            _ => starred = None,
        }
    }
    (file.len(), false)
}

/// Past the text that `from` is in, as ISO 10303-21 has it: past the first apostrophe by itself,
/// two together being one in the text, and one after `\S\` a letter's there. And whether OCCT ends
/// it elsewhere. OCCT ends one at the first apostrophe, whichever, with a comma or a closing
/// parenthesis after it and nothing but spaces, line ends, and quotation marks between: so it goes
/// on past the end where a comment, a tab, or anything else is there, and stops short of it at two
/// before a comma.
fn past_the_text(file: &[u8], from: usize) -> (usize, bool) {
    let ends_for_occt = |at: usize| {
        let mut rest = file.get(at..).unwrap_or_default().iter();
        let next = rest.find(|byte| !matches!(byte, b' ' | b'\r' | b'\n' | b'"'));
        matches!(next, Some(b',' | b')'))
    };
    // The first byte from `at` on but control characters, which say nothing, and past it.
    let next = |at: usize| {
        zip(at + 1.., file.get(at..).unwrap_or_default()).find(|(_, byte)| !byte.is_ascii_control())
    };
    let past = |at: usize, what: u8| {
        next(at)
            .filter(|&(_, &byte)| byte == what)
            .map(|(at, _)| at)
    };
    let mut at = from;
    while let Some((after, &byte)) = next(at) {
        // Past one character of the text, and whether an apostrophe ends what writes it.
        let (after, is_apostrophe) = match byte {
            b'\'' => match past(after, b'\'') {
                Some(two) => (two, true),
                None => return (after, !ends_for_occt(after)),
            },
            b'\\' => match past(after, b'S').and_then(|at| past(at, b'\\')) {
                Some(page) => next(page).map_or((page, false), |(at, byte)| (at, *byte == b'\'')),
                None => (past(after, b'\\').unwrap_or(after), false),
            },
            _ => (after, false),
        };
        if is_apostrophe && ends_for_occt(after) {
            return (after, true);
        }
        at = after;
    }
    (file.len(), false)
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
            // The `*` that begins a comment doesn't end it, and a `/` by itself begins none.
            ("/*/#9=Y();*/#1=X(/*/#8*/#2);", one(1, &["X"], &[2])),
            ("#1=X(/,#2)/;", one(1, &["X"], &[2])),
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
            // However deep, and in a value of a kind of its own.
            ("#1=X((#2),#3,(#4,(#5)));", &[2, 4, 5]),
            ("#1=X('',SET((#2,#3)),#4);", &[2, 3]),
            (
                "#1=( ONE('',(#2),#3) TWO() THREE((#4,(#5)),#6) );",
                &[2, 4, 5],
            ),
            ("#1=X(#2);", &[]),
            ("#1=( ONE(#2) );", &[]),
        ] {
            assert_eq!(lists(file), [(1, lists_it.to_vec())], "{file}");
        }
    }

    #[test]
    fn a_kind_written_further_in_is_none_of_the_statements_own_and_a_value_is_no_kind() {
        for (file, own, within) in [
            ("#1=X(Y(1.),(Z (#2)),#3);", &["X"][..], &["Y", "Z"][..]),
            ("#1=( A(Y(1.)) B(((Z(2.)))) );", &["A", "B"], &["Y", "Z"]),
            // Whatever says nothing is between a kind and its parenthesis.
            ("#1=X\r\n\t\0/* ( */ (Y /**//**/ (1.));", &["X"], &["Y"]),
            // A value, a text, and a word that something else is after.
            (
                "#1=X(.BLOCK.,'BLOCK(',BLOCK,(1.),\"BLOCK\"(1.),BLOCK#2(1.),BLOCK''(1.));",
                &["X"],
                &[],
            ),
        ] {
            let mut all = Vec::new();
            statements(file.as_bytes(), |one| {
                all.push((one.kinds.clone(), one.within.clone()));
            });
            assert_eq!(all, [(own.to_vec(), within.to_vec())], "{file}");
        }
    }

    #[test]
    fn what_occt_would_misread_is_found_wherever_it_is() {
        let wrong = |data: &str| stated(format!("ISO-10303-21;DATA;{data}").as_bytes()).misread;
        for (data, number) in [
            ("#0=X();", "0"),
            ("#1=X();#00=X();#0=X();", "00"),
            ("#1=X(#0);", "0"),
            ("#1=X('',((#2,#2147483648)));", "2147483648"),
            ("#1=X(LENGTH(#4294967396));", "4294967396"),
            ("#99999999999999999999=X(#0);", "99999999999999999999"),
            ("#1=X(#123456789012345678901);", "12345678901234567890…"),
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
        // A text that ends before more than spaces, or before anything else that ends none; one
        // that goes on after two apostrophes, or after one that's a letter's; and each of those
        // through control characters, which say nothing.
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
            "#1=X('\\S\\',#2);/*',#3);/**/",
            "#1=X('\\\\\\S\\' )',#2);",
            "#1=X('5'\n',#2);",
            "#1=X('\\\nS\0\\\r',#2);/*',#3);/**/",
        ] {
            let says = "OCCT ends a text in #1 where STEP doesn't";
            assert_eq!(wrong(data).as_deref(), Some(says), "{data}");
        }
        for (data, number) in [
            ("#1=X();#7=X('a'\t,#2);#8=X('c');", 7),
            ("#1=X();#7=X();('a'\t);#8=X('c');", 0),
            ("#3=X(#4,'a'\t", 3),
        ] {
            let says = match number {
                0 => "OCCT ends a text in its header where STEP doesn't".to_owned(),
                number => format!("OCCT ends a text in #{number} where STEP doesn't"),
            };
            assert_eq!(wrong(data), Some(says), "{data}");
        }
        // A comment with no end that OCCT sees, whatever ends it for STEP, in a statement or
        // not.
        for data in [
            "/* a *\n/ #1=X();/* */",
            "#1=X(/* *\r\n/ #2);/* */",
            "/**\0/#1=X();",
            "/***\t/#1=X();",
            "/* / * \n *\n/#1=X();",
        ] {
            let says = "it has a comment that ends with a line end between its * and its /";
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
            // A letter's apostrophe with more of the text after it, a page's name, and a
            // backslash by itself.
            "#1=X('\\S\\'5','\\PA\\','\\\\','a\\S','\\S');",
            // A comment ends at the first end it has, and one of stars at its last.
            "/* * / /* **/#1=X();/***//****/#2=X();",
            "/* a *\n",
        ] {
            assert_eq!(wrong(data), None, "{data}");
        }
        // Wherever it is, whatever the file begins with: OCCT passes by a control character
        // there too.
        for begins in ["", "\0ISO-10303-21;", "/* */ISO-10303-21;"] {
            let wrong = stated(format!("{begins}#0=X();").as_bytes()).misread;
            let says = Some("no entity's number is 0".to_owned());
            assert_eq!(wrong, says, "{begins}");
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
            let of = stated(format!("{HELD}{more}").as_bytes()).uses;
            assert_eq!(of, uses, "{more}");
        }
    }

    #[test]
    fn the_statements_occt_read_are_those_the_file_has_each_in_its_place() {
        let stated = stated(b"FILE_NAME('');#7=X();#5=X(#7,Y(1.));/*#6=X();*/#30=(A()B()A());");
        assert_eq!(stated.statements, [7, 5, 30]);
        // Each statement once, though it says a kind twice.
        assert_eq!(stated.kinds, BTreeMap::from([("A", 1), ("B", 1), ("X", 2)]));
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
            // Two of AP242's special kinds of one, whose names don't end as its does.
            ("SHAPE_REPRESENTATION_WITH_PARAMETERS('',(),#9)", false),
            (
                "TESSELLATED_SHAPE_REPRESENTATION_WITH_ACCURACY_PARAMETERS('',(),#9,(1.))",
                false,
            ),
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
                assert_eq!(owed(&file), named, "{kind}, {of}");
            }
            // Another property's may be of any kind.
            let of = "PROPERTY_DEFINITION_REPRESENTATION(#1,#2)";
            let file = format!("#1=PROPERTY_DEFINITION('','',#8);#2={kind};#3={of};");
            assert_eq!(owed(&file), [0; 0], "{kind}");
        }
    }

    /// The [`Stated::owed`] of `file`.
    fn owed(file: &str) -> Vec<u32> {
        stated(file.as_bytes()).owed.into_iter().collect()
    }

    #[test]
    fn a_statement_that_writes_a_kind_of_solid_is_owed_whatever_else_it_is() {
        assert!(SOLIDS.is_sorted_by(|one, next| one < next));
        for kind in SOLIDS {
            // Whatever holds it, or nothing; of one kind or several, a use's among them; in
            // another's place; and one written across lines.
            for one in [
                format!("{kind}('');"),
                format!("( GEOMETRIC_REPRESENTATION_ITEM() {kind}(#9) REPRESENTATION_ITEM('') );"),
                format!("( {kind}(#9) MAPPED_ITEM(#8,#9) REPRESENTATION_ITEM('') );"),
                format!("SHAPE_REPRESENTATION('',({kind}('',#9,1.)),#9);"),
                format!("X({kind}(#9));"),
                format!("{kind}\r\n /* a solid */ ('');"),
            ] {
                for holder in [
                    "",
                    "#2=SHAPE_REPRESENTATION('',(#1),#9);",
                    "#2=DRAUGHTING_MODEL('',(#1),#9);",
                    "#2=X('',#1);",
                ] {
                    assert_eq!(owed(&format!("#1={one}{holder}")), [1], "{one} {holder}");
                }
            }
            // Its name as a value, as text, in a comment, or as part of another's.
            for none in [
                format!("X(.{kind}.);"),
                format!("X('{kind}(');"),
                format!("X(/*{kind}*/(#9));"),
                format!("X{kind}('');"),
                format!("{kind}_X('');"),
            ] {
                assert_eq!(owed(&format!("#1={none}")), [0; 0], "{none}");
            }
        }
        // The flat ones of AP242, a frame, triangles, and a kind misspelt or not known.
        for kind in [
            "CSG_SOLID_2D",
            "CIRCULAR_AREA",
            "AXIS2_PLACEMENT_3D",
            "TESSELLATED_SOLID",
            "XBLOCK",
            "block",
            "TACTILE_ITEM",
        ] {
            let file = format!("#1={kind}('');#2=SHAPE_REPRESENTATION('',(#1),#9);");
            assert_eq!(owed(&file), [0; 0], "{kind}");
        }
    }

    #[test]
    fn a_closed_shell_is_owed_where_a_shape_lists_it_by_itself() {
        for shell in [
            "CLOSED_SHELL('',(#9))",
            "ORIENTED_CLOSED_SHELL('',*,#9,.T.)",
        ] {
            for (holder, is_owed) in [
                ("SHAPE_REPRESENTATION('',(#1),#9)", true),
                ("XSHAPE_REPRESENTATION('',(#8,#1),#9)", true),
                (
                    "( REPRESENTATION('',(#1),#9) SHAPE_REPRESENTATION() )",
                    true,
                ),
                (
                    "TESSELLATED_SHAPE_REPRESENTATION_WITH_ACCURACY_PARAMETERS('',(#1),#9,(1.))",
                    true,
                ),
                // In its place, a solid's or a drawing's, and in no shape.
                ("SHAPE_REPRESENTATION('',(),#1)", false),
                ("BREP_WITH_VOIDS('',#8,(#1))", false),
                ("DRAUGHTING_MODEL('',(#1),#9)", false),
                (
                    "( DRAUGHTING_MODEL() REPRESENTATION('',(#1),#9) SHAPE_REPRESENTATION() )",
                    false,
                ),
                ("REPRESENTATION('',(#1),#9)", false),
                ("X('',(#1),#9)", false),
            ] {
                let mut all = owed(&format!("#1={shell};#2={holder};"));
                // The solid in its own right.
                all.retain(|&one| one != 2);
                let is = if is_owed { &[1][..] } else { &[] };
                assert_eq!(all, is, "{shell}, {holder}");
            }
            // And an open one isn't.
            let open = shell.replace("CLOSED", "OPEN");
            let file = format!("#1={open};#2=SHAPE_REPRESENTATION('',(#1),#9);");
            assert_eq!(owed(&file), [0; 0], "{open}");
        }
    }

    #[test]
    fn what_refers_to_a_solid_however_far_is_found_and_each_gone_through_once() {
        let over = |file: &str, solids: &[u32]| -> Vec<u32> {
            let solids = solids.iter().copied().collect();
            stated(file.as_bytes()).over(&solids).into_iter().collect()
        };
        let two = "#1=S();#2=S();#3=X(#1);#4=X(#2,#1);#5=X(#6);#6=X();";
        for (file, solids, all) in [
            // By itself, in a list, in a value, and among several kinds; and what refers to those.
            (
                "#1=S();#2=X(#1);#3=X((#9,#1));#4=X('',Y((#1)));#5=(A()B(#1));#6=X(#3);#7=X(#8);",
                &[1][..],
                &[2, 3, 4, 5, 6][..],
            ),
            // In no order of their numbers, and round to where it began.
            ("#9=X(#3);#3=X(#9,#5);#5=S(#9);", &[5], &[3, 5, 9]),
            (two, &[1, 2], &[3, 4]),
            (two, &[2], &[4]),
            (two, &[], &[]),
            (two, &[7], &[]),
            // Not past triangles, which are counted, and may name the solid they're of.
            (
                "#1=S();#2=TESSELLATED_SOLID('',(#9),#1);#3=X((#2));#4=X(#1);",
                &[1],
                &[4],
            ),
        ] {
            assert_eq!(over(file, solids), all, "{file}, {solids:?}");
        }
        // As deep as a file may have it.
        let deep = 200_000;
        let mut file = "#1=S();".to_owned();
        for n in 2..=deep {
            file.push_str(&format!("#{n}=X(#{});", n - 1));
        }
        assert_eq!(over(&file, &[1]), (2..=deep).collect::<Vec<u32>>());
    }

    #[test]
    fn what_a_shape_lists_that_refers_to_a_solid_is_passed_by_unless_its_a_solid_or_a_use() {
        // The solid 1, in the shape 2; and in the shape 3, an item that maps that, a frame, a
        // style of the solid, and one of the frame. A drawing's own style is none of a shape's.
        let file = "#1=MANIFOLD_SOLID_BREP('',#90);#2=SHAPE_REPRESENTATION('',(#8,#1),#91);\
                    #3=SHAPE_REPRESENTATION('',(#4,#8,#6,#7),#91);#4=MAPPED_ITEM('',#5,#8);\
                    #5=REPRESENTATION_MAP(#8,#2);#6=STYLED_ITEM('',(#92),#1);\
                    #7=STYLED_ITEM('',(#92),#8);#8=AXIS2_PLACEMENT_3D('',#93,$,$);\
                    #9=DRAUGHTING_MODEL('',(#10),#91);#10=STYLED_ITEM('',(#92),#1);";
        let stated = stated(file.as_bytes());
        let solids = BTreeSet::from([1]);
        let over = stated.over(&solids);
        assert_eq!(over, BTreeSet::from([2, 3, 4, 5, 6, 9, 10]));
        let passed_by: Vec<u32> = stated.passed_by(&over, &solids).collect();
        assert_eq!(passed_by, [6]);
    }

    #[test]
    fn what_is_held_as_triangles_is_counted_once_a_statement_moved_or_not() {
        for (file, triangulated) in [
            ("#1=TESSELLATED_SOLID('',(#9),$);", 1),
            (
                "#1=TESSELLATED_SHELL('',(#9),$);#2=TESSELLATED_SOLID('',(#9),$);",
                2,
            ),
            // Moved, as AP242 writes one: of several kinds at once.
            (
                "#1=( GEOMETRIC_REPRESENTATION_ITEM() REPOSITIONED_TESSELLATED_ITEM(#8) \
                 REPRESENTATION_ITEM('') TESSELLATED_ITEM() TESSELLATED_SHELL((#9),$) );",
                1,
            ),
            (
                "#1=( TESSELLATED_SHELL((#9),$) TESSELLATED_SOLID((#9),$) );",
                1,
            ),
            ("#1=X(TESSELLATED_SOLID('',(#9),$));", 1),
            (
                "#1=TESSELLATED_FACE('',#9,3,(),$);#2=X('TESSELLATED_SOLID(');",
                0,
            ),
        ] {
            let stated = stated(file.as_bytes());
            assert_eq!(stated.triangulated, triangulated, "{file}");
            assert!(stated.owed.is_empty(), "{file}");
        }
    }

    #[test]
    fn a_file_begins_as_step_where_its_first_word_is_steps() {
        for begins in [
            "ISO-10303-21;",
            "iso-10303-21;HEADER;",
            "ISO;",
            "STEP;",
            "Step;",
            "\0\0 \t\r\nISO-10303-21;",
            "/* ISO; */ISO-10303-21;",
            "/**//***/ /*/ */\n/* a\n*b*/ISO-10303-21;",
        ] {
            assert!(begins_as_step(begins.as_bytes()), "{begins:?}");
        }
        for other in [
            "",
            ";",
            "ISO-10303-21",
            "ISO-10303-21 ;",
            "ISO-10303-21A;",
            "ISOS;",
            "STEPS;",
            "STE;",
            "HEADER;ISO-10303-21;",
            "END-ISO-10303-21;",
            "\u{feff}ISO-10303-21;",
            "\x0cISO-10303-21;",
            "'ISO-10303-21;",
            "/ISO-10303-21;",
            "/* ISO-10303-21;",
            "/*/ISO-10303-21;",
            "{\"silico\": 1};",
        ] {
            assert!(!begins_as_step(other.as_bytes()), "{other:?}");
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
