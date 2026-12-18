//! The naming scheme's version (`naming::NAMING_SCHEME`), held to the names it gives: a
//! set of documents' every element name, on the fake kernel, and every name the map's
//! builder gives from histories that use each of its steps (the real kernel's, recorded in
//! `fixtures/histories/`, and some written by hand), digested and pinned with the version.
//! The fake keeps or moves every element, so its names alone are a primitive's: the review
//! found the builder's later steps free to change unnoticed. A change to how elements are
//! named (the grammar, the map's builder, a primitive's numbers) changes the digest and
//! fails this until the version is bumped too, since a fillet's result kept on disk is
//! keyed by it (a result made from the edges an older scheme's names found must not be
//! taken for today's). Bump NAMING_SCHEME (and NAMING_SCHEME_NUMBER, which documents
//! record, with it), then pin the new digest here.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sha2::{Digest, Sha256};
use silico_core::document::{Checked, FeatureId, read};
use silico_core::fake::FakeKernel;
use silico_core::kernel::{
    ElementCounts, ElementFate, ElementKind, ElementRef, History, InputHistory, Primitive,
    Reported, Topology,
};
use silico_core::naming::{Copied, ElementMap, Instance, NAMING_SCHEME, OpCode};
use silico_core::recompute::{Recompute, RunOutcome};

