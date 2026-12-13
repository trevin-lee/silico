//! A loft: solids through sections in order, the kernel's request for the loft
//! (docs/ports/loft.md, §7, *The kernel request*). The core matches and cuts the sections'
//! loops itself (decision 3) and sends each section as a face made from them, or as a point;
//! the worker lofts exactly what it's sent, with OCCT's matching off, and decides nothing
//! (ARCHITECTURE.md, invariant 2). The rules for what can be sent live here: those of the
//! request's values ([`check_loft`]), which the core checks before sending and the worker
//! again; and those of its faces ([`loft_sections_refusal`]), which the worker checks on what
//! it measured of them, since only it decodes them. OCCT takes all of them on trust with its
//! matching off (it sizes its arrays by the first section's edges and reads past them).

use serde::{Deserialize, Serialize};

use crate::ShapeData;
use crate::classify::point_beyond;
use crate::primitive::{InvalidParameter, MAX_LENGTH};

/// The most sections a loft may have. OCCT builds 200 ruled sections valid (M6.L1's break-it
/// probe); a sketch for each is far past any part's.
pub const MAX_LOFT_SECTIONS: usize = 1000;

/// The most edges a loft's sections may have in all, every section's outer loop and hole: as
/// many as one face may have (`MAX_FACE_CURVES`), so the core's matching, which cuts every
/// section into as many edges as there are columns, stops before its work grows with the
/// square of the sections, and OCCT is never asked for a loft of more walls than a face's
/// curves.
pub const MAX_LOFT_EDGES: usize = crate::MAX_FACE_CURVES;

/// One of a loft's sections, in order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum LoftSection {
    /// A planar face, as [`crate::Op::MakeFaces`] makes it of one region: its outer loop, then
    /// at most one hole, each walked from the start and in the direction the core matched,
    /// every section's loop cut into as many edges as every other's.
    Face(ShapeData),
    /// A point the loft starts or ends at, in model space: the first section or the last.
    Point([f64; 3]),
}

impl LoftSection {
    /// Whether it's a point.
    pub fn is_point(&self) -> bool {
        matches!(self, LoftSection::Point(_))
    }
}

/// A loft's values refused, before its faces are looked at: fewer than two sections, or more
/// than [`MAX_LOFT_SECTIONS`]; a closed loft of fewer than three, or not ruled (OCCT smooths a
/// closed loft with a surface that isn't periodic, creased where it closes: decision 6); a
/// point anywhere but first or last, in a closed loft, or not finite and within a kilometre of
/// the origin; and every section a point. The words are the stress test's, whose harness keeps
/// its own copy of these rules (tests/determinism/stress.cpp, `loftMalformed`) so its rows are
/// written as before; nothing holds the two copies to each other but this note.
pub fn check_loft(
    sections: &[LoftSection],
    ruled: bool,
    closed: bool,
) -> Result<(), InvalidParameter> {
    let points: Vec<Option<[f64; 3]>> = sections
        .iter()
        .map(|section| match section {
            LoftSection::Point(point) => Some(*point),
            LoftSection::Face(_) => None,
        })
        .collect();
    check_loft_points(&points, ruled, closed)
}

/// [`check_loft`]'s rule, of each section's point (`None` for a face): for the worker, which
/// holds its sections' faces decoded.
pub fn check_loft_points(
    sections: &[Option<[f64; 3]>],
    ruled: bool,
    closed: bool,
) -> Result<(), InvalidParameter> {
    let refuse =
        |parameter: &'static str, message: String| Err(InvalidParameter { parameter, message });
    let n = sections.len();
    if n < 2 {
        return refuse("sections", "a loft takes two sections or more".to_owned());
    }
    if n > MAX_LOFT_SECTIONS {
        return refuse(
            "sections",
            format!("a loft takes at most {MAX_LOFT_SECTIONS} sections, got {n}"),
        );
    }
    if closed && n < 3 {
        return refuse(
            "closed",
            "a closed loft takes three sections or more".to_owned(),
        );
    }
    if closed && !ruled {
        return refuse("ruled", "a closed loft must be ruled".to_owned());
    }
    for (i, section) in sections.iter().enumerate() {
        let Some(point) = section else { continue };
        if i != 0 && i + 1 != n {
            return refuse(
                "sections",
                format!("section {i} is a point between two others"),
            );
        }
        if closed {
            return refuse(
                "sections",
                format!("section {i} is a point in a closed loft"),
            );
        }
        if let Some(message) = point_beyond(&format!("section {i}'s point"), *point, MAX_LENGTH) {
            return refuse("sections", message);
        }
    }
    if sections.iter().all(Option::is_some) {
        return refuse("sections", "every section is a point".to_owned());
    }
    Ok(())
}

