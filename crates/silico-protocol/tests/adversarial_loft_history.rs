//! break-it: a loft's history as the core reads it (`History::paired_loft`,
//! `History::loft_fault`, `History::checked_loft`): ruled lofts of any count of sections and
//! columns, open and closed, built by a numbering of the test's own (each wall, side edge, and
//! loop numbered by hand from its span and column) and paired against what each bounds there;
//! the most sections and edges a loft may have, judged in time; and histories no worker would
//! send (no section, one, counts far past the topology, spoiled fates), each refused with
//! words or kept to the rule, never a panic or a hang.

use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use proptest::prelude::*;
use silico_protocol::{
    ElementCounts, ElementFate, ElementKind, ElementRef, Ends, History, InputHistory, Reported,
    Topology,
};

/// A ruled loft of `n` sections, each a loop of `c` columns (a polygon's corners), numbered by
/// hand: faces the first end (open), each span's walls in column order, the last end (open);
/// edges each section's loop, then each span's side edges; vertices each section's corners.
/// Span s joins sections s and s + 1 (closed, the last joins the first).
struct Ruled {
    n: u32,
    c: u32,
    closed: bool,
}

impl Ruled {
    fn spans(&self) -> u32 {
        if self.closed { self.n } else { self.n - 1 }
    }

    fn ends(&self) -> u32 {
        u32::from(!self.closed)
    }

    fn next(&self, j: u32) -> u32 {
        (j + 1) % self.c
    }

    fn after(&self, k: u32) -> u32 {
        (k + 1) % self.n
    }

    fn wall(&self, s: u32, j: u32) -> u32 {
        self.ends() + s * self.c + j + 1
    }

    fn last_end(&self) -> u32 {
        self.ends() + self.spans() * self.c + 1
    }

    fn loop_edge(&self, k: u32, j: u32) -> u32 {
        k * self.c + j + 1
    }

    fn side(&self, s: u32, j: u32) -> u32 {
        self.n * self.c + s * self.c + j + 1
    }

    fn vertex(&self, k: u32, j: u32) -> u32 {
        k * self.c + j + 1
    }

    /// The spans section k is an end of.
    fn spans_of(&self, k: u32) -> Vec<u32> {
        let mut spans = Vec::new();
        if k > 0 {
            spans.push(k - 1);
        } else if self.closed {
            spans.push(self.n - 1);
        }
        if k + 1 < self.n || self.closed {
            spans.push(k);
        }
        spans.sort_unstable();
        spans.dedup();
        spans
    }

    fn topology(&self) -> Topology {
        let mut face_edges = Vec::new();
        if !self.closed {
            face_edges.push((0..self.c).map(|j| self.loop_edge(0, j)).collect());
        }
        for s in 0..self.spans() {
            for j in 0..self.c {
                face_edges.push(once(&[
                    self.loop_edge(s, j),
                    self.side(s, self.next(j)),
                    self.loop_edge(self.after(s), j),
                    self.side(s, j),
                ]));
            }
        }
        if !self.closed {
            face_edges.push((0..self.c).map(|j| self.loop_edge(self.n - 1, j)).collect());
        }
        let mut edge_vertices: Vec<Vec<u32>> = Vec::new();
        for k in 0..self.n {
            for j in 0..self.c {
                edge_vertices.push(once(&[self.vertex(k, j), self.vertex(k, self.next(j))]));
            }
        }
        for s in 0..self.spans() {
            for j in 0..self.c {
                edge_vertices.push(vec![self.vertex(s, j), self.vertex(self.after(s), j)]);
            }
        }
        let outer_edges = face_edges
            .iter()
            .map(|edges: &Vec<u32>| {
                let mut sorted = edges.clone();
                sorted.sort_unstable();
                sorted.dedup();
                sorted
            })
            .collect();
        let faces = u32::try_from(face_edges.len()).unwrap();
        Topology {
            face_edges,
            outer_edges,
            edge_vertices,
            solid_faces: vec![(1..=faces).collect()],
        }
    }

