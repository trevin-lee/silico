#!/usr/bin/env bash
# A mutants shard's memory, capped (mutants.yml). A mutant can turn a loop that ends into one
# that allocates without end: `n += 1.0` made `n -= 1.0` or `n *= 1.0` in lines.rs's
# `dashes`, `j += 1` made `j *= 1` there, `<=` made `>` in render.rs's `Tree::of`. Each
# such test grows by about 400 MB a second (measured on the CI VM, 2026-12-12), so four at
# once fill a hosted runner's 16 GB in about ten seconds. Uncapped, that took the runner
# down ("The runner has received a shutdown signal") and the shard reported nothing: one
# such mutant in each of the 3 shards of run 47433101228 and in 4 of the 11 of run
# 47384861088 (2026-12-04). Capped, the kernel's OOM killer ends a test, the runaway, whose
# failure catches the mutant, and the runner lives.
#
# A test, never the run around it: the step's shell, and so everything it starts, is made one
# the OOM killer never chooses (oom_score_adj -1000), and each test binary is started through
# `test` below (cargo's target runner, which nextest takes), which makes it, and the workers it
# starts, the killer's first choice again (1000; raising one's own score needs no privilege),
# so the largest test goes. With only the tests raised, the killer twice took pixi while the
# runaway tests it had ended were being torn down, and the shard failed with its mutant caught
# (runs 48978822074 and 48983547235, exit 137). With nothing it may choose, a page fault in
# the cgroup waits for that memory to be freed instead (an allocation inside a system call
# fails with ENOMEM). A runaway that isn't a test (a build script, say, which no mutant
# changes) would wait so until the job's time limit.
#
# The cap is on the step's whole tree (cargo-mutants, its builds, nextest, and every test,
# with the test scratch they write to /dev/shm, .github/scratch.sh), not on each test: a
# cgroup counts the memory a process really uses, where a test's address space (prlimit
# --as) counts what lavapipe's and the thread pools' reservations only map. It's the
# runner's memory but 2 GiB, which the runner's own processes and the system keep, with no
# swap, so a runaway meets the cap at once instead of first filling the swap at disk's speed.
# The cgroup is the job's own, named as its test scratch is (.github/scratch.sh), so jobs
# sharing a machine never share a cap.
#
# Usage: bash .github/memory-cap.sh start PID   PID (the step's shell, and so everything it
#                                                starts after) moved into the cgroup, capped,
#                                                never the OOM killer's choice, and sampled
#                                                every 2 s until `end`
#        bash .github/memory-cap.sh test CMD...  CMD run as the OOM killer's first choice
#                                                (CARGO_TARGET_<triple>_RUNNER, mutants.yml)
#        bash .github/memory-cap.sh end          the peaks sampled, and how many processes the
#                                                cap ended, written to the step summary (or
#                                                that nothing was capped); the cgroup removed
set -euo pipefail

runner=${RUNNER_NAME:-local}
cgroup="/sys/fs/cgroup/silico-mutants-${GITHUB_RUN_ID:-local}-${GITHUB_RUN_ATTEMPT:-1}-${runner//[^A-Za-z0-9_.-]/-}"
peaks=${RUNNER_TEMP:-/tmp}/memory-cap-peaks
reserve_mib=2048

case "${1-}" in
  start)
    pid=${2:?usage: $0 start PID}
    total_kib=$(awk '/^MemTotal:/ { print $2 }' /proc/meminfo)
    limit=$(((total_kib / 1024 - reserve_mib) * 1024 * 1024))
    sudo -n mkdir -p "$cgroup"
    echo "$limit" | sudo -n tee "$cgroup/memory.max" >/dev/null
    echo 0 | sudo -n tee "$cgroup/memory.swap.max" >/dev/null
    echo "$pid" | sudo -n tee "$cgroup/cgroup.procs" >/dev/null
    # After the move, so a failure here leaves the step capped, as the report then says.
    echo -1000 | sudo -n tee "/proc/$pid/oom_score_adj" >/dev/null ||
      echo "::warning::the step's shell couldn't be made one the OOM killer never chooses: it may end the run around a test"
    # The largest the cgroup's anonymous and shared memory grew (what a cap can't reclaim:
    # its page cache it can, so memory.peak, which counts the cache too, says nothing of
    # the need), and its largest process then, and the largest any one process grew, with
    # its command line (a test's names it: `--exact <test>`). Sampled from outside the
    # cgroup (this script isn't moved), so the cap never ends the sampler.
    (
      used_peak=0 used_top='' one_peak=0 one_top=''
      while [ -d "$cgroup" ]; do
        used=$(awk '$1 == "anon" || $1 == "shmem" { s += $2 } END { print s + 0 }' "$cgroup/memory.stat" 2>/dev/null) || used=0
        procs=$(paste -sd, "$cgroup/cgroup.procs" 2>/dev/null) || procs=''
        # awk reads all of ps's output (a build's command lines are long), so ps never meets
        # a closed pipe.
        top_line=$(ps ww -o rss=,args= --sort=-rss -p "${procs:-0}" 2>/dev/null |
          awk 'NR == 1 { print substr($0, 1, 300) }') || top_line=''
        read -r top top_line <<<"${top_line:-0}"
        top=$((top * 1024))
        changed=0
        if [ "$used" -gt "$used_peak" ]; then used_peak=$used used_top="$top $top_line" changed=1; fi
        if [ "$top" -gt "$one_peak" ]; then one_peak=$top one_top=$top_line changed=1; fi
        if [ "$changed" -eq 1 ]; then
          printf '%s\n%s\n%s\n%s\n' "$used_peak" "$used_top" "$one_peak" "$one_top" >"$peaks.new" &&
            mv -f "$peaks.new" "$peaks"
        fi
        sleep 2
      done
    ) >/dev/null 2>&1 &
    disown
    echo "Memory capped at $((limit / 1024 / 1024)) MiB of the runner's $((total_kib / 1024)) MiB, no swap ($cgroup)"
    ;;
  test)
    shift
    # Raising one's own score needs no privilege.
    echo 1000 >/proc/self/oom_score_adj
    exec "$@"
    ;;
  end)
    mib() { echo "$((${1:-0} / 1024 / 1024)) MiB"; }
    if [ -f "$peaks" ]; then
      { read -r used_peak; read -r top_bytes top_line; read -r one_peak; read -r one_top; } <"$peaks"
      killed=$(awk '$1 == "oom_kill" { print $2 }' "$cgroup/memory.events" 2>/dev/null) || killed=''
      {
        echo "Memory (sampled every 2 s): the shard's peak $(mib "$used_peak") (anonymous and shared), its largest process then $(mib "$top_bytes"): $top_line"
        echo "Memory: the largest one process $(mib "$one_peak"): $one_top"
        echo "Memory: processes the cap ended: ${killed:-unknown}"
      } | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
    else
      # `start` failed (and its step warned why), or never ran.
      echo "Memory: not capped (the Mutants step's warning says why)" | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
    fi
    # The cgroup is empty once the step is over; the sampler ends when it's gone.
    sudo -n rmdir "$cgroup" 2>/dev/null || true
    ;;
  *)
    echo "usage: $0 start PID | test CMD... | end" >&2
    exit 2
    ;;
esac
