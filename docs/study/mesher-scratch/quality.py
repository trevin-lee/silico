import json,sys,statistics as st,collections
rows=[json.loads(l) for l in open(sys.argv[1]+'/quality.jsonl')]
f=lambda v:'-' if v is None else f'{v:.3g}' if isinstance(v,float) else str(v)
def base(c):  # all but the Jacobians
    return c['indices'] and not any(c[k] for k in ("torn","crowded","unlisted","stray","repeated","mid_mismatch","orphans","out_of_range","empty_faces")) and c['agreed']==c['sampled'] and abs(c['volume_error'])<.02
V=list(dict.fromkeys(r['variant'] for r in rows))
print('variant|set|shapes|meshed|whole|good|good mended|bad els max|most moved/h|p1 dih med|min dih med|<5deg|<1deg|nodes med|nodes max|s sum|s max|maxdV|midgap')
for v in V:
    for s in ('Silico','NIST'):
        m=[r for r in rows if r['variant']==v and (r['shape'].startswith('nist'))==(s=='NIST')]
        if not m: continue
        c=[(r,r['check']) for r in m if r.get('check')]
        whole=[(r,x) for r,x in c if base(x)]
        good=[1 for r,x in whole if not x['bad_nodes'] and not x['bad_gauss']]
        mend=[1 for r,x in whole if not x['bad_nodes'] or not x['still_bad']]
        med=lambda k: f(st.median([x[k] for _,x in c])) if c else '-'
        print('|'.join(map(f,[v,s,len(m),sum(r['outcome']=='meshed' for r in m),len(whole),len(good),len(mend),max((x['bad_nodes'] for _,x in c),default=None),
          max((x['mend_moved']/r['h'] for r,x in c if x.get('mend_moved')),default=None),med('p1_dihedral'),med('min_dihedral'),sum(x['min_dihedral']<5 for _,x in c),sum(x['min_dihedral']<1 for _,x in c),
          st.median([x['nodes'] for _,x in c]) if c else None,max((x['nodes'] for _,x in c),default=None),round(sum(r['wall'] for r in m)),max(r['wall'] for r in m),max((abs(x['volume_error']) for _,x in c),default=None),max((x['mid_gap'] for _,x in c),default=None)])))
print()
for v in V:
    bad=[r for r in rows if r['variant']==v and (r['outcome']!='meshed' or not r.get('check') or not base(r['check']) or (r['check']['bad_nodes'] and r['check']['still_bad']))]
    print('--',v,len(bad))
    for r in bad:
        c=r.get('check') or {}
        print('  ',r['shape'],r['outcome'],r.get('exit'),round(r['wall'],1),'nodes',(r['made'] or {}).get('nodes'),'bad',c.get('bad_nodes'),'still',c.get('still_bad'),'dV',f(c.get('volume_error')),'empty',c.get('empty_faces'),'unl',c.get('unlisted'),'torn',c.get('torn'),'agree',c.get('agreed'),c.get('sampled'),((r['made'] or {}).get('error') or r.get('check_error') or r.get('stderr') or '')[-110:].replace('\n',' '))
