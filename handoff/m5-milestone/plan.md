# M5 milestone review: plan (2026-11-25)

Coordinator: this agent (Main's M5 review lane). Follows .claude/skills/adversarial-review/SKILL.md with --milestone (every persona), in the shape of m3-milestone-plan.md and m4-milestone/ (target.md, ledger.md).

**Target:** ~/.cache/silico-review/m5-milestone/target.md. M5 at main c73f38677f5810990429026dd9bdedd6836c6957, read-only worktree /tmp/silico-m5-review; range a8b6416c4..c73f38677 (a8b6416c4 = where M4's review ended, #225); M5's own commits = commits.txt (240), the rest (M6, CI, test timing, deps, CLAUDE.md, M4's close-out) in excluded-shas.txt (86). Split into five areas: A (app shell and panes), V (viewport, picking, selection, render frame API), K (sketch mode, drags, face sketches), E (sketch edits), C (core commands, sessions, document edits, MCP, CLI, contracts).

**Ledger:** ~/.cache/silico-review/m5-milestone/ledger.md.

## The council, round 1 (16 agents, all opus, read-only)

| # | Lens | Areas | Exact target string |
|---|---|---|---|
| 1 | tests | A | `M5 milestone, area A, as ~/.cache/silico-review/m5-milestone/target.md defines it` |
| 2 | tests | V | `M5 milestone, area V, as ~/.cache/silico-review/m5-milestone/target.md defines it` |
| 3 | tests | K | `M5 milestone, area K, as ~/.cache/silico-review/m5-milestone/target.md defines it` |
| 4 | tests | E | `M5 milestone, area E, as ~/.cache/silico-review/m5-milestone/target.md defines it` |
| 5 | tests | C | `M5 milestone, area C, as ~/.cache/silico-review/m5-milestone/target.md defines it` |
| 6 | robustness | A and V | `M5 milestone, areas A and V, as ~/.cache/silico-review/m5-milestone/target.md defines them` |
| 7 | robustness | K and E | `M5 milestone, areas K and E, as ~/.cache/silico-review/m5-milestone/target.md defines them` |
| 8 | robustness | C | `M5 milestone, area C, as ~/.cache/silico-review/m5-milestone/target.md defines it` |
| 9 | quality | A | `M5 milestone, area A, as ~/.cache/silico-review/m5-milestone/target.md defines it` |
| 10 | quality | V and K | `M5 milestone, areas V and K, as ~/.cache/silico-review/m5-milestone/target.md defines them` |
| 11 | quality | C and E | `M5 milestone, areas C and E, as ~/.cache/silico-review/m5-milestone/target.md defines them` |
| 12 | architecture | A and V, and K's app side | `M5 milestone, areas A and V and the app side of area K (crates/silico-app/src/sketch/), as ~/.cache/silico-review/m5-milestone/target.md defines them` |
| 13 | architecture | C, E, and K's core side | `M5 milestone, areas C and E and the core side of area K, as ~/.cache/silico-review/m5-milestone/target.md defines them` |
| 14 | port | E | `M5 milestone, area E, as ~/.cache/silico-review/m5-milestone/target.md defines it` |
| 15 | port | K and C, and "also in the range" | `M5 milestone, areas K and C and the section "Also in the range, outside the areas", as ~/.cache/silico-review/m5-milestone/target.md defines them` |
| 16 | format | all | `M5 milestone, every area (A, V, K, E, C, and "Also in the range"), as ~/.cache/silico-review/m5-milestone/target.md defines them` |

Why split: the app's source alone is ~117k added lines (tab.rs 16.8k) and its tests ~69k; the core's ~80k and ~95k. Tests gets one agent per area (it reads tests against code, the heaviest read); robustness and quality three each; architecture two (app and render; core and MCP); port two (sketch edits vs FreeCAD's Sketcher; attacher, drag, suppression, chain, fuzzy booleans); format one (every document-touching change is in one lens's view).

Prompt, filled in per agent and nothing else about the change (no summary, no framing):

> You are the `<lens>` reviewer on Silico's council, for the repository at `/tmp/silico-m5-review` (a read-only worktree of main at c73f38677). Read `.claude/skills/review-<lens>/SKILL.md` and follow it exactly; read it as a file, never invoke it as a skill. Review target: `<target string>`. This is round 1. Return the report in the format it specifies.
>
> Operational rules (these override the skill's where they differ): never run cargo or pixi on this Mac; reason from the code first. If a finding needs a proof (a failing test, an evil version), make one `/tmp/silico-m5-<lens>-<n>` worktree at c73f38677 and run it on the CI VM: `SILICO_VM_WORKER=m5r<n> ~/.local/bin/silico-vm /tmp/silico-m5-<lens>-<n> -- <cmd>` (how-to: ~/.cache/silico-review/silico-vm.md; a fresh tree needs `pixi run occt` and `pixi run cargo build --workspace --bins` first); remove the worktree and `SILICO_VM_WORKER=m5r<n> ~/.local/bin/silico-vm --remove /tmp/silico-m5-<lens>-<n>` before you report. Scratch only under /tmp. Mutation testing for this milestone is run separately by the coordinator; don't dispatch a mutants run (tests lens: skip step 3, do step 2 thoroughly). Budget about 60 minutes; report what you verified and what you didn't reach.

Skeptics: opus, `isolation: "worktree"` not used (the main checkout is shared with other lanes): each skeptic gets its findings verbatim, the refuted list, the skill's skeptic prompt, and its own /tmp worktree at c73f38677 and VM worker name (m5s<n>), at most 3 per batch, grouped by area.

## After round 1
- Approve rule per the skill: no CONFIRMED medium+, no PLAUSIBLE high+.
- Fixes: PRs off origin/main, one per area/theme, each proof test failing first; implementers on opus, each its own worktree and VM worker name; each PR a Small/Normal /adversarial-review of its own diff and one scoped mutants run, then ready; reported to Main, who merges.
- Round 2+: the fix commits only; personas with fixed medium+ findings, plus tests. Lows never open a round.

## Milestone mutants (beside the council)
The asked-for single run doesn't fit the workflow: `cargo mutants --list` over M5's 178 non-test source files in silico-app, silico-render, silico-core, and silico-mcp, lines changed since a8b6416c4, gives **18,387 mutants** (app 10,622, core 6,463, render 1,289, mcp 13). A run holds at most 32 shards of ~40 (1,280); past that each shard holds more and is cut off at 350 minutes, INCOMPLETE. So it's packed into 17 batches of ≤1,250 by file (mutants/batchNN.files), core and MCP first (1–6), render (6–8), app sketch (8–9), the rest of the app (10–17), dispatched one at a time as long runs (12 runners each, leaving 8 for gates), each after the last finishes and only when no gates queue. Batch 1 dispatched 2026-11-25 as run 45625452780. At ~3 waves of ~1.5–4.5 h per batch, the whole set is days; Main to decide whether the app's batches 10–17 (8.6k mutants, mostly drawing and layout) run in full or sampled.

## Mutants: what the batches taught (2026-11-27)
- Batch 1 (45625452780): one shard never reported; its 39 re-run by regex (45963602829) → 1 new miss, killed in #618.
- Batch 2 (45963654014): shards 0, 3, 4, 9 ran to the shard's 350-minute limit and were cancelled; ~40 core sketch-edit mutants a shard is too many when each runs core and its dependents' suites. Re-run their untested mutants by regex in shards of ~15 once the batch ends. Later core batches: ask for more shards (shards=N) so each holds ≤20.

## Main's decision, 2026-11-27: every batch in full
Remaining 16,190 mutants (batches 3–17) repacked as mutants/chunks/c01..c28 (≤580 each, by file:line regex at c73f38677, `files`/`packages` narrowing, shards = ceil(n/18) ≤ 32, long=true). One run at a time (≤12 shards at once). Batch 2's untested become chunks/c00, run first once 45963654014 ends. Driven by mutants/driver.sh (nohup on the Mac; log mutants/driver.log; each chunk's outcome lists in its dir, `run`/`done` markers so it resumes if restarted: `nohup bash driver.sh &`). Survivors triaged in PRs as each batch finishes; they don't block the council.
