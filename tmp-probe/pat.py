import sys,re
src=open(sys.argv[1]).read().split("only = ")[0].split("part = ")[0].split("# RUN")[0]
ns={}
exec(src.split("\npart, parts")[0], ns)
root=sys.argv[2]+'/'
for name,edits in ns['EVIL'].items():
    for p,o,n in edits:
        c=open(root+p).read().count(o)
        if c!=1: print(c,name,'|',o[:80].replace('\n','\\n'))
print(len(ns['EVIL']))
