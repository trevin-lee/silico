# Temporary: every element's name, and every feature's fingerprint, of the documents given, as
# `silico serve` answers, so one setting's can be compared with another's.
#   python3 -I names.py SILICO WORKSPACE OUT FILE...      (each FILE inside WORKSPACE)
# A line each document: its bodies' faces, edges, and vertices by name with their geometry, and
# the fingerprints a save would write.
import json, os, subprocess, sys

silico, workspace, to, files = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4:]
server = subprocess.Popen([silico, "serve", "--workspace", workspace], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
sent = 0


def ask(method, params, answer=True):
    global sent
    sent += 1
    message = dict(jsonrpc="2.0", method=method, params=params)
    if answer:
        message["id"] = sent
    server.stdin.write(json.dumps(message).encode() + b"\n")
    server.stdin.flush()
    while answer:
        line = server.stdout.readline()
        if not line:
            raise SystemExit("the server ended")
        said = json.loads(line)
        if said.get("id") == sent:
            return said


def call(tool, **arguments):
    said = ask("tools/call", dict(name=tool, arguments=arguments))
    if "error" in said:
        return dict(error=said["error"])
    return json.loads(said["result"]["content"][0]["text"])


ask("initialize", dict(protocolVersion="2025-06-18", capabilities={}, clientInfo=dict(name="probe", version="0")))
ask("notifications/initialized", {}, answer=False)
with open(to, "w") as out:
    for file in files:
        name = os.path.basename(file)[:-7]
        opened = call("open", path=os.path.abspath(file), create=False)
        session = (opened.get("session") or {}).get("id")
        if not opened.get("ok") or session is None:
            out.write(json.dumps(dict(document=name, refused=opened)) + "\n")
            continue
        entries, after, why = [], None, None
        while True:
            said = call("elements", session=session, feature=None, limit=1000, model="current", after=after)
            body = said.get("result") or {}
            if "elements" not in body:
                why = said
                break
            entries += body["elements"]
            after = body.get("next")
            if not after:
                break
        out.write(json.dumps(dict(document=name, elements=entries, why=why)) + "\n")
        call("close", session=session)
server.stdin.close()
server.wait(30)