const DOCUMENTS: &[&str] = &[
    // The design's example: a block, a pin, a hole.
    r#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "features": [
{"id": "k7f2qx3m", "type": "box", "v": 1, "name": "Block", "position": [0, 0, 0], "length": 40, "width": 20, "height": 10},
{"id": "a91cw0de", "type": "cylinder", "v": 1, "name": "Pin", "position": [20, 10, -1], "radius": 2.5, "height": 12},
{"id": "m3tq8v0z", "type": "cut", "v": 1, "name": "Hole", "base": "k7f2qx3m", "tool": "a91cw0de"},
{"id": "f0000001", "type": "fillet", "v": 1, "name": "Round", "base": "m3tq8v0z", "edges": ["m3tq8v0z.cut.Edge(I a91cw0de.cylinder.Edge2)"], "radius": 0.5}]}"#,
    // Every primitive, a cone pointed at either end among them, fused in turn, and the
    // fuse in common with a sphere at its box's corner (so the common takes some of it).
    r#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "features": [
{"id": "b0000001", "type": "box", "v": 1, "name": "B", "position": [0, 0, 0], "length": 1, "width": 2, "height": 3},
{"id": "c0000001", "type": "cone", "v": 1, "name": "C", "position": [5, 0, 0], "radius1": 2, "radius2": 0, "height": 3},
{"id": "f0000001", "type": "fuse", "v": 1, "name": "F", "base": "b0000001", "tool": "c0000001"},
{"id": "c0000002", "type": "cone", "v": 1, "name": "C2", "position": [9, 0, 0], "radius1": 0, "radius2": 2, "height": 3},
{"id": "f0000002", "type": "fuse", "v": 1, "name": "F2", "base": "f0000001", "tool": "c0000002"},
{"id": "s0000001", "type": "sphere", "v": 1, "name": "S", "position": [0, 0, 0], "radius": 1},
{"id": "f0000003", "type": "common", "v": 1, "name": "F3", "base": "f0000002", "tool": "s0000001"},
{"id": "t0000001", "type": "torus", "v": 1, "name": "T", "position": [20, 0, 0], "radius1": 3, "radius2": 1},
{"id": "f0000004", "type": "fuse", "v": 1, "name": "F4", "base": "f0000003", "tool": "t0000001"},
{"id": "c0000003", "type": "chamfer", "v": 1, "name": "Ch", "base": "f0000004", "edges": ["f0000003.common.Edge(I b0000001.box.Edge1)"], "size": {"distance": 0.1}}]}"#,
    // M3.6's features: a square with a round hole padded, two circles pocketed up into it,
    // a ring revolved onto it whole, grooved a quarter turn, and a fillet of the pad's top
    // edge by name.
    r#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "features": [
{"id": "s0000001", "type": "sketch", "v": 1, "name": "Plate", "plane": "xy", "points": [{"id": "pa000001", "x": 0, "y": 0, "construction": false}, {"id": "pa000002", "x": 10, "y": 0, "construction": false}, {"id": "pa000003", "x": 10, "y": 10, "construction": false}, {"id": "pa000004", "x": 0, "y": 10, "construction": false}, {"id": "pc000001", "x": 5, "y": 5, "construction": false}], "lines": [{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}, {"id": "na000002", "from": "pa000002", "to": "pa000003", "construction": false}, {"id": "na000003", "from": "pa000003", "to": "pa000004", "construction": false}, {"id": "na000004", "from": "pa000004", "to": "pa000001", "construction": false}], "circles": [{"id": "ca000001", "center": "pc000001", "radius": 2, "construction": false}], "arcs": [], "constraints": []},
{"id": "p0000001", "type": "pad", "v": 1, "name": "Pad", "sketch": "s0000001", "extent": {"type": "one_side", "length": 5, "reversed": false}},
{"id": "s0000002", "type": "sketch", "v": 1, "name": "Holes", "plane": "xy", "points": [{"id": "pc000001", "x": 2, "y": 2, "construction": false}, {"id": "pc000002", "x": 8, "y": 8, "construction": false}], "lines": [], "circles": [{"id": "ca000001", "center": "pc000001", "radius": 1, "construction": false}, {"id": "ca000002", "center": "pc000002", "radius": 1, "construction": false}], "arcs": [], "constraints": []},
{"id": "q0000001", "type": "pocket", "v": 1, "name": "Pocket", "base": "p0000001", "sketch": "s0000002", "extent": {"type": "one_side", "length": 2, "reversed": true}},
{"id": "s0000003", "type": "sketch", "v": 1, "name": "Ring", "plane": "xz", "points": [{"id": "pa000001", "x": 12, "y": 0, "construction": false}, {"id": "pa000002", "x": 14, "y": 0, "construction": false}, {"id": "pa000003", "x": 14, "y": 2, "construction": false}, {"id": "pa000004", "x": 12, "y": 2, "construction": false}], "lines": [{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}, {"id": "na000002", "from": "pa000002", "to": "pa000003", "construction": false}, {"id": "na000003", "from": "pa000003", "to": "pa000004", "construction": false}, {"id": "na000004", "from": "pa000004", "to": "pa000001", "construction": false}], "circles": [], "arcs": [], "constraints": []},
{"id": "r0000001", "type": "revolve", "v": 1, "name": "Ring", "base": "q0000001", "sketch": "s0000003", "axis": "y_axis", "extent": {"type": "one_side", "angle": 360, "reversed": false}},
{"id": "g0000001", "type": "groove", "v": 1, "name": "Groove", "base": "r0000001", "sketch": "s0000003", "axis": "y_axis", "extent": {"type": "symmetric", "angle": 90}},
{"id": "f0000001", "type": "fillet", "v": 1, "name": "Round", "base": "g0000001", "edges": ["p0000001.pad.Edge(G s0000001.sketch.Edge.na000003)"], "radius": 0.5}]}"#,
    // M6.10's shell: a square padded and shelled 1 inward, its top removed.
    r#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "naming": 7, "features": [
{"id": "s0000001", "type": "sketch", "v": 1, "name": "Square", "plane": "xy", "points": [{"id": "pa000001", "x": 0, "y": 0, "construction": false}, {"id": "pa000002", "x": 10, "y": 0, "construction": false}, {"id": "pa000003", "x": 10, "y": 10, "construction": false}, {"id": "pa000004", "x": 0, "y": 10, "construction": false}], "lines": [{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}, {"id": "na000002", "from": "pa000002", "to": "pa000003", "construction": false}, {"id": "na000003", "from": "pa000003", "to": "pa000004", "construction": false}, {"id": "na000004", "from": "pa000004", "to": "pa000001", "construction": false}], "circles": [], "arcs": [], "constraints": []},
{"id": "p0000001", "type": "pad", "v": 1, "name": "Pad", "sketch": "s0000001", "extent": {"type": "one_side", "length": 10, "reversed": false}},
{"id": "h0000001", "type": "shell", "v": 1, "name": "Shell", "base": "p0000001", "faces": ["p0000001.pad.Face(G s0000001.sketch.Face1)"], "thickness": 1, "direction": "inside", "join": "arc"}]}"#,
    // M6.12's holes: a square padded, a counterbore through it at two points, a countersink
    // to a drill point's tip at a third, and a flat hole at a fourth (N12's roles).
    r#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "naming": 8, "features": [
{"id": "s0000001", "type": "sketch", "v": 1, "name": "Square", "plane": "xy", "points": [{"id": "pa000001", "x": 0, "y": 0, "construction": false}, {"id": "pa000002", "x": 40, "y": 0, "construction": false}, {"id": "pa000003", "x": 40, "y": 40, "construction": false}, {"id": "pa000004", "x": 0, "y": 40, "construction": false}], "lines": [{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}, {"id": "na000002", "from": "pa000002", "to": "pa000003", "construction": false}, {"id": "na000003", "from": "pa000003", "to": "pa000004", "construction": false}, {"id": "na000004", "from": "pa000004", "to": "pa000001", "construction": false}], "circles": [], "arcs": [], "constraints": []},
{"id": "p0000001", "type": "pad", "v": 1, "name": "Pad", "sketch": "s0000001", "extent": {"type": "one_side", "length": 10, "reversed": true}},
{"id": "s0000002", "type": "sketch", "v": 1, "name": "Points", "plane": "xy", "points": [{"id": "pb000001", "x": 10, "y": 10, "construction": false}, {"id": "pb000002", "x": 30, "y": 10, "construction": false}], "lines": [], "circles": [], "arcs": [], "constraints": []},
{"id": "h0000001", "type": "hole", "v": 1, "name": "Counterbores", "base": "p0000001", "sketch": "s0000002", "diameter": 6.6, "head": {"type": "counterbore", "diameter": 11, "depth": 6.4}, "extent": {"type": "through_all", "reversed": false}},
{"id": "s0000003", "type": "sketch", "v": 1, "name": "Point", "plane": "xy", "points": [{"id": "pc000001", "x": 10, "y": 30, "construction": false}], "lines": [], "circles": [], "arcs": [], "constraints": []},
{"id": "h0000002", "type": "hole", "v": 1, "name": "Countersink", "base": "h0000001", "sketch": "s0000003", "diameter": 6, "head": {"type": "countersink", "diameter": 12, "angle": 90}, "extent": {"type": "blind", "depth": 8, "drill_point": {"type": "angle", "angle": 118, "depth_to": "tip"}, "reversed": false}},
{"id": "s0000004", "type": "sketch", "v": 1, "name": "Point", "plane": "xy", "points": [{"id": "pd000001", "x": 30, "y": 30, "construction": false}], "lines": [], "circles": [], "arcs": [], "constraints": []},
{"id": "h0000003", "type": "hole", "v": 1, "name": "Flat", "base": "h0000002", "sketch": "s0000004", "diameter": 6, "head": {"type": "none"}, "extent": {"type": "blind", "depth": 5, "drill_point": {"type": "flat"}, "reversed": false}}]}"#,
    // The helix's (docs/ports/helix.md, 7.5): a disc swept 2.5 turns about its sketch's y
    // axis, alone, and a rectangle cut from a block 2 turns left-handed, a turn's edge of it
    // chamfered by its name (N13's turns).
    r#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "naming": 9, "features": [
{"id": "s0000001", "type": "sketch", "v": 1, "name": "Disc", "plane": "xz", "points": [{"id": "pc000001", "x": 10, "y": 0, "construction": false}], "lines": [], "circles": [{"id": "ca000001", "center": "pc000001", "radius": 1, "construction": false}], "arcs": [], "constraints": []},
{"id": "x0000001", "type": "helix", "v": 1, "name": "Spring", "sketch": "s0000001", "axis": "y_axis", "extent": {"type": "pitch_height", "pitch": 5, "height": 12.5, "reversed": false}, "hand": "right"},
{"id": "k0000001", "type": "box", "v": 1, "name": "Block", "position": [-15, -15, 0], "length": 30, "width": 30, "height": 20},
{"id": "s0000002", "type": "sketch", "v": 1, "name": "Thread", "plane": "xz", "points": [{"id": "pb000001", "x": 9, "y": 1, "construction": false}, {"id": "pb000002", "x": 11, "y": 1, "construction": false}, {"id": "pb000003", "x": 11, "y": 2, "construction": false}, {"id": "pb000004", "x": 9, "y": 2, "construction": false}], "lines": [{"id": "nb000001", "from": "pb000001", "to": "pb000002", "construction": false}, {"id": "nb000002", "from": "pb000002", "to": "pb000003", "construction": false}, {"id": "nb000003", "from": "pb000003", "to": "pb000004", "construction": false}, {"id": "nb000004", "from": "pb000004", "to": "pb000001", "construction": false}], "circles": [], "arcs": [], "constraints": []},
{"id": "y0000001", "type": "helix_cut", "v": 1, "name": "Thread", "base": "k0000001", "sketch": "s0000002", "axis": "y_axis", "extent": {"type": "pitch_height", "pitch": 3, "height": 6, "reversed": false}, "hand": "left"},
{"id": "c0000001", "type": "chamfer", "v": 1, "name": "Chamfer", "base": "y0000001", "edges": ["y0000001.helix_cut.Edge(G turn1 s0000002.sketch.Vertex.pb000002)"], "size": {"distance": 0.1}}]}"#,
    // The loft's (docs/ports/loft.md, section 3): a square lofted to a point, a closed ruled
    // ring of a circle and two squares drawn with the same point IDs, and a square lofted to
    // a larger one cut from a block, a side edge of it filleted by its two corners (N14).
    r#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "naming": 10, "features": [
{"id": "s0000001", "type": "sketch", "v": 1, "name": "Base", "plane": "xy", "points": [{"id": "pa000001", "x": -5, "y": -5, "construction": false}, {"id": "pa000002", "x": 5, "y": -5, "construction": false}, {"id": "pa000003", "x": 5, "y": 5, "construction": false}, {"id": "pa000004", "x": -5, "y": 5, "construction": false}], "lines": [{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}, {"id": "na000002", "from": "pa000002", "to": "pa000003", "construction": false}, {"id": "na000003", "from": "pa000003", "to": "pa000004", "construction": false}, {"id": "na000004", "from": "pa000004", "to": "pa000001", "construction": false}], "circles": [], "arcs": [], "constraints": []},
{"id": "w0000001", "type": "plane", "v": 1, "name": "Offset", "method": {"type": "offset", "from": "xy", "distance": 15}, "reversed": false},
{"id": "s0000002", "type": "sketch", "v": 1, "name": "Apex", "plane": {"feature": "w0000001", "x": "+x", "reversed": false}, "points": [{"id": "pp000001", "x": 0, "y": 0, "construction": false}], "lines": [], "circles": [], "arcs": [], "constraints": []},
{"id": "k0000001", "type": "loft", "v": 1, "name": "Pyramid", "sections": ["s0000001", "s0000002"], "ruled": true, "closed": false},
{"id": "w0000003", "type": "plane", "v": 1, "name": "Spoke", "method": {"type": "angle", "from": "xz", "hinge": "z", "angle": 0}, "reversed": false},
{"id": "w0000004", "type": "plane", "v": 1, "name": "Spoke", "method": {"type": "angle", "from": "xz", "hinge": "z", "angle": 120}, "reversed": false},
{"id": "w0000005", "type": "plane", "v": 1, "name": "Spoke", "method": {"type": "angle", "from": "xz", "hinge": "z", "angle": -120}, "reversed": false},
{"id": "s0000003", "type": "sketch", "v": 1, "name": "Circle", "plane": {"feature": "w0000003", "x": "+x", "reversed": false}, "points": [{"id": "pc000001", "x": 20, "y": 0, "construction": false}], "lines": [], "circles": [{"id": "ca000001", "center": "pc000001", "radius": 5, "construction": false}], "arcs": [], "constraints": []},
{"id": "s0000004", "type": "sketch", "v": 1, "name": "Square", "plane": {"feature": "w0000004", "x": "-x", "reversed": false}, "points": [{"id": "pa000001", "x": 15, "y": -5, "construction": false}, {"id": "pa000002", "x": 25, "y": -5, "construction": false}, {"id": "pa000003", "x": 25, "y": 5, "construction": false}, {"id": "pa000004", "x": 15, "y": 5, "construction": false}], "lines": [{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}, {"id": "na000002", "from": "pa000002", "to": "pa000003", "construction": false}, {"id": "na000003", "from": "pa000003", "to": "pa000004", "construction": false}, {"id": "na000004", "from": "pa000004", "to": "pa000001", "construction": false}], "circles": [], "arcs": [], "constraints": []},
{"id": "s0000005", "type": "sketch", "v": 1, "name": "Square", "plane": {"feature": "w0000005", "x": "-x", "reversed": false}, "points": [{"id": "pa000001", "x": 15, "y": -5, "construction": false}, {"id": "pa000002", "x": 25, "y": -5, "construction": false}, {"id": "pa000003", "x": 25, "y": 5, "construction": false}, {"id": "pa000004", "x": 15, "y": 5, "construction": false}], "lines": [{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}, {"id": "na000002", "from": "pa000002", "to": "pa000003", "construction": false}, {"id": "na000003", "from": "pa000003", "to": "pa000004", "construction": false}, {"id": "na000004", "from": "pa000004", "to": "pa000001", "construction": false}], "circles": [], "arcs": [], "constraints": []},
{"id": "k0000002", "type": "loft", "v": 1, "name": "Ring", "sections": ["s0000003", "s0000004", "s0000005"], "ruled": true, "closed": true},
{"id": "b0000001", "type": "box", "v": 1, "name": "Block", "position": [-20, -20, -5], "length": 40, "width": 40, "height": 40},
{"id": "s0000006", "type": "sketch", "v": 1, "name": "Small", "plane": "xy", "points": [{"id": "pa000001", "x": -5, "y": -5, "construction": false}, {"id": "pa000002", "x": 5, "y": -5, "construction": false}, {"id": "pa000003", "x": 5, "y": 5, "construction": false}, {"id": "pa000004", "x": -5, "y": 5, "construction": false}], "lines": [{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}, {"id": "na000002", "from": "pa000002", "to": "pa000003", "construction": false}, {"id": "na000003", "from": "pa000003", "to": "pa000004", "construction": false}, {"id": "na000004", "from": "pa000004", "to": "pa000001", "construction": false}], "circles": [], "arcs": [], "constraints": []},
{"id": "w0000002", "type": "plane", "v": 1, "name": "Offset", "method": {"type": "offset", "from": "xy", "distance": 30}, "reversed": false},
{"id": "s0000007", "type": "sketch", "v": 1, "name": "Large", "plane": {"feature": "w0000002", "x": "+x", "reversed": false}, "points": [{"id": "pa000001", "x": -10, "y": -10, "construction": false}, {"id": "pa000002", "x": 10, "y": -10, "construction": false}, {"id": "pa000003", "x": 10, "y": 10, "construction": false}, {"id": "pa000004", "x": -10, "y": 10, "construction": false}], "lines": [{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}, {"id": "na000002", "from": "pa000002", "to": "pa000003", "construction": false}, {"id": "na000003", "from": "pa000003", "to": "pa000004", "construction": false}, {"id": "na000004", "from": "pa000004", "to": "pa000001", "construction": false}], "circles": [], "arcs": [], "constraints": []},
{"id": "k0000003", "type": "loft_cut", "v": 1, "name": "Cut", "base": "b0000001", "sections": ["s0000006", "s0000007"], "ruled": true, "closed": false},
{"id": "f0000001", "type": "fillet", "v": 1, "name": "Round", "base": "k0000003", "edges": ["k0000003.loft_cut.Edge(G s0000006.sketch.Vertex.pa000001, G s0000007.sketch.Vertex.pa000001)"], "radius": 0.5}]}"#,
    // The sweep's (docs/ports/sweep.md, section 3): a square tube along a line, a quarter
    // arc, and a line, a fillet on its rail along the arc by the rail's two sources; a bore
    // swept `fixed` along a slanted line and cut from a block; and a ring, a circle swept
    // round a circle (N15).
    r#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "naming": 11, "features": [
{"id": "s0000001", "type": "sketch", "v": 1, "name": "Tube section", "plane": "xy", "points": [{"id": "pa000001", "x": -1, "y": -1, "construction": false}, {"id": "pa000002", "x": 1, "y": -1, "construction": false}, {"id": "pa000003", "x": 1, "y": 1, "construction": false}, {"id": "pa000004", "x": -1, "y": 1, "construction": false}], "lines": [{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}, {"id": "na000002", "from": "pa000002", "to": "pa000003", "construction": false}, {"id": "na000003", "from": "pa000003", "to": "pa000004", "construction": false}, {"id": "na000004", "from": "pa000004", "to": "pa000001", "construction": false}], "circles": [], "arcs": [], "constraints": []},
{"id": "s0000002", "type": "sketch", "v": 1, "name": "Tube path", "plane": "xz", "points": [{"id": "pb000001", "x": 0, "y": 0, "construction": false}, {"id": "pb000002", "x": 0, "y": 20, "construction": false}, {"id": "pb000003", "x": -10, "y": 20, "construction": false}, {"id": "pb000004", "x": -10, "y": 30, "construction": false}, {"id": "pb000005", "x": -40, "y": 30, "construction": false}], "lines": [{"id": "nb000001", "from": "pb000001", "to": "pb000002", "construction": false}, {"id": "nb000002", "from": "pb000004", "to": "pb000005", "construction": false}], "circles": [], "arcs": [{"id": "ab000001", "center": "pb000003", "start": "pb000002", "end": "pb000004", "construction": false}], "constraints": []},
{"id": "e0000001", "type": "sweep", "v": 1, "name": "Tube", "sketch": "s0000001", "path": "s0000002", "orientation": "follow"},
{"id": "f0000001", "type": "fillet", "v": 1, "name": "Rail round", "base": "e0000001", "edges": ["e0000001.sweep.Edge(G s0000001.sketch.Vertex.pa000003, G s0000002.sketch.Edge.ab000001)"], "radius": 0.25},
{"id": "k0000001", "type": "box", "v": 1, "name": "Block", "position": [95, -5, 0], "length": 20, "width": 10, "height": 10},
{"id": "s0000003", "type": "sketch", "v": 1, "name": "Bore section", "plane": "xy", "points": [{"id": "pc000001", "x": 100, "y": 0, "construction": false}], "lines": [], "circles": [{"id": "cc000001", "center": "pc000001", "radius": 1, "construction": false}], "arcs": [], "constraints": []},
{"id": "s0000004", "type": "sketch", "v": 1, "name": "Bore path", "plane": "xz", "points": [{"id": "pd000001", "x": 100, "y": 0, "construction": false}, {"id": "pd000002", "x": 105, "y": 20, "construction": false}], "lines": [{"id": "nd000001", "from": "pd000001", "to": "pd000002", "construction": false}], "circles": [], "arcs": [], "constraints": []},
{"id": "e0000002", "type": "sweep_cut", "v": 1, "name": "Slanted bore", "base": "k0000001", "sketch": "s0000003", "path": "s0000004", "orientation": "fixed"},
{"id": "s0000005", "type": "sketch", "v": 1, "name": "Ring section", "plane": "xy", "points": [{"id": "pe000001", "x": -60, "y": 0, "construction": false}], "lines": [], "circles": [{"id": "ce000001", "center": "pe000001", "radius": 2, "construction": false}], "arcs": [], "constraints": []},
{"id": "s0000006", "type": "sketch", "v": 1, "name": "Ring path", "plane": "xz", "points": [{"id": "pf000001", "x": -80, "y": 0, "construction": false}], "lines": [], "circles": [{"id": "cf000001", "center": "pf000001", "radius": 20, "construction": false}], "arcs": [], "constraints": []},
{"id": "e0000003", "type": "sweep", "v": 1, "name": "Ring", "sketch": "s0000005", "path": "s0000006", "orientation": "follow"}]}"#,
];

