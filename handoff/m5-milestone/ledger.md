# M5 milestone review ledger

Target: ~/.cache/silico-review/m5-milestone/target.md (M5 at c73f38677, worktree /tmp/silico-m5-review; range a8b6416c4..c73f38677, M5's own commits in commits.txt). Plan: plan.md.

## Round 1 (2026-11-25)
Personas: tests ×5 (A, V, K, E, C), robustness ×3 (A+V, K+E, C), quality ×3 (A, V+K, C+E), architecture ×2 (app+render, core+MCP), port ×2 (E; K+C+also), format ×1 (all). All opus, read-only.

### tests A: APPROVE (3 low)
- T1-L1: status bar's "· Unstable" mark and "N selected" untested (status.rs:250-276; evil survived 2,559 tests).
- T1-L2: status::of's Reloading and Faulted never asserted through the bar (status.rs:186-188, :200; evils survived).
- T1-L3: reload banner's singular wordings untested (changes.rs:178-191).
- Note: stale silico-app entries in .github/mutants-triaged.txt (e.g. `panes.rs | mark`).
### tests V: APPROVE (3 low)
- T2-L1: meshes.rs mesh_bytes omits vertex_points (#402); fixture has none (meshes.rs:55-71).
- T2-L2: MeshCache::known's recency refresh untested (meshes.rs:147,152).
- T2-L3: Copy name through held_name untested with an unstable-own-name face (tab.rs:2497).
### tests K: APPROVE (2 low)
- T3-L1: move after crashed drag asserted only is_err (adversarial_sketch_drag.rs:176,186).
- T3-L2: end after solver panic asserted only is_err (adversarial_drag_session.rs:196,208).
### tests E: APPROVE (1 low) — 11 evils run on VM, all caught (5 by one test only: A, C, H, P, S).
- T4-L1: join's inverse property tested on ~6 fixed sketches only; no proptest; no join oracle cases.
### tests C: CHANGES REQUESTED (1 medium PROVEN, 1 low)
- T5-M (PROVEN: evil passes 4813 core tests; proof test failed on evil, passes clean): timeline.rs:263 `.chain(f.operation.sketch())` droppable; no test pins Error for a pad blocked by a failed sketch. Fix: add the test; tighten agrees_with_check.
- T5-L: adversarial_session_disk.rs (420,452,480,492,515,536,693), session/tests.rs:726, disk_reload.rs:1113 assert is_err only.
- Maintainer flag: goldens' centres (#389) only four checked by hand; oracle-reference.json re-recorded (#383). CORRECTED 2026-11-27 (Fable): no sign flip; the "x −0.020546 → +0.020546" is #389's squash message, the expected drift of a fillet deliberately moved to its mirror edge; oracle-reference.json holds only digests.
### robustness A+V: APPROVE (1 low)
- R6-L: app_data::write_bytes .new temp files left by a killed write never pruned (recent, pane_widths).
### robustness K+E: APPROVE (0). Unverified possible low: SketchStates::poll re-asks a refused published read each frame (sketch/mod.rs:1644-1647).
### robustness C: CHANGES REQUESTED (1 medium PROVEN)
- R8-M (PROVEN, test failed on main: healths s2/s3 Unknown): timeline marks a face sketch blocked by the document's failure (Blocked{on}) as Unknown, not Error; `uses` lacks FacePlane::feature (timeline.rs:250-262, :309-325). Fix: add the face's feature to uses, or take Blocked{on}.
### quality A: CHANGES REQUESTED (5 medium, 6 low)
- Q9-M1: shortcuts::REGISTRY lacks 15 prototype CMDs built (pad, fillet, union, selectOther…); stale SEAM(M5.7); toolbar.rs keeps a second Command table (labels/descriptions twice). (skeptic)
- Q9-M2: docs/walkthrough/m5.md:67-68 lists Sketch on this face and volume as missing; built (#565, #602). (skeptic)
- Q9-M3: CLAUDE.md:7 lists properties pane's parameters/Edit feature/Suppress as not built; #566 built them. (skeptic)
- Q9-M4: theme.rs VIEWPORT_BODY/EDGE/EDGE_WIDTH/HOVER/SELECTION widths, FOCUS_HALO_WIDTH, PANEL_MARGIN unused; render draws other values. (skeptic)
- Q9-M5: Tab::use_candidate and remove_reference duplicate a 40-line guard chain (tab.rs:7706-7798). (skeptic)
- Q9-L1: m5.0-app.md:1636 names App::search_can (is search_row).
- Q9-L2: unit step constants three ways; two private fn mm differing.
- Q9-L3: start::listed vs words::listed_at_most.
- Q9-L4: background reader scaffolding copied (recent, pane_widths, thumbs, boxes).
- Q9-L5: bool args for OK/Cancel (close_dialog, finish_sketch, revert).
- Q9-L6: tab.rs 9.8k-line impl, 113-field struct.
### quality V+K: CHANGES REQUESTED (2 medium, 4 low)
- Q10-M1: sketch/style.rs duplicates ~56 tokens of theme.rs (+Rgba8, color32); overlay uses style.rs, 3D lines/browser use theme. (skeptic)
- Q10-M2: app sketch/tools.rs curve_at's distance falls back to an arc's nearer end; core's curves_near drops an arc whose foot is outside its sweep; doc says same rule. (skeptic)
- Q10-L1: two pub fn scale_at (sketch/mod.rs:1549, lines.rs:80); box_of beside model_box.
- Q10-L2: two 3D box types across crates.
- Q10-L3: 2D vector helpers in five modules; vec3 lacks add/scale.
- Q10-L4: viewport.rs holds ViewCube and nav bar inline (5,565 lines).
### quality C+E: CHANGES REQUESTED (3 medium, 4 low)
- Q11-M1: split.rs Shape duplicates trim.rs Geo incl. tangency contact; Geo lives in trim.rs; curve-points helper ×4. (skeptic)
- Q11-M2: chain.rs input_fields/set_input re-implement Operation::inputs; set_input `_ => {}` would silently skip a new feature's base. (skeptic)
- Q11-M3: ARCHITECTURE.md:42,46 and module docs (timeline.rs:3, disk.rs:2, sketch_edit.rs:230, drag.rs:3, drag/sketch.rs:2) say "pending the maintainer"/"planned for M5". (skeptic)
- Q11-L1: six geometry edits copy a ~30-line body (sketch_edits.rs).
- Q11-L2: extend.rs strings for noun/carrier; Result<(),()>.
- Q11-L3: silico-cli dev-dep cpu-time unused.
- Q11-L4: ExtendBy::Point vs extend::By::To.
### architecture app+render: CHANGES REQUESTED (1 medium, 2 low)
- A12-M: no upload budget; every face's GPU mesh rebuilt in one UI-thread prepare on open/edit/zoom level; m5.0-app.md §10 promised the bench timings and a budget if a frame is missed; bench excludes upload frames. (skeptic)
- A12-L1: sketch mode clones cached drawing and re-makes shapes every frame (sketch/mod.rs:988-1012, :757).
- A12-L2: Construction on N curves = N sequential set_field (tab.rs:5122-5147); multi-field set_field.
### architecture core+MCP: CHANGES REQUESTED (2 medium, 3 low)
- A13-M1 (PROVEN, test failed on main): face sketch placed only after its round's whole thread::scope settles, so its pad waits for unrelated branches (recompute.rs:4588,4600,4840); attacher.md:192 claims otherwise.
- A13-M2: geometry sketch edits solve 2–4× and the rebuild solves the same text again; edit's solve not put in keep_solutions (sketch_edits.rs:520-545). (skeptic)
- A13-L1: MCP tool list ~138 KB (35k tokens), sketch_add schema repeats add_feature's.
- A13-L2: every status lists every feature's state (wire/session.rs:270).
- A13-L3: fmt --merge-touching procedure CLI-only; sketch_merge's tool text points to the CLI flag.
### port E: APPROVE (1 low)
- P14-L: sketch-edit.md §9 omits FreeCAD's testJoinCurves/testJoinCurvesWhenTangent from Not ported.
### port K+C: APPROVE (1 low)
- P15-L: attacher.md:308-320 lists five FreeCAD TNP face-sketch tests as ported; none exists.
### format: APPROVE (1 low)
- F16-L: #290/#498 gate rules refuse whole M4-saved documents that only warned before; no recorded maintainer agreement or per-sketch failure. → maintainer.

## Skeptics, round 1
Three skeptics (opus): S1 (Q9-M1..M5), S2 (Q10-M1, Q10-M2, A12-M), S3 (Q11-M1..M3, A13-M2).
- Q9-M1: CONFIRMED medium (enum lacks 15; search "pad" finds nothing; sheet lacks Select Other; FACES/EDGES/VERTICES words untied).
- Q9-M2: CONFIRMED → low (docs only; Measure clause still true).
- Q9-M3: CONFIRMED → low (CLAUDE.md clause stale).
- Q9-M4: CONFIRMED medium (unused; viewport departs from approved DESIGN.md:128 body #b9c0ca, edges #101010 1.5/3/3.5 pt, unrecorded).
- Q9-M5: CONFIRMED → low (identical today).
- Q10-M1: CONFIRMED → low (values agree today; lines.rs mixes both).
- Q10-M2: CONFIRMED by hand → low (band past an arc's ends; split refuses off-arc; doc wrong; no arc-end test; third rule sketch/mod.rs:1467 on_curve).
- A12-M: CONFIRMED medium. Synthetic 10×664-face bench on VM lavapipe: first frame prepare 106–146 ms (still 23–29), all replaced 52–95 ms; upload() 2–3 ms, cost in prepare on UI thread. Zoom past [level,2·level) re-uploads. Probe at /tmp/m5s2-upload-bench.rs.
- Q11-M1: CONFIRMED → low (no drift yet; end_ids different question).
- Q11-M2: duplication CONFIRMED, silent skip REFUTED (candidate() re-gates: unknown reference / one-consumer rule refuse) → low.
- Q11-M3: CONFIRMED medium (ARCHITECTURE.md is required reading).
- A13-M2: CONFIRMED medium by proof test (rebuild_features.rs: requests 1 and 2 byte-equal SketchSystems; edit's solve then rebuild's); MoveOnce not waste; before-solve likely cached.

## Round 1 verdicts
tests: A/V/K/E APPROVE (lows); C CHANGES (T5-M proven). robustness: A+V APPROVE (1 low), K+E APPROVE, C CHANGES (R8-M proven). quality: A CHANGES (Q9-M1, Q9-M4), V+K → closed with lows, C+E CHANGES (Q11-M3). architecture: app+render CHANGES (A12-M), core CHANGES (A13-M1 proven, A13-M2). port: both APPROVE (lows). format: APPROVE (F16-L → maintainer).
Blocking (8): T5-M, R8-M, A13-M1, A13-M2, A12-M, Q9-M1, Q9-M4, Q11-M3.

## Fix PRs, round 1
- F1 fix(core) timeline health: R8-M, T5-M (+T5-L, T3-L1, T3-L2).
- F2 perf(core) face sketches placed as their faces are built: A13-M1.
- F3 perf(core) a sketch edit's solve kept for the rebuild: A13-M2.
- F4 fix(app) every built command in the registry: Q9-M1 (+Q9-M5, Q9-L1, T1-L1..L3, T2-L3, R6-L).
- F5 perf(render) upload budget: A12-M (+T2-L1, T2-L2).
- F6 fix(app) one source of colours, and sketch tools' curve pick the core's: Q9-M4, Q10-M1, Q10-M2.
- F7 docs (coordinator): Q11-M3, Q9-M2, Q9-M3, P14-L, P15-L (marked), Q11-L3 (cpu-time).

## Round 1 fix PRs: status (2026-11-27)
- #609 docs (coordinator; Q11-M3, Q9-M2, Q9-M3, Q9-L1, P14-L, P15-L, Q11-L3): generalist APPROVE (3 lows: join tests are at 1.1.3 lines 995/1026; crates table "planned", no silico-font, silico-view "until the app"; warm start's idle cost unstated) fixed cea785da0; merged main (CLAUDE.md conflict). Doc comments only: no mutants. Ready.
- #610 (F1, R8-M+T5-M+T5-L+T3-L1/L2): R8-M fix keeps Placed::Blocked's `through` solids (Model::blocked_through); timeline judges blocked by what it uses. 2 rounds approved; mutants 45650353122 1 miss (dead guard removed). Open low: add_feature's plane.x refusal and sketch's plane_problem name only first root. Ready, aa260d820.
- #611 (F3, A13-M2): Recompute::offer_solve; 2 rounds approved; mutants 45650950651 1 miss killed. Open: before-solve still runs when flagged; drag end sends same system 3× on fake; sketch_extend re-solves current sketch. Ready, 89c08716b.
- #612 (F4, Q9-M1+Q9-M5+T1-L1..3+T2-L3+R6-L): registry 64 commands; 2 rounds approved; mutants 45641591300 2 misses killed. Maintainer question: should Revert to saved ask first? Open low: Revert's not-while-closing check from search. Ready, 6252f3d26.
- #613 (F6, Q9-M4+Q10-M1+Q10-M2): renderer Look set by app (approved #b9c0ca/#101010/1.5/3.5), render worker keeps Look::RENDER; 1 round approved (lows); mutants 45651338202 1 killed 1 argued/triaged. Ready, 69125a277.
- F2 (A13-M1) and F5 (A12-M) implementers cut off by the weekly limit 2026-11-25; resumed 2026-11-27 from their branches (854a06398, c82a70e73).
## Milestone mutants
- Batch 1 (45625452780, core command/): 580 caught, 13 missed (9 new: drag.rs:375/537/615 triaged before; new: edits.rs:53 hold_then >×3, registry.rs:152 release, :699 claim, :775 reclaim, revisions.rs:110 not_held [] arm, sketch_edits.rs:625 (killed by #611), command/sketch.rs:232 unsolved arm), 590 unviable; shard 22 never reported → its 39 mutants re-run by regex as 45963602829.
- Batch 2 dispatched 2026-11-27.

## Round 2 (2026-11-27; target: the fix PRs #609–#613 diffs; personas tests, robustness (#610), quality (#609, #612, #613), architecture (#611, #613))
- tests: APPROVE (1 low: curves_near's `at == center` skip makes a round's pick flip at its exact centre vs (40,1e-12); Geo::off says a centre is a radius away).
- robustness: APPROVE (1 low: edit.rs:1112 no_default reads only Blocked's `on`, not `through`, so add_feature without plane.x words a first-solid fault over a later document failure; = #610's open low).
- architecture: APPROVE (0).
- quality: CHANGES (1 high PROVEN by CI: #609 removed cpu-time from silico-cli dev-deps but adversarial_worker_start.rs #path-includes silico-core's share.rs which uses cpu_time → gate 45963453626 failed; Q11-L3 was a false positive) + lows: #609 conflict resolution must keep search_row; selection.rs:98/app.rs:39957 "2 points" stale; #612 SKETCH_TOOLS beside toolbar Button mapping (search runs sketch tools two ways); OUTLINE_WIDTH name.
- Fix: 0092f034 (merge main, reapplied edits) + 6eba7287 (cpu-time restored with a comment; "1.5 points" comments). VM: cargo check --tests -p silico-cli -p silico-app clean.
## Round 3 (target 0092f034+6eba7287; tests, quality): tests APPROVE (0); quality APPROVE (2 lows: unjoin doc line 149 cols; Cargo.toml "until the app exists") → fixed 8f74abc44.
## Main 2026-11-27: #610–#613 merged; Revert question settled by SolidWorks rule (asks first) → F7 #616.
- #616 (F7, Revert to saved asks first): ready 529f2bb75, gate green; 2 rounds own review approved; mutants 45969513221 11/0. Open low: untitled part's question says "the saved file".
- #614 (F2, A13-M1): ready 8b0cbe344; 3 own rounds approved; mutants 45650037482 108: 15 missed → 5 killed, 5 removed with code, 5 argued. Stress byte-identical. Cold nested face sketches ~1.5× on fake, 5–10% on real kernel. Gate shard 3 failed on silico-kernel adversarial_pool a_clients_submits_racing_its_pools_drop_leave_no_worker_or_thread_behind (attempt 92: threads 3 → 4), a pool test #614 doesn't touch → re-ran failed job (flake to report).
- #615 (F5, A12-M): draft 18c30f733, final mutants 45968721693 queued.
- 2026-11-27: #609, #614, #616 merged (#614 = 79d183fed, #616 = 7bc0227e5); worktrees removed. #618 (batch-1 mutants: 7 killed, 2 argued) ready c2ad46dd4. #615 merged main (#619–#621, #614, #616) as abfd3de5 (m5.0-app.md: main's command-search line + #615's picking line); VM check running.
## Round 4 (closing; target #614 79d183fed, #616 7bc0227e5, #615 branch; architecture, tests)
- architecture: CHANGES (1 medium, measured on VM): A4-M #614's look_ahead re-models and re-plans the whole document once per settle → cold wide rebuild O(k·n): 1 fake worker k=200: 141 → 2296 ms (16×), k=100 5.4×; 4 workers 1.2×. → fix PR F9 perf/m5-look-ahead-cost (F2's implementer, resumed). Lows: #615 bench times upload() outside prepare (check_render_mesh, Uploaded::new linear, unbudgeted, in the first frame); UPLOAD_BUDGET tuned on loaded lavapipe only, not Metal.
- tests: CHANGES (1 medium, reasoning + unrun proof test): T4-M #615 no test has a pick that hits a current body while passing a replaced one (evils: nearest's stale only when nothing found; app's click arm guarded on hit.is_none()) → F5's implementer adds render + app tests (evil must pass before). Lows: #615 head mutants run red with 2 untriaged (seen_by → true; selection.rs:1569 > → >=) → triage lines; #614 servers mutants untriaged (+=→*=, -=→+=) → F9.
- #616 and #614's scheduling held against every hand evil.
- #618 merged 2026-11-27; worktree removed.
- Main 2026-11-27: all 17 batches in full, smaller shards, ≤12 milestone shards at once, triage per batch (non-blocking). Format low (#290/#498) and golden centres (#389/#383) routed to Fable by Main. Driver started (mutants/driver.sh).
- Fable 2026-11-27 (via Main), for the maintainer under his standing brief, veto open: Q1 #290/#498 acceptable as merged (docs in #622; close-packet line; protected-fable.md §5(a) corrected to one hand edit). Q2 no regression; all 26 golden centres now held by hand in #622 (every row matches to the nm; a perturbed chamfer fails). Optional low (one_tangency suggestion naming its direction) not taken: would change refusal text that contract examples may pin.
- 2026-11-27: Main: #614's test adversarial_face_plane::a_step_never_run_is_counted_once_so_done_stays_under_steps_while_a_pad_placed_ahead_is_held flaked on #622's gate (run 46031214101; :1329 saw b0000003 box still running) → sent to F2's implementer for #623 (or its own PR): deterministic wait, proved under load.
