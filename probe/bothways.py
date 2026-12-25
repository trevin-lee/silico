# The other half of item 4: what FreeCAD's own features give for the ordinary designs Silico builds right.
import os
src = open('probe/nothing.py').read(); cut = src.index("near = go('as drawn, as swept now'"); exec(compile(src[:cut], 'probe/nothing.py', 'exec'))
outs = go('both ways', [old('as drawn', n) for n in names], told=False, quiet=True); good = [o for o in outs if o['is'] == 'right' and o['change'] > 2e-9 * o['whole']]
fc = freecad(good, 'right in Silico'); t = C(theirs(o, fc) for o in good); say('BOTH WAYS', len(outs), 'right in Silico', len(good), dict(t))
bad = [o for o in good if not theirs(o, fc).startswith('right')]
say('BOTH WAYS wrong in FreeCAD', len(bad), 'by corners', C(o['corner'] for o in bad), 'by part', C(o['name'][len('old-asdrawn-'):].split('_')[0] for o in bad).most_common(), 'by tool', C(o['note']['fam'] for o in bad).most_common(12))
for o in bad: say('BOTH ROW', o['name'][len('old-asdrawn-'):], theirs(o, fc), 'by hand %.6g of %.6g' % (o['change'], o['whole']), json.dumps(fc.get(o['name'], {}).get('got')))
several = [o for o in good if 'several' in theirs(o, fc) or ('solids' in theirs(o, fc))]; say('BOTH WAYS in several solids or none', len(several), [o['name'] for o in several[:10]]); say('BOTHWAYSDONE')
