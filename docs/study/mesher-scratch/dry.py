# Runs run.py's experiments with stubs in place of the meshers, to find slips before a runner does.
import sys, types, re, os, tempfile, json, random
names=sys.argv[1:]
src=open('/tmp/silico-mesher/spike/mesher/run.py').read()
out=tempfile.mkdtemp(prefix='dry.', dir='/tmp/mesher-src')
sys.argv=['run.py','/tmp/mesher-src/dl.BOxy','/tmp/mesher-src',out]
head,tail=src.split('failed = []\nstarted = ')
g={'__name__':'dry','__file__':'/tmp/silico-mesher/spike/mesher/run.py'}
exec(compile(head,'run.py','exec'),g)
rows=[json.loads(l) for l in open('/tmp/mesher-src/r1.b61w/ubuntu-24.04/work/silico/silico/results/handover_mesh.jsonl')]
okc=next(r for r in rows if r['outcome']=='meshed')['check']; okc=dict(okc,mended=0,still_bad=0,mend_moved=0.0)
def facts(k): return {'volume':1000.0,'area':600.0,'diag':10.0,'faces':[{'type':1,'area':3.0},{'type':0,'area':5.0},{'type':0,'area':69.115038}],'edges':[{'faces':[1,2],'length':3.0},{'faces':[1,3],'length':3.0}]}
g['facts']=facts
def run(spec,check=True,keep=None,then=None):
    spec=dict(spec); o=random.choice(['meshed']*6+['refused','timeout'])
    m={'error':None if o=='meshed' else 'no','nodes':10000,'tets':5000,'seconds':{'total':1.0,'load':0.1},'about':'x','glue':1,'sides':1}
    r={**spec,'outcome':o,'wall':1.0,'rss_mb':10.0,'exit':0,'made':m if o!='timeout' else None}
    if o=='meshed': r['sha']=random.choice('ab')*20; r['check']=okc
    if spec.get('job',{}).get('pieces') and o=='meshed': r['pieces']={k:0 for k in('pieces','edges','degenerate','doubled','out_of_range','on_degenerate','off_facets','other_middle','other_faces','between_faces','uncovered','edges_without','end_gap','middle_gap','worst_length_error')}; r['sha_edges']='x'
    if then: r['then']={'faces':{1:1.0},'agreed':1,'sampled':2,'corner_gap':.1,'worst_face_area_error':.1} if 'max' in spec.get('job',{}) else {}
    return r
g['run']=run
def kit(*a,**k):
    if a[0]=='trip':
        x={'faces':[1,1],'same_number':1,'found':1,'vertices':[1,1],'vertex_moved':0.0,'same_bytes':True}
        for e in ('.brep','.step','.bin'): open(a[2]+e,'w').close()
        return {'text':x,'step':x,'binary':x}
    return {}
g['kit']=kit; g['fit']=lambda b,s,t:1.0; g['form']=lambda k,v:'x'
for n in names or ['smoke','joint','sizing','failures','determinism','quality','speed']:
    try: 
        import io,contextlib
        b=io.StringIO()
        with contextlib.redirect_stdout(b): g[n]()
        print(n,'ok',len(b.getvalue()))
        if n not in ('x',): print(b.getvalue()[:1500])
    except Exception as e:
        import traceback; print(n,'BROKE'); traceback.print_exc()
