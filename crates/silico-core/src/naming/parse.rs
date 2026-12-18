//! Silico's form of a name read back (M2.8): exactly the grammar [`Name`]'s `Display` writes,
//! nothing looser, so a name a document stores is either one a map can hold or refused,
//! saying where. The form leaves out what isn't a name's identity (OCCT's raw positions,
//! an element's last operation). Each feature's type is read from the text (N8), never
//! taken from what the feature is now: a name whose feature has another type now reads,
//! and finds nothing (`reference_broken`). `operation_of` says only which features there
//! are, and which make no solid. A modified element's name is its source's (N7), so a name
//! read is never [`Name::Modified`].
//!
//! Bounded as the builder bounds names: at most 256 levels deep, a `~n` a level, and at
//! most 4,096 names written out.
//!
//! ```text
//! name     = base ( "~" count )*
//! base     = feature "." type "." kind index                         by its number
//!          | feature "." type "." kind "(" source ( ", " source )* ")"   derived (1 to 5)
//!          | feature "." type "." kind "(U" [ place ] " " name ( ", " name )* ")"
//!                                                  from the elements above (1 to 5)
//!          | feature "." type "." kind "(L " name ( ", " name )* ")"  from those below (1 to 5)
//!          | feature ".sketch." ( "Edge" | "Vertex" ) "." id     a sketch's curve or point
//!          | feature "." type "." kind "(" ( "C" | "S" ) instance " " name ")"
//!                                  a copy (scheme 6, N10): `C` of a tool's element, `S` of
//!                                  the base solid's, placed at `instance`
//! source   = ( "M" | "G" | "I" ) [ place ] " " [ role " " ] name
//!                                  a role under `hole` only, its name a sketch's point
//!                                  (scheme 8, docs/ports/hole.md, 7.6); `turn` count under
//!                                  `helix` and `helix_cut` only, `G`, its name a sketch's
//!                                  curve or point, count 1 to 2^32 − 1 (the gate alone
//!                                  caps a helix's turns), required where a curve's face
//!                                  or a point's edge is named (docs/ports/helix.md, 7.5)
//! role     = "top" | "bore_wall" | "bore_floor" | "sink" | "wall" | "floor" | "tip"
//!                                  a profile curve's: under `Face` or `Edge`
//!          | "rim" | "bore_rim" | "bore_corner" | "bore_step" | "sink_rim" | "sink_step"
//!          | "shoulder" | "tip_shoulder" | "apex"
//!                                  a profile point's: under `Edge` or `Vertex`
//! place    = count "/" count                                 rank/size, size >= 2
//! instance = offset ( "," offset )*     one a direction, direction 1's first, the last 1 or more
//! offset   = "0" | a number from 1, no leading zero, at most 2^32 - 1
//! type     = "box" | "cylinder" | "sphere" | "cone" | "torus"   a primitive's: by number only
//!          | "cut" | "fuse" | "common" | "fillet" | "chamfer"   an operation's: any form, its
//!          | "pad" | "pocket" | "revolve" | "groove"            number the last resort, unstable
//!          | "linear_pattern" | "polar_pattern" | "mirror"      the only ones that copy
//!          | "shell"                                            scheme 7's (a shell's wall)
//!          | "hole"                                             scheme 8's, its sources' roles
//!          | "helix" | "helix_cut"                              the helix's, its sources' turns
//!          | "sweep" | "sweep_cut"                              scheme 11's, a path sweep's (sweep.md,
//!                                  section 3), its sources the profile's and the path's
//!          | "sketch"                    `Face1` (its only region), its IDs, `U` and `L` only
//! kind     = "Vertex" | "Edge" | "Face" | "Solid"
//! id       = 8 characters of the ID alphabet
//! count    = a number from 1, no leading zero, at most 2^32 - 1
//! ```
//!
//! A sketch's elements are in no solid, so a name that is one, whole, is refused: they
//! appear only as sources in what a feature made of them (docs/design/m3.6-sketch-features.md,
//! S4).
//!
//! A role is read by the type word its text writes too: refused under any word but `hole`,
//! on a source that isn't a sketch's point, a point's role under `Face` or a curve's under
//! `Vertex`, and a role the grammar hasn't, each at its column; and a hole's source that's a
//! sketch's point is refused without its role, which every element a hole makes of one has.
//!
//! A copy is read by the type word its text writes (N8, N10), whatever the feature is now:
//! refused under a word that copies nothing, with more offsets than its word has directions
//! (two for `linear_pattern`, one for `polar_pattern` and `mirror`), in any spelling but an
//! instance's one (`C`, `C0`, `C2,0`, `C02`, `C2,`), as a tool's copy (`C`) of anything
//! but a sweep's element (a tool is always a sweep step), or as a solid's copy (`S`) of a
//! sketch's element, which is in no solid. An instance the feature doesn't make reads, and
//! finds nothing.