/// Documents of features no digested document built when the slices below were pinned,
/// digested with [`DOCUMENTS`] by the pin, by a pin of their own that a scheme bump never
/// moves (every scheme a strict superset of the one before), and outside the slices, each
/// of which holds the digest its scheme gave the documents before it: a linear pattern's
/// grid of a pocket with a skip, its copies overlapping the original, patterned again
/// about z, and the whole solid mirrored (N10's copies, scheme 6: which instance each copy
/// is, and the copies step's map built over its inputs in instance order); and a pad's two
/// sides drafted, every element keeping its base's name (docs/ports/draft.md), a hole at
/// two points drilled through it, and the hole patterned, each instance's second hole moved
/// from its first (N12, docs/ports/hole.md 7.7).
const COPIES_AND_DRAFT: &[&str] = &[
    r#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "naming": 11, "features": [
{"id": "s0000001", "type": "sketch", "v": 1, "name": "Plate", "plane": "xy", "points": [{"id": "pa000001", "x": -50, "y": -30, "construction": false}, {"id": "pa000002", "x": 50, "y": -30, "construction": false}, {"id": "pa000003", "x": 50, "y": 30, "construction": false}, {"id": "pa000004", "x": -50, "y": 30, "construction": false}], "lines": [{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}, {"id": "na000002", "from": "pa000002", "to": "pa000003", "construction": false}, {"id": "na000003", "from": "pa000003", "to": "pa000004", "construction": false}, {"id": "na000004", "from": "pa000004", "to": "pa000001", "construction": false}], "circles": [], "arcs": [], "constraints": []},
{"id": "p0000001", "type": "pad", "v": 1, "name": "Pad", "sketch": "s0000001", "extent": {"type": "one_side", "length": 5, "reversed": false}},
{"id": "s0000002", "type": "sketch", "v": 1, "name": "Hole", "plane": "xy", "points": [{"id": "pc000001", "x": -40, "y": -20, "construction": false}], "lines": [], "circles": [{"id": "ca000001", "center": "pc000001", "radius": 2.75, "construction": false}], "arcs": [], "constraints": []},
{"id": "q0000001", "type": "pocket", "v": 1, "name": "Hole", "base": "p0000001", "sketch": "s0000002", "extent": {"type": "through_all", "reversed": true}},
{"id": "t0000001", "type": "linear_pattern", "v": 1, "name": "Grid", "base": "q0000001", "copies": {"type": "features", "features": ["q0000001"]}, "directions": [{"along": "x", "reversed": false, "distribution": {"type": "spacing", "length": 4}, "count": 3}, {"along": "y", "reversed": false, "distribution": {"type": "spacing", "length": 4}, "count": 2}], "skip": [[1, 1]]},
{"id": "t0000002", "type": "polar_pattern", "v": 1, "name": "Turned", "base": "t0000001", "copies": {"type": "features", "features": ["q0000001"]}, "axis": "z", "reversed": false, "distribution": {"type": "extent", "angle": 360}, "count": 2, "skip": []},
{"id": "m0000001", "type": "mirror", "v": 1, "name": "Mirror", "base": "t0000002", "copies": {"type": "solid"}, "plane": "xy"}]}"#,
    r#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "naming": 11, "features": [
{"id": "s0000001", "type": "sketch", "v": 1, "name": "Square", "plane": "xy", "points": [{"id": "pa000001", "x": -20, "y": -20, "construction": false}, {"id": "pa000002", "x": 20, "y": -20, "construction": false}, {"id": "pa000003", "x": 20, "y": 20, "construction": false}, {"id": "pa000004", "x": -20, "y": 20, "construction": false}], "lines": [{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}, {"id": "na000002", "from": "pa000002", "to": "pa000003", "construction": false}, {"id": "na000003", "from": "pa000003", "to": "pa000004", "construction": false}, {"id": "na000004", "from": "pa000004", "to": "pa000001", "construction": false}], "circles": [], "arcs": [], "constraints": []},
{"id": "p0000001", "type": "pad", "v": 1, "name": "Pad", "sketch": "s0000001", "extent": {"type": "one_side", "length": 10, "reversed": true}},
{"id": "d0000001", "type": "draft", "v": 1, "name": "Draft", "base": "p0000001", "faces": ["p0000001.pad.Face(G s0000001.sketch.Edge.na000001)", "p0000001.pad.Face(G s0000001.sketch.Edge.na000003)"], "angle": 3, "neutral": "xy", "reversed": false},
{"id": "s0000002", "type": "sketch", "v": 1, "name": "Points", "plane": "xy", "points": [{"id": "pb000001", "x": 0, "y": 0, "construction": false}, {"id": "pb000002", "x": 10, "y": 0, "construction": false}], "lines": [], "circles": [], "arcs": [], "constraints": []},
{"id": "h0000001", "type": "hole", "v": 1, "name": "Holes", "base": "d0000001", "sketch": "s0000002", "diameter": 6, "head": {"type": "none"}, "extent": {"type": "through_all", "reversed": false}},
{"id": "t0000001", "type": "linear_pattern", "v": 1, "name": "Rows", "base": "h0000001", "copies": {"type": "features", "features": ["h0000001"]}, "directions": [{"along": "y", "reversed": false, "distribution": {"type": "spacing", "length": 12}, "count": 2}], "skip": []}]}"#,
];

