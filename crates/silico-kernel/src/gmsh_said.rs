//! What Gmsh says of a mesh it failed at, told of the solid it was given. Gmsh numbers its
//! surfaces and curves itself, and a face cut for it (cpp/cuts.h) is several of its surfaces, so
//! none of its numbers is the solid's own but by chance.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

/// The solid's face or edge each of Gmsh's surfaces and curves is of, by Gmsh's number for it.
#[derive(Debug, Default)]
pub struct Whose {
    faces: BTreeMap<u32, u32>,
    /// None for a curve that's no edge of the solid's: one a face was cut along.
    edges: BTreeMap<u32, Option<u32>>,
    /// The faces of the solid each curve joins.
    joined: BTreeMap<u32, BTreeSet<u32>>,
}

/// What Gmsh warns of a surface, before its number, each time it has made it and got it wrong.
const GOT_WRONG: &str = " remain invalid in surface ";

/// What Gmsh left of a mesh it failed at.
#[derive(Debug, Default)]
pub struct Said {
    /// What it threw: its first error's words, or none.
    pub thrown: String,
    /// All it had logged, first to last.
    pub log: Vec<String>,
    /// The surfaces the corners of facets that cross are on, since it names one of the two.
    pub crossed: Vec<u32>,
    /// The surfaces it left with no triangles, of which no error of its own says anything.
    pub bare: Vec<u32>,
    /// Whether it was meshing the faces, not the edges or the volume.
    pub in_faces: bool,
}

/// What to tell of a mesh Gmsh failed at, each number in it the solid's own.
#[derive(Debug, PartialEq, Eq)]
pub struct Fault {
    /// The faces it was at fault on, in increasing order.
    pub faces: Vec<u32>,
    /// What it threw.
    pub words: String,
}

/// A surface or a curve that words name: `surface 9`, or `curve 14`.
struct Named {
    curve: bool,
    number: u32,
    /// Where they do, both the word and the number.
    at: Range<usize>,
}

impl Whose {
    /// From pairs of Gmsh's number for a surface or a curve and the solid's for what it's of: its
    /// face, its edge (0 for none), and each face a curve joins.
    pub fn new(faces: &[[u32; 2]], edges: &[[u32; 2]], joined: &[[u32; 2]]) -> Self {
        let mut whose = Self {
            faces: faces
                .iter()
                .map(|&[surface, face]| (surface, face))
                .collect(),
            edges: edges
                .iter()
                .map(|&[curve, edge]| (curve, (edge > 0).then_some(edge)))
                .collect(),
            joined: BTreeMap::new(),
        };
        for &[curve, face] in joined {
            whose.joined.entry(curve).or_default().insert(face);
        }
        whose
    }

    /// What `said` comes to for the solid.
    pub fn fault(&self, said: &Said) -> Fault {
        Fault {
            faces: self.at_fault(said),
            words: self.reworded(&said.thrown),
        }
    }

    /// The solid's faces Gmsh was at fault on, in increasing order: a face for a surface it names,
    /// and those a curve joins. Those are in what it threw, or in the first of its errors that
    /// names any; with those the facets that cross are on. One it left with no triangles is at
    /// fault itself, unless it warned of one beside it and not of it: then that one is, whose edges
    /// it had cut, and it ran out of tries with this one still to be made again. And where there
    /// are none still and it failed at the faces, it's the one it had last said it was meshing.
    fn at_fault(&self, said: &Said) -> Vec<u32> {
        let errors = said
            .log
            .iter()
            .filter_map(|line| line.strip_prefix("Error: "));
        let mut faces = std::iter::once(said.thrown.as_str())
            .chain(errors)
            .map(|error| self.blamed(error))
            .find(|faces| !faces.is_empty())
            .unwrap_or_default();
        faces.extend(
            said.crossed
                .iter()
                .filter_map(|surface| self.faces.get(surface)),
        );
        let warned = said.log.iter().filter(|line| line.contains(GOT_WRONG));
        let wrong: BTreeSet<u32> = warned.flat_map(|line| self.blamed(line)).collect();
        for face in said.bare.iter().filter_map(|bare| self.faces.get(bare)) {
            let joined = self.joined.values().filter(|faces| faces.contains(face));
            let beside = joined.flatten().filter(|face| wrong.contains(face));
            let beside: BTreeSet<u32> = beside.copied().collect();
            if wrong.contains(face) || beside.is_empty() {
                faces.insert(*face);
            } else {
                faces.extend(beside);
            }
        }
        if faces.is_empty() && said.in_faces {
            let mut lines = said.log.iter().rev();
            if let Some(last) = lines.find(|line| line.contains("Meshing surface ")) {
                faces = self.blamed(last);
            }
        }
        faces.into_iter().collect()
    }