    fn counts(&self) -> ElementCounts {
        ElementCounts {
            faces: 2 * self.ends() + self.spans() * self.c,
            edges: self.n * self.c + self.spans() * self.c,
            vertices: self.n * self.c,
            solids: 1,
        }
    }

    /// The history as the worker reports it (`paired` false) or as the core pairs it.
    fn history(&self, paired: bool) -> History {
        let reported = |kind, list: Vec<u32>| -> Vec<Reported> {
            (1u32..)
                .zip(list)
                .map(|(position, index)| Reported {
                    element: ElementRef { kind, index },
                    position,
                })
                .collect()
        };
        let inputs = (0..self.n)
            .map(|k| {
                let mut face = ElementFate::default();
                if !self.closed && k == 0 {
                    face.modified = reported(ElementKind::Face, vec![1]);
                }
                if !self.closed && k + 1 == self.n {
                    face.generated = reported(ElementKind::Face, vec![self.last_end()]);
                }
                let spans = self.spans_of(k);
                InputHistory {
                    faces: vec![face],
                    edges: (0..self.c)
                        .map(|j| ElementFate {
                            kept: Some(self.loop_edge(k, j)),
                            modified: Vec::new(),
                            generated: if paired {
                                reported(
                                    ElementKind::Face,
                                    spans.iter().map(|&s| self.wall(s, j)).collect(),
                                )
                            } else {
                                Vec::new()
                            },
                        })
                        .collect(),
                    vertices: (0..self.c)
                        .map(|j| ElementFate {
                            kept: Some(self.vertex(k, j)),
                            modified: Vec::new(),
                            generated: if paired {
                                reported(
                                    ElementKind::Edge,
                                    spans.iter().map(|&s| self.side(s, j)).collect(),
                                )
                            } else {
                                Vec::new()
                            },
                        })
                        .collect(),
                }
            })
            .collect();
        History {
            inputs,
            result: self.counts(),
            ends: Ends::default(),
            topology: self.topology(),
            cells: Vec::new(),
        }
    }
}

/// `list` in order, each once, where it first comes (a circle's seam bounds its wall once).
fn once(list: &[u32]) -> Vec<u32> {
    let mut out: Vec<u32> = Vec::new();
    for &item in list {
        if !out.contains(&item) {
            out.push(item);
        }
    }
    out
}

/// `f`'s answer within `limit`, or a panic naming `what`.
fn within<T: Send + 'static>(
    what: &str,
    limit: Duration,
    f: impl FnOnce() -> T + Send + 'static,
) -> T {
    let (send, receive) = mpsc::channel();
    thread::spawn(move || {
        let _ = send.send(f());
    });
    receive
        .recv_timeout(limit)
        .unwrap_or_else(|_| panic!("{what}: no answer within {limit:?}"))
}

#[test]
fn a_box_ruled_or_asked_smoothed_is_paired_by_hand() {
    // Two squares, as the box: the bottom 1, walls 2–5, the top 6; each edge its one wall
    // and each vertex its one side, by the test's numbering.
    let box_ = Ruled {
        n: 2,
        c: 4,
        closed: false,
    };
    for ruled in [true, false] {
        assert_eq!(
            box_.history(false).checked_loft(ruled, false),
            Ok(box_.history(true))
        );
    }
}

#[test]
fn the_most_sections_and_edges_a_loft_may_have_are_paired_and_judged_in_time() {
    // A thousand sections of ten columns: ten thousand loop edges, MAX_LOFT_EDGES, and as
    // many walls and side edges, ruled, open and closed.
    for closed in [false, true] {
        let ruled = Ruled {
            n: 1000,
            c: 10,
            closed,
        };
        let (raw, want) = (ruled.history(false), ruled.history(true));
        let got = within("a thousand sections", Duration::from_secs(20), move || {
            raw.checked_loft(true, closed)
        });
        assert!(got == Ok(want), "closed {closed}");
    }
}