/// What keeps a loop of a section's face from being lofted, as the worker found it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LoopProblem {
    /// Its ends don't meet.
    NotClosed,
    /// An edge in it twice: an edge out and back reads as closed, and OCCT counts each time.
    EdgeTwice,
    /// Edges the walk from its first doesn't reach: two loops in one wire.
    NotOneLoop,
    /// The face's other loop, the same wire.
    Shared,
}

impl LoopProblem {
    fn words(self) -> &'static str {
        match self {
            LoopProblem::NotClosed => "isn't a closed wire",
            LoopProblem::EdgeTwice => "uses an edge twice",
            LoopProblem::NotOneLoop => "isn't one loop",
            LoopProblem::Shared => "is its other loop",
        }
    }
}

/// One loop of a section's face, as the worker measured it: its edges, each counted as it
/// occurs (as OCCT counts them), and what keeps it from being lofted, if anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoopFacts {
    pub edges: u32,
    pub problem: Option<LoopProblem>,
}

/// A section's shape, as the worker measured it: how many faces it holds, whether it holds
/// anything else (an edge or vertex in no face, a solid, a shell), and its one face's loops,
/// the outer first, as the face holds them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaceFacts {
    pub faces: u32,
    pub other: bool,
    pub loops: Vec<LoopFacts>,
}

/// The refusal of a loft whose values [`check_loft`] took, by what the worker measured of its
/// sections (`None` for a point), if it's refused before OCCT: a section that isn't one face
/// of one outer loop and at most one hole (decision 4), each one closed loop of its edges each
/// once; sections whose outer loops differ in edges, or whose holes differ in number or edges;
/// a point with sections that have a hole; and more than [`MAX_LOFT_EDGES`] edges in all. The
/// kernel and the fake kernel both refuse by it; its words, but the last's, the stress test's.
pub fn loft_sections_refusal(sections: &[Option<FaceFacts>]) -> Option<InvalidParameter> {
    let refuse = |message: String| {
        Some(InvalidParameter {
            parameter: "sections",
            message,
        })
    };
    let mut edges: Option<(usize, u32)> = None;
    let mut holes: Option<usize> = None;
    let mut hole_edges: Option<u32> = None;
    for (i, facts) in sections.iter().enumerate() {
        let Some(facts) = facts else { continue };
        if facts.faces != 1 || facts.other {
            return refuse(format!("section {i} isn't one face"));
        }
        let Some((outer, rest)) = facts.loops.split_first() else {
            return refuse(format!("section {i}'s face has no loop"));
        };
        if rest.len() > 1 {
            return refuse(format!(
                "section {i} has {} holes; a loft takes at most one",
                rest.len()
            ));
        }
        if let Some(problem) = outer.problem {
            return refuse(format!("section {i}'s outer loop {}", problem.words()));
        }
        match edges {
            Some((_, e)) if e != outer.edges => {
                return refuse(format!(
                    "section {i}'s outer loop has {} edges, not {e}",
                    outer.edges
                ));
            }
            _ => edges = Some((i, outer.edges)),
        }
        match holes {
            Some(h) if h != rest.len() => {
                return refuse(format!("section {i} has {} holes, not {h}", rest.len()));
            }
            _ => holes = Some(rest.len()),
        }
        if let Some(hole) = rest.first() {
            if let Some(problem) = hole.problem {
                return refuse(format!("section {i}'s hole {}", problem.words()));
            }
            match hole_edges {
                Some(e) if e != hole.edges => {
                    return refuse(format!(
                        "section {i}'s hole has {} edges, not {e}",
                        hole.edges
                    ));
                }
                _ => hole_edges = Some(hole.edges),
            }
        }
    }
    if holes == Some(1) && sections.iter().any(Option::is_none) {
        return refuse("a point section with sections that have a hole".to_owned());
    }
    let all: u64 = sections
        .iter()
        .flatten()
        .flat_map(|facts| &facts.loops)
        .map(|l| u64::from(l.edges))
        .sum();
    if all > MAX_LOFT_EDGES as u64 {
        return refuse(format!(
            "the sections have {all} edges in all; a loft takes at most {MAX_LOFT_EDGES}"
        ));
    }
    None
}