use std::num::NonZeroU32;
use std::sync::Arc;

use super::build::{MOST_DEPTH, MOST_SOURCES, MOST_WEIGHT};
use super::{
    Copied, Instance, Name, OpCode, Place, PrimitiveKind, Raw, Relation, Role, Source, TypeWord,
};
use crate::document::{ElementId, FeatureId, Made, Operation};
use crate::kernel::{ElementKind, ElementRef};

/// Why a name's text isn't a name: what's wrong, and where (the column, from 1, in
/// characters: the text is ASCII up to where it goes wrong).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameError {
    pub column: usize,
    pub why: String,
}

impl std::fmt::Display for NameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}, at column {}", self.why, self.column)
    }
}

impl Name {
    /// The name `text` writes, if it's one: `operation_of` says what each feature it names
    /// is (`None` for a feature there's no such thing as, and a sketch, which makes no
    /// solid: their names are refused). The type each name writes is read as written,
    /// whatever the feature is now.
    pub fn parse(
        text: &str,
        operation_of: &dyn Fn(&FeatureId) -> Option<Maker>,
    ) -> Result<Name, NameError> {
        Self::read(text, operation_of, false)
    }

    /// The name `text` writes, as [`parse`](Self::parse) reads it, of a model rather than of
    /// a feature's place in a document (a selection's: it has no place in the timeline), so
    /// a feature `operation_of` doesn't know is "no feature ... in the model".
    pub(crate) fn parse_in_model(
        text: &str,
        operation_of: &dyn Fn(&FeatureId) -> Option<Maker>,
    ) -> Result<Name, NameError> {
        Self::read(text, operation_of, true)
    }

    fn read(
        text: &str,
        operation_of: &dyn Fn(&FeatureId) -> Option<Maker>,
        in_model: bool,
    ) -> Result<Name, NameError> {
        let mut reader = Reader {
            text: text.as_bytes(),
            at: 0,
            weight: 0,
            height: 0,
            operation_of,
            in_model,
        };
        let name = reader.name(0)?;
        if reader.at != reader.text.len() {
            return Err(reader.error("more after the name"));
        }
        Ok(name)
    }
}

/// What a feature is now: a primitive, of this kind, or an operation (a sketch's is its
/// faces'). A name's own type is read from its text (N8); this says only which features
/// there are, which is a sketch (whose elements are in no solid), and, for messages, what
/// each is now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Maker {
    Itself(PrimitiveKind),
    By(OpCode),
}

impl Maker {
    /// The type the feature is now, as its elements' names write it.
    pub fn type_word(self) -> TypeWord {
        match self {
            Maker::Itself(kind) => TypeWord::Primitive(kind),
            Maker::By(op) => TypeWord::Operation(op),
        }
    }

    /// How a document's feature makes its elements; none for a plane, which makes none and
    /// is referenced by its ID (docs/ports/construction-planes.md, section 7.6), so a name
    /// that mentions one names nothing.
    pub fn of(operation: &Operation) -> Option<Maker> {
        #[cfg(test)]
        MAKERS_READ.with(|read| read.set(read.get() + 1));
        Some(match operation.made() {
            Made::Primitive(primitive) => Maker::Itself(PrimitiveKind::of(&primitive)),
            Made::Boolean(op) => Maker::By(op.into()),
            Made::Fillet { .. } => Maker::By(OpCode::Fillet),
            Made::Chamfer { .. } => Maker::By(OpCode::Chamfer),
            Made::Sketch => Maker::By(OpCode::Sketch),
            Made::SketchFeature(kind) => Maker::By(kind.into()),
            Made::Pattern(kind) => Maker::By(kind.into()),
            Made::Shell { .. } => Maker::By(OpCode::Shell),
            Made::Draft { .. } => Maker::By(OpCode::Draft),
            Made::Hole => Maker::By(OpCode::Hole),
            Made::Loft { adds: true } => Maker::By(OpCode::Loft),
            Made::Loft { adds: false } => Maker::By(OpCode::LoftCut),
            Made::Plane => return None,
        })
    }
}

