//! M6.L3's document: a loft and a loft cut read, written in canonical form, outlined, and
//! checked by the gate, each a child of every section it lofts (docs/ports/loft.md, section
//! 7). Every message is the design's example where it has one, its words otherwise.

use silico_core::command::outline;
use silico_core::document::{Operation, read, validate, write};

use super::sweeps::{assert_refused, block, checked_document, document, id, rectangle};

/// A loft's text: `base` if given, `sections` in order, `ruled`, and `closed`.
fn loft(
    kind: &str,
    feature: &str,
    base: Option<&str>,
    sections: &[&str],
    ruled: bool,
    closed: bool,
) -> String {
    let base = base.map_or(String::new(), |base| format!(r#""base": "{base}", "#));
    let sections: Vec<String> = sections.iter().map(|s| format!(r#""{s}""#)).collect();
    format!(
        r#"{{"id": "{feature}", "type": "{kind}", "v": 1, "name": "Loft", {base}"sections": [{}], "ruled": {ruled}, "closed": {closed}}}"#,
        sections.join(", ")
    )
}

/// Three squares' sketches, `s0000001` to `s0000003`, on xy (the gate reads no geometry).
fn squares() -> Vec<String> {
    (1..=3)
        .map(|k| rectangle(&format!("s000000{k}"), "xy", [-5.0, -5.0], 10.0, 10.0))
        .collect()
}

fn doc(features: &[String]) -> String {
    let texts: Vec<&str> = features.iter().map(String::as_str).collect();
    document(&texts)
}

/// Every problem `features` have.
fn problems(features: &[String]) -> Vec<silico_core::Error> {
    validate(&read(doc(features).as_bytes()).unwrap())
        .unwrap_err()
        .errors()
        .to_vec()
}

/// The one problem `features` have.
fn problem(features: &[String]) -> silico_core::Error {
    let found = problems(features);
    assert_eq!(found.len(), 1, "{found:#?}");
    found[0].clone()
}

fn with(mut features: Vec<String>, more: &[String]) -> Vec<String> {
    features.extend_from_slice(more);
    features
}

#[test]
fn the_designs_loft_reads_as_its_values_writes_back_as_written_and_passes_the_gate() {
    // Section 7's example: three sections, smooth, open, no base.
    let features = with(
        squares(),
        &[loft(
            "loft",
            "k0000001",
            None,
            &["s0000001", "s0000002", "s0000003"],
            false,
            false,
        )],
    );
    let document = read(doc(&features).as_bytes()).unwrap();
    validate(&document).unwrap();
    assert_eq!(
        document.features[3].operation,
        Operation::Loft {
            base: None,
            sections: vec![id("s0000001"), id("s0000002"), id("s0000003")],
            ruled: false,
            closed: false,
        }
    );
    // Written on one line, as an object that holds no object is, its sections in the loft's
    // order; read back the same.
    let text = write(&document).unwrap();
    assert!(
        text.contains(
            "    {\"id\": \"k0000001\", \"type\": \"loft\", \"v\": 1, \"name\": \"Loft\", \"sections\": [\"s0000001\", \"s0000002\", \"s0000003\"], \"ruled\": false, \"closed\": false}\n"
        ),
        "{text}"
    );
    assert_eq!(read(text.as_bytes()).unwrap(), document);
    let outlined = outline(&document);
    assert!(
        outlined.contains(
            "k0000001 \"Loft\" loft sections s0000001 s0000002 s0000003, ruled false, closed false\n"
        ),
        "{outlined}"
    );
}

#[test]
fn sections_are_an_order_written_as_given_not_sorted() {
    // Reordering a loft's sections reorders its solid (SolidWorks' order of selection), so
    // the writer keeps their order: s3, s1, s2 stays s3, s1, s2.
    let features = with(
        squares(),
        &[loft(
            "loft",
            "k0000001",
            None,
            &["s0000003", "s0000001", "s0000002"],
            true,
            false,
        )],
    );
    let document = read(doc(&features).as_bytes()).unwrap();
    validate(&document).unwrap();
    let text = write(&document).unwrap();
    assert!(
        text.contains("\"sections\": [\"s0000003\", \"s0000001\", \"s0000002\"],"),
        "{text}"
    );
}

#[test]
fn a_loft_cut_with_its_base_reads_writes_and_passes_the_gate() {
    let features = with(
        squares(),
        &[
            block("b0000001"),
            loft(
                "loft_cut",
                "k0000001",
                Some("b0000001"),
                &["s0000001", "s0000002", "s0000003"],
                true,
                true,
            ),
        ],
    );
    let document = read(doc(&features).as_bytes()).unwrap();
    validate(&document).unwrap();
    assert_eq!(
        document.features[4].operation,
        Operation::LoftCut {
            base: id("b0000001"),
            sections: vec![id("s0000001"), id("s0000002"), id("s0000003")],
            ruled: true,
            closed: true,
        }
    );
    let text = write(&document).unwrap();
    assert!(
        text.contains(
            "    {\"id\": \"k0000001\", \"type\": \"loft_cut\", \"v\": 1, \"name\": \"Loft\", \"base\": \"b0000001\", \"sections\": [\"s0000001\", \"s0000002\", \"s0000003\"], \"ruled\": true, \"closed\": true}\n"
        ),
        "{text}"
    );
    assert_eq!(read(text.as_bytes()).unwrap(), document);
    let outlined = outline(&document);
    assert!(
        outlined.contains(
            "k0000001 \"Loft\" loft_cut base b0000001, sections s0000001 s0000002 s0000003, ruled true, closed true\n"
        ),
        "{outlined}"
    );
}

#[test]
fn a_loft_cut_without_a_base_is_refused_by_the_reader() {
    let features = with(
        squares(),
        &[loft(
            "loft_cut",
            "k0000001",
            None,
            &["s0000001", "s0000002"],
            false,
            false,
        )],
    );
    let refused = read(doc(&features).as_bytes()).unwrap_err();
    assert_eq!(refused.parameter(), Some("base"), "{refused:?}");
}

#[test]
fn a_closed_loft_of_two_sections_is_refused_in_the_designs_words() {
    // Section 7's example, byte for byte but its feature's label.
    let features = with(
        squares(),
        &[loft(
            "loft",
            "k0000001",
            None,
            &["s0000001", "s0000002"],
            true,
            true,
        )],
    );
    assert_refused(
        &problem(&features),
        "k0000001",
        "closed",
        "loft k0000001 is closed with 2 sections: a closed loft joins its last section back to its first, which takes 3 or more",
        "add a section, or set closed to false",
    );
}

#[test]
fn a_closed_smooth_loft_is_refused() {
    let features = with(
        squares(),
        &[loft(
            "loft",
            "k0000001",
            None,
            &["s0000001", "s0000002", "s0000003"],
            false,
            true,
        )],
    );
    assert_refused(
        &problem(&features),
        "k0000001",
        "closed",
        "loft k0000001 is closed and smooth: OCCT smooths a closed loft with a surface that isn't periodic, creased where it closes",
        "set ruled to true, or set closed to false",
    );
    // Closed with two sections and smooth: both said, at once.
    let both = with(
        squares(),
        &[loft(
            "loft",
            "k0000001",
            None,
            &["s0000001", "s0000002"],
            false,
            true,
        )],
    );
    let found = problems(&both);
    assert_eq!(found.len(), 2, "{found:#?}");
    assert!(found.iter().all(|e| e.parameter() == Some("closed")));
}

#[test]
fn fewer_than_two_sections_or_more_than_a_thousand_are_refused() {
    for (count, message) in [
        (
            0,
            "loft k0000001 has 0 sections: a loft joins 2 sections or more",
        ),
        (
            1,
            "loft k0000001 has 1 section: a loft joins 2 sections or more",
        ),
    ] {
        let sections = &["s0000001", "s0000002"][..count];
        let features = with(
            squares(),
            &[loft("loft", "k0000001", None, sections, true, false)],
        );
        assert_refused(
            &problem(&features),
            "k0000001",
            "sections",
            message,
            "add a sketch to sections",
        );
    }
    // A thousand sketches lofted pass; a thousand and one are refused, the kernel's cap.
    let many = |n: usize| {
        let ids: Vec<String> = (0..n).map(|k| format!("s{k:07}")).collect();
        let mut features: Vec<String> = ids
            .iter()
            .map(|s| rectangle(s, "xy", [-5.0, -5.0], 10.0, 10.0))
            .collect();
        let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
        features.push(loft("loft", "k0000001", None, &refs, true, false));
        features
    };
    validate(&read(doc(&many(1000)).as_bytes()).unwrap()).unwrap();
    assert_refused(
        &problem(&many(1001)),
        "k0000001",
        "sections",
        "loft k0000001 has 1001 sections: a loft joins at most 1000",
        "loft fewer sections",
    );
}

#[test]
fn a_loft_of_150_sections_none_a_feature_lists_100_and_counts_them_all() {
    // Each section's refusal goes through the gate's list, which makes the first 100 errors
    // and counts the rest: 150 IDs of no feature, so 100 listed, from sections.0 in order,
    // and 150 counted.
    let ids: Vec<String> = (0..150).map(|k| format!("s{k:07}")).collect();
    let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
    let features = vec![loft("loft", "k0000001", None, &refs, true, false)];
    let invalid = validate(&read(doc(&features).as_bytes()).unwrap()).unwrap_err();
    assert_eq!(invalid.total(), 150);
    assert_eq!(invalid.errors().len(), 100);
    for (k, error) in invalid.errors().iter().enumerate() {
        assert_eq!(error.parameter(), Some(format!("sections.{k}").as_str()));
        assert_eq!(
            error.message(),
            format!("sections.{k} s{k:07} isn't the ID of any feature")
        );
    }
}

#[test]
fn each_section_that_isnt_a_sketch_before_the_loft_once_is_refused_at_its_place() {
    let advice = "use the ID of a sketch before this feature";
    // Not any feature's ID.
    let features = with(
        squares(),
        &[loft(
            "loft",
            "k0000001",
            None,
            &["s0000001", "s0000009"],
            true,
            false,
        )],
    );
    assert_refused(
        &problem(&features),
        "k0000001",
        "sections.1",
        "sections.1 s0000009 isn't the ID of any feature",
        advice,
    );
    // A box, not a sketch.
    let features = with(
        squares(),
        &[
            block("b0000001"),
            loft(
                "loft",
                "k0000001",
                None,
                &["b0000001", "s0000002"],
                true,
                false,
            ),
        ],
    );
    assert_refused(
        &problem(&features),
        "k0000001",
        "sections.0",
        "sections.0 b0000001 is b0000001 (\"Block\"), a box, not a sketch",
        advice,
    );
    // Itself.
    let features = with(
        squares(),
        &[loft(
            "loft",
            "k0000001",
            None,
            &["s0000001", "k0000001"],
            true,
            false,
        )],
    );
    assert_refused(
        &problem(&features),
        "k0000001",
        "sections.1",
        "sections.1 k0000001 is this feature: a feature can't use itself",
        advice,
    );
    // After the loft.
    let mut features = squares();
    features.insert(
        2,
        loft(
            "loft",
            "k0000001",
            None,
            &["s0000001", "s0000002", "s0000003"],
            true,
            false,
        ),
    );
    assert_refused(
        &problem(&features),
        "k0000001",
        "sections.2",
        "sections.2 s0000003 is s0000003 (\"Sketch\"), which comes after this feature: a feature may use only features before it",
        "move this feature after the sketches it lofts, or use a sketch before it",
    );
    // Named twice: the second refused, naming the first.
    let features = with(
        squares(),
        &[loft(
            "loft",
            "k0000001",
            None,
            &["s0000001", "s0000002", "s0000001"],
            true,
            false,
        )],
    );
    assert_refused(
        &problem(&features),
        "k0000001",
        "sections.2",
        "sections.2 s0000001 is sections.0 too: a loft joins each section once",
        "name each sketch once, or loft a copy of it",
    );
}

#[test]
fn a_loft_is_a_child_of_every_section_in_removals_and_suppression() {
    use silico_core::document::chain;
    let features = with(
        squares(),
        &[loft(
            "loft",
            "k0000001",
            None,
            &["s0000001", "s0000002", "s0000003"],
            true,
            false,
        )],
    );
    let document = read(doc(&features).as_bytes()).unwrap();
    // A section suppressed while its loft isn't: refused at the loft's sections.N.
    let mut suppressed = document.clone();
    suppressed.features[1].suppressed = true;
    let invalid = validate(&suppressed).unwrap_err();
    let error = &invalid.errors()[0];
    assert_eq!(error.feature(), Some("k0000001"), "{error:?}");
    assert_eq!(error.parameter(), Some("sections.1"), "{error:?}");
    assert!(
        error
            .message()
            .contains("its section s0000002 is suppressed"),
        "{error:?}"
    );
    // And the loft with it: both suppressed pass.
    suppressed.features[3].suppressed = true;
    validate(&suppressed).unwrap();
    // A section can't be removed from under its loft, nor the loft moved before it.
    let texts: Vec<&str> = features.iter().map(String::as_str).collect();
    let checked = checked_document(&texts);
    let refused = chain::remove(&checked, &id("s0000003")).unwrap_err();
    assert_eq!(
        refused.message(),
        "k0000001 lofts s0000003 as a section, so s0000003 can't be removed"
    );
    assert_eq!(
        refused.suggestion(),
        Some("remove k0000001 first, or take s0000003 out of its sections")
    );
    let refused =
        chain::move_feature(&checked, &id("k0000001"), Some(&id("s0000002"))).unwrap_err();
    assert!(
        refused.message().contains("which it lofts as a section"),
        "{refused:?}"
    );
}

#[test]
fn a_loft_moves_anywhere_after_its_sections_and_never_before_one() {
    use silico_core::document::chain;
    // Squares s0000001 to s0000003, a fourth sketch s0000004, then the loft of the first
    // three: moved before s0000004 it still comes after all three of its sections, so it
    // moves from place 4 to place 3, nothing else changing; moved before s0000002 it would
    // come before that section (and after s0000001), so it's refused naming s0000002.
    let mut features = squares();
    features.push(rectangle("s0000004", "xy", [-5.0, -5.0], 10.0, 10.0));
    let lofted = loft(
        "loft",
        "k0000001",
        None,
        &["s0000001", "s0000002", "s0000003"],
        true,
        false,
    );
    features.push(lofted.clone());
    let texts: Vec<&str> = features.iter().map(String::as_str).collect();
    let checked = checked_document(&texts);
    let moved = chain::move_feature(&checked, &id("k0000001"), Some(&id("s0000004"))).unwrap();
    let mut reordered = squares();
    reordered.push(lofted);
    reordered.push(rectangle("s0000004", "xy", [-5.0, -5.0], 10.0, 10.0));
    assert_eq!(moved.document, read(doc(&reordered).as_bytes()).unwrap());
    assert_eq!((moved.from, moved.to, moved.changed), (4, 3, true));
    assert!(moved.rewired.is_empty(), "{:?}", moved.rewired);
    let refused =
        chain::move_feature(&checked, &id("k0000001"), Some(&id("s0000002"))).unwrap_err();
    assert_eq!(
        refused.message(),
        "k0000001 would come before s0000002, which it lofts as a section"
    );
    assert_eq!(refused.feature(), Some("k0000001"));
    assert_eq!(refused.parameter(), Some("before"));
    assert_eq!(
        refused.suggestion(),
        Some("move s0000002 first, or move k0000001 after it")
    );
}
