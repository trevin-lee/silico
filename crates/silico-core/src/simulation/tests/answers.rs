//! What `ccx` left, read or refused (docs/design/simulation.md, section 7.2), and each
//! refusal's words (section 10.4).

use proptest::prelude::*;

use super::super::*;
use super::block::{Case, SAID, block, recorded};
use crate::{Error, ErrorCode};

/// A block of six elements, each node moved by its own number.
fn moved() -> (Deck, Vec<[f64; 3]>) {
    let case = Case::new(block([1, 1, 1], |at| at.map(|c| c * 10.0 / 3.0)));
    let nodes = case.mesh.nodes().len();
    let movements = (0..nodes)
        .map(|node| [node as f64 / 7.0, -(node as f64), 1e-300])
        .collect();
    (case.deck(), movements)
}

fn read(deck: &Deck, results: &[u8]) -> Result<Vec<[f64; 3]>, Fault> {
    results::movements(
        deck,
        &Answer {
            exit: 0,
            said: SAID,
            results: Some(results),
        },
    )
}

#[track_caller]
fn unread(result: Result<Vec<[f64; 3]>, Fault>) -> String {
    match result {
        Err(Fault::Unread { cause }) => cause,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_whole_answer_gives_each_nodes_movement_to_the_bit() {
    let (deck, movements) = moved();
    assert_eq!(
        read(&deck, &recorded(&deck, &movements)).unwrap(),
        movements
    );
}

/// A full disk leaves a file short, and `ccx` exits with 0 all the same. Cut at any byte, it's
/// refused, and by its end mark when that's all that's gone.
#[test]
fn a_file_cut_short_anywhere_is_refused() {
    let (deck, movements) = moved();
    let whole = recorded(&deck, &movements);
    for length in 0..whole.len() {
        let cause = unread(read(&deck, &whole[..length]));
        assert!(cause.starts_with("its results file "), "{length}: {cause}");
    }
    let mark = whole.len() - " 9999\n".len();
    assert_eq!(
        unread(read(&deck, &whole[..mark])),
        "its results file has no end mark"
    );
    let within = |part: &str| {
        let at = whole.windows(part.len()).position(|w| w == part.as_bytes());
        unread(read(&deck, &whole[..at.unwrap() + 100]))
    };
    assert_eq!(within("    2C"), "its results file ends within its nodes");
    assert_eq!(
        within("    3C"),
        "its results file ends within its elements"
    );
    assert_eq!(
        within("    1PSTEP"),
        "its results file ends within its movements"
    );
    let mut more = whole.clone();
    more.push(b' ');
    assert_eq!(
        unread(read(&deck, &more)),
        "its results file has something else where its end mark should be"
    );
}

/// Each bit of the nodes, the elements, and what counts them: one that's flipped is refused.
/// In the movements a flipped bit is another movement, which the balance judges; one that
/// makes a node's number another, or a value that isn't finite, is refused here.
#[test]
fn a_bit_out_of_place_is_refused() {
    let (deck, movements) = moved();
    let whole = recorded(&deck, &movements);
    let find = |part: &str| {
        let found = whole.windows(part.len()).position(|w| w == part.as_bytes());
        found.unwrap()
    };
    let (nodes, step) = (find("    2C"), find("    1PSTEP"));
    let mut file = whole.clone();
    // Only the spaces of a block's own line are read by nothing.
    let blank = |at: usize| whole[at] == b' ';
    for at in (nodes..step).filter(|&at| !blank(at)) {
        for bit in 0..8 {
            file[at] ^= 1 << bit;
            assert!(read(&deck, &file).is_err(), "byte {at}, bit {bit}");
            file[at] ^= 1 << bit;
        }
    }
    let first = find("1ALL\n") + 5;
    for node in 0..movements.len() {
        let at = first + 28 * node;
        let mut numbered = whole.clone();
        numbered[at] ^= 1;
        assert_eq!(
            unread(read(&deck, &numbered)),
            format!("its movements have no node {} where it belongs", node + 1)
        );
        for (part, value) in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY]
            .iter()
            .enumerate()
        {
            let mut bad = whole.clone();
            let at = at + 4 + 8 * part;
            bad[at..at + 8].copy_from_slice(&value.to_le_bytes());
            let cause = unread(read(&deck, &bad));
            let moves = format!("it moves node {} by [", node + 1);
            assert!(cause.starts_with(&moves), "{cause}");
        }
    }
}

/// A node missing from the file, one there twice, and two that changed places.
#[test]
fn a_file_with_other_nodes_is_refused() {
    let (deck, movements) = moved();
    let whole = recorded(&deck, &movements);
    let first = whole.windows(5).position(|w| w == b"1ALL\n").unwrap() + 5;
    let record = |node: usize| first + 28 * node..first + 28 * (node + 1);
    let mut missing = whole.clone();
    missing.drain(record(4));
    assert_eq!(
        unread(read(&deck, &missing)),
        "its movements have no node 5 where it belongs"
    );
    let mut twice = whole.clone();
    twice.splice(record(4), whole[record(3)].iter().copied());
    assert_eq!(
        unread(read(&deck, &twice)),
        "its movements have no node 5 where it belongs"
    );
    // The nodes' own block is the deck's to the bit, and is said with both.
    let mut other = deck.clone();
    other.mesh.nodes[2][1] = 5.000_000_000_000_001;
    assert_eq!(
        unread(read(&other, &whole)),
        format!(
            "its node 3 is at {:?}, and the deck's at {:?}",
            deck.mesh.nodes()[2],
            other.mesh.nodes()[2]
        )
    );
    // A minus zero is another double than the deck's 0.
    let mut other = deck.clone();
    assert_eq!(other.mesh.nodes[0][0].to_bits(), 0);
    other.mesh.nodes[0][0] = -0.0;
    assert!(read(&other, &whole).is_err());
    let mut other = deck.clone();
    other.mesh.elements[1].swap(4, 5);
    assert_eq!(
        unread(read(&other, &whole)),
        "its element 2 isn't the deck's"
    );
}

/// Words and lines that aren't one static solve's in doubles: a file in text, or in single
/// precision, a second result, or a stress beside the movements.
#[test]
fn a_file_of_another_form_is_refused() {
    let (deck, movements) = moved();
    let whole = recorded(&deck, &movements);
    let changed = |from: &str, to: &str| {
        let at = whole.windows(from.len()).position(|w| w == from.as_bytes());
        let at = at.unwrap();
        let mut file = whole.clone();
        file.splice(at..at + from.len(), to.bytes());
        unread(read(&deck, &file))
    };
    let instead =
        |part: &str| format!("its results file has something else where {part} should be");
    let count = format!("{:12}", deck.mesh.nodes().len());
    let nodes = |kind: u8| format!("{count}{kind:38}\n");
    assert_eq!(changed(&nodes(3), &nodes(1)), instead("its nodes"));
    assert_eq!(changed(&nodes(3), &nodes(2)), instead("its nodes"));
    let fewer = format!("{:12}", deck.mesh.nodes().len() - 1);
    let step = |count: &str| format!("1.000000000{count}");
    assert_eq!(
        changed(&step(&count), &step(&fewer)),
        instead("its movements")
    );
    assert_eq!(
        changed("    1PSTEP", "    1PMODE"),
        instead("its movements")
    );
    assert_eq!(changed("  100CL", "  100CX"), instead("its movements"));
    assert_eq!(changed("DISP  ", "STRESS"), instead("its movements"));
    assert_eq!(changed("    3C", "    4C"), instead("its elements"));
    assert_eq!(changed(" 9999\n", "    1PSTEP\n"), instead("its end mark"));
    assert_eq!(
        unread(read(&deck, b"")),
        "its results file ends within its heading"
    );
    assert_eq!(
        unread(read(&deck, b"no lines at all")),
        "its results file ends within its heading"
    );
}

/// The solver study's endings (docs/study/simulation-solver.md): what it says counts before
/// how it exits, and an exit of 0 is nothing without the word.
#[test]
fn an_answer_has_to_have_finished_and_said_so() {
    let (deck, movements) = moved();
    let whole = recorded(&deck, &movements);
    let judged = |exit: i32, said: &str, results: Option<&[u8]>| {
        results::movements(
            &deck,
            &Answer {
                exit,
                said,
                results,
            },
        )
        .unwrap_err()
    };
    assert_eq!(
        judged(255, "", None),
        Fault::Unsolved {
            exit: 255,
            finished: false
        }
    );
    assert_eq!(
        judged(0, "\n", Some(&whole)),
        Fault::Unsolved {
            exit: 0,
            finished: false
        }
    );
    assert_eq!(
        judged(1, SAID, Some(&whole)),
        Fault::Unsolved {
            exit: 1,
            finished: true
        }
    );
    assert_eq!(
        unread(Err(judged(0, SAID, None))),
        "it left no results file"
    );
    // Before how it ended, whatever it says of that; and what was wrong is on the lines after
    // the first, down to a blank one (`inputerror.f`, `e_c3d.f`; FreeCAD reads them there
    // too, 36c9944199).
    for (complaint, told) in [
        (
            " *WARNING reading *BOUNDARY: node 3 is not used\n",
            "*WARNING reading *BOUNDARY: node 3 is not used",
        ),
        (
            " *ERROR reading *CLOAD. Card image:\n        12,3,1.73E-\n",
            "*ERROR reading *CLOAD. Card image: 12,3,1.73E-",
        ),
        (
            " *ERROR in e_c3d: nonpositive jacobian\n        determinant in element           7\n",
            "*ERROR in e_c3d: nonpositive jacobian determinant in element           7",
        ),
        (
            " *ERROR reading *NODE. Nodal coefficient\n        contains more than 20 characters.\n *ERROR reading *NODE. Card image:\n        1,-0.010000000000000002,0,0\n",
            "*ERROR reading *NODE. Nodal coefficient contains more than 20 characters. *ERROR reading *NODE. Card image: 1,-0.010000000000000002,0,0",
        ),
    ] {
        // A blank line may hold spaces, as `boundarys.f` writes one.
        for (exit, blank) in [(0, ""), (201, ""), (0, "   "), (201, "   ")] {
            let said = format!("one\n\n{complaint}{blank}\n *ERROR later\n{SAID}");
            assert_eq!(
                judged(exit, &said, Some(&whole)),
                Fault::Refused {
                    complaint: told.to_string()
                }
            );
        }
    }
    let Fault::Refused { complaint } = judged(201, &format!("*ERROR {}", "é".repeat(4000)), None)
    else {
        panic!("an error it printed was let through");
    };
    assert_eq!(complaint.chars().count(), 300);
}

/// Section 10.4's rows, word for word where it gives them.
#[test]
fn each_fault_is_said_as_the_design_has_it() {
    let said = |fault: Fault| -> Error {
        let error = fault.error("y0000001", "y0000001 \"Bracket under load\"");
        assert_eq!(error.feature(), Some("y0000001"));
        error
    };
    let report = "this is a fault in Silico or its solver, not in the study: report it with the deck, which export writes";
    let mend = "most often this comes of a part that's thin for its length, or held loosely: thicken it, shorten what overhangs, or hold it nearer the load. If no part of it is either, or that doesn't help, it may be a fault in Silico: report it with the deck, which export writes";
    let unsettled = said(Fault::Unsettled { change: 0.0312 });
    assert_eq!(unsettled.code(), ErrorCode::InvalidResult);
    assert_eq!(
        unsettled.message(),
        "y0000001 \"Bracket under load\": the arithmetic can't carry this solve: after two corrections its answer is still changing by 3.1%, and Silico answers to 0.1%"
    );
    assert_eq!(
        (unsettled.cause(), unsettled.suggestion()),
        (None, Some(mend))
    );
    // One just past the limit is given the digits that show it, and a large one two.
    for (change, percent) in [(0.001_04, "0.104"), (0.001_000_4, "0.10004"), (5.3, "530")] {
        let unsettled = said(Fault::Unsettled { change });
        let words = format!(" still changing by {percent}%, ");
        assert!(unsettled.message().contains(&words), "{unsettled}");
    }
    let uncorrected = |misses| said(Fault::Uncorrected { misses });
    assert_eq!(uncorrected(3).code(), ErrorCode::InvalidResult);
    assert_eq!(
        uncorrected(3).message(),
        "y0000001 \"Bracket under load\": the arithmetic can't carry this solve: corrected twice, 3 components still miss by more than Silico allows for rounding"
    );
    assert_eq!(uncorrected(3).suggestion(), Some(mend));
    assert!(uncorrected(1).message().ends_with(
        ": corrected twice, 1 component still misses by more than Silico allows for rounding"
    ));
    // What to do about this one is the mesh's to say (known.rs).
    let strayed = |again| {
        let missed = 0.06;
        said(Fault::Strayed {
            strayed: Strayed { missed, again },
            reads: 32.4,
        })
    };
    assert_eq!(strayed(1.0).code(), ErrorCode::InvalidResult);
    assert_eq!(
        strayed(1.0).message(),
        "y0000001 \"Bracket under load\": the arithmetic can't carry this solve: asked to move the part as one piece, the solver missed some of the movement, and asked for exactly what it missed, it missed 100% of that again. Each correction leaves that share of what's wrong, and an answer is given only where it's 3% or less"
    );
    assert_eq!(
        (strayed(1.0).cause(), strayed(1.0).suggestion()),
        (None, None)
    );
    for (again, percent) in [
        (0.038, "3.8"),
        (0.106_7, "10.7"),
        (0.999_6, "100"),
        (1.019_7, "102"),
        (0.030_000_04, "3.000004"),
        (10.496, "1,050"),
    ] {
        let words = format!(", it missed {percent}% of that again. ");
        let strayed = strayed(again);
        assert!(strayed.message().contains(&words), "{strayed}");
    }
    let unbalanced = |solve, misses| {
        said(Fault::Unbalanced {
            solve: Solve::Study(solve),
            misses,
            of: Missed::Load,
            times: 2.58,
            node: 811,
            along: [0.0, -0.0, 1.0],
            by: 4.13e-9,
            may: 1.6e-9,
        })
    };
    assert_eq!(unbalanced(1, 3).code(), ErrorCode::InvalidResult);
    assert_eq!(
        unbalanced(1, 3).message(),
        "y0000001 \"Bracket under load\": the solver's answer to the first solve doesn't balance what it was given: 3 components miss by more than a direct solve's rounding can leave, the worst by 2.6 times that"
    );
    assert!(
        unbalanced(1, 1)
            .message()
            .contains(": 1 component misses by ")
    );
    for (solve, words) in [(2, " to the second solve "), (3, " to the third solve ")] {
        assert!(unbalanced(solve, 1).message().contains(words));
    }
    assert_eq!(unbalanced(1, 3).suggestion(), Some(report));
    assert_eq!(
        unbalanced(1, 3).cause(),
        Some(
            "node 812 misses the load it was given by 4.1e-9 N along (0, 0, 1), and a direct solve's rounding can leave 1.6e-9 N there"
        )
    );
    // A node that slipped is the solver's fault too, and is told from a load by its cause.
    let slipped = said(Fault::Unbalanced {
        solve: Solve::Known,
        misses: 1,
        of: Missed::Hold,
        times: 1.017,
        node: 811,
        along: [0.6, 0.0, 0.8],
        by: 1e-6,
        may: 9.83e-7,
    });
    assert_eq!(
        slipped.message(),
        "y0000001 \"Bracket under load\": the solver's answer to the known movement doesn't balance what it was given: 1 component misses by more than a direct solve's rounding can leave, the worst by 1.02 times that"
    );
    assert_eq!(
        slipped.cause(),
        Some(
            "node 812 is held along (0.6, 0, 0.8), and moves by 1e-6 mm, and a direct solve's rounding can leave 9.8e-7 mm there"
        )
    );
    let asked_again = said(Fault::Unbalanced {
        solve: Solve::Missed,
        misses: 1,
        of: Missed::Load,
        times: 2.0,
        node: 811,
        along: [0.0, 0.0, 1.0],
        by: 1e-6,
        may: 1e-6,
    });
    assert!(
        asked_again.message().contains(
            ": the solver's answer to what it missed of the known movement doesn't balance what it was given: "
        ),
        "{asked_again}"
    );
    let refused = said(Fault::Refused {
        complaint: "*ERROR reading *NODE".into(),
    });
    assert_eq!(refused.code(), ErrorCode::Internal);
    assert_eq!(
        refused.message(),
        "y0000001 \"Bracket under load\": the solver refused the deck Silico wrote"
    );
    assert_eq!(refused.cause(), Some("*ERROR reading *NODE"));
    let folded = said(Fault::Folded { element: 6 });
    assert_eq!(folded.code(), ErrorCode::Internal);
    assert!(folded.message().contains("element 7 of the mesh is folded"));
    for (finished, words) in [
        (false, "ccx exited with 255, and never said it finished"),
        (true, "ccx exited with 255, and said it finished"),
    ] {
        let unsolved = said(Fault::Unsolved {
            exit: 255,
            finished,
        });
        assert_eq!(unsolved.code(), ErrorCode::InvalidResult);
        assert_eq!(
            unsolved.message(),
            "y0000001 \"Bracket under load\": the solver found no answer"
        );
        assert_eq!(unsolved.suggestion(), Some(report));
        assert_eq!(unsolved.cause(), Some(words));
    }
    let unread = said(Fault::Unread {
        cause: "its results file has no end mark".into(),
    });
    assert_eq!(unread.code(), ErrorCode::InvalidResult);
    assert_eq!(
        unread.message(),
        "y0000001 \"Bracket under load\": the solver's answer isn't whole"
    );
    assert_eq!(unread.cause(), Some("its results file has no end mark"));
}

proptest! {
    /// Whatever bytes are where the file's were: a refusal, or movements that are all finite,
    /// and never a panic.
    #[test]
    fn any_bytes_are_refused_or_are_finite_movements(
        at in 0.0..1.0_f64,
        gone in 0..200_usize,
        bytes in prop::collection::vec(any::<u8>(), 0..200),
    ) {
        let (deck, movements) = moved();
        let mut file = recorded(&deck, &movements);
        let start = (at * file.len() as f64) as usize;
        let end = file.len().min(start + gone);
        file.splice(start..end, bytes);
        match read(&deck, &file) {
            Ok(read) => prop_assert!(read.iter().flatten().all(|part| part.is_finite())),
            Err(fault) => prop_assert!(matches!(fault, Fault::Unread { .. }), "{fault:?}"),
        }
    }

    /// Whatever finite movements a solver gives, they're judged, and never a panic: those of a
    /// bar pulled evenly, each part times any double, answer its deck only if they're its own.
    #[test]
    fn any_movements_are_judged(
        times in prop_oneof![prop::num::f64::ANY, -4.0..4.0_f64],
    ) {
        prop_assume!(times.is_finite() && (times - 1.0).abs() > 1e-9);
        let (case, moved) = super::judged::pulled(|at| at);
        let moved: Vec<_> = moved.iter().map(|by| by.map(|part| part * times)).collect();
        let judged = super::judged::first(&case.deck(), &moved);
        prop_assert!(judged.is_err(), "{judged:?}");
    }
}