#[test]
fn a_history_of_no_section_or_one_isnt_a_lofts() {
    // BREAKS (fixed): with no section, nothing was judged, and a history of none passed.
    let none = History {
        result: ElementCounts {
            solids: 1,
            ..ElementCounts::default()
        },
        ..History::default()
    };
    assert_eq!(
        none.loft_fault(true, false).as_deref(),
        Some("the loft's history has 0 sections, not two or more")
    );
    let mut one = Ruled {
        n: 2,
        c: 4,
        closed: false,
    }
    .history(true);
    one.inputs.pop();
    assert_eq!(
        one.loft_fault(false, false).as_deref(),
        Some("the loft's history has 1 sections, not two or more")
    );
}

#[test]
fn counts_far_past_the_topology_are_judged_in_time() {
    // BREAKS (fixed): a smoothed loft's edges no vertex generates were each looked at, so a
    // count of four billion edges ran for minutes. Faces and vertices past the topology
    // fault at the first one nothing reports.
    let smoothed = |change: fn(&mut History)| {
        let mut history = Ruled {
            n: 3,
            c: 4,
            closed: false,
        }
        .history(true);
        // Smoothed as the real kernel reports it: one row of walls and sides, no edge kept,
        // the middle's vertices not kept.
        for (k, input) in history.inputs.iter_mut().enumerate() {
            for (j, fate) in (0u32..).zip(input.edges.iter_mut()) {
                fate.kept = None;
                fate.generated.truncate(1);
                fate.generated[0].element.index = 2 + j;
            }
            for (j, fate) in (0u32..).zip(input.vertices.iter_mut()) {
                if k == 1 {
                    fate.kept = None;
                }
                if k == 2 {
                    fate.kept = Some(5 + j);
                }
                fate.generated.truncate(1);
                fate.generated[0].element.index = 9 + j;
            }
        }
        history.inputs[2].faces[0].generated[0].element.index = 6;
        history.result = ElementCounts {
            faces: 6,
            edges: 12,
            vertices: 8,
            solids: 1,
        };
        change(&mut history);
        history
    };
    assert_eq!(smoothed(|_| {}).loft_fault(false, false), None);
    type Change = fn(&mut History);
    let cases: [(Change, Option<&str>); 3] = [
        (|h| h.result.edges = u32::MAX, None),
        (
            |h| h.result.faces = u32::MAX,
            Some("Face7 is generated by nothing, not by one edge of each face section"),
        ),
        (
            |h| h.result.vertices = u32::MAX,
            Some("Vertex9 is kept by no section's vertex"),
        ),
    ];
    for (change, want) in cases {
        let history = smoothed(change);
        let got = within(
            "a count past the topology",
            Duration::from_secs(5),
            move || history.loft_fault(false, false),
        );
        assert_eq!(got.as_deref(), want);
    }
    // Ruled, too: each edge nothing keeps or generates faults at once.
    let mut ruled = Ruled {
        n: 3,
        c: 4,
        closed: false,
    }
    .history(true);
    ruled.result.edges = u32::MAX;
    let got = within(
        "ruled edges past the topology",
        Duration::from_secs(5),
        move || ruled.loft_fault(true, false),
    );
    assert_eq!(
        got.as_deref(),
        Some("Edge21 is generated by nothing, not by one vertex of each section of one span")
    );
}

#[test]
fn a_kept_number_past_the_result_is_paired_with_nothing_and_refused_by_validate() {
    let mut raw = Ruled {
        n: 2,
        c: 4,
        closed: false,
    }
    .history(false);
    raw.inputs[1].vertices[3].kept = Some(u32::MAX);
    let paired = raw.paired_loft(true).unwrap();
    assert!(paired.inputs[1].vertices[3].generated.is_empty());
    assert_eq!(
        raw.checked_loft(true, false),
        Err(format!(
            "input 2 Vertex4 is kept as Vertex{}, which the result doesn't have",
            u32::MAX
        ))
    );
}

