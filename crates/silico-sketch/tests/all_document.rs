//! silico-sketch's document tests, as one test program: each file a module, its tests
//! as they were, the modules they share loaded once: fewer programs to build and link than
//! one a file, for every change (each mutant's build most of all).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

// Shared by the files below, each loaded once.
#[path = "../../silico-core/tests/common/bracket.rs"]
mod bracket;
#[path = "../../silico-core/tests/common/sketch.rs"]
mod fixture;
#[path = "common/generate.rs"]
mod generate;
#[path = "../../silico-core/tests/common/lateness.rs"]
mod lateness;
#[path = "common/saves.rs"]
mod saves;
#[path = "../../silico-core/tests/common/share.rs"]
mod share;
#[path = "common/systems.rs"]
mod systems;
#[path = "common/wait.rs"]
mod wait;

#[path = "adversarial_collapsed_symmetry.rs"]
mod adversarial_collapsed_symmetry;
#[path = "adversarial_document_drag.rs"]
mod adversarial_document_drag;
#[path = "adversarial_drag.rs"]
mod adversarial_drag;
#[path = "adversarial_drag_session.rs"]
mod adversarial_drag_session;
#[path = "adversarial_edge_drag.rs"]
mod adversarial_edge_drag;
#[path = "adversarial_extend.rs"]
mod adversarial_extend;
#[path = "adversarial_load_path.rs"]
mod adversarial_load_path;
#[path = "adversarial_sketch_extend.rs"]
mod adversarial_sketch_extend;
#[path = "adversarial_sketch_geometry_edits.rs"]
mod adversarial_sketch_geometry_edits;
#[path = "adversarial_sketch_read.rs"]
mod adversarial_sketch_read;
#[path = "adversarial_stored_coordinates.rs"]
mod adversarial_stored_coordinates;
#[path = "document.rs"]
mod document;
#[path = "document_drag.rs"]
mod document_drag;
#[path = "drag.rs"]
mod drag;
#[path = "extend.rs"]
mod extend;
#[path = "session_sketch_edits.rs"]
mod session_sketch_edits;
#[path = "session_sketch_extend.rs"]
mod session_sketch_extend;
#[path = "session_sketch_geometry_edits.rs"]
mod session_sketch_geometry_edits;
#[path = "sketch_edit.rs"]
mod sketch_edit;
#[path = "sketch_read.rs"]
mod sketch_read;
#[path = "sketch_repeats.rs"]
mod sketch_repeats;
#[path = "sketch_states.rs"]
mod sketch_states;
#[path = "sketch_tools.rs"]
mod sketch_tools;
#[path = "worker.rs"]
mod worker;
