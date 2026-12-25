"""python3 contact.py CCX OUT: a bolted joint in contact, on one thread, twice; every record of its restart
file and its text results hashed, to lay beside another platform's."""
import hashlib
import json
import os
import shutil
import sys

import bolted
from fea import environment, frd_lines, run

ccx, out = sys.argv[1:]
pulls = [round(20000.0 / (1 - bolted.SHARE) * part, 3) for part in (0.5, 0.95, 1.25)]
text = bolted.deck(bolted.collars(), 20000.0, pulls, meets="SURFACE TO SURFACE", guided=True, stiff_heads=True, load_to=(bolted.HOLE, 10.0), keep=True)
short = lambda raw: hashlib.sha256(raw).hexdigest()[:16]
with open(os.path.join(out, "contact.inp"), "w") as f:
    f.write(text)
said = []
for _ in range(2):
    ran = run(ccx, text, env=environment(1), timeout=1500)
    records = bolted.rout_records(ran.path(".rout"))
    with open(ran.path(".dat"), "rb") as f:
        dat = f.read()
    said.append({"deck": short(text.encode()), "ended": ran.ended(), "dat": short(dat), "frd": short(b"".join(frd_lines(ran.path(".frd")))), "restart": [short(r) for r in records]})
with open(os.path.join(out, "contact.json"), "w") as f:
    json.dump(said[0], f)
with open(os.path.join(out, "contact.dat"), "wb") as f:
    f.write(dat)
# The last records: vold, sti, and what follows them.
with open(os.path.join(out, "contact.tail"), "wb") as f:
    f.write(b"".join(records[-8:-6]))
print(json.dumps({**said[0], "restart": len(records), "twice alike": said[0] == said[1], "seconds": round(ran.seconds, 1)}))