#[test]
fn an_apex_edge_listing_its_apex_twice_or_an_edge_with_no_ends_are_read_by_their_sets() {
    // A cone, a circle to a point: its apex edge (Edge3) with its one vertex listed twice is
    // still the apex's; an edge with no vertices is no apex's, and faults as a side.
    let cone = |apex_ends: Vec<u32>| {
        let kept = |n: u32| ElementFate {
            kept: Some(n),
            ..ElementFate::default()
        };
        History {
            inputs: vec![
                InputHistory {
                    faces: vec![ElementFate {
                        modified: vec![Reported {
                            element: ElementRef::face(1),
                            position: 1,
                        }],
                        ..ElementFate::default()
                    }],
                    edges: vec![kept(1)],
                    vertices: vec![kept(1)],
                },
                InputHistory {
                    faces: Vec::new(),
                    edges: Vec::new(),
                    vertices: vec![kept(2)],
                },
            ],
            result: ElementCounts {
                faces: 2,
                edges: 3,
                vertices: 2,
                solids: 1,
            },
            ends: Ends::default(),
            topology: Topology {
                face_edges: vec![vec![1], vec![1, 2, 3]],
                outer_edges: vec![vec![1], vec![1, 2, 3]],
                edge_vertices: vec![vec![1], vec![1, 2], apex_ends],
                solid_faces: vec![vec![1, 2]],
            },
            cells: Vec::new(),
        }
    };
    let twice = cone(vec![2, 2]).paired_loft(false).unwrap();
    assert_eq!(twice.loft_fault(false, false), None);
    let none = cone(Vec::new()).paired_loft(false).unwrap();
    assert_eq!(
        none.loft_fault(false, false).as_deref(),
        Some("Edge3 is generated by nothing, not by one vertex of each section of one span")
    );
}

/// An open ruled loft of three sections whose first wall, or first side edge, joins the first
/// section to the last: a span only a closed loft has, refused.
#[test]
fn an_open_ruled_wall_or_side_from_the_first_section_to_the_last_is_refused() {
    let r = Ruled {
        n: 3,
        c: 4,
        closed: false,
    };
    let mut raw = r.history(false);
    let f = (r.wall(0, 0) - 1) as usize;
    let list = &mut raw.topology.face_edges[f];
    let i = list.iter().position(|&e| e == r.loop_edge(1, 0)).unwrap();
    list[i] = r.loop_edge(2, 0);
    let mut outer = list.clone();
    outer.sort_unstable();
    raw.topology.outer_edges[f] = outer;
    assert_eq!(raw.validate(3), Ok(()));
    assert_eq!(
        raw.checked_loft(true, false),
        Err(format!(
            "Face{} is generated by section 0's Edge1, section 2's Edge1, not by one edge of each face section of one span",
            r.wall(0, 0)
        ))
    );
    // Closed, the same three sections' last span joins them, and the history is a loft's.
    let ring = Ruled {
        n: 3,
        c: 4,
        closed: true,
    };
    assert_eq!(
        ring.history(false).checked_loft(true, true),
        Ok(ring.history(true))
    );

    let mut raw = r.history(false);
    let e = (r.side(0, 0) - 1) as usize;
    raw.topology.edge_vertices[e] = vec![r.vertex(0, 0), r.vertex(2, 0)];
    assert_eq!(raw.validate(3), Ok(()));
    assert_eq!(
        raw.checked_loft(true, false),
        Err(format!(
            "Edge{} is generated by section 0's Vertex1, section 2's Vertex1, not by one vertex of each section of one span",
            r.side(0, 0)
        ))
    );
}

