//! The corpus of real parts (`pixi run corpus`, docs/roadmap/m1-kernel.md, M1.9): STEP
//! files read by FreeCAD and written as OCCT text B-reps, each then a case for each side
//! to read and measure, as it is and moved. Real geometry (splines, small features, loose
//! tolerances) is what the generated cases lack.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use silico_core::document::{Fingerprint, Length};
use silico_core::kernel::{KernelWorker, ShapeData};
use silico_core::mesh_worker::{MeshWorkers, Mesher as _, Meshing, NoMesh};
use silico_core::simulation::{Sizes, automatic_size};
use silico_core::{Error, ErrorCode};

use crate::case::{Case, Shape};
use crate::freecad;
use crate::silico;
use crate::{Difference, Validity};

/// The cases for every STEP file directly in `dir`, in name order, the files FreeCAD
/// couldn't read (with why), and each B-rep FreeCAD wrote, with its SHA-256 (a part's
/// B-rep is this platform's FreeCAD's reading of it, so two platforms' can differ). Each
/// file's B-rep is written beside it, in `dir/brep/`, and that of its one solid alone, if
/// one is what it has.
pub fn cases(dir: &Path) -> Result<Corpus, String> {
    let entries =
        std::fs::read_dir(dir).map_err(|e| format!("can't read {}: {e}", dir.display()))?;
    let mut files: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "stp" | "step"))
        })
        .collect();
    files.sort();
    let out = dir.join("brep");
    std::fs::create_dir_all(&out).map_err(|e| format!("can't make {}: {e}", out.display()))?;
    let mut corpus = Corpus::default();
    for file in files {
        // Named for the whole file name, so `a.stp` and `a.step` don't share a case.
        let stem = file
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| format!("{} has no name", file.display()))?
            .to_owned();
        let brep = out.join(format!("{stem}.brep"));
        let solid = out.join(format!("{stem}.solid.brep"));
        // The paths reach Python as JSON in a string literal (whose escapes JSON's are):
        // any name is passed as it is.
        let jobs = serde_json::to_string(&[&file, &brep, &solid])
            .and_then(|json| serde_json::to_string(&json))
            .map_err(|e| format!("can't write the paths: {e}"))?;
        let script = format!(
            r#"
import json, Part
source, target, alone = json.loads({jobs})
try:
    s = Part.Shape()
    s.read(source)
    if s.isNull() or not s.Solids:
        raise RuntimeError("it has no solid")
    s.exportBrep(target)
    out = len(s.Solids) == 1
    if out:
        s.Solids[0].exportBrep(alone)
except Exception as e:
    out = str(e) or type(e).__name__
print("SILICO_ORACLE " + json.dumps(out))
"#
        );
        match freecad::script(&script)? {
            serde_json::Value::Bool(one_solid) => {
                let bytes = std::fs::read(&brep)
                    .map_err(|e| format!("can't read {}: {e}", brep.display()))?;
                let digest = sha256(&bytes);
                corpus.breps.push(format!("{stem}: B-rep SHA-256 {digest}"));
                let shape = |brep: &Path| Shape::Brep {
                    path: brep.to_string_lossy().into_owned(),
                };
                let part = shape(&brep);
                if one_solid {
                    corpus.solids.push(case(&stem, shape(&solid)));
                }
                corpus.cases.push(case(&stem, part.clone()));
                corpus.cases.push(case(
                    &format!("{stem}_moved"),
                    Shape::Translate {
                        shape: Box::new(part),
                        by: [13.7, -4.2, 9.1],
                    },
                ));
            }
            why => {
                let why = format!("{stem}: FreeCAD can't read it: {why}");
                corpus.unread.push(why);
            }
        }
    }
    Ok(corpus)
}

/// What [`cases`] found in a directory of STEP files.
#[derive(Default)]
pub struct Corpus {
    pub cases: Vec<Case>,
    /// Each part that's one solid, that solid alone, as a study has a body: most of NIST's
    /// files have loose edges and faces beside theirs.
    pub solids: Vec<Case>,
    /// The files FreeCAD couldn't read, with why.
    pub unread: Vec<String>,
    /// Each B-rep FreeCAD wrote, `name: B-rep SHA-256 hex`.
    pub breps: Vec<String>,
}

fn sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The platform this runs on, as [`Known::platforms`] names it: the architecture and the
/// operating system (`aarch64-macos`, `x86_64-linux`).
pub fn platform() -> String {
    format!("{}-{}", std::env::consts::ARCH, std::env::consts::OS)
}

