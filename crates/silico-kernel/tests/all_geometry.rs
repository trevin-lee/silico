//! silico-kernel's geometry tests, as one test program: each file a module, its tests
//! as they were, the modules they share loaded once: fewer programs to build and link than
//! one a file, for every change (each mutant's build most of all).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

// Shared by the files below, each loaded once.
#[path = "common/bolted_parts.rs"]
mod bolted_parts;
#[path = "common/box_edges.rs"]
mod box_edges;
#[path = "common/brep_fixture.rs"]
mod brep_fixture;
#[path = "common/cached.rs"]
mod cached;
#[path = "common/chamfer_sizes.rs"]
mod chamfer_sizes;
#[path = "common/close.rs"]
mod close;
#[path = "common/cube_elements.rs"]
mod cube_elements;
#[path = "common/drafting.rs"]
mod drafting;
#[path = "../../silico-core/tests/common/profile.rs"]
mod draw;
#[path = "common/exported.rs"]
mod exported;
#[path = "common/face_where.rs"]
mod face_where;
#[path = "common/facts.rs"]
mod facts;
#[path = "../../silico-core/tests/common/sketch.rs"]
mod fixture;
#[path = "common/mesh_geometry.rs"]
mod geometry;
#[path = "common/helix_profiles.rs"]
mod helix_profiles;
#[path = "../../silico-core/tests/common/hostile_profiles.rs"]
mod hostile;
#[path = "common/imports.rs"]
mod imports;
#[path = "common/kernel.rs"]
mod kernel;
#[path = "../../silico-core/tests/common/lateness.rs"]
mod lateness;
#[path = "common/logs.rs"]
mod logs;
#[path = "../../silico-core/tests/common/loops.rs"]
mod loops;
#[path = "common/numbers.rs"]
mod numbers;
#[path = "common/oracle.rs"]
mod oracle;
#[path = "../../silico-core/tests/common/paths.rs"]
mod paths;
#[path = "common/planes.rs"]
mod planes;
#[path = "common/quadrature.rs"]
mod quadrature;
#[path = "common/reach.rs"]
mod reach;
#[path = "../../silico-core/tests/common/share.rs"]
mod share;
#[path = "common/slanted.rs"]
mod slanted;
#[path = "common/sweep_curves.rs"]
mod sweep_curves;
#[path = "../../silico-core/tests/common/sweeps.rs"]
mod sweeps;
#[path = "common/wait.rs"]
mod wait;

#[path = "adversarial_arc_range.rs"]
mod adversarial_arc_range;
#[path = "adversarial_bolted_holes.rs"]
mod adversarial_bolted_holes;
#[path = "adversarial_bolted_stack.rs"]
mod adversarial_bolted_stack;
#[path = "adversarial_boolean.rs"]
mod adversarial_boolean;
#[path = "adversarial_boolean_skipped.rs"]
mod adversarial_boolean_skipped;
#[path = "adversarial_chamfer.rs"]
mod adversarial_chamfer;
#[path = "adversarial_chamfer_report.rs"]
mod adversarial_chamfer_report;
#[path = "adversarial_classify.rs"]
mod adversarial_classify;
#[path = "adversarial_copies.rs"]
mod adversarial_copies;
#[path = "adversarial_copies_cells.rs"]
mod adversarial_copies_cells;
#[path = "adversarial_describe.rs"]
mod adversarial_describe;
#[path = "adversarial_distance.rs"]
mod adversarial_distance;
#[path = "adversarial_draft.rs"]
mod adversarial_draft;
#[path = "adversarial_export.rs"]
mod adversarial_export;
#[path = "adversarial_face_frames.rs"]
mod adversarial_face_frames;
#[path = "adversarial_faces.rs"]
mod adversarial_faces;
#[path = "adversarial_fillet.rs"]
mod adversarial_fillet;
#[path = "adversarial_helix.rs"]
mod adversarial_helix;
#[path = "adversarial_helix_pairing.rs"]
mod adversarial_helix_pairing;
#[path = "adversarial_loft.rs"]
mod adversarial_loft;
#[path = "adversarial_measure_refine_u.rs"]
mod adversarial_measure_refine_u;
#[path = "adversarial_mesh.rs"]
mod adversarial_mesh;
#[path = "adversarial_point_distance.rs"]
mod adversarial_point_distance;
#[path = "adversarial_profile_faces.rs"]
mod adversarial_profile_faces;
#[path = "adversarial_revolution_measures.rs"]
mod adversarial_revolution_measures;
#[path = "adversarial_sketch_feature_build.rs"]
mod adversarial_sketch_feature_build;
#[path = "adversarial_slender_line.rs"]
mod adversarial_slender_line;
#[path = "adversarial_step_export.rs"]
mod adversarial_step_export;
#[path = "adversarial_sweep.rs"]
mod adversarial_sweep;
#[path = "adversarial_sweep_along.rs"]
mod adversarial_sweep_along;
#[path = "adversarial_sweep_path.rs"]
mod adversarial_sweep_path;
#[path = "adversarial_thick_solid.rs"]
mod adversarial_thick_solid;
#[path = "bolted_holes.rs"]
mod bolted_holes;
#[path = "bolted_stack.rs"]
mod bolted_stack;
#[path = "boolean.rs"]
mod boolean;
#[path = "boolean_degenerate_section.rs"]
mod boolean_degenerate_section;
#[path = "boolean_solids.rs"]
mod boolean_solids;
#[path = "bridge.rs"]
mod bridge;
#[path = "chamfer.rs"]
mod chamfer;
#[path = "classify.rs"]
mod classify;
#[path = "copies.rs"]
mod copies;
#[path = "copies_cells.rs"]
mod copies_cells;
#[path = "describe.rs"]
mod describe;
#[path = "distance.rs"]
mod distance;
#[path = "draft.rs"]
mod draft;
#[path = "export.rs"]
mod export;
#[path = "extruded_bsplines.rs"]
mod extruded_bsplines;
#[path = "face_frames.rs"]
mod face_frames;
#[path = "face_orientation.rs"]
mod face_orientation;
#[path = "faces.rs"]
mod faces;
#[path = "fillet.rs"]
mod fillet;
#[path = "finite.rs"]
mod finite;
#[path = "helix.rs"]
mod helix;
#[path = "loft.rs"]
mod loft;
#[path = "mesh.rs"]
mod mesh;
#[path = "mesh_floor.rs"]
mod mesh_floor;
#[path = "nearest_faces.rs"]
mod nearest_faces;
#[path = "point_distance.rs"]
mod point_distance;
#[path = "primitive_numbers.rs"]
mod primitive_numbers;
#[path = "primitives.rs"]
mod primitives;
#[path = "profile_faces.rs"]
mod profile_faces;
#[path = "revolution_measures.rs"]
mod revolution_measures;
#[path = "slanted_cut.rs"]
mod slanted_cut;
#[path = "step_export.rs"]
mod step_export;
#[path = "sweep.rs"]
mod sweep;
#[path = "sweep_along.rs"]
mod sweep_along;
#[path = "sweep_path.rs"]
mod sweep_path;
#[path = "thick_solid.rs"]
mod thick_solid;
#[path = "thin_wall.rs"]
mod thin_wall;
