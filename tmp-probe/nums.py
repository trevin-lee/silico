"""One number in a STEP file changed at a time, by the entity and place it's in: what the reader does.
python3 -I nums.py PROBE OUT DIR..."""
import collections, concurrent.futures as cf, os, random, re, signal, subprocess, sys
probe, out, dirs = sys.argv[1], sys.argv[2], sys.argv[3:]
os.makedirs(out, exist_ok=True)
random.seed(7)
VALUES = [b"1.E999", b"NAN", b"1.E300", b"1.E100", b"1.E30", b"1.E15", b"1.E9", b"-1.E9", b"-1.", b"0."]
tok = re.compile(rb"'(?:[^']|'')*'|#\d+|\.[A-Z_0-9]+\.|[-+]?\d+\.\d*(?:E[-+]?\d+)?|[A-Z_][A-Z_0-9]*|[()=;,$*]|\d+")
keys = collections.defaultdict(list)
files = {}
for d in dirs:
    for f in sorted(os.listdir(d)):
        p = os.path.join(d, f)
        if not f.lower().endswith((".stp", ".step", ".p21")) or os.path.getsize(p) > 1_100_000: continue
        if f.startswith(("doubl", "extern", "cells", "voids", "checker")): continue
        data = open(p, "rb").read(); files[p] = data
        at = data.find(b"DATA;"); stack = []; word = b""; n = collections.Counter(); ent = 0
        for m in tok.finditer(data, at + 5):
            w = m.group()
            if w == b";": stack = []; word = b""; ent = m.end(); n = collections.Counter()
            elif w == b"(": stack.append(word); word = b""
            elif w == b")":
                if stack: stack.pop()
            elif re.fullmatch(rb"[A-Z_][A-Z_0-9]*", w): word = w
            elif re.fullmatch(rb"[-+]?\d+\.\d*(?:E[-+]?\d+)?", w):
                t = next((s for s in reversed(stack) if s), b"?")
                k = (t.decode(), min(n[t], 7)); n[t] += 1
                keys[k].append((p, m.start(), m.end()))
picks = []
for k, v in sorted(keys.items()):
    for p, a, b in random.sample(v, min(3, len(v))):
        for val in VALUES: picks.append((k, p, a, b, val))
print(len(keys), "places", len(picks), "runs", flush=True)

def run(i):
    k, p, a, b, val = picks[i]
    f = os.path.join(out, f"{i}.stp")
    d = files[p]
    open(f, "wb").write(d[:a] + val + d[b:])
    r = subprocess.Popen([probe, f], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, start_new_session=True)
    try:
        text = r.communicate(timeout=20)[0]; code = r.returncode
    except subprocess.TimeoutExpired:
        os.killpg(r.pid, signal.SIGKILL); r.communicate(); code, text = "hang", b""
    try: os.remove(f)
    except OSError: pass
    return i, code, text

got = collections.defaultdict(collections.Counter); ex = {}
with cf.ThreadPoolExecutor(int(os.environ.get("JOBS", "8"))) as pool:
    for i, code, text in pool.map(run, range(len(picks))):
        k, p, a, b, val = picks[i]
        text = text.decode("utf-8", "replace")
        if code == "hang": what = "HANG"
        elif "worker_crashed" in text: what = "CRASH"
        elif "protocol_error" in text or "internal" in text: what = "CRASH? " + text[-200:]
        elif "worker_" in text or code != 0: what = "CRASH? " + text[-160:]
        elif "invalid_input" in text: what = "refused"
        elif re.search(r"others \[[^\]]", text): what = "a faulty solid"
        elif re.search(r": 0 shapes|, 0 shapes| ms, 0 shapes", text): what = "no solid"
        else: what = "sound"
        got[(k[0], val.decode())][what] += 1
        if what[:2] in ("HA", "CR"): ex.setdefault((k, val.decode(), what), (os.path.basename(p), a))
bad = sorted(ex)
print("== hangs and crashes, by place")
for k in bad: print(k, ex[k])
print("== by value")
by = collections.defaultdict(collections.Counter)
for (t, v), c in got.items(): by[v].update(c)
for v in by: print(v, dict(by[v]))