/// Why OCCT's loft isn't done: `BRepFill_ThruSectionErrorStatus`, as the worker read it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LoftStatus {
    /// Done, though not done: OCCT caught its own throw inside the build and only cleared its
    /// done flag (`BRepOffsetAPI_ThruSections.cxx:497-500`; a point on a section's corner).
    Done,
    /// Not done: OCCT sets it only before a build, so a build never ends with it.
    NotDone,
    NotSameTopology,
    ProfilesInconsistent,
    WrongUsage,
    Null3DCurve,
    Failed,
    /// A status Silico's bridge doesn't know (`BRepFill_ThruSectionErrorStatus` names each
    /// it does): OCCT's own number for it.
    Other {
        code: u32,
    },
}

impl LoftStatus {
    /// What it means, for a message.
    pub fn words(self) -> String {
        match self {
            LoftStatus::Done => "OCCT failed inside the loft and caught its own error".to_owned(),
            LoftStatus::NotDone => "OCCT's NotDone".to_owned(),
            LoftStatus::NotSameTopology => "OCCT's NotSameTopology".to_owned(),
            LoftStatus::ProfilesInconsistent => "OCCT's ProfilesInconsistent".to_owned(),
            LoftStatus::WrongUsage => "OCCT's WrongUsage".to_owned(),
            LoftStatus::Null3DCurve => "OCCT's Null3DCurve: an edge without a 3D curve".to_owned(),
            LoftStatus::Failed => "OCCT's Failed".to_owned(),
            LoftStatus::Other { code } => format!("OCCT's status {code}, unknown to Silico"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face() -> LoftSection {
        LoftSection::Face(ShapeData::unchecked(crate::Blob::inline(Vec::new())))
    }

    fn point(p: [f64; 3]) -> LoftSection {
        LoftSection::Point(p)
    }

    fn message(r: Result<(), InvalidParameter>) -> (&'static str, String) {
        let e = r.unwrap_err();
        (e.parameter, e.message)
    }

    #[test]
    fn a_point_is_a_point_and_a_face_isnt() {
        assert!(point([0.0; 3]).is_point());
        assert!(point([1.0, -2.0, 3.0]).is_point());
        assert!(!face().is_point());
    }

    #[test]
    fn two_faces_ruled_or_smoothed_and_three_closed_ruled_pass() {
        assert!(check_loft(&[face(), face()], true, false).is_ok());
        assert!(check_loft(&[face(), face()], false, false).is_ok());
        assert!(check_loft(&[face(), face(), face()], true, true).is_ok());
        assert!(
            check_loft(
                &[point([0.0; 3]), face(), point([0.0, 0.0, 9.0])],
                false,
                false
            )
            .is_ok()
        );
    }

    #[test]
    fn each_value_refused_in_the_stress_tests_words() {
        let p = point([0.0, 0.0, 5.0]);
        let cases: Vec<(Vec<LoftSection>, bool, bool, &str, &str)> = vec![
            (
                vec![face()],
                true,
                false,
                "sections",
                "a loft takes two sections or more",
            ),
            (
                vec![],
                true,
                false,
                "sections",
                "a loft takes two sections or more",
            ),
            (
                vec![face(), face()],
                true,
                true,
                "closed",
                "a closed loft takes three sections or more",
            ),
            (
                vec![face(), face(), face()],
                false,
                true,
                "ruled",
                "a closed loft must be ruled",
            ),
            (
                vec![face(), p.clone(), face()],
                true,
                false,
                "sections",
                "section 1 is a point between two others",
            ),
            (
                vec![p.clone(), face(), face()],
                true,
                true,
                "sections",
                "section 0 is a point in a closed loft",
            ),
            (
                vec![p.clone(), p.clone()],
                true,
                false,
                "sections",
                "every section is a point",
            ),
        ];
        for (sections, ruled, closed, parameter, words) in cases {
            assert_eq!(
                message(check_loft(&sections, ruled, closed)),
                (parameter, words.to_owned())
            );
        }
    }

    #[test]
    fn the_cap_is_exact() {
        let most = vec![face(); MAX_LOFT_SECTIONS];
        assert!(check_loft(&most, true, false).is_ok());
        let past = vec![face(); MAX_LOFT_SECTIONS + 1];
        assert_eq!(
            message(check_loft(&past, true, false)),
            (
                "sections",
                "a loft takes at most 1000 sections, got 1001".to_owned()
            )
        );
    }

    #[test]
    fn a_point_not_finite_or_past_a_kilometre_is_refused_and_one_at_it_passes() {
        for bad in [
            f64::NAN,
            f64::INFINITY,
            -f64::INFINITY,
            MAX_LENGTH * (1.0 + f64::EPSILON),
        ] {
            let (parameter, words) =
                message(check_loft(&[face(), point([0.0, bad, 0.0])], true, false));
            assert_eq!(parameter, "sections");
            assert!(words.starts_with("section 1's point"), "{words}");
        }
        assert!(
            check_loft(
                &[point([-MAX_LENGTH, 0.0, MAX_LENGTH]), face()],
                true,
                false
            )
            .is_ok()
        );
    }

    fn facts(loops: &[(u32, Option<LoopProblem>)]) -> Option<FaceFacts> {
        Some(FaceFacts {
            faces: 1,
            other: false,
            loops: loops
                .iter()
                .map(|&(edges, problem)| LoopFacts { edges, problem })
                .collect(),
        })
    }

    fn refused(sections: &[Option<FaceFacts>]) -> String {
        let e = loft_sections_refusal(sections).unwrap();
        assert_eq!(e.parameter, "sections");
        e.message
    }

    #[test]
    fn matched_sections_and_a_point_pass() {
        assert!(loft_sections_refusal(&[facts(&[(4, None)]), facts(&[(4, None)])]).is_none());
        assert!(
            loft_sections_refusal(&[
                facts(&[(4, None), (1, None)]),
                facts(&[(4, None), (1, None)])
            ])
            .is_none()
        );
        assert!(loft_sections_refusal(&[None, facts(&[(4, None)]), None]).is_none());
    }

    #[test]
    fn each_section_refused_in_the_stress_tests_words() {
        let two_faces = Some(FaceFacts {
            faces: 2,
            other: false,
            loops: vec![],
        });
        let loose = Some(FaceFacts {
            faces: 1,
            other: true,
            loops: vec![LoopFacts {
                edges: 4,
                problem: None,
            }],
        });
        let no_loop = Some(FaceFacts {
            faces: 1,
            other: false,
            loops: vec![],
        });
        let ok = facts(&[(4, None)]);
        let holed = facts(&[(4, None), (4, None)]);
        let cases: Vec<(Vec<Option<FaceFacts>>, &str)> = vec![
            (vec![ok.clone(), two_faces], "section 1 isn't one face"),
            (vec![loose, ok.clone()], "section 0 isn't one face"),
            (vec![ok.clone(), no_loop], "section 1's face has no loop"),
            (
                vec![facts(&[(4, None), (4, None), (4, None)]), ok.clone()],
                "section 0 has 2 holes; a loft takes at most one",
            ),
            (
                vec![facts(&[(4, Some(LoopProblem::NotClosed))]), ok.clone()],
                "section 0's outer loop isn't a closed wire",
            ),
            (
                vec![facts(&[(2, Some(LoopProblem::EdgeTwice))]), ok.clone()],
                "section 0's outer loop uses an edge twice",
            ),
            (
                vec![facts(&[(8, Some(LoopProblem::NotOneLoop))]), ok.clone()],
                "section 0's outer loop isn't one loop",
            ),
            (
                vec![ok.clone(), facts(&[(1, None)])],
                "section 1's outer loop has 1 edges, not 4",
            ),
            (
                vec![holed.clone(), ok.clone()],
                "section 1 has 0 holes, not 1",
            ),
            (
                vec![
                    facts(&[(4, None), (3, Some(LoopProblem::NotClosed))]),
                    holed.clone(),
                ],
                "section 0's hole isn't a closed wire",
            ),
            (
                vec![
                    facts(&[(4, None), (4, Some(LoopProblem::Shared))]),
                    holed.clone(),
                ],
                "section 0's hole is its other loop",
            ),
            (
                vec![holed.clone(), facts(&[(4, None), (1, None)])],
                "section 1's hole has 1 edges, not 4",
            ),
            (
                vec![None, holed.clone()],
                "a point section with sections that have a hole",
            ),
            (
                vec![holed.clone(), None],
                "a point section with sections that have a hole",
            ),
        ];
        for (sections, words) in cases {
            assert_eq!(refused(&sections), words);
        }
    }

    #[test]
    fn ten_thousand_edges_in_all_pass_and_one_more_is_refused() {
        // 1,250 sections of a square with a square hole, 8 edges each: 10,000, the cap; one
        // more, 10,008.
        let holed = facts(&[(4, None), (4, None)]);
        assert!(loft_sections_refusal(&vec![holed.clone(); 1250]).is_none());
        assert_eq!(
            refused(&vec![holed.clone(); 1251]),
            "the sections have 10008 edges in all; a loft takes at most 10000"
        );
        // Two loops of 5,000 edges pass; three, 15,000, don't.
        let mut one = vec![facts(&[(5000, None)]); 2];
        assert!(loft_sections_refusal(&one).is_none());
        one.push(facts(&[(5000, None)]));
        assert_eq!(
            refused(&one),
            "the sections have 15000 edges in all; a loft takes at most 10000"
        );
        // Counts past u32 in all don't wrap.
        assert_eq!(
            refused(&[facts(&[(u32::MAX, None)]), facts(&[(u32::MAX, None)])]),
            "the sections have 8589934590 edges in all; a loft takes at most 10000"
        );
    }

    #[test]
    fn the_first_faces_counts_set_the_rule_past_a_leading_point() {
        // A point first: section 1's counts are the ones the rest are held to.
        assert_eq!(
            refused(&[None, facts(&[(3, None)]), facts(&[(4, None)])]),
            "section 2's outer loop has 4 edges, not 3"
        );
    }

    #[test]
    fn every_status_in_words() {
        // Each named as OCCT's `BRepFill_ThruSectionErrorStatus` names it (the bridge maps
        // them by name, silico-kernel's `each_status_the_bridge_reports_is_its_status`).
        for (status, words) in [
            (LoftStatus::NotDone, "OCCT's NotDone"),
            (LoftStatus::NotSameTopology, "OCCT's NotSameTopology"),
            (
                LoftStatus::ProfilesInconsistent,
                "OCCT's ProfilesInconsistent",
            ),
            (LoftStatus::WrongUsage, "OCCT's WrongUsage"),
            (
                LoftStatus::Null3DCurve,
                "OCCT's Null3DCurve: an edge without a 3D curve",
            ),
            (LoftStatus::Failed, "OCCT's Failed"),
        ] {
            assert_eq!(status.words(), words);
        }
        assert_eq!(
            LoftStatus::Other { code: 9 }.words(),
            "OCCT's status 9, unknown to Silico"
        );
        assert_eq!(
            LoftStatus::Done.words(),
            "OCCT failed inside the loft and caught its own error"
        );
    }
}
