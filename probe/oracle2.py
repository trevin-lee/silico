# Option C over the oracle's own booleans: how many would warn, and what the check costs.
import sys
sys.path.insert(0, 'probe')
from run2 import booleans, warns
import statistics as st
bs = booleans(sys.argv[1])
w = [b for b in bs if warns(b)]
print('ORACLE booleans', len(bs), 'warned', len(w))
for b in w: print('ORACLE WARN', {k: b[k] for k in ('op', 'faces', 'fuzzy', 'v', 'v0', 'area', 'solids', 'solids0', 'valid', 'said', 'nearest')})
f, a, v, v2, l = (sum(b[k] for b in bs) / 1e3 for k in ('first_us', 'again_us', 'volume_us', 'volume2_us', 'look_us'))
print('ORACLE total ms: boolean %.0f again %.0f volume %.0f its volume %.0f look %.0f' % (f, a, v, v2, l))
r = sorted((b['again_us'] + b['volume2_us']) / b['first_us'] for b in bs)
print('ORACLE check/boolean ratio median %.2f p90 %.2f max %.2f' % (st.median(r), r[int(.9 * len(r))], r[-1]))
near = [b for b in bs if b['seams'] and b['nearest'] < 3 * (b['fuzzy'] + 2e-7)]
print('ORACLE a new corner within 3 reaches of a seam', len(near), 'of', len(bs), 'with seams', sum(1 for b in bs if b['seams']))
big = sorted(bs, key=lambda b: -b['faces'])[:8]
for b in big: print('ORACLE big', {k: round(b[k], 1) for k in ('faces', 'first_us', 'again_us', 'volume_us', 'volume2_us', 'look_us', 'seams', 'pairs')})
