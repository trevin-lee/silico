//! A mesh of as many nodes as one may have, and whether what's sent of it fits a frame
//! (docs/design/simulation.md, section 4.4). No mesher and no solver runs.

use silico_protocol::frame::{MAX_FRAME_LEN, encoded_len};
use silico_protocol::{
    Blob, DeckSolved, Generation, MAX_MESH_NODES, MAX_PRINTED, MemoryWatch, MeshFacet, MeshPiece,
    Op, Printed, ProgramEnd, Reply, Request, RequestId, Response, SolidMesh, SolveDeck, TraceId,
};

use super::super::*;
use super::block::{Case, SAID, block, recorded};
use super::meshed::whole;

/// As many cells each way as the cap leaves room for: 99 · 99 · 101 is 989,901 nodes, and six
/// elements a cell are 720,300.
const CUBE: [usize; 3] = [49, 49, 50];
/// One element thick, so that most of what there is, is on its two great faces: 577 · 577 · 3
/// is 998,787 nodes, a third of them on each.
const PLATE: [usize; 3] = [288, 288, 1];

/// Three directions square to each other, no component of them a short number.
const AXES: [[f64; 3]; 3] = [
    [2.0 / 3.0, -1.0 / 3.0, 2.0 / 3.0],
    [2.0 / 3.0, 2.0 / 3.0, -1.0 / 3.0],
    [-1.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0],
];

/// A block 288 by 288 mm, and 10 thick, along [`AXES`].
fn turned(at: [f64; 3]) -> [f64; 3] {
    let along = [at[0] * 288.0, at[1] * 288.0, at[2] * 10.0];
    [0, 1, 2]
        .map(|axis| along[0] * AXES[0][axis] + along[1] * AXES[1][axis] + along[2] * AXES[2][axis])
}

/// The third of [`AXES`], this long.
fn slanted(long: f64) -> [f64; 3] {
    AXES[2].map(|part| part * long)
}

/// How long `op` is on its way to a worker.
fn asked(op: Op) -> usize {
    let request = Request {
        id: RequestId(u64::MAX),
        generation: Generation(u64::MAX),
        trace: TraceId(u64::MAX),
        op,
    };
    encoded_len(&request).unwrap()
}

/// How long `reply` is on its way back.
fn answered(reply: Reply) -> usize {
    let response = Response {
        id: RequestId(u64::MAX),
        generation: Generation(u64::MAX),
        result: Ok(reply),
    };
    encoded_len(&response).unwrap()
}

/// By hand: a number of a mesh's takes three bytes at most, being under 2^21, and a place's
/// eight. So a node is 24 bytes, an element 30, a facet 21, a piece 12, and the rest under 100.
#[test]
fn a_mesh_at_the_cap_fits_its_reply() {
    for cells in [CUBE, PLATE] {
        let made = whole(cells, turned);
        let nodes = made.nodes.len();
        assert!((980_000..=MAX_MESH_NODES as usize).contains(&nodes));
        let facet = |(_, facet): &(u32, Facet)| MeshFacet {
            face: facet.face,
            nodes: facet.nodes,
        };
        let piece = |piece: &Piece| MeshPiece {
            edge: piece.edge,
            nodes: piece.nodes,
        };
        let by_hand = 24 * nodes
            + 30 * made.elements.len()
            + 21 * made.facets.len()
            + 12 * made.pieces.len()
            + 100;
        let mesh = SolidMesh {
            facets: made.facets.iter().map(facet).collect(),
            pieces: made.pieces.iter().map(piece).collect(),
            nodes: made.nodes,
            elements: made.elements,
        };
        let long = answered(Reply::SolidMeshed(Box::new(mesh)));
        assert!(long <= by_hand, "{long} and {by_hand} by hand");
        assert!(by_hand <= MAX_FRAME_LEN as usize / 4, "{by_hand}");
    }
}

/// By hand: a number `ccx` reads is 20 characters at most, and a node's or an element's own is
/// 7. So a node's line is 71 bytes, an element's 88, and a force's 31. A roller's equation is 2
/// and three times 31, and a node that two hold has two of 2 and twice 31. A set has 8 for each
/// node it names. Ten-node tetrahedra are always fewer than their nodes. So at the cap
/// everything but the sets is under 71 + 88 + 93 + 128 = 380 bytes a node, and what's left of
/// a frame names 19 million.
#[test]
fn a_deck_at_the_cap_fits_a_frame() {
    for cells in [CUBE, PLATE] {
        let mut case = Case::new(block(cells, turned));
        let nodes = case.mesh.nodes().len();
        // Gravity along the slant, no two nodes alike.
        case.forces = (1..=nodes)
            .map(|node| slanted(-1e-4 * (node as f64).sqrt()))
            .collect();
        case.loads.push(ShownLoad::Gravity);
        // One great face on rollers, and the other pushed.
        case.roll(AXES[2], 10.0);
        case.load(AXES[2], 0.0, slanted(5.0));
        let held = (2 * cells[0] + 1) * (2 * cells[1] + 1);
        assert_eq!(case.held.len(), held);

        let deck = case.deck();
        let elements = case.mesh.elements().len();
        assert!(elements < nodes);
        let by_hand = (71 + 93) * nodes + 88 * elements + (95 + 2 * 8) * held + 1_000;
        let text = deck.text().len();
        assert!(text <= by_hand, "{text} and {by_hand} by hand");
        let long = asked(Op::SolveDeck(Box::new(SolveDeck {
            deck: Blob::inline(deck.text().as_bytes().to_vec()),
            directory: "/tmp/silico-solve-0123456789abcdef".into(),
            program: "/opt/silico/bin/ccx".into(),
            files: vec!["job.frd".to_owned()],
            memory_share: 0.5,
        })));
        assert!(long <= by_hand, "{long} and {by_hand} by hand");
        let everything = 380 * MAX_MESH_NODES as usize + 8 * 19_000_000 + 1_000;
        assert!(by_hand <= everything && everything <= MAX_FRAME_LEN as usize);

        answer_fits(&deck);
    }
}

/// By hand: 28 bytes for each node's place, 28 for its movement, 56 for an element, and lines
/// that come to under 2,000. With as many elements as nodes, that's 112 bytes a node; and the
/// solver's two streams are kept to 16 MiB each.
fn answer_fits(deck: &Deck) {
    let nodes = deck.mesh.nodes().len();
    let movements: Vec<_> = (1..=nodes)
        .map(|node| slanted(1e-3 * (node as f64).sqrt()))
        .collect();
    let file = recorded(deck, &movements);
    let read = Answer {
        exit: 0,
        said: SAID,
        results: Some(&file),
    };
    assert!(results::movements(deck, &read).unwrap() == movements);

    let printed = || Printed {
        kept: Blob::inline(vec![b' '; MAX_PRINTED]),
        bytes: u64::MAX,
    };
    let long = answered(Reply::DeckSolved(Box::new(DeckSolved {
        ended: ProgramEnd::Exited(0),
        printed: printed(),
        complained: printed(),
        files: vec![Some(Blob::inline(file))],
        millis: u64::MAX,
        free: u64::MAX,
        memory: MemoryWatch::NotMeasured,
    })));
    let by_hand = 56 * nodes + 56 * deck.mesh.elements().len() + 2 * MAX_PRINTED + 3_000;
    assert!(long <= by_hand, "{long} and {by_hand} by hand");
    let everything = 112 * MAX_MESH_NODES as usize + 2 * MAX_PRINTED + 3_000;
    assert!(by_hand <= everything && everything <= MAX_FRAME_LEN as usize);
}