/// A difference the corpus shows that's understood: the case, the difference as it's
/// written, why, and the platforms it shows on (a part's B-rep is the platform's FreeCAD's
/// reading of its STEP file, so a borderline check can fall either way by platform).
/// Generated cases have theirs too ([`generate::KNOWN`](crate::generate::KNOWN)).
#[derive(Clone, Copy)]
pub struct Known {
    pub case: &'static str,
    pub difference: &'static str,
    pub why: &'static str,
    pub platforms: &'static [&'static str],
}

fn case(name: &str, shape: Shape) -> Case {
    Case {
        name: name.to_owned(),
        note: "a real part, from the corpus".to_owned(),
        boundary: None,
        shape,
    }
}

/// Every case Silico can't mesh (deflection a thousandth of the part's largest side), and
/// why: a mesh Silico refuses is worth a look, and a worker lost meshing is a bug.
pub fn meshes(cases: &[Case]) -> Result<Vec<String>, String> {
    let mut kernel = KernelWorker::start().map_err(|e| e.to_string())?;
    let mut found = Vec::new();
    for case in cases {
        // A worker lost building or measuring a part (the comparison reports that) is
        // replaced, so the next part isn't blamed for it.
        let shape = match silico::build(&mut kernel, &case.shape) {
            Ok(shape) => shape,
            Err(e) => {
                replace_if_lost(&mut kernel, &e)?;
                continue;
            }
        };
        let bounds = match kernel.measure_as_freecad(&shape) {
            Ok(m) => m.bounds,
            Err(e) => {
                replace_if_lost(&mut kernel, &e)?;
                continue;
            }
        };
        let size = bounds.map_or(1.0, |[low, high]| {
            (0..3).map(|k| high[k] - low[k]).fold(0.0, f64::max)
        });
        let deflection = size / 1000.0;
        if let Err(e) = kernel.tessellate(&shape, deflection) {
            found.push(format!(
                "{}: Silico can't mesh it at a deflection of {deflection}: {e}",
                case.name
            ));
            replace_if_lost(&mut kernel, &e)?;
        }
    }
    Ok(found)
}

/// A part as a study would have it.
struct Body {
    part: String,
    solid: ShapeData,
    /// Each face's edges.
    faces: Vec<Vec<u32>>,
    /// The study's own size for it (docs/design/simulation.md, section 5.1).
    size: Length,
}

/// The part of `case`, one solid.
fn body(kernel: &mut KernelWorker, case: &Case) -> Result<Body, Error> {
    let solid = silico::build(kernel, &case.shape)?;
    let measured = Fingerprint::of(&kernel.summarize(&solid)?);
    let size = measured.as_ref().and_then(automatic_size);
    // A move by nothing keeps every element's number, and says what each face's edges are.
    let faces = kernel.translate(&solid, [0.0; 3])?.history.topology;
    let no_size = || Error::new(ErrorCode::InvalidResult, "it has no size of its own");
    Ok(Body {
        part: case.name.clone(),
        solid,
        faces: faces.face_edges,
        size: size.ok_or_else(no_size)?,
    })
}

/// Why a study would have no mesh of `body` with elements of `size`: the mesher's or the core's
/// words, if it wouldn't.
fn no_mesh(mesher: &MeshWorkers, body: &Body, size: Length) -> Option<String> {
    let study = Meshing {
        id: "y0000001",
        name: &body.part,
    };
    let made = mesher.mesh(&body.solid, Sizes::new(size), study, &|_| ());
    let sound = made.and_then(|made| made.check(&body.faces).map_err(NoMesh::Unsound));
    Some(match sound {
        Ok(_) => return None,
        Err(NoMesh::Unsound(unsound) | NoMesh::Uncut(unsound)) => {
            format!("{} (faces {:?})", unsound.cause, unsound.faces)
        }
        Err(NoMesh::Failed(error)) => error.to_string(),
    })
}

/// What a study makes of the corpus's parts that are one solid.
#[derive(Debug, Default, PartialEq)]
pub struct StudyMeshes {
    /// Those it meshes, by name.
    pub meshed: Vec<String>,
    /// Those it can't, and why.
    pub unmeshed: Vec<String>,
    /// Those Silico has no solid of to mesh, and why: the comparison's to judge, by whether
    /// FreeCAD has one.
    pub refused: Vec<String>,
}

impl StudyMeshes {
    /// Each part a study can't mesh, a problem, and what a run notes beside those: how many it
    /// meshes, and the parts it was given no solid of.
    pub fn said(self) -> (Vec<String>, Vec<String>) {
        let all = self.meshed.len() + self.unmeshed.len() + self.refused.len();
        let mut notes = vec![format!(
            "a study meshes {} of the {all} parts that are one solid",
            self.meshed.len()
        )];
        let refused = self.refused.into_iter();
        notes.extend(
            refused.map(|part| format!("Silico has no solid of one for a study to mesh: {part}")),
        );
        (self.unmeshed, notes)
    }
}

