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
//! - **bare** ([`Fate::Bare`]): nothing under it has a solid;
//! - **left out** ([`Fate::Left`]), and named in [`StepRead::left_out`](silico_protocol::StepRead):
//!   OCCT passes it by, or it isn't written as its kind is, so that what it says isn't known.
//!
//! None is passed by, or stood at a default, in silence.
//!
//! [`stated`] finds the uses by a plain scan of the file's text, with none of what OCCT made of
//! it: a use is known by how it's spelled or by what it refers to, so one that's misspelt, or of
//! a kind OCCT passes by, is found too. The reader's own account of them comes from OCCT's model
//! and the walk that places them. [`account`] holds the two to be the same.

use std::collections::{BTreeMap, BTreeSet};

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
/// where it's of several at once (`#12=(ONE(…) TWO(…));`), the entities it refers to itself, not
/// those in a list, and the first number in it, its own or one it refers to in a list or out of
/// it, that no entity can have.
#[derive(Debug, Default, PartialEq, Eq)]
struct Statement<'a> {
    number: u32,
    kinds: Vec<&'a str>,
    refers_to: Vec<u32>,
    past: Option<&'a str>,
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
                || *kind == "SHAPE_REPRESENTATION_WITH_PARAMETERS"
        };
        self.kinds.iter().any(is_one) && !self.is_any(&["DRAUGHTING_MODEL"])
    }
}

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

/// The first number in `file`, if it begins as a STEP file does, that no entity can have: 0,
/// whose statement OCCT passes by, or one past 2³¹ − 1, which OCCT takes for another, the
/// remainder in 32 bits. In both it says nothing.
pub(super) fn past_any(file: &[u8]) -> Option<String> {
    let mut past = None;
    if is_step(file) {
        statements(file, |one| {
            past = past.take().or_else(|| one.past.map(str::to_owned));
        });
    }
    past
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

/// The uses of a shape `file` states, by its text alone, each by its number: a statement of one of
/// [`USES`]; one of any other kind that refers to what only a use does, a map, a transformation
/// between frames, two parts, or two shapes; and a map nothing refers to, whose item is gone.
pub(super) fn stated(file: &[u8]) -> BTreeSet<u32> {
    let [mut maps, mut moves, mut parts, mut shapes] = [const { BTreeSet::new() }; 4];
    statements(file, |one| {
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
    let mut uses = BTreeSet::new();
    let mut gone_by = BTreeSet::new();
    statements(file, |one| {
        let to = |some: &BTreeSet<u32>| one.refers_to.iter().filter(|at| some.contains(at)).count();
        gone_by.extend(one.refers_to.iter().filter(|at| maps.contains(at)));
        if one.is_any(&USES) || to(&maps) > 0 || to(&moves) > 0 || to(&parts) > 1 || to(&shapes) > 1
        {
            uses.insert(one.number);
        }
    });
    uses.extend(maps.difference(&gone_by));
    uses
}

/// Gives `each` of the statements of `file`, an exchange structure of ISO 10303-21, in order.
/// Text and comments say nothing, and what no number names is passed by.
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
            b'\'' => at = past_the_text(file, at),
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
                if depth == 0 {
                    one = Statement {
                        number,
                        ..Statement::default()
                    };
                    several = false;
                } else if depth == if several { 2 } else { 1 } {
                    one.refers_to.push(number);
                }
                if !digits.is_empty() && !(1..=i32::MAX as u32).contains(&number) {
                    one.past = one.past.or(std::str::from_utf8(digits).ok());
                }
            }
            b'(' => {
                several |= depth == 0 && one.kinds.is_empty();
                depth += 1;
            }
            b')' => depth = depth.saturating_sub(1),
            b';' => {
                if one.number != 0 || one.past.is_some() {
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
}

/// How far a comment goes on in `rest`, what's after its start: past its end, or all of it.
fn past_the_comment(rest: &[u8]) -> usize {
    let end = rest.windows(2).position(|two| two == b"*/");
    end.map_or(rest.len(), |end| end + 2)
}

/// Past the text that `from` is in: past the first apostrophe before a comma or a closing
/// parenthesis. (An apostrophe in a text is written as two, but some write one: `'5' long'`.)
fn past_the_text(file: &[u8], from: usize) -> usize {
    let mut at = from;
    while let Some(&byte) = file.get(at) {
        at += 1;
        if byte == b'\'' {
            let rest = file.get(at..).unwrap_or_default();
            let next = rest.iter().find(|byte| !byte.is_ascii_whitespace());
            if matches!(next, Some(b',' | b')')) {
                break;
            }
        }
    }
    at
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
            // Its text, with an apostrophe written twice, or once, and what's text no more.
            (
                "#1=X('a;b(#2','','it''s','5' long',')(',\n '#3' ,#4,'' );",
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

    #[test]
    fn a_number_no_entity_can_have_is_found_wherever_it_is_and_only_in_a_step_file() {
        let past = |data: &str| past_any(format!(" \nISO-10303-21;DATA;{data}").as_bytes());
        for (data, number) in [
            ("#0=X();", "0"),
            ("#1=X();#00=X();#0=X();", "00"),
            ("#1=X(#0);", "0"),
            ("#1=X('',((#2,#2147483648)));", "2147483648"),
            ("#1=X(LENGTH(#4294967396));", "4294967396"),
            ("#99999999999999999999=X(#0);", "99999999999999999999"),
        ] {
            assert_eq!(past(data).as_deref(), Some(number), "{data}");
        }
        for data in [
            "#1=X(#2147483647);#002147483647=X();",
            "#1=X('#0');/*#0=X();*/",
            "#=X(#);",
            "",
        ] {
            assert_eq!(past(data), None, "{data}");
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
            let past = past_any(format!("{begins}#0=X();").as_bytes());
            assert_eq!(past.is_some(), is_step, "{begins}");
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
            let mut uses = stated(format!("{HELD}{gone_by}{more}").as_bytes());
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
        assert_eq!(stated(HELD.as_bytes()), BTreeSet::from([1, 2, 3]));
        // It's gone by where it's referred to itself, by whatever does, and not in a list.
        for (more, uses) in [
            ("#60=MAPPED_ITEM('',#1,#90);", &[2, 3, 60][..]),
            ("#60=X(#1);", &[2, 3, 60]),
            ("#60=X((#1));", &[1, 2, 3]),
            ("#60=XCAMERA_IMAGE('',#2,#90);", &[1, 3, 60]),
        ] {
            let uses = uses.iter().copied().collect();
            assert_eq!(stated(format!("{HELD}{more}").as_bytes()), uses, "{more}");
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
