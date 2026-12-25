# The other half of item 4: what FreeCAD's own features give for the ordinary designs Silico builds right.
import os
src = open('probe/nothing.py').read(); cut = src.index("near = go('as drawn, as swept now'"); exec(compile(src[:cut], 'probe/nothing.py', 'exec'))
outs = go('both ways', [old('as drawn', n) for n in names], told=False, quiet=True); good = [o for o in outs if o['is'] == 'right' and o['change'] > 2e-9 * o['whole']]
fc = freecad(good, 'right in Silico'); t = C(theirs(o, fc) for o in good); say('BOTH WAYS', len(outs), 'right in Silico', len(good), dict(t))
bad = [o for o in good if not theirs(o, fc).startswith('right')]
say('BOTH WAYS wrong in FreeCAD', len(bad), 'by corners', C(o['corner'] for o in bad), 'by part', C(o['name'][len('old-asdrawn-'):].split('_')[0] for o in bad).most_common(), 'by tool', C(o['note']['fam'] for o in bad).most_common(12))
for o in bad: say('BOTH ROW', o['name'][len('old-asdrawn-'):], theirs(o, fc), 'by hand %.6g of %.6g' % (o['change'], o['whole']), json.dumps(fc.get(o['name'], {}).get('got')))
several = [o for o in good if 'several' in theirs(o, fc) or ('solids' in theirs(o, fc))]; say('BOTH WAYS in several solids or none', len(several), [o['name'] for o in several[:10]]); say('BOTHWAYSDONE')
# Square features and wedges with full corners that Silico refuses, though the right answer isn't in pieces: FreeCAD's own feature on each.
parts = {k: p for k, p in PARTS.items() if k not in ('ball', 'cylinder', 'cone')}; parts = {'small': parts['small']} if SMOKE else parts
for by in ('exact', 'part'):
    items = []
    for k, part in parts.items():
        whole = whole_of(part)
        for tool, raw in natural.tools(part).items():
            if not SQUARE.match(tool) and not tool.startswith(('wedge', 'gusset')) or SMOKE and tool not in ('tab-rim', 'rib90-left-wide', 'wedge-wide'): continue
            for angle in (37.7,) if SMOKE else (37.7, 7.5, 15, 30, 45, 60, 90, 135, 180, 217.3): items += [ordinary('sq-%s-%s-%s-%s-%s-%s' % (by, k, tool, kind, z.replace(' ', ''), angle), part, tool, raw, kind, z, 6, by, angle, whole) for kind, z in TWO + ONE[2:]]
    outs = go('refused squares, ' + by, items, told=False, quiet=True)
    x = [o for o in outs if o['is'] == 'refused' and o['change'] > 1.002e-6 * o['whole'] and not (o['said'] == 'in several pieces' and abs(o['got'] - o['change']) <= max(2e-6 * o['whole'], 1e-3 * o['change']))]; fc = freecad(x, 'refused squares, ' + by)
    say('REFUSED SQUARES', by, len(outs), 'refused though not rightly in pieces', len(x), sorted(((a, n) for a, n in C((o['said'], theirs(o, fc)) for o in x).items()), key=lambda y: -y[1])); say('REFUSED SQUARES right in FreeCAD', by, [o['name'] for o in x if theirs(o, fc) == 'right'][:400]); tidy(outs)
say('SQUARESDONE')
