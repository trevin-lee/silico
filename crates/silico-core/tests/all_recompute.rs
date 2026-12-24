//! silico-core's recompute tests (recompute and its tracing, naming, measures and their
//! refusals, validation, and saves' tracing), as one test program: each file a module, its
//! tests as they were, the modules they share loaded once: fewer programs to build and link
//! than one a file, for every change (each mutant's build most of all).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

// Shared by the files below, each loaded once.
#[path = "common/cache.rs"]
mod cache;
#[path = "common/cache_format.rs"]
mod cache_format;
#[path = "common/cpu_work.rs"]
mod cpu_work;
#[path = "common/describing.rs"]
mod describing;
#[path = "common/drafts.rs"]
mod drafts;
#[path = "common/example.rs"]
mod example;
#[path = "common/fake_named.rs"]
mod fake_named;
#[path = "common/fake_rebuild.rs"]
mod fake_rebuild;
#[path = "common/helices.rs"]
mod helices;
#[path = "common/holes.rs"]
mod holes;
#[path = "common/lateness.rs"]
mod lateness;
#[path = "common/entries.rs"]
mod listing;
#[path = "common/lofts.rs"]
mod lofts;
#[path = "common/model.rs"]
mod model;
#[path = "common/outcomes.rs"]
mod outcomes;
#[path = "common/path_sweeps.rs"]
mod path_sweeps;
#[path = "common/patterns.rs"]
mod pattern_docs;
#[path = "common/recompute.rs"]
mod recompute;
#[path = "common/refusals.rs"]
mod refusals;
#[path = "common/share.rs"]
mod share;
#[path = "common/shells.rs"]
mod shells;
#[path = "common/sweeps.rs"]
mod sweeps;
#[path = "common/within.rs"]
mod within;

#[path = "adversarial_described.rs"]
mod adversarial_described;
#[path = "adversarial_draft.rs"]
mod adversarial_draft;
#[path = "adversarial_draft_plane.rs"]
mod adversarial_draft_plane;
#[path = "adversarial_entries.rs"]
mod adversarial_entries;
#[path = "adversarial_helix_features.rs"]
mod adversarial_helix_features;
#[path = "adversarial_helix_turns.rs"]
mod adversarial_helix_turns;
#[path = "adversarial_hole.rs"]
mod adversarial_hole;
#[path = "adversarial_loft_feature.rs"]
mod adversarial_loft_feature;
#[path = "adversarial_measure_refusal.rs"]
mod adversarial_measure_refusal;
#[path = "adversarial_path_sweep_rebuild.rs"]
mod adversarial_path_sweep_rebuild;
#[path = "adversarial_pattern_read.rs"]
mod adversarial_pattern_read;
#[path = "adversarial_pattern_rebuild.rs"]
mod adversarial_pattern_rebuild;
#[path = "adversarial_rebuild_features.rs"]
mod adversarial_rebuild_features;
#[path = "adversarial_recompute.rs"]
mod adversarial_recompute;
#[path = "adversarial_selection.rs"]
mod adversarial_selection;
#[path = "adversarial_shell.rs"]
mod adversarial_shell;
#[path = "adversarial_validate.rs"]
mod adversarial_validate;
#[path = "described.rs"]
mod described;
#[path = "draft_document.rs"]
mod draft_document;
#[path = "draft_read.rs"]
mod draft_read;
#[path = "draft_rebuild.rs"]
mod draft_rebuild;
#[path = "entries.rs"]
mod entries;
#[path = "helix_rebuild.rs"]
mod helix_rebuild;
#[path = "hole_rebuild.rs"]
mod hole_rebuild;
#[path = "loft_rebuild.rs"]
mod loft_rebuild;
#[path = "measure_refusal.rs"]
mod measure_refusal;
#[path = "name_copies.rs"]
mod name_copies;
#[path = "name_parse.rs"]
mod name_parse;
#[path = "naming.rs"]
mod naming;
#[path = "naming_header.rs"]
mod naming_header;
#[path = "naming_scheme.rs"]
mod naming_scheme;
#[path = "path_sweep_rebuild.rs"]
mod path_sweep_rebuild;
#[path = "pattern_rebuild.rs"]
mod pattern_rebuild;
#[path = "recompute_naming_cost.rs"]
mod recompute_naming_cost;
#[path = "recompute_steps.rs"]
mod recompute_steps;
#[path = "recompute_tracing.rs"]
mod recompute_tracing;
#[path = "recompute_tracing_warn.rs"]
mod recompute_tracing_warn;
#[path = "save_tracing.rs"]
mod save_tracing;
#[path = "shared_step_verdicts.rs"]
mod shared_step_verdicts;
#[path = "shell_names.rs"]
mod shell_names;
#[path = "shell_rebuild.rs"]
mod shell_rebuild;
#[path = "validate.rs"]
mod validate;