/// Every element name of every feature of every document, in timeline and element order.
fn names() -> String {
    names_of(DOCUMENTS) + &names_of(COPIES_AND_DRAFT)
}

/// Every element name of every feature of `documents`, in timeline and element order.
fn names_of(documents: &[&str]) -> String {
    let engine = Recompute::new(FakeKernel::new(2).unwrap())
        .with_sketches(silico_core::fake::FakeSketches::new());
    let mut out = String::new();
    for text in documents {
        let document = Checked::new(read(text.as_bytes()).unwrap()).unwrap();
        let Ok(RunOutcome::Published(model)) = engine.start(document).wait() else {
            panic!("not published");
        };
        assert!(
            model.errors().next().is_none(),
            "{:?}",
            model.errors().collect::<Vec<_>>()
        );
        for (feature, outcome) in model.features() {
            // A sketch makes no solid: its elements are named in what sweeps it. Nor does a
            // construction plane, which names none.
            if matches!(
                outcome,
                silico_core::recompute::FeatureOutcome::Sketch(_)
                    | silico_core::recompute::FeatureOutcome::Plane(_)
            ) {
                continue;
            }
            let map = model.element_map(feature).unwrap();
            for (element, names) in map.iter() {
                for name in names {
                    out.push_str(&format!("{feature} {element:?} {name}\n"));
                }
            }
        }
    }
    out
}