/// The corpus's `solids`, each meshed by the mesh worker at the size a study sets itself, and
/// checked as the core checks a study's mesh. Four at a time, each a worker of its own on one
/// thread.
pub fn study_meshes(solids: &[Case]) -> Result<StudyMeshes, String> {
    let mut kernel = KernelWorker::start().map_err(|e| e.to_string())?;
    let (mut bodies, mut refused) = (Vec::new(), Vec::new());
    for case in solids {
        match body(&mut kernel, case) {
            Ok(body) => bodies.push(body),
            Err(e) => {
                refused.push(format!("{}: {e}", case.name));
                replace_if_lost(&mut kernel, &e)?;
            }
        }
    }
    let mesher = MeshWorkers::new();
    let found = Mutex::new((Vec::new(), Vec::new()));
    let next = Mutex::new(bodies.iter());
    std::thread::scope(|threads| {
        for _ in 0..4 {
            threads.spawn(|| {
                loop {
                    let Some(body) = next.lock().ok().and_then(|mut next| next.next()) else {
                        return;
                    };
                    let why = no_mesh(&mesher, body, body.size);
                    let Ok(mut found) = found.lock() else {
                        return;
                    };
                    match why {
                        None => found.0.push(body.part.clone()),
                        Some(why) => found.1.push(format!(
                            "{}: a study can't mesh it at {} mm, its own size: {why}",
                            body.part, body.size
                        )),
                    }
                }
            });
        }
    });
    let (mut meshed, mut unmeshed) = found.into_inner().map_err(|e| e.to_string())?;
    meshed.sort();
    unmeshed.sort();
    Ok(StudyMeshes {
        meshed,
        unmeshed,
        refused,
    })
}

