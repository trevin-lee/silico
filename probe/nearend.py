# Every turned or full-corner set of the count again, swept from the near end as main does, to set beside the count's own rows (swept as FreeCAD does).
import re
src = open('probe/nothing.py').read(); at = lambda s: src.index(s); exec(compile(src[:at("near = go('as drawn, as swept now'")], 'probe/nothing.py', 'exec'))
go_ = go
def go(label, items, *a, **k): return go_(label + ', as swept now', items, 1e-6, False, False, True)
def finish(label, outs): say('NEAR SET', label, len(outs), dict(C(o['is'] for o in outs)), '%.0f s in' % (time.time() - START)); tidy(outs)
def tells(*a, **k): pass
section = lambda a, b: re.sub(r'(?m)^(assert|.*TOOL SURFACE|    s = \[o for o in outs if o\[.note.\]\[.square.\]\]; bad|    say\(.SQUARES ROUND|    for angle in sorted).*\n', '', src[at(a):at(b)])
parts = {k: p for k, p in PARTS.items() if k not in ('ball', 'cylinder', 'cone')}; parts = {'small': parts['small']} if SMOKE else parts; every = []
WHAT = os.environ.get('NEAR', 'full rest')
if 'full' in WHAT: exec(compile(section("for by, angle in (('full', 0)", 'W1 = json.load'), 'corners in full', 'exec')); say('NEAR FULL DONE')
if 'rest' not in WHAT: raise SystemExit(0)
exec(compile(section("for by in ('tool', 'part'): outs = go('ordinary, %s turned'", "for by, angle in (('full', 0)"), 'ordinary turned', 'exec')); say('NEAR TURNED DONE')
for by in ('exact', 'part', 'tool'):
    items = []
    for k, part in parts.items():
        whole = whole_of(part)
        for tool, raw in natural.tools(part).items():
            if not SQUARE.match(tool) and not tool.startswith(('wedge', 'gusset')) or SMOKE and tool not in ('tab-rim', 'rib90-left-wide', 'wedge-wide'): continue
            for angle in (37.7,) if SMOKE else (37.7, 7.5, 15, 30, 45, 60, 90, 135, 180, 217.3): items += [ordinary('sq-%s-%s-%s-%s-%s-%s' % (by, k, tool, kind, z.replace(' ', ''), angle), part, tool, raw, kind, z, 6, by, angle, whole) for kind, z in TWO + ONE[2:]]
    outs = go('squares and wedges, ' + by, items); finish('squares and wedges, ' + by, outs)
say('NEARENDDONE')