/// The real kernel's histories, recorded from OCCT 7.9.3 through a kernel worker by
/// silico-kernel's `tests/history_fixtures.rs`, which holds them to what the kernel reports
/// (each file: the operation, its inputs' IDs, primitives, and where each is moved to, and
/// the history): a chamfer of a 10 mm cube's Edge7 and Edge8 (the elements above several
/// named faces), a fillet of its Edge1, a ball (r 10) with a pin (r 2) through it (ranked
/// rims and seam points), a plate (40 × 20 × 5) with a slot across it (ranked pieces),
/// two unit cubes fused, the second moved by (0.5, 0.5, 0.5) (ranked split edges), and a
/// 20 mm cube shelled, its top removed, 2 inward and 2 outward with the arc join (offsets,
/// a rim, an inside's edges from its faces, tubes, and balls: docs/ports/shell.md, §3).
const RECORDED: &[&str] = &[
    "chamfer-edge7-edge8",
    "fillet-edge1",
    "ball-through-hole",
    "plate-slot",
    "two-cubes-fuse",
    "shell-cube-inward",
    "shell-cube-outward-arc",
];

fn id(text: &str) -> FeatureId {
    FeatureId::new(text).unwrap()
}

fn written(map: &ElementMap, out: &mut String) {
    for (element, names) in map.iter() {
        for name in names {
            out.push_str(&format!("{} {element:?} {name}\n", map.feature()));
        }
    }
}

fn recorded(case: &str) -> (OpCode, Vec<ElementMap>, History) {
    let path = format!(
        "{}/tests/fixtures/histories/{case}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let op = match json["op"].as_str().unwrap() {
        "Fuse" => OpCode::Fuse,
        "Cut" => OpCode::Cut,
        "Common" => OpCode::Common,
        "Fillet" => OpCode::Fillet,
        "Chamfer" => OpCode::Chamfer,
        "ThickSolid" => OpCode::Shell,
        other => panic!("{other}"),
    };
    let inputs = json["inputs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|input| {
            let primitive: Primitive = serde_json::from_value(input["primitive"].clone()).unwrap();
            ElementMap::primitive(id(input["id"].as_str().unwrap()), &primitive)
        })
        .collect();
    let history: History = serde_json::from_value(json["history"].clone()).unwrap();
    history
        .validate(json["inputs"].as_array().unwrap().len())
        .unwrap();
    (op, inputs, history)
}

fn reported(kind: ElementKind, index: u32, position: u32) -> Reported {
    Reported {
        element: ElementRef { kind, index },
        position,
    }
}