/// A point where a loft takes none: between two sections, in a closed loft, or every section
/// one. Each is refused by the shape of what the worker sent, as `check_loft` refuses it in a
/// request.
#[test]
fn a_point_section_where_a_loft_takes_none_is_refused() {
    let point = |history: &mut History, k: usize| {
        let section = &mut history.inputs[k];
        section.faces.clear();
        section.edges.clear();
        section.vertices.truncate(1);
    };
    let r = Ruled {
        n: 4,
        c: 3,
        closed: false,
    };
    let mut middle = r.history(true);
    point(&mut middle, 2);
    assert_eq!(
        middle.loft_fault(true, false).as_deref(),
        Some("section 2 is a point, but only a loft's first or last section may be")
    );
    let ring = Ruled {
        n: 3,
        c: 3,
        closed: true,
    };
    let mut closed = ring.history(true);
    point(&mut closed, 0);
    assert_eq!(
        closed.loft_fault(true, true).as_deref(),
        Some("section 0 is a point, but a closed loft's sections are faces")
    );
    let pair = Ruled {
        n: 2,
        c: 1,
        closed: false,
    };
    let mut points = pair.history(true);
    point(&mut points, 0);
    point(&mut points, 1);
    assert_eq!(
        points.loft_fault(true, false).as_deref(),
        Some("every section is a point, but a loft has a face among them")
    );
}

/// A reply whose 4,000 section edges all keep Edge1, which bounds 4,000 faces (or whose
/// 4,000 section vertices all keep Vertex1, which bounds 4,000 edges): a few tens of
/// kilobytes the pairing would turn into 16,000,000 pairs before any rule refused it (the M6
/// review's round 2). Refused before it's paired, as two section elements keeping one
/// result element, so the pairs stay bounded by the topology's lists.
#[test]
fn a_reply_whose_section_elements_all_keep_one_element_is_refused_before_its_paired() {
    let (n, m) = (4000usize, 4000usize);
    let kept = ElementFate {
        kept: Some(1),
        ..ElementFate::default()
    };
    let edges = History {
        inputs: vec![
            InputHistory {
                faces: vec![],
                edges: vec![kept.clone(); n],
                vertices: vec![],
            },
            InputHistory::default(),
        ],
        result: ElementCounts {
            faces: u32::try_from(m).unwrap(),
            edges: 1,
            vertices: 0,
            solids: 0,
        },
        ends: Ends::default(),
        topology: Topology {
            face_edges: vec![vec![1]; m],
            outer_edges: vec![vec![]; m],
            edge_vertices: vec![vec![]],
            solid_faces: vec![],
        },
        cells: vec![],
    };
    let vertices = History {
        inputs: vec![
            InputHistory {
                faces: vec![],
                edges: vec![],
                vertices: vec![kept; n],
            },
            InputHistory::default(),
        ],
        result: ElementCounts {
            faces: 0,
            edges: u32::try_from(m).unwrap(),
            vertices: 1,
            solids: 0,
        },
        ends: Ends::default(),
        topology: Topology {
            face_edges: vec![],
            outer_edges: vec![],
            edge_vertices: vec![vec![1]; m],
            solid_faces: vec![],
        },
        cells: vec![],
    };
    for (history, word) in [(edges, "Edge"), (vertices, "Vertex")] {
        assert_eq!(history.validate(2), Ok(()));
        let bytes = silico_protocol::encoded_len(&history).unwrap();
        assert!(bytes < 100_000, "the reply is {bytes} bytes");
        let got = within("pairing", Duration::from_secs(5), move || {
            history.paired_loft(true)
        });
        assert_eq!(
            got,
            Err(format!(
                "{word}1 is kept by both section 0's {word}1 and section 0's {word}2"
            )),
            "a {bytes}-byte reply"
        );
    }
}

