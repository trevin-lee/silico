import re,sys
root=sys.argv[1]
def sub(path, pairs):
    s=open(path).read()
    for a,b in pairs:
        assert s.count(a)==1,(path,a,s.count(a))
        s=s.replace(a,b)
    open(path,'w').write(s)
sub(root+'/CMakeLists.txt',[("          TKDESTEP TKDEIGES TKXSBase\n","          TKDESTEP TKXSBase\n")])
sub(root+'/src/geo/GModelIO_OCC.cpp',[
 ("#include <IGESControl_Reader.hxx>\n#include <IGESControl_Writer.hxx>\n",""),
 ("#if defined(HAVE_OCC_CAF)\n#include <IGESCAFControl_Reader.hxx>\n","#if defined(HAVE_OCC_CAF)\n"),
])
s=open(root+'/src/geo/GModelIO_OCC.cpp').read()
a=s.index('    else if(format == "iges" || split[2] == ".iges" || split[2] == ".igs" ||\n            split[2] == ".IGES" || split[2] == ".IGS") {\n      setTargetUnit')
b=s.index('    else {\n      Msg::Error("Unknown file type',a)
s=s[:a]+s[b:]
a=s.index('    else if(format == "iges" || split[2] == ".iges" || split[2] == ".igs" ||\n            split[2] == ".IGES" || split[2] == ".IGS") {\n      IGESControl_Writer')
b=s.index('    else {\n      Msg::Error("Unknown format to export',a)
s=s[:a]+s[b:]
open(root+'/src/geo/GModelIO_OCC.cpp','w').write(s)