/// Histories written by hand for the builder's steps no recorded one takes: elements
/// above with places (two edges bounding the same faces), five above of six (a vertex
/// ending six named edges), elements below, a duplicate (`~1`), and an element nothing
/// names (by its number). The first two are tests/naming.rs's, whose tests say what each
/// names: a copy, since this digest must hold them whatever those tests become.
fn by_hand() -> Vec<History> {
    let counts = |faces, edges, vertices| ElementCounts {
        faces,
        edges,
        vertices,
        solids: 1,
    };
    let modified = |kind, index| ElementFate {
        modified: vec![reported(kind, index, 1)],
        ..ElementFate::default()
    };
    let generated = |list: Vec<Reported>| ElementFate {
        generated: list,
        ..ElementFate::default()
    };
    vec![
        // Face1 modified from Face1, Face2 generated from Edge1; Edge1 and Edge2 bound both,
        // Edge3 Face2 alone.
        History {
            inputs: vec![InputHistory {
                faces: vec![modified(ElementKind::Face, 1)],
                edges: vec![generated(vec![reported(ElementKind::Face, 2, 1)])],
                vertices: vec![],
            }],
            result: counts(2, 3, 0),
            ends: Default::default(),
            topology: Topology {
                face_edges: vec![vec![1, 2], vec![2, 1, 3]],
                outer_edges: vec![vec![1, 2], vec![1, 2, 3]],
                edge_vertices: vec![vec![], vec![], vec![]],
                solid_faces: vec![vec![1, 2]],
            },
            cells: Vec::new(),
        },
        // Six edges, each generated from one of the input's faces, all ending Vertex1.
        History {
            inputs: vec![InputHistory {
                faces: (1..=6)
                    .map(|e| generated(vec![reported(ElementKind::Edge, e, 1)]))
                    .collect(),
                edges: vec![],
                vertices: vec![],
            }],
            result: counts(0, 6, 1),
            ends: Default::default(),
            topology: Topology {
                face_edges: vec![],
                outer_edges: vec![],
                edge_vertices: vec![vec![1]; 6],
                solid_faces: vec![vec![]],
            },
            cells: Vec::new(),
        },
        // Two edges joining the same two kept vertices: named from below alike, `~1`; and
        // a face nothing names, by its number.
        History {
            inputs: vec![InputHistory {
                faces: vec![],
                edges: vec![],
                vertices: vec![
                    ElementFate {
                        kept: Some(1),
                        ..ElementFate::default()
                    },
                    ElementFate {
                        kept: Some(2),
                        ..ElementFate::default()
                    },
                ],
            }],
            result: counts(1, 2, 2),
            ends: Default::default(),
            topology: Topology {
                face_edges: vec![vec![]],
                outer_edges: vec![vec![]],
                edge_vertices: vec![vec![1, 2], vec![2, 1]],
                solid_faces: vec![vec![1]],
            },
            cells: Vec::new(),
        },
    ]
}

/// A unit cube's map, the hand-written histories' input.
fn cube() -> ElementMap {
    ElementMap::primitive(
        id("aaaaaaaa"),
        &Primitive::Box {
            dx: 1.0,
            dy: 1.0,
            dz: 1.0,
        },
    )
}

/// A sweep's map of three faces, two edges, and a vertex, by number: the copies' tool.
fn pad() -> ElementMap {
    ElementMap::by_number(
        id("pppppppp"),
        OpCode::Pad,
        ElementCounts {
            faces: 3,
            edges: 2,
            vertices: 1,
            ..ElementCounts::default()
        },
    )
}

/// Every name the builder gives from the recorded and the hand-written histories.
fn built() -> String {
    let mut out = String::new();
    for case in RECORDED {
        let (op, inputs, history) = recorded(case);
        let inputs: Vec<&ElementMap> = inputs.iter().collect();
        written(
            &ElementMap::operation(id("rrrrrrrr"), op, &inputs, &history),
            &mut out,
        );
    }
    let cube = cube();
    for history in by_hand() {
        history.validate(1).unwrap();
        written(
            &ElementMap::operation(id("ffffffff"), OpCode::Fillet, &[&cube], &history),
            &mut out,
        );
    }
    // Copies (N10, scheme 6): a sweep's map copied as a pattern's tool, at a grid's
    // instances and a polar pattern's, and the cube copied whole by a mirror and a grid.
    let pad = pad();
    for (op, copied, of, offsets) in [
        (OpCode::LinearPattern, Copied::Tool, &pad, &[2][..]),
        (OpCode::LinearPattern, Copied::Tool, &pad, &[0, 1]),
        (OpCode::LinearPattern, Copied::Tool, &pad, &[2, 1]),
        (OpCode::PolarPattern, Copied::Tool, &pad, &[3]),
        (OpCode::Mirror, Copied::Tool, &pad, &[1]),
        (OpCode::Mirror, Copied::Solid, &cube, &[1]),
        (OpCode::LinearPattern, Copied::Solid, &cube, &[1, 1]),
    ] {
        let instance = Instance::new(offsets).unwrap();
        written(
            &ElementMap::copy(of, id("tttttttt"), op, copied, &instance).unwrap(),
            &mut out,
        );
    }
    out
}

/// Every name the builder gives a copies step's result from a history written by hand
/// (N10), outside [`built`] since the slices below pinned that, as no recorded history is a
/// copies step's: the cube as its base, then the pad's map copied at instance 2 and at
/// instance 1, in that order; the base's Face1 kept, and its Face2 and each copy's Face1
/// merged into one face, named from all three, ordered by input (the base's first, then
/// instance 2's, then instance 1's), not by their text.
fn built_copies() -> String {
    let mut out = String::new();
    let cube = cube();
    let pad = pad();
    let copy = |offsets: &[u32]| {
        let instance = Instance::new(offsets).unwrap();
        ElementMap::copy(
            &pad,
            id("tttttttt"),
            OpCode::LinearPattern,
            Copied::Tool,
            &instance,
        )
        .unwrap()
    };
    let (second, first) = (copy(&[2]), copy(&[1]));
    let merged = || ElementFate {
        modified: vec![reported(ElementKind::Face, 2, 1)],
        ..ElementFate::default()
    };
    let copied = || InputHistory {
        faces: vec![merged()],
        edges: vec![],
        vertices: vec![],
    };
    let history = History {
        inputs: vec![
            InputHistory {
                faces: vec![
                    ElementFate {
                        kept: Some(1),
                        ..ElementFate::default()
                    },
                    merged(),
                ],
                edges: vec![],
                vertices: vec![],
            },
            copied(),
            copied(),
        ],
        result: ElementCounts {
            faces: 2,
            edges: 0,
            vertices: 0,
            solids: 1,
        },
        ends: Default::default(),
        topology: Topology {
            face_edges: vec![vec![], vec![]],
            outer_edges: vec![vec![], vec![]],
            edge_vertices: vec![],
            solid_faces: vec![vec![1, 2]],
        },
        cells: vec![vec![0], vec![0, 1], vec![0, 2]],
    };
    history.validate(3).unwrap();
    written(
        &ElementMap::operation(
            id("tttttttt"),
            OpCode::LinearPattern,
            &[&cube, &second, &first],
            &history,
        ),
        &mut out,
    );
    out
}