#[cfg(test)]
thread_local! {
    /// How many features' makers ([`Maker::of`]) this thread has read.
    static MAKERS_READ: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// How many features' makers ([`Maker::of`]) this thread has read so far: a test's count of
/// the features a plan or a read looked at to know what they make.
#[cfg(test)]
pub(crate) fn makers_read() -> u64 {
    MAKERS_READ.with(std::cell::Cell::get)
}

/// Every type word, as a message lists them: `box`, ..., `chamfer`.
fn words() -> String {
    TypeWord::all()
        .map(|made| format!("`{}`", made.word()))
        .collect::<Vec<_>>()
        .join(", ")
}

/// How a base name begins: a whole name (by number, or a sketch's by ID), or the feature,
/// operation, and kind of one whose sources or elements above or below follow.
enum Head {
    Whole(Name),
    Parts(FeatureId, OpCode, ElementKind),
}

struct Reader<'a> {
    text: &'a [u8],
    at: usize,
    /// The names read so far, written out.
    weight: u64,
    /// How deep the name last read is, itself and the longest chain of names inside it,
    /// each `~n` a level, as the builder counts a map's names.
    height: u32,
    operation_of: &'a dyn Fn(&FeatureId) -> Option<Maker>,
    /// Whether the name is of a model (a selection's), not of a place in a document.
    in_model: bool,
}