/// A new worker in place of `kernel`, if `error` says it was lost.
fn replace_if_lost(kernel: &mut KernelWorker, error: &Error) -> Result<(), String> {
    if silico::lost(error.code()) {
        *kernel = KernelWorker::start().map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Differences the corpus shows that are understood, each with why and where: reported as
/// known, not failed, on the platforms they show on. A known difference that changes, goes
/// away, or shows on another platform, is reported as it is.
pub const KNOWN: &[Known] = &[Known {
    case: "nist_stc_07_asme1_ap242-e3.stp",
    difference: "valid: Silico false, FreeCAD true",
    why: "OCCT's analyzer finds four faces' wires unorientable in Silico's build of OCCT \
          7.9.3, and the part valid in FreeCAD's, reading the same B-rep: a borderline \
          numeric check, most likely the exact math Silico's build uses. On the Mac only: on \
          the x64 Linux runner, each reading that platform's FreeCAD's B-rep, they agree",
    platforms: &["aarch64-macos"],
}];

/// `differences` without those `known` lists on `platform`, the known ones found (in
/// words), and the known ones not found there, with what each side said of the case's
/// validity (`validity`, by case): a problem, since the list should say what the corpus
/// shows.
pub fn without_known(
    differences: Vec<Difference>,
    known: &[Known],
    platform: &str,
    validity: &[Validity],
) -> (Vec<Difference>, Vec<String>, Vec<String>) {
    let here: Vec<&Known> = known
        .iter()
        .filter(|k| k.platforms.contains(&platform))
        .collect();
    let mut found = Vec::new();
    let mut seen = vec![false; here.len()];
    let rest = differences
        .into_iter()
        .filter(|d| {
            let how = d.how.join("; ");
            match here
                .iter()
                .position(|k| k.case == d.case && k.difference == how)
            {
                Some(i) => {
                    seen[i] = true;
                    found.push(format!("{d} (known: {})", here[i].why));
                    false
                }
                None => true,
            }
        })
        .collect();
    let said =
        |valid: Option<bool>| valid.map_or("didn't build it".to_owned(), |v| format!("valid {v}"));
    let missing = here
        .iter()
        .zip(seen)
        .filter(|(_, seen)| !seen)
        .map(|(k, _)| {
            let verdicts = validity.iter().find(|v| v.case == k.case).map_or_else(
                || "no such case".to_owned(),
                |v| format!("Silico {}, FreeCAD {}", said(v.silico), said(v.freecad)),
            );
            format!(
                "{}: a known difference didn't show on {platform}: {} ({verdicts})",
                k.case, k.difference
            )
        })
        .collect();
    (rest, found, missing)
}

#[cfg(test)]
mod tests {
    use super::{KNOWN, Known, StudyMeshes, without_known};
    use crate::{Difference, Outcome, Validity};

    fn validity(case: &str, silico: Option<bool>, freecad: Option<bool>) -> Validity {
        Validity {
            case: case.to_owned(),
            silico,
            freecad,
        }
    }

    const WHY: &str = "why";

    fn known(platforms: &'static [&'static str]) -> [Known; 1] {
        [Known {
            case: "a",
            difference: "valid: Silico false, FreeCAD true",
            why: WHY,
            platforms,
        }]
    }

    fn difference(case: &str, how: &str) -> Difference {
        Difference {
            case: case.to_owned(),
            ours: Outcome::Failed(String::new()),
            theirs: Outcome::Failed(String::new()),
            how: vec![how.to_owned()],
        }
    }

    #[test]
    fn a_part_a_study_cant_mesh_is_a_problem_and_the_rest_are_counted() {
        let owned = |all: &[&str]| all.iter().map(|&said| said.to_owned()).collect();
        let meshes = StudyMeshes {
            meshed: owned(&["c", "d"]),
            unmeshed: owned(&["a: why"]),
            refused: owned(&["e: no solid"]),
        };
        let notes = [
            "a study meshes 2 of the 4 parts that are one solid",
            "Silico has no solid of one for a study to mesh: e: no solid",
        ];
        assert_eq!(meshes.said(), (owned(&["a: why"]), owned(&notes)));
    }

    #[test]
    fn only_a_known_difference_exactly_as_listed_is_set_aside() {
        let (rest, found, missing) = without_known(
            vec![
                difference("a", "valid: Silico false, FreeCAD true"),
                difference("a", "valid: Silico true, FreeCAD false"),
                difference("b", "valid: Silico false, FreeCAD true"),
            ],
            &known(&["here"]),
            "here",
            &[],
        );
        assert_eq!(rest.len(), 2);
        assert_eq!(rest[0].how, ["valid: Silico true, FreeCAD false"]);
        assert_eq!(rest[1].case, "b");
        assert_eq!(
            found,
            [format!(
                "a: valid: Silico false, FreeCAD true (known: {WHY})"
            )]
        );
        assert!(missing.is_empty());
    }

    #[test]
    fn a_known_difference_that_didnt_show_is_a_problem() {
        let validity = [validity("a", Some(true), Some(true))];
        let (rest, found, missing) = without_known(
            vec![difference("b", "x")],
            &known(&["here"]),
            "here",
            &validity,
        );
        assert_eq!(rest.len(), 1);
        assert!(found.is_empty());
        assert_eq!(
            missing,
            [
                "a: a known difference didn't show on here: valid: Silico false, FreeCAD true (Silico valid true, FreeCAD valid true)"
            ]
        );
    }

    #[test]
    fn a_known_difference_is_expected_only_where_it_shows() {
        // Elsewhere, it's not looked for: absent, nothing's missing; shown, it's a difference.
        let (rest, found, missing) = without_known(Vec::new(), &known(&["there"]), "here", &[]);
        assert!(rest.is_empty() && found.is_empty() && missing.is_empty());
        let (rest, found, missing) = without_known(
            vec![difference("a", "valid: Silico false, FreeCAD true")],
            &known(&["there"]),
            "here",
            &[],
        );
        assert_eq!(rest.len(), 1);
        assert!(found.is_empty() && missing.is_empty());
    }

    #[test]
    fn a_known_difference_on_a_case_that_didnt_build_says_so() {
        let validity = [validity("a", None, Some(true))];
        let (_, _, missing) = without_known(Vec::new(), &known(&["here"]), "here", &validity);
        assert_eq!(
            missing,
            [
                "a: a known difference didn't show on here: valid: Silico false, FreeCAD true (Silico didn't build it, FreeCAD valid true)"
            ]
        );
    }

    #[test]
    fn every_known_differences_platforms_are_ones_this_code_names() {
        // `platform()` writes `std::env::consts`' architecture and system: a platform
        // listed some other way (`arm64-macos`, `aarch64-apple-darwin`) never matches.
        const ARCHES: [&str; 3] = ["aarch64", "x86_64", "riscv64"];
        const SYSTEMS: [&str; 3] = ["macos", "linux", "windows"];
        for known in KNOWN {
            for platform in known.platforms {
                let (arch, os) = platform.split_once('-').unwrap();
                assert!(
                    ARCHES.contains(&arch) && SYSTEMS.contains(&os),
                    "{platform}"
                );
            }
        }
        #[cfg(all(target_arch = "aarch64", target_os = "macos"))]
        assert_eq!(super::platform(), "aarch64-macos");
        #[cfg(all(target_arch = "x86_64", target_os = "linux"))]
        assert_eq!(super::platform(), "x86_64-linux");
    }

    #[test]
    fn a_known_difference_on_a_case_the_corpus_hasnt_says_so() {
        let (_, _, missing) = without_known(Vec::new(), &known(&["here"]), "here", &[]);
        assert_eq!(
            missing,
            [
                "a: a known difference didn't show on here: valid: Silico false, FreeCAD true (no such case)"
            ]
        );
    }
}