#[test]
fn the_histories_take_every_step_of_the_builder() {
    // So the digest holds each step's names: places among derived and upper names, upper
    // and lower names, five above of six, a duplicate, an element by its number, and a
    // piece.
    let names = built();
    for (what, needle) in [
        ("a derived name's place", "(G1/2 "),
        ("a split's place", "(M1/2 "),
        ("an element above", "Edge(U "),
        ("an element above with a place", "Edge(U1/2 "),
        (
            "several above",
            "Edge(U rrrrrrrr.chamfer.Face(G aaaaaaaa.box.Edge7), ",
        ),
        ("elements below", "(L "),
        ("a duplicate", ")~1"),
        ("an element by its number", "ffffffff.fillet.Face1\n"),
        // N10: a copy of a tool's element, at a grid's instance, and of a solid's.
        (
            "a copy of a tool's element",
            "tttttttt.linear_pattern.Face(C2,1 pppppppp.pad.Face1)\n",
        ),
        (
            "a copy of a solid's element",
            "tttttttt.mirror.Edge(S1 aaaaaaaa.box.Edge12)\n",
        ),
        // N11: a shell's offset of a kept face, and its arc join's ball from a corner.
        (
            "a shell's offset face",
            "rrrrrrrr.shell.Face(G aaaaaaaa.box.Face5)\n",
        ),
        (
            "a shell's ball",
            "rrrrrrrr.shell.Face(G aaaaaaaa.box.Vertex2)\n",
        ),
        // N9: what of a cut's tool it keeps is a piece, the cut's own, `I`.
        (
            "a piece of a cut's tool",
            "rrrrrrrr.cut.Face(I pppppppp.cylinder.Face1)\n",
        ),
    ] {
        assert!(names.contains(needle), "no {what} ({needle}) in:\n{names}");
    }
    // Five above of the six edges the vertex ends.
    let five = names
        .lines()
        .find(|line| line.contains("ffffffff.fillet.Vertex(U "))
        .unwrap();
    assert_eq!(five.matches("aaaaaaaa.box.Face").count(), 5, "{five}");
}

#[test]
fn the_documents_take_every_form_of_a_sweep_features_names() {
    // So the digest holds M3.6's forms (design S4): a sketch's curve, point, circle's vertex
    // (from above), only region, and one of several (from below), each as a source of a
    // sketch feature's element, M uncollapsed and G.
    let names = names();
    for needle in [
        "p0000001.pad.Face(G s0000001.sketch.Edge.na000001)",
        "p0000001.pad.Edge(M s0000001.sketch.Edge.ca000001)",
        "p0000001.pad.Edge(G s0000001.sketch.Vertex.pa000002)",
        "p0000001.pad.Face(G s0000001.sketch.Face1)",
        "p0000001.pad.Edge(G s0000001.sketch.Vertex(U s0000001.sketch.Edge.ca000001))",
        "q0000001.pocket.Face(G s0000002.sketch.Face(L s0000002.sketch.Edge.ca000002))",
        "r0000001.revolve.Edge(M s0000003.sketch.Edge.na000002)",
        "g0000001.groove.Face(G s0000003.sketch.Face1)",
        // The fillet, built, its base's names kept (the fake's fillet keeps every element).
        "f0000001 ElementRef { kind: Edge",
        // The shell's offset of the pad's side (M6.10, docs/ports/shell.md, §3).
        "h0000001.shell.Face(G p0000001.pad.Face(G s0000001.sketch.Edge.na000001))",
        // The helix's side faces and edges by turn, and its end with none (N13).
        "x0000001.helix.Face(G turn3 s0000001.sketch.Edge.ca000001)",
        "x0000001.helix.Edge(G turn2 s0000001.sketch.Edge.ca000001)",
        "x0000001.helix.Vertex(G turn1 s0000001.sketch.Vertex(U s0000001.sketch.Edge.ca000001))",
        "x0000001.helix.Face(G s0000001.sketch.Face1)",
        "y0000001.helix_cut.Edge(G turn2 s0000002.sketch.Vertex.pb000003)",
        // The loft's (N14): a point section's apex; a ruled wall to it by its side and the
        // point (Fable, 2026-12-13), and a side edge to it, the apex first by its role; the
        // first end face; a cut point on the circle by its column's cause, the earlier
        // square's corner (the two squares share their IDs, so the least sketch ID decides);
        // the square's point at angle 0 by the circle's vertex there and the side it cuts;
        // and a loft cut's wall by its two sections' sides and its side edge by their
        // corners.
        "k0000001.loft.Vertex(G s0000002.sketch.Vertex.pp000001)",
        "k0000001.loft.Face(G s0000002.sketch.Vertex.pp000001, G s0000001.sketch.Edge.na000001)",
        "k0000001.loft.Edge(G s0000002.sketch.Vertex.pp000001, G s0000001.sketch.Vertex.pa000001)",
        "k0000001.loft.Face(M s0000001.sketch.Face1)",
        "k0000002.loft.Vertex(G s0000004.sketch.Vertex.pa000001, G s0000003.sketch.Edge.ca000001)",
        "k0000002.loft.Vertex(G s0000003.sketch.Vertex(U s0000003.sketch.Edge.ca000001), G s0000004.sketch.Edge.na000002)",
        "k0000003.loft_cut.Face(G s0000006.sketch.Edge.na000001, G s0000007.sketch.Edge.na000001)",
        "k0000003.loft_cut.Edge(G s0000006.sketch.Vertex.pa000001, G s0000007.sketch.Vertex.pa000001)",
        // The sweep's (N15): a wall by its profile curve and its path curve; a rail by its
        // profile point and path curve; a section edge at a joint, the path's point first, and
        // a vertex there; the end rim by its profile curve alone; a sweep cut's wall; and a
        // closed circle path's joint at its vertex at angle 0.
        "e0000001.sweep.Face(G s0000001.sketch.Edge.na000001, G s0000002.sketch.Edge.ab000001)",
        "e0000001.sweep.Edge(G s0000001.sketch.Vertex.pa000003, G s0000002.sketch.Edge.ab000001)",
        "e0000001.sweep.Edge(G s0000002.sketch.Vertex.pb000002, G s0000001.sketch.Edge.na000001)",
        "e0000001.sweep.Vertex(G s0000001.sketch.Vertex.pa000001, G s0000002.sketch.Vertex.pb000004)",
        "e0000001.sweep.Edge(G s0000001.sketch.Edge.na000003)",
        "e0000002.sweep_cut.Face(G s0000003.sketch.Edge.cc000001, G s0000004.sketch.Edge.nd000001)",
        "e0000003.sweep.Edge(G s0000006.sketch.Vertex(U s0000006.sketch.Edge.cf000001), G s0000005.sketch.Edge.ce000001)",
    ] {
        assert!(names.contains(needle), "no {needle} in:\n{names}");
    }
}