impl Reader<'_> {
    fn error(&self, why: &str) -> NameError {
        NameError {
            column: self.at + 1,
            why: why.to_owned(),
        }
    }

    fn peek(&self) -> Option<u8> {
        self.text.get(self.at).copied()
    }

    fn eat(&mut self, expected: &str) -> bool {
        let found = self
            .text
            .get(self.at..)
            .is_some_and(|rest| rest.starts_with(expected.as_bytes()));
        if found {
            self.at += expected.len();
        }
        found
    }

    fn expect(&mut self, expected: &str) -> Result<(), NameError> {
        if self.eat(expected) {
            Ok(())
        } else {
            Err(self.error(&format!("expected {expected:?}")))
        }
    }

    /// A name, `depth` names inside another.
    fn name(&mut self, depth: u32) -> Result<Name, NameError> {
        if depth >= MOST_DEPTH {
            return Err(self.too_deep());
        }
        let mut name = self.base(depth)?;
        // Each `~n` a level on top of the name's own, as the builder counts it, and the
        // whole name's depth bounded, not one level's chain (the review found chains on
        // top of chains reading as a name 4,096 deep): no deeper than a map's names, so
        // nothing that walks a name read overflows a stack.
        // (The height comes back in a field, not with the name: a larger return value on
        // every level made a 256-deep name's frames overflow a 2 MB stack.)
        let mut height = self.height;
        while self.eat("~") {
            height += 1;
            if height > MOST_DEPTH {
                return Err(self.too_deep());
            }
            self.weight += 1;
            if self.weight > MOST_WEIGHT {
                return Err(self.error(&format!(
                    "a name of more than {MOST_WEIGHT} names written out, which no map holds"
                )));
            }
            let ordinal = self.count()?;
            name = Name::Duplicate {
                name: Arc::new(name),
                ordinal,
            };
        }
        self.height = height;
        Ok(name)
    }

    /// The text, `word` and a `.` put in where the reader is, as an example of what to write:
    /// the name as given, with what it lacks, if it's short; or its start, if not (an
    /// example quotes a name, and a name can be long).
    fn with_word(&self, word: &str) -> String {
        const SHOWN: usize = 200;
        let before = String::from_utf8_lossy(self.text.get(..self.at).unwrap_or_default());
        let after = String::from_utf8_lossy(self.text.get(self.at..).unwrap_or_default());
        if self.text.len() <= SHOWN {
            format!("{before}{word}.{after}")
        } else {
            format!("{before}{word}.…")
        }
    }

    /// A name deeper than [`MOST_DEPTH`], counting its `~n`s: deeper than a reference can
    /// be, though a map can hold one a level deeper, a duplicate (`~n`) of a name at the
    /// bound, which no reference may name.
    fn too_deep(&self) -> NameError {
        self.error(&format!(
            "a name nested more than {MOST_DEPTH} deep, deeper than a reference can be"
        ))
    }

    fn base(&mut self, depth: u32) -> Result<Name, NameError> {
        // What comes before any name inside this one, read by a function of its own, so this
        // one's frame, which every level of a nested name holds, stays small (a 256-deep
        // name's frames overflowed a 2 MB stack once this read sketches' forms too).
        let (feature, operation, kind) = match self.head(depth)? {
            Head::Whole(name) => return Ok(name),
            Head::Parts(feature, operation, kind) => (feature, operation, kind),
        };
        if matches!(self.peek(), Some(b'C' | b'S')) {
            return self.copy(depth, feature, operation, kind);
        }
        let mut tallest = 0;
        let name = if self.eat("U") {
            let place = self.place()?;
            self.expect(" ")?;
            let upper = Arc::new(self.name(depth + 1)?);
            tallest = tallest.max(self.height);
            let mut more = Vec::new();
            while self.eat(", ") {
                if more.len() + 1 >= MOST_SOURCES {
                    return Err(self.error(&format!("more than {MOST_SOURCES} elements above")));
                }
                more.push(Arc::new(self.name(depth + 1)?));
                tallest = tallest.max(self.height);
            }
            Name::Upper {
                feature,
                operation,
                kind,
                upper,
                more,
                place,
                // Not a name's identity: FreeCAD's count, which the text doesn't hold.
                nth: Raw(NonZeroU32::MIN),
            }
        } else if self.eat("L ") {
            let first = Arc::new(self.name(depth + 1)?);
            tallest = tallest.max(self.height);
            let mut more = Vec::new();
            while self.eat(", ") {
                if more.len() + 1 >= MOST_SOURCES {
                    return Err(self.error(&format!("more than {MOST_SOURCES} elements below")));
                }
                more.push(Arc::new(self.name(depth + 1)?));
                tallest = tallest.max(self.height);
            }
            Name::Lower {
                feature,
                operation,
                kind,
                first,
                more,
            }
        } else {
            let first = self.source(depth, operation, kind)?;
            tallest = tallest.max(self.height);
            let mut more = Vec::new();
            while self.eat(", ") {
                if more.len() + 1 >= MOST_SOURCES {
                    return Err(self.error(&format!("more than {MOST_SOURCES} sources")));
                }
                more.push(self.source(depth, operation, kind)?);
                tallest = tallest.max(self.height);
            }
            Name::Derived {
                feature,
                operation,
                kind,
                first,
                more,
            }
        };
        self.expect(")")?;
        // Every level counted, not only a `~n`'s (the review found 255 levels on top of a
        // chain read as a name 511 deep).
        self.height = tallest + 1;
        if self.height > MOST_DEPTH {
            return Err(self.too_deep());
        }
        Ok(name)
    }

    /// A base name's feature, type, and kind, and, for a name by number or by ID, the whole
    /// name; refused where they can't begin a name.
    #[inline(never)]
    fn head(&mut self, depth: u32) -> Result<Head, NameError> {
        let start = self.at;
        // Every name written out counts, as the builder's bound counts them.
        self.weight += 1;
        if self.weight > MOST_WEIGHT {
            return Err(self.error(&format!(
                "a name of more than {MOST_WEIGHT} names written out, which no map holds"
            )));
        }
        let feature = self.feature()?;
        let Some(maker) = (self.operation_of)(&feature) else {
            self.at = start;
            let place = if self.in_model {
                "in the model"
            } else {
                "before this one"
            };
            return Err(self.error(&format!("no feature {feature} {place}")));
        };
        // A sketch's elements are in no solid: a name that's one, whole, names nothing a
        // reference can take (S4).
        if depth == 0 && maker == Maker::By(OpCode::Sketch) {
            self.at = start;
            return Err(self.error(&format!(
                "{feature} is a sketch: its elements are in no solid; name what a feature made of it"
            )));
        }
        self.expect(".")?;
        // Every element says the type of the feature that made it (`box.`, `cut.`).
        let Some(made) = self.type_word() else {
            return Err(self.error(&format!(
                "expected the type of the feature that made the element ({}), as `{}`",
                words(),
                self.with_word(maker.type_word().word())
            )));
        };
        let sketch = made == TypeWord::Operation(OpCode::Sketch);
        let kind_at = self.at;
        let kind = self.kind()?;
        if self.peek() == Some(b'.') {
            if !sketch {
                return Err(self.error(&format!(
                    "a {} names its elements by number or by how they came about; only a sketch's are by ID",
                    made.word()
                )));
            }
            if !matches!(kind, ElementKind::Edge | ElementKind::Vertex) {
                self.at = kind_at;
                return Err(self.error(
                    "a sketch names its curves (`Edge.`) and points (`Vertex.`) by ID; its only region is `Face1`",
                ));
            }
            self.at += 1;
            let id = self.element_id()?;
            self.height = 1;
            return Ok(Head::Whole(Name::Sketch { feature, kind, id }));
        }
        if !self.eat("(") {
            let index = self.count()?;
            if sketch && !(kind == ElementKind::Face && index.get() == 1) {
                self.at = kind_at;
                return Err(self.error(
                    "a sketch names its curves and points by ID (`Edge.<id>`, `Vertex.<id>`), and its only region `Face1`: no other number",
                ));
            }
            self.height = 1;
            return Ok(Head::Whole(Name::Element {
                feature,
                made,
                element: ElementRef {
                    kind,
                    index: index.get(),
                },
            }));
        }
        // A sketch derives nothing: its forms in parentheses are from above or below.
        if sketch && !matches!(self.peek(), Some(b'U' | b'L')) {
            return Err(self.error(
                "a sketch derives nothing: only a circle's vertex (`U`) and a region of several (`L`) are named in parentheses",
            ));
        }
        match made {
            TypeWord::Operation(operation) => Ok(Head::Parts(feature, operation, kind)),
            TypeWord::Primitive(primitive) => {
                self.at = kind_at;
                Err(self.error(&format!(
                    "a {} makes its elements itself: it names them by their numbers",
                    primitive.word()
                )))
            }
        }
    }

    /// The rest of a copy's name, from its letter (`C` or `S`) on: what `feature`'s
    /// `operation` made of an element of a tool or of its base solid, placed at an
    /// instance (N10).
    #[inline(never)]
    fn copy(
        &mut self,
        depth: u32,
        feature: FeatureId,
        operation: OpCode,
        kind: ElementKind,
    ) -> Result<Name, NameError> {
        let Some(directions) = operation.directions() else {
            return Err(self.error(&format!(
                "a {} copies nothing: only a linear_pattern, polar_pattern, or mirror names an element by its copy (`(C…)` or `(S…)`)",
                operation.word()
            )));
        };
        let copied = if self.eat("C") {
            Copied::Tool
        } else {
            self.expect("S")?;
            Copied::Solid
        };
        let mut offsets = Vec::new();
        // Where the last offset begins.
        let last_at = loop {
            let at = self.at;
            offsets.push(self.offset()?);
            if !self.eat(",") {
                break at;
            }
            if offsets.len() == directions {
                // At the `,` that begins one offset too many.
                self.at -= 1;
                return Err(self.error(&match directions {
                    1 => format!(
                        "a {}'s copy is placed along one direction: its instance is one offset",
                        operation.word()
                    ),
                    _ => format!(
                        "a {}'s copy is placed along at most {directions} directions: its instance is at most {directions} offsets",
                        operation.word()
                    ),
                }));
            }
        };
        // The one spelling: no trailing zero, so neither the original (every offset 0) nor
        // an instance written with a zero more than it has.
        let instance = match (offsets.last(), Instance::new(&offsets)) {
            (Some(&last), Some(instance)) if last > 0 => instance,
            _ => {
                self.at = last_at;
                return Err(self.error(
                    "an instance's last offset is 1 or more: trailing zeros are left off, and the original is no copy",
                ));
            }
        };
        self.expect(" ")?;
        let inner_at = self.at;
        let of = self.name(depth + 1)?;
        let end = self.at;
        // Where the inner name writes its type, past its feature's ID and its `.`.
        self.at = inner_at + crate::document::ID_LENGTH + 1;
        let made = of.type_word();
        if !copied.wraps(made) {
            return Err(self.error(&match copied {
                Copied::Tool => format!(
                    "a copy marked `C` is of a tool's element, a pad's, pocket's, revolve's, or groove's, and a {made}'s isn't one: a copy of the base solid's element is marked `S`"
                ),
                Copied::Solid => "a copy marked `S` is of the base solid's element, and a sketch's elements are in no solid".to_owned(),
            }));
        }
        self.at = end;
        self.expect(")")?;
        self.height += 1;
        if self.height > MOST_DEPTH {
            return Err(self.too_deep());
        }
        Ok(Name::Copy {
            feature,
            operation,
            kind,
            copied,
            instance,
            of: Arc::new(of),
        })
    }

    /// An instance's offset: 0, or a number from 1 without a leading zero, that fits in 32
    /// bits.
    fn offset(&mut self) -> Result<u32, NameError> {
        if self.peek() == Some(b'0') {
            self.at += 1;
            if self.peek().is_some_and(|b| b.is_ascii_digit()) {
                self.at -= 1;
                return Err(self.error("an offset is 0 or a number without a leading zero"));
            }
            return Ok(0);
        }
        if !self.peek().is_some_and(|b| b.is_ascii_digit()) {
            return Err(self.error("expected an offset, a whole number from 0"));
        }
        Ok(self.count()?.get())
    }

    /// A source of an element of `kind` that `operation` made, `depth` names inside
    /// another; [`Reader::height`] its name's.
    fn source(
        &mut self,
        depth: u32,
        operation: OpCode,
        kind: ElementKind,
    ) -> Result<Source, NameError> {
        let relation = if self.eat("M") {
            Relation::Modified
        } else if self.eat("G") {
            Relation::Generated
        } else if self.eat("I") {
            Relation::Inside
        } else {
            return Err(self.error("expected a source: `M`, `G`, or `I`"));
        };
        let place = self.place()?;
        self.expect(" ")?;
        let turn_at = self.at;
        let turn = self.turn(operation)?;
        let role = self.role(operation, kind)?;
        let name_at = self.at;
        let name = self.name(depth + 1)?;
        let name = self.turned(
            turn.map(|turn| (turn, turn_at)),
            name_at,
            name,
            (operation, kind),
            relation,
        )?;
        let point = matches!(
            name,
            Name::Sketch {
                kind: ElementKind::Vertex,
                ..
            }
        );
        let name = match role {
            Some(role) if point => Name::Role {
                role,
                point: Arc::new(name),
            },
            Some(role) => {
                self.at = name_at;
                return Err(self.error(&format!(
                    "a role ({}) is of the profile drawn at a hole's point: the name after it is a sketch's point (`<sketch>.sketch.Vertex.<id>`)",
                    role.word()
                )));
            }
            None if operation == OpCode::Hole && point => {
                self.at = name_at;
                return Err(self.error(
                    "a hole names what its profile made at a sketch's point by the profile's role, before the point (`G wall <sketch>.sketch.Vertex.<id>`)",
                ));
            }
            None => name,
        };
        // A role or a turn is a level of its own, as the builder counts it.
        if role.is_some() || matches!(name, Name::Turn { .. }) {
            self.height += 1;
            self.weight += 1;
            if self.weight > MOST_WEIGHT {
                return Err(self.error(&format!(
                    "a name of more than {MOST_WEIGHT} names written out, which no map holds"
                )));
            }
        }
        Ok(Source {
            relation,
            place,
            // Not a name's identity: what OCCT's list said, which the text doesn't hold.
            position: Raw(None),
            name: Arc::new(name),
        })
    }

    /// A source's turn and its space, if the text writes one here: `turn` and a count, 1 to
    /// 2^32 − 1 (docs/ports/helix.md, 7.5), under a helix or a helix cut only. The grammar
    /// holds no cap of turns: the gate's alone does (decision 9, as amended), so raising it
    /// needs no new scheme, and a turn past a helix's is a name of nothing, found or not as
    /// any name is.
    fn turn(&mut self, operation: OpCode) -> Result<Option<NonZeroU32>, NameError> {
        let rest = self.text.get(self.at..).unwrap_or_default();
        if !rest.starts_with(b"turn") || !rest.get(4).is_some_and(u8::is_ascii_digit) {
            return Ok(None);
        }
        if !matches!(operation, OpCode::Helix | OpCode::HelixCut) {
            return Err(self.error(&format!(
                "a turn is a helix's: a {}'s sources have none",
                operation.word()
            )));
        }
        self.at += 4;
        let turn = self.count()?;
        self.expect(" ")?;
        Ok(Some(turn))
    }

    /// `name`, a source of an element of `kind` that `operation` made, `relation` its, in
    /// `turn` if the text wrote one (and where, its name at `name_at`): a helix's side and
    /// where its turns meet are named by their turn, and nothing else is (docs/ports/helix.md,
    /// 7.5). A turn is of what the helix generated from a sketch's curve or point (or a
    /// circle's vertex): a curve's names the face it swept or the edge where the turn ends;
    /// a point's, the edge it swept or the vertex where the turn ends. Under a helix, what a
    /// turn names, a face from a curve or an edge from a point, is refused without one.
    fn turned(
        &mut self,
        turn: Option<(NonZeroU32, usize)>,
        name_at: usize,
        name: Name,
        (operation, kind): (OpCode, ElementKind),
        relation: Relation,
    ) -> Result<Name, NameError> {
        let of_sketch_element = name.type_word() == TypeWord::Operation(OpCode::Sketch)
            && matches!(name.kind(), ElementKind::Edge | ElementKind::Vertex);
        // Whether `kind` is what the element swept (a curve's face, a point's edge), or
        // where a turn ends (a curve's edge, a point's vertex); none for any other pair.
        let swept =
            match (name.kind(), kind) {
                (ElementKind::Edge, ElementKind::Face)
                | (ElementKind::Vertex, ElementKind::Edge) => Some(true),
                (ElementKind::Edge, ElementKind::Edge)
                | (ElementKind::Vertex, ElementKind::Vertex) => Some(false),
                _ => None,
            };
        let Some((turn, turn_at)) = turn else {
            if matches!(operation, OpCode::Helix | OpCode::HelixCut)
                && relation == Relation::Generated
                && of_sketch_element
                && swept == Some(true)
            {
                self.at = name_at;
                return Err(self.error(
                    "a helix names what it swept by its turn, before the sketch's element (`G turn1 <sketch>.sketch.Edge.<id>`)",
                ));
            }
            return Ok(name);
        };
        if !of_sketch_element {
            self.at = name_at;
            return Err(self.error(
                "a turn is of a sketch's curve or point (`<sketch>.sketch.Edge.<id>`, `<sketch>.sketch.Vertex.<id>`)",
            ));
        }
        if swept.is_none() {
            self.at = turn_at;
            let made = match name.kind() {
                ElementKind::Edge => {
                    "a curve's turn names the face it swept or the edge where the turn ends"
                }
                _ => "a point's turn names the edge it swept or the vertex where the turn ends",
            };
            return Err(self.error(&format!("a turn names no {} here: {made}", kind.word())));
        }
        if relation != Relation::Generated {
            self.at = turn_at;
            return Err(self.error("a turn is of what a helix generated (`G`)"));
        }
        Ok(Name::Turn {
            turn,
            of: Arc::new(name),
        })
    }

    /// A source's role and its space, if the text writes one here: a word of lower-case
    /// letters and `_` and a space, which no feature's ID begins (an ID is eight characters
    /// with no space). Refused under any operation but a hole, of a kind the role's sweep
    /// makes none of, or not one of the grammar's roles.
    fn role(&mut self, operation: OpCode, kind: ElementKind) -> Result<Option<Role>, NameError> {
        let rest = self.text.get(self.at..).unwrap_or_default();
        let length = rest
            .iter()
            .take_while(|b| b.is_ascii_lowercase() || **b == b'_')
            .count();
        if length == 0 || rest.get(length) != Some(&b' ') {
            return Ok(None);
        }
        let word = std::str::from_utf8(rest.get(..length).unwrap_or_default()).unwrap_or("");
        let Some(role) = Role::NAMED.into_iter().find(|role| role.word() == word) else {
            let roles: Vec<&str> = Role::NAMED.iter().map(|role| role.word()).collect();
            return Err(self.error(&format!(
                "`{word}` isn't a role a hole's name writes: one of {}",
                roles.join(", ")
            )));
        };
        if operation != OpCode::Hole {
            return Err(self.error(&format!(
                "a role (`{word}`) is a hole's: a {}'s sources have none",
                operation.word()
            )));
        }
        if !role.makes(kind) {
            let made = match role.kind() {
                ElementKind::Edge => "a curve's role names a face it sweeps, or its seam (an edge)",
                _ => "a point's role names the circle it sweeps (an edge), or itself (a vertex)",
            };
            return Err(self.error(&format!("`{word}` names no {}: {made}", kind.word())));
        }
        self.at += length + 1;
        Ok(Some(role))
    }

    /// A place, `rank/size`, if the text says one here.
    fn place(&mut self) -> Result<Option<Place>, NameError> {
        if !self.peek().is_some_and(|b| b.is_ascii_digit()) {
            return Ok(None);
        }
        let rank = self.count()?;
        self.expect("/")?;
        let size = self.count()?;
        if size.get() < 2 {
            return Err(self.error("a place is among 2 or more"));
        }
        if rank > size {
            return Err(self.error("a place's rank is at most its group's size"));
        }
        Ok(Some(Place { rank, size }))
    }

    /// A sketch element's ID.
    fn element_id(&mut self) -> Result<ElementId, NameError> {
        let end = (self.at + crate::document::ID_LENGTH).min(self.text.len());
        let id = self
            .text
            .get(self.at..end)
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .and_then(ElementId::new)
            .ok_or_else(|| self.error("expected a sketch element's ID"))?;
        self.at = end;
        Ok(id)
    }

    fn feature(&mut self) -> Result<FeatureId, NameError> {
        let end = (self.at + crate::document::ID_LENGTH).min(self.text.len());
        let id = self
            .text
            .get(self.at..end)
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .and_then(FeatureId::new)
            .ok_or_else(|| self.error("expected a feature's ID"))?;
        self.at = end;
        Ok(id)
    }

    /// A feature's type and its `.`, if the text says one here.
    fn type_word(&mut self) -> Option<TypeWord> {
        TypeWord::all().find(|made| self.eat(&format!("{}.", made.word())))
    }

    fn kind(&mut self) -> Result<ElementKind, NameError> {
        for (word, kind) in [
            ("Vertex", ElementKind::Vertex),
            ("Edge", ElementKind::Edge),
            ("Face", ElementKind::Face),
            ("Solid", ElementKind::Solid),
        ] {
            if self.eat(word) {
                return Ok(kind);
            }
        }
        Err(self.error("expected `Vertex`, `Edge`, `Face`, or `Solid`"))
    }

    /// A number from 1, written without a leading zero, that fits in 32 bits.
    fn count(&mut self) -> Result<NonZeroU32, NameError> {
        let start = self.at;
        while self.peek().is_some_and(|b| b.is_ascii_digit()) {
            self.at += 1;
        }
        let digits = self.text.get(start..self.at).unwrap_or_default();
        let at_start = |reader: &mut Self, why: &str| {
            reader.at = start;
            reader.error(why)
        };
        match digits {
            [] => Err(at_start(self, "expected a number")),
            [b'0', ..] => Err(at_start(self, "a number from 1, without a leading zero")),
            _ => std::str::from_utf8(digits)
                .ok()
                .and_then(|d| d.parse::<NonZeroU32>().ok())
                .ok_or_else(|| at_start(self, "a number past 4294967295")),
        }
    }
}
