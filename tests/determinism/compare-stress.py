"""Compare two stress outputs bit for bit and summarize per operation kind.

Usage: python3 -I compare-stress.py <a.json> <b.json>
"""

import collections
import json
import struct
import sys

KINDS = ["boolean", "rotated boolean", "fillet", "chamfer", "shell", "offset",
         "revolve", "bspline prism", "loft", "pipe sweep", "mesh"]
HELIX = len(KINDS)  # the helices, named helix000 on, after every kind's cases
KINDS.append("helix")
SWEEP = len(KINDS)  # the sweeps after the helices, keyed by name (sweep_S1, sweep000)
KINDS.append("sweep")
LOFT = len(KINDS)  # the kernel's lofts after the sweeps, keyed by name (loft_L3r, loft000)
KINDS.append("loft (kernel)")
DRAFT = len(KINDS)  # the drafts after the lofts, keyed by name (draft_A, draft_occt_G8, draft000)
KINDS.append("draft")
STEP = len(KINDS)  # the STEP files after the drafts, keyed by name (step_voids27, step000)
KINDS.append("STEP file")


def kind_of(case):
    if case.startswith("helix"):
        return HELIX
    if case.startswith("sweep"):
        return SWEEP
    if case.startswith("loft"):
        return LOFT
    if case.startswith("draft"):
        return DRAFT
    if case.startswith("step"):
        return STEP
    return int(case.split("kind")[1])


def as_double(h):
    return struct.unpack(">d", bytes.fromhex(h))[0]


def main(a_path, b_path):
    a = json.load(open(a_path))
    b = json.load(open(b_path))
    per_kind = collections.defaultdict(lambda: [0, 0, 0])  # identical, differ, errors-in-both
    worst = []
    for case, ra in a.items():
        kind = kind_of(case)
        rb = b.get(case)
        if rb is None:
            per_kind[kind][1] += 1
            worst.append(f"  {case}: missing from B")
            continue
        if ra == rb:
            per_kind[kind][0] += 1
            if "error" in ra:
                per_kind[kind][2] += 1
            continue
        per_kind[kind][1] += 1
        detail = []
        if "error" in ra or "error" in rb:
            detail.append(f"error A={ra.get('error')!r} B={rb.get('error')!r}")
        elif ra.keys() != rb.keys():
            # One built where the other wasn't (a sweep's not_done and status, say).
            only = sorted(ra.keys() ^ rb.keys())
            detail.append(f"fields only in one: {only}; not_done A={ra.get('not_done')!r} "
                          f"B={rb.get('not_done')!r}, status A={ra.get('status')!r} B={rb.get('status')!r}")
        else:
            for k, va in ra.items():
                if va != rb[k]:
                    if isinstance(va, list):
                        x, y = as_double(va[0]), as_double(rb[k][0])
                        detail.append(f"{k} abs {abs(x - y):.1e}")
                    else:
                        detail.append(k)
        worst.append(f"  {case}: " + ", ".join(detail))
    for case in sorted(b.keys() - a.keys()):
        per_kind[kind_of(case)][1] += 1
        worst.append(f"  {case}: missing from A")
    total_same = sum(v[0] for v in per_kind.values())
    for k in sorted(per_kind):
        same, diff, errs = per_kind[k]
        print(f"{KINDS[k]:16} {same:3}/{same + diff:<3} identical  ({errs} identical failures)")
    print(f"\nTOTAL: {total_same}/{len(a.keys() | b.keys())} cases bit-identical")
    if worst:
        print("\nDifferences:")
        print("\n".join(worst[:30]))


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