/// One change to a ruled raw history: a fate's kept number, a reported element added, a
/// topology list's entry, or a face's end moved.
fn spoil(history: &mut History, (what, at, value): (u8, usize, u32)) {
    let n = history.inputs.len();
    let input = &mut history.inputs[at % n];
    let kinds = [ElementKind::Face, ElementKind::Edge, ElementKind::Vertex];
    match what % 6 {
        0 if !input.edges.is_empty() => {
            let i = at % input.edges.len();
            input.edges[i].kept = (value % 3 != 0).then_some(value % 40);
        }
        1 if !input.vertices.is_empty() => {
            let i = at % input.vertices.len();
            input.vertices[i].kept = (value % 3 != 0).then_some(value % 30);
        }
        2 => {
            let fate = &mut input.faces[0];
            fate.generated = vec![Reported {
                element: ElementRef {
                    kind: kinds[value as usize % 3],
                    index: value % 30,
                },
                position: 1,
            }];
        }
        3 if !history.topology.face_edges.is_empty() => {
            let f = at % history.topology.face_edges.len();
            let list = &mut history.topology.face_edges[f];
            if !list.is_empty() {
                let i = (value as usize) % list.len();
                list[i] = value % 40;
            }
        }
        4 if !history.topology.edge_vertices.is_empty() => {
            let e = at % history.topology.edge_vertices.len();
            history.topology.edge_vertices[e] = vec![value % 30];
        }
        _ => {
            let i = at % input.vertices.len();
            let fate = &mut input.vertices[i];
            fate.generated.push(Reported {
                element: ElementRef::edge(value % 40),
                position: 1,
            });
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    /// Any ruled loft of 2 to 12 sections of 1 to 8 columns, open or closed (of three or
    /// more): the worker's history is paired to the test's own numbering, and keeps the rule.
    #[test]
    fn every_ruled_loft_is_paired_to_what_its_numbering_says_each_bounds(
        n in 2u32..13, c in 1u32..9, closed in any::<bool>()
    ) {
        let ruled = Ruled { n, c, closed: closed && n >= 3 };
        let got = ruled.history(false).checked_loft(true, ruled.closed);
        prop_assert_eq!(got, Ok(ruled.history(true)));
    }

    /// A ruled loft's raw history spoiled one to three ways: the core never panics, and
    /// whatever it pairs and passes still keeps every section's elements apart, each result
    /// vertex kept by one of them, and every face but the ends a wall of one span.
    #[test]
    fn a_spoiled_raw_history_is_refused_or_still_a_lofts(
        n in 2u32..6, c in 1u32..6,
        changes in prop::collection::vec((0u8..6, 0usize..40, 0u32..1000), 1..4)
    ) {
        let ruled = Ruled { n, c, closed: false };
        let mut history = ruled.history(false);
        for change in changes {
            spoil(&mut history, change);
        }
        if let Ok(paired) = history.checked_loft(true, false) {
            let mut kept = std::collections::BTreeSet::new();
            for input in &paired.inputs {
                for fate in &input.vertices {
                    prop_assert!(kept.insert(fate.kept));
                }
            }
            prop_assert_eq!(u32::try_from(kept.len()).unwrap(), paired.result.vertices);
            for input in &paired.inputs {
                for fate in &input.edges {
                    prop_assert!(!fate.generated.is_empty());
                    prop_assert!(fate.generated.len() <= 2);
                }
            }
            // Every face but the ends is a wall of one span: one edge of section k and one
            // of section k + 1.
            let ends: std::collections::BTreeSet<u32> = paired
                .inputs
                .iter()
                .flat_map(|input| &input.faces)
                .flat_map(|fate| fate.modified.iter().chain(&fate.generated))
                .map(|r| r.element.index)
                .collect();
            let mut walls: std::collections::BTreeMap<u32, Vec<usize>> = (1..=paired.result.faces)
                .filter(|f| !ends.contains(f))
                .map(|f| (f, Vec::new()))
                .collect();
            for (k, input) in paired.inputs.iter().enumerate() {
                for fate in &input.edges {
                    for r in &fate.generated {
                        if let Some(sections) = walls.get_mut(&r.element.index) {
                            sections.push(k);
                        }
                    }
                }
            }
            for (face, mut sections) in walls {
                sections.sort_unstable();
                prop_assert!(
                    sections.len() == 2 && sections[0] + 1 == sections[1],
                    "Face{} is a wall of sections {:?}", face, sections
                );
            }
        }
    }
}