    fn blamed(&self, words: &str) -> BTreeSet<u32> {
        let mut faces = BTreeSet::new();
        for Named { curve, number, .. } in named(words) {
            if curve {
                faces.extend(self.joined.get(&number).into_iter().flatten());
            } else {
                faces.extend(self.faces.get(&number));
            }
        }
        faces
    }

    /// Gmsh's `words` with the solid's own number for each surface and curve they name.
    fn reworded(&self, words: &str) -> String {
        let mut said = words.to_owned();
        for Named { curve, number, at } in named(words).into_iter().rev() {
            let own = if curve {
                self.edges.get(&number).copied()
            } else {
                self.faces.get(&number).copied().map(Some)
            };
            match own {
                Some(Some(own)) => {
                    let digits = at.end - number.to_string().len()..at.end;
                    said.replace_range(digits, &own.to_string());
                }
                Some(None) => said.replace_range(at, "a line it was cut along"),
                // Gmsh has none of that number: its words are left as they are.
                None => {}
            }
        }
        said
    }
}

/// Each surface and curve `words` name by number, in order.
fn named(words: &str) -> Vec<Named> {
    let mut found = Vec::new();
    let mut start = 0;
    let mut kind = None;
    for word in words.split(' ') {
        if let Some((curve, from)) = kind {
            let digits = word.len() - word.trim_start_matches(|c: char| c.is_ascii_digit()).len();
            if let Ok(number) = word[..digits].parse() {
                found.push(Named {
                    curve,
                    number,
                    at: from..start + digits,
                });
            }
        }
        let bare = word.trim_start_matches(|c: char| !c.is_alphanumeric());
        let from = start + word.len() - bare.len();
        kind = match bare {
            "surface" | "Surface" => Some((false, from)),
            "curve" | "Curve" => Some((true, from)),
            _ => None,
        };
        start += word.len() + 1;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A solid whose Face1 was cut in five, so Gmsh's surfaces 6 to 8 are its Face2 to Face4, and
    /// whose Edge1 to Edge3 are Gmsh's curves 1, 2 and 9, among those the cut made.
    fn cut() -> Whose {
        let pieces = (1..=5).map(|surface| [surface, 1]);
        let rest = (6..=8).map(|surface| [surface, surface - 4]);
        let faces: Vec<_> = pieces.chain(rest).collect();
        let edges = [[1, 1], [2, 2], [3, 0], [4, 0], [9, 3]];
        let joined = [[1, 1], [1, 2], [2, 1], [3, 1], [9, 3], [9, 4]];
        Whose::new(&faces, &edges, &joined)
    }

    fn said(thrown: &str, log: &[&str]) -> Said {
        Said {
            thrown: thrown.to_owned(),
            log: log.iter().map(|&line| line.to_owned()).collect(),
            ..Said::default()
        }
    }

    #[test]
    fn the_faces_at_fault_are_those_named_and_those_a_named_curve_joins() {
        // As its meshGRegionBoundaryRecovery and meshGFace word each.
        for (thrown, faces) in [
            (
                "Invalid boundary mesh (overlapping facets) on surface 6 surface 8",
                vec![2, 4],
            ),
            (
                "Invalid boundary mesh (segment-facet intersection) on surface 7 curve 1, \
              intersection (1,2,3)",
                vec![1, 2, 3],
            ),
            (
                "Invalid boundary mesh (overlapping segments) on curve 9 surface 3",
                vec![1, 3, 4],
            ),
            ("Impossible to mesh periodic surface 6", vec![2]),
            // A piece of a cut face, and a curve it was cut along, are the face's.
            ("Impossible to mesh periodic surface 4", vec![1]),
            (
                "Invalid boundary mesh (overlapping segments) on curve 3 curve 3",
                vec![1],
            ),
        ] {
            assert_eq!(cut().fault(&said(thrown, &[])).faces, faces, "{thrown}");
        }
    }

    #[test]
    fn a_number_that_isnt_a_surfaces_or_a_curves_names_no_face() {
        for words in [
            "",
            "surface",
            "surface ",
            "on surface(6), curve: 1",
            "6 surfaces 7 and 8",
            "point 6 of 7 and subsurface 8",
            // Past any number Gmsh has given, or can.
            "surface 77",
            "curve 99999999999999999999",
        ] {
            let fault = cut().fault(&said(words, &[]));
            assert_eq!((fault.faces, fault.words), (vec![], words.to_owned()));
        }
    }

    #[test]
    fn where_what_it_threw_names_none_its_first_error_that_does_is_read() {
        let log = [
            "Info: Meshing surface 8 (Plane, Delaunay)",
            "Error: One that names none",
            "Warning: Of surface 8, and no error",
            "Error: Impossible to mesh periodic surface 7",
            "Error: Impossible to mesh periodic surface 6",
        ];
        let faces = |thrown| cut().fault(&said(thrown, &log)).faces;
        assert_eq!(faces("One that names none"), [3]);
        assert_eq!(faces("Impossible to mesh periodic surface 6"), [2]);
    }

    #[test]
    fn facets_that_cross_are_on_faces_it_may_not_name() {
        let mut crossing = said("facets intersect at some point on surface 6", &[]);
        crossing.crossed = vec![8, 6, 5, 77];
        assert_eq!(cut().fault(&crossing).faces, [1, 2, 4]);
        crossing.thrown.clear();
        assert_eq!(cut().fault(&crossing).faces, [1, 2, 4]);
    }

    #[test]
    fn a_face_left_bare_is_told_of_as_the_one_it_got_wrong() {
        // As it words a cone's wall it got wrong, whose edges it cut, and the flat face beside it,
        // whose edges they are too: it ran out of tries with that still to be made again.
        let log = [
            "Info: Meshing surface 6 (Plane, Frontal-Delaunay)",
            "Info: Meshing surface 4 (Cone, MeshAdapt)",
            "Warning: 2 elements remain invalid in surface 4",
            "Info: Serializing surface 4 and refining all its bounding edges",
            "Info: Meshing surface 6 (Plane, Frontal-Delaunay)",
            "Info: Meshing surface 4 (Cone, MeshAdapt)",
            "Warning: No elements in surface 6",
        ];
        let words = "it couldn't get the triangles right on every face";
        let faces = |log: &[&str], bare: &[u32]| {
            let mut left = said(words, log);
            left.in_faces = true;
            left.bare = bare.to_vec();
            cut().fault(&left).faces
        };
        // Face2 has an edge with Face1, which Gmsh's surface 4 is part of.
        assert_eq!(faces(&log, &[6]), [1]);
        // Face4 has none, so nothing it got wrong is why, and it's told of itself, with Face1.
        assert_eq!(faces(&log, &[6, 8]), [1, 4]);
        // One it got wrong and left bare is told of alone, though one beside it was wrong before.
        let both = [
            &log[..],
            &["Warning: 1 element remain invalid in surface 6"],
        ]
        .concat();
        assert_eq!(faces(&both, &[6]), [2]);
        // It warned of none, and it isn't the last it was at.
        assert_eq!(faces(&log[4..], &[6]), [2]);
        // One it got wrong and then right is no fault of what stops it in the volume.
        let crossing = "Invalid boundary mesh (overlapping facets) on surface 6 surface 8";
        assert_eq!(cut().fault(&said(crossing, &log)).faces, [2, 4]);
        assert!(cut().fault(&said("", &log)).faces.is_empty());
    }

    #[test]
    fn a_failure_at_the_faces_that_names_none_is_of_the_one_it_was_meshing() {
        let mut nameless = said(
            "std::bad_function_call",
            &[
                "Info: Meshing surface 6 (Cone, MeshAdapt)",
                "Info: Meshing surface 7 (Plane)",
                "Info: Done",
            ],
        );
        // At the edges or in the volume, the faces are done, or not begun.
        assert!(cut().fault(&nameless).faces.is_empty());
        nameless.in_faces = true;
        assert_eq!(cut().fault(&nameless).faces, [3]);
        nameless.thrown = "Impossible to mesh periodic surface 1".to_owned();
        assert_eq!(cut().fault(&nameless).faces, [1]);
    }

    #[test]
    fn its_words_are_given_the_solids_own_numbers() {
        for (words, own) in [
            (
                "Invalid boundary mesh (segment-facet intersection) on surface 8 curve 9, intersection (8,9,7)",
                "Invalid boundary mesh (segment-facet intersection) on surface 4 curve 3, intersection (8,9,7)",
            ),
            (
                "Invalid boundary mesh (overlapping segments) on curve 4 surface 2",
                "Invalid boundary mesh (overlapping segments) on a line it was cut along surface 1",
            ),
            // None of Gmsh's: what else a word beside a number could be.
            ("Surface 6: 8 of curve 2 é", "Surface 2: 8 of curve 2 é"),
            ("surface 77 and surface 7", "surface 77 and surface 3"),
        ] {
            assert_eq!(cut().fault(&said(words, &[])).words, own);
        }
    }
}
