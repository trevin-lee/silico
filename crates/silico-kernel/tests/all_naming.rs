//! silico-kernel's naming tests, as one test program: each file a module, its tests
//! as they were, the modules they share loaded once: fewer programs to build and link than
//! one a file, for every change (each mutant's build most of all).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

// Shared by the files below, each loaded once.
#[path = "../../silico-core/tests/common/advice.rs"]
mod advice;
#[path = "common/cached.rs"]
mod cached;
#[path = "common/close.rs"]
mod close;
#[path = "../../silico-core/tests/common/drafts.rs"]
mod drafts;
#[path = "../../silico-core/tests/common/sketch.rs"]
mod fixture;
#[path = "../../silico-core/tests/common/helices.rs"]
mod helices;
#[path = "../../silico-core/tests/common/holes.rs"]
mod holes;
#[path = "common/imports.rs"]
mod imports;
#[path = "common/lofted.rs"]
mod lofted;
#[path = "../../silico-core/tests/common/lofts.rs"]
mod lofts;
#[path = "common/numbers.rs"]
mod numbers;
#[path = "common/oracle.rs"]
mod oracle;
#[path = "../../silico-core/tests/common/outcomes.rs"]
mod outcomes;
#[path = "../../silico-core/tests/common/path_sweeps.rs"]
mod path_sweeps;
#[path = "../../silico-core/tests/common/patterns.rs"]
mod pattern_docs;
#[path = "../../silico-core/tests/common/planes.rs"]
mod plane_docs;
#[path = "common/planes.rs"]
mod planes;
#[path = "common/quadrature.rs"]
mod quadrature;
#[path = "common/rebuilt.rs"]
mod rebuilt;
#[path = "../../silico-core/tests/common/share.rs"]
mod share;
#[path = "../../silico-core/tests/common/shells.rs"]
mod shells;
#[path = "common/slanted.rs"]
mod slanted;
#[path = "../../silico-core/tests/common/sweeps.rs"]
mod sweeps;
#[path = "common/wait.rs"]
mod wait;

#[path = "adversarial_draft_documents.rs"]
mod adversarial_draft_documents;
#[path = "adversarial_face_plane_rounds.rs"]
mod adversarial_face_plane_rounds;
#[path = "adversarial_helix_documents.rs"]
mod adversarial_helix_documents;
#[path = "adversarial_hole_documents.rs"]
mod adversarial_hole_documents;
#[path = "adversarial_hole_patterns.rs"]
mod adversarial_hole_patterns;
#[path = "adversarial_loft_documents.rs"]
mod adversarial_loft_documents;
#[path = "adversarial_naming.rs"]
mod adversarial_naming;
#[path = "adversarial_patterns.rs"]
mod adversarial_patterns;
#[path = "adversarial_references.rs"]
mod adversarial_references;
#[path = "adversarial_shell_documents.rs"]
mod adversarial_shell_documents;
#[path = "adversarial_sweep_faces.rs"]
mod adversarial_sweep_faces;
#[path = "adversarial_type_words.rs"]
mod adversarial_type_words;
#[path = "construction_planes.rs"]
mod construction_planes;
#[path = "draft_documents.rs"]
mod draft_documents;
#[path = "draft_read.rs"]
mod draft_read;
#[path = "face_sketches.rs"]
mod face_sketches;
#[path = "helix_documents.rs"]
mod helix_documents;
#[path = "history.rs"]
mod history;
#[path = "history_fixtures.rs"]
mod history_fixtures;
#[path = "hole_documents.rs"]
mod hole_documents;
#[path = "hole_patterns.rs"]
mod hole_patterns;
#[path = "loft_documents.rs"]
mod loft_documents;
#[path = "name_collisions.rs"]
mod name_collisions;
#[path = "naming.rs"]
mod naming;
#[path = "path_sweep_documents.rs"]
mod path_sweep_documents;
#[path = "pattern_read.rs"]
mod pattern_read;
#[path = "patterns.rs"]
mod patterns;
#[path = "references.rs"]
mod references;
#[path = "refusal_words.rs"]
mod refusal_words;
#[path = "shell_documents.rs"]
mod shell_documents;
#[path = "sketch_edit_references.rs"]
mod sketch_edit_references;
#[path = "sketch_feature_names.rs"]
mod sketch_feature_names;
#[path = "slanted_cut_documents.rs"]
mod slanted_cut_documents;
#[path = "sweep_faces.rs"]
mod sweep_faces;
#[path = "topology.rs"]
mod topology;
