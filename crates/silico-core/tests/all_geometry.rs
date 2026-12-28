//! silico-core's geometry tests (profiles, sweeps, the fake kernel, the pool, refusals, and
//! errors), as one test program: each file a module, its tests as they were, the modules
//! they share loaded once: fewer programs to build and link than one a file, for every
//! change (each mutant's build most of all).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

// Shared by the files below, each loaded once.
#[path = "common/advice.rs"]
mod advice;
#[path = "common/profile.rs"]
mod draw;
#[path = "common/echo.rs"]
mod echo;
#[path = "common/example.rs"]
mod example;
#[path = "common/export_report.rs"]
mod export_report;
#[path = "common/fake_rebuild.rs"]
mod fake_rebuild;
#[path = "common/sketch.rs"]
mod fixture;
#[path = "common/hostile_profiles.rs"]
mod hostile;
#[path = "common/loops.rs"]
mod loops;
#[path = "common/model.rs"]
mod model;
#[path = "common/outcomes.rs"]
mod outcomes;
#[path = "common/paths.rs"]
mod paths;
#[path = "common/sweeps.rs"]
mod sweeps;
#[path = "common/within.rs"]
mod within;

#[path = "adversarial_axis_regions.rs"]
mod adversarial_axis_regions;
#[path = "adversarial_bolted.rs"]
mod adversarial_bolted;
#[path = "adversarial_distance_request.rs"]
mod adversarial_distance_request;
#[path = "adversarial_export.rs"]
mod adversarial_export;
#[path = "adversarial_export_unraised.rs"]
mod adversarial_export_unraised;
#[path = "adversarial_fake_face_frame.rs"]
mod adversarial_fake_face_frame;
#[path = "adversarial_fake_kernel.rs"]
mod adversarial_fake_kernel;
#[path = "adversarial_loft_matching.rs"]
mod adversarial_loft_matching;
#[path = "adversarial_meshes.rs"]
mod adversarial_meshes;
#[path = "adversarial_path.rs"]
mod adversarial_path;
#[path = "adversarial_profile.rs"]
mod adversarial_profile;
#[path = "adversarial_profile_faces.rs"]
mod adversarial_profile_faces;
#[path = "adversarial_slender_line.rs"]
mod adversarial_slender_line;
#[path = "adversarial_step_export.rs"]
mod adversarial_step_export;
#[path = "adversarial_sweep_recompute.rs"]
mod adversarial_sweep_recompute;
#[path = "adversarial_sweep_refusals.rs"]
mod adversarial_sweep_refusals;
#[path = "adversarial_thick_solid_request.rs"]
mod adversarial_thick_solid_request;
#[path = "candidate_ranking.rs"]
mod candidate_ranking;
#[path = "distance_request.rs"]
mod distance_request;
#[path = "error.rs"]
mod error;
#[path = "export.rs"]
mod export;
#[path = "export_command.rs"]
mod export_command;
#[path = "fake_kernel.rs"]
mod fake_kernel;
#[path = "loft_matching_cases.rs"]
mod loft_matching_cases;
#[path = "path.rs"]
mod path;
#[path = "pool.rs"]
mod pool;
#[path = "profile.rs"]
mod profile;
#[path = "profile_geometry.rs"]
mod profile_geometry;
#[path = "profile_ties.rs"]
mod profile_ties;
#[path = "profile_tolerance.rs"]
mod profile_tolerance;
#[path = "recompute_sweeps.rs"]
mod recompute_sweeps;
#[path = "refusals.rs"]
mod refusals;
#[path = "step_read.rs"]
mod step_read;
#[path = "sweep_axis.rs"]
mod sweep_axis;
#[path = "sweep_names.rs"]
mod sweep_names;
#[path = "sweep_refusals.rs"]
mod sweep_refusals;