#[test]
fn the_digest_takes_a_copies_steps_names_and_a_drafts() {
    // So the digest holds a copies step's map (N10), whose names no recorded history and no
    // older document gives: the grid's copy at (2, 1) of the pocket's wall, never at the
    // skipped (1, 1); the polar pattern's copy of it; the mirror's copy of the pad's side;
    // the hole's second point's wall copied, moved from its first (N12, hole.md 7.7); the
    // draft's sides keeping the pad's names; and the hand-written step's face named from
    // its three inputs in input order.
    let names = names();
    for needle in [
        "t0000001.linear_pattern.Face(C2,1 q0000001.pocket.Face(G s0000002.sketch.Edge.ca000001))",
        "t0000002.polar_pattern.Face(C1 q0000001.pocket.Face(G s0000002.sketch.Edge.ca000001))",
        "m0000001.mirror.Face(S1 p0000001.pad.Face(G s0000001.sketch.Edge.na000001))",
        "t0000001.linear_pattern.Face(C1 h0000001.hole.Face(G wall s0000002.sketch.Vertex.pb000002))",
    ] {
        assert!(names.contains(needle), "no {needle} in:\n{names}");
    }
    assert!(
        !names.contains("t0000001.linear_pattern.Face(C1,1 "),
        "the skipped instance named:\n{names}"
    );
    // The draft's map: each of its sides by the pad's own name, under the draft's ID.
    for side in ["na000001", "na000003"] {
        let kept = format!(" p0000001.pad.Face(G s0000001.sketch.Edge.{side})\n");
        assert!(
            names
                .lines()
                .any(|line| line.starts_with("d0000001 ") && format!("{line}\n").ends_with(&kept)),
            "{side}:\n{names}"
        );
    }
    let copies = built_copies();
    let merged = copies
        .lines()
        .find(|line| line.contains("aaaaaaaa.box.Face2"))
        .unwrap();
    let at = |needle: &str| {
        merged
            .find(needle)
            .unwrap_or_else(|| panic!("{needle}: {merged}"))
    };
    assert!(
        at("aaaaaaaa.box.Face2") < at("C2 pppppppp.pad.Face1")
            && at("C2 pppppppp.pad.Face1") < at("C1 pppppppp.pad.Face1"),
        "{merged}"
    );
}

#[test]
fn the_names_a_scheme_gives_are_pinned_with_its_version() {
    let digest: String = Sha256::digest((names() + &built() + &built_copies()).as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(
        (std::str::from_utf8(NAMING_SCHEME).unwrap(), digest.as_str()),
        (
            "silico naming 11\n",
            "bdde311737079694357d5519215cf0806a9ab988f12af373aaf9e6b0d604385e"
        ),
        "the names changed: bump NAMING_SCHEME, then pin the new digest"
    );
}

#[test]
fn scheme_11_names_its_documents_as_before_the_copies_and_the_draft_joined_the_digest() {
    // Scheme 11's pin before COPIES_AND_DRAFT and built_copies joined it: no name of
    // DOCUMENTS or of the hand-written histories moved when they did.
    let digest: String = Sha256::digest((names_of(DOCUMENTS) + &built()).as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(
        digest,
        "ad7f187ea841a6153691ff265cf16be6d85f5d932267ce96d4c6f8e43690d5a5"
    );
}

#[test]
fn the_copies_and_the_drafts_names_are_pinned_for_every_scheme_after() {
    // Each scheme names what the one before did (a strict superset), so this pin is never
    // moved by a bump: a later scheme that renames a copy, a copies step's merged face, or a
    // draft's kept face fails it.
    let digest: String = Sha256::digest((names_of(COPIES_AND_DRAFT) + &built_copies()).as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(
        digest,
        "2bf04086069b7b258c8318378521fa03edcb9d58f8b6f83ade240bafb8d3f43c"
    );
}

#[test]
fn scheme_11_names_every_older_documents_elements_as_scheme_10_did() {
    // Scheme 11 is a strict superset of 10 (N15): without the sweep's document, the digest
    // is scheme 10's, as the loft pinned it, so no older name moved.
    let older = &DOCUMENTS[..DOCUMENTS.len() - 1];
    assert!(older.iter().all(|text| !text.contains("\"type\": \"sweep")));
    let digest: String = Sha256::digest((names_of(older) + &built()).as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(
        digest,
        "e9d9f71b98b645d08180f3b61b15243251f27d53613df3a3a603f28532cc50f9"
    );
}

#[test]
fn scheme_10_names_every_older_documents_elements_as_scheme_9_did() {
    // Scheme 10 is a strict superset of 9 (N14): without the loft's and the sweep's
    // documents, the digest is scheme 9's, as the helix pinned it, so no older name moved.
    let older = &DOCUMENTS[..DOCUMENTS.len() - 2];
    assert!(
        older
            .iter()
            .all(|text| !text.contains("\"type\": \"loft") && !text.contains("\"type\": \"sweep"))
    );
    let digest: String = Sha256::digest((names_of(older) + &built()).as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(
        digest,
        "fbf52991770e3446093cd649bcc1eee24cfe5516ba90924accf42ebea4bb3b0f"
    );
}

#[test]
fn scheme_9_names_every_older_documents_elements_as_scheme_8_did() {
    // Scheme 9 is a strict superset of 8 (N13): without the helix's, the loft's, and the
    // sweep's documents, the digest is scheme 8's, as M6.12 pinned it, so no older name moved.
    let older = &DOCUMENTS[..DOCUMENTS.len() - 3];
    assert!(older.iter().all(|text| {
        !text.contains("\"type\": \"helix")
            && !text.contains("\"type\": \"loft")
            && !text.contains("\"type\": \"sweep")
    }));
    let digest: String = Sha256::digest((names_of(older) + &built()).as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(
        digest,
        "63e4cbb0cab70977fd62ced85b5bd291883720338c77b10c9f94ff37d46e1344"
    );
}

#[test]
fn scheme_8_names_every_older_documents_elements_as_scheme_7_did() {
    // Scheme 8 is a strict superset of 7 (N12): without the hole's, the helix's, the loft's,
    // and the sweep's documents, the digest is scheme 7's, as M6.10 pinned it, so no older
    // name moved.
    let older = &DOCUMENTS[..DOCUMENTS.len() - 4];
    assert!(older.iter().all(|text| {
        !text.contains("\"type\": \"hole\"")
            && !text.contains("\"type\": \"helix")
            && !text.contains("\"type\": \"loft")
            && !text.contains("\"type\": \"sweep")
    }));
    let digest: String = Sha256::digest((names_of(older) + &built()).as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(
        digest,
        "d652a75f1c0673e891276e644ed91a7e1bc3aa3d40aa5f41d9cf899a21f28dda"
    );
}

#[test]
fn every_name_the_scheme_gives_reads_back_as_itself() {
    // N8: each name says its features' types, which the parser reads from the text (the
    // makers only say which features there are), so every name the documents and the
    // histories get reads back, written alike; and with its type word changed, reads as
    // another name. (Names by number are unstable, refused as references by the gate, but
    // they read.)
    let all = names() + &built() + &built_copies();
    let any = |_: &FeatureId| Some(silico_core::naming::Maker::By(OpCode::Fuse));
    let mut read = 0;
    for line in all.lines() {
        let Some((_, text)) = line.split_once("} ") else {
            panic!("{line}");
        };
        let name =
            silico_core::naming::Name::parse(text, &any).unwrap_or_else(|e| panic!("{text}: {e}"));
        assert_eq!(name.to_string(), text);
        read += 1;
    }
    assert!(read > 500, "{read}");
    let rim = "m3tq8v0z.cut.Edge(G k7f2qx3m.box.Face6, G a91cw0de.cylinder.Face1)";
    let as_common = rim.replacen(".cut.", ".common.", 1);
    assert_ne!(
        silico_core::naming::Name::parse(rim, &any).unwrap(),
        silico_core::naming::Name::parse(&as_common, &any).unwrap()
    );
}
