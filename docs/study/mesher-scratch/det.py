import json,sys,collections
f=lambda v:'-' if v is None else str(v)
def load(d): return [json.loads(l) for l in open(d+'/determinism.jsonl')]
A=load(sys.argv[1]); B=load(sys.argv[2]) if len(sys.argv)>2 else []
for name,rows in (('A',A),('B',B)):
    print(name,len(rows))
    g=collections.OrderedDict()
    for r in rows: g.setdefault((r['way']),collections.OrderedDict()).setdefault(r['shape'],collections.defaultdict(list))[r['job']['threads']].append(r)
    for w,sh in g.items():
        one=[];all_=[];none=[];varied=[]
        for s,t in sh.items():
            sha={k:{r.get('sha') if r['outcome']=='meshed' else r['outcome'] for r in v} for k,v in t.items()}
            if len(sha[1])==1: one.append(s)
            if len(set().union(*[sha[k] for k in sha if k]))==1: all_.append(s)
            else: varied.append((s,{k:len(v) for k,v in sha.items()}))
        mesh=sum(r['outcome']=='meshed' for t in sh.values() for v in t.values() for r in v); n=sum(len(v) for t in sh.values() for v in t.values())
        print('  ',w,'| shapes',len(sh),'runs',n,'meshed',mesh,'| same at 1 thread',len(one),'| same at 1,2,4',len(all_),varied)
if B:
    a={(r['way'],r['shape']):r for r in A if r['job']['threads']==1 and r['times']==0}; b={(r['way'],r['shape']):r for r in B if r['job']['threads']==1 and r['times']==0}
    c=collections.OrderedDict()
    for k in a:
        if k in b and a[k]['outcome']==b[k]['outcome']=='meshed': c.setdefault(k[0],[]).append((k[1],a[k]['sha']==b[k]['sha'],a[k]['made']['nodes'],b[k]['made']['nodes']))
    for w,v in c.items(): print(w,'both',len(v),'same across',sum(x[1] for x in v),[x for x in v if not x[1]][:8])
