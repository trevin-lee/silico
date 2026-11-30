# Rules for an M5-review fix implementer

You fix confirmed findings from the M5 milestone review of Silico (repo /Users/trevin/Git/silico, GitHub trevin-lee/silico, public; main protected, required check silico/gate). Read CLAUDE.md and ARCHITECTURE.md first; they bind you.

## Branch and worktree
- Your own worktree off origin/main: `git -C /Users/trevin/Git/silico fetch origin && git -C /Users/trevin/Git/silico worktree add -b <branch> /tmp/<tree> origin/main`. Scratch only under /tmp. Never touch /Users/trevin/Git/silico's own checkout or other worktrees.
- Repo-local identity in your worktree: `git config user.name "Trevin Lee"` and `git config user.email 134039857+trevin-lee@users.noreply.github.com`.
- Append-only: never force-push, amend, or rebase a pushed branch; bring it current by `git merge origin/main`.
- Stage by name only (never `git add -A`, `.`, or `commit -a`). Before each push: `git status`, `git show --stat HEAD`, read the diff.
- Conventional commits, scope = crate without `silico-` (`fix(core): …`, `perf(render): …`, `test(app): …`, `docs: …`); subjects say what the project gains, no version numbers. Each commit body ends with the line `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Push after each pass (`git push -u origin <branch>`).

## Building and testing: ONLY on the CI VM
- `SILICO_VM_WORKER=<your worker name> ~/.local/bin/silico-vm /tmp/<tree> -- <cmd>`; how-to ~/.cache/silico-review/silico-vm.md (read it: `set -o pipefail` in `bash -c`, read the Summary line).
- A fresh tree first needs `pixi run occt`, then `pixi run cargo build --workspace --bins`, and `pixi install -e oracle` if you run silico-app's suite (the slice needs FreeCAD) or the oracle.
- Never run cargo (beyond `cargo fmt -p <crate>`, which is fine locally with rustup's cargo) or pixi on this Mac.
- At most 2 trees per worker name. When you're done (PR ready), `SILICO_VM_WORKER=<name> ~/.local/bin/silico-vm --remove /tmp/<tree>`; leave the local worktree in place until the coordinator says the PR merged (it may need more commits).

## The work
- Each finding: write its proof test first and watch it fail on origin/main's code (say so in the commit body and PR body, with the failing output's key line), then fix until it passes. A finding about docs needs no test. Expected values come from an independent source (hand calculation, analytic result, FreeCAD), never from the code under test.
- No unwrap/expect/panic on paths reachable from input; structured errors. Never block the UI thread. Every capability through the core command API. No HashMap order, time, or randomness in results. No new lint allows.
- Never weaken, delete, or #[ignore] a test. Never edit protected files (tests/oracle/, tests/golden/, tests/determinism/*reference*.json, any crate's tests/contract/): if a fix needs one, stop and report to the coordinator.
- Run the touched crates' suites and their dependents' on the VM, plus `pixi run lint` (fmt and clippy). Before marking ready, the full `pixi run test` on the VM (or at least every package that depends on what you touched; say which).

## Review and mutants (then ready)
- Open the PR as a draft: `gh pr create -R trevin-lee/silico --draft --base main`, body: what it fixes (finding IDs and one line each), the proof tests and that each failed first, what was run on the VM; ending with the line `🤖 Generated with [Claude Code](https://claude.com/claude-code)`.
- Run /adversarial-review on the PR's diff at the tier its size gives (Small: one generalist; Normal: the personas whose trigger matches), by reading .claude/skills/adversarial-review/SKILL.md and following it as its coordinator: spawn fresh reviewers (model opus, passed explicitly, never fable or sonnet), each told to read .claude/skills/review-<lens>/SKILL.md (or reviewer-rules.md for a generalist) as a file and never invoke it, never to run cargo or pixi on the Mac, builds only on the VM under a worker name you give them (not yours), and that the mutants run is yours (tests lens skips step 3). Target string: `git diff origin/main...<branch>` in your worktree's repo, with the PR number. Skeptics on opus as the skill says. Fix what's confirmed, rounds until approved; lows never open a round.
- One scoped mutants run near the final head, when `gh api 'repos/trevin-lee/silico/actions/runs?status=queued' --jq .total_count` shows the hosted runners aren't backed up with gates: `gh workflow run mutants.yml -R trevin-lee/silico --ref main -f ref=<full head sha> -f base=main -f packages="<touched packages>"` (no long). Find it by its title, wait for it (`gh run watch <id> --exit-status` in the background). Each missed mutant: kill it with a test, or argue it equivalent in the PR body. Cancel only runs you dispatched.
- Then mark the PR ready (`gh pr ready`), and report to the coordinator: PR number and head, findings fixed with their proof tests, review rounds and verdicts, mutants run id and counts, anything left open. Don't merge.
