import sys
root=sys.argv[1]
eol={}
def rd(path):
    s=open(path,newline='').read()
    eol[path]='\r\n' if '\r\n' in s else '\n'
    if eol[path]=='\r\n': assert s.count('\n')==s.count('\r\n'),path
    return s.replace('\r\n','\n')
def wr(path,s):
    open(path,'w',newline='').write(s.replace('\n',eol[path]))
def cut(path, start, end, new=''):
    s=rd(path)
    a=s.index(start); b=s.index(end,a)
    s=s[:a]+new+s[b:]
    wr(path,s)
def sub(path, pairs):
    s=rd(path)
    for a,b in pairs:
        assert s.count(a)==1,(path,a,s.count(a))
        s=s.replace(a,b)
    wr(path,s)
c=root+'/CMakeLists.txt'
sub(c,[
 ("    find_package(OpenCascade NAMES OpenCASCADE opencascade REQUIRED CMAKE_FIND_ROOT_PATH_BOTH)\n",
  "    # Silico's OCCT carries no CMake package: its headers and libraries are given.\n    set(OpenCASCADE_MAJOR_VERSION 7)\n    set(OpenCASCADE_MINOR_VERSION 9)\n    set(OpenCASCADE_BUILD_SHARED_LIBS ON)\n    link_directories(${OpenCASCADE_LIBRARY_DIR})\n"),
 ("list(APPEND OCC_LIBRARIES TKDEIGES TKDESTEP TKDESTL)","list(APPEND OCC_LIBRARIES TKDESTEP)"),
 ("    get_target_property(occ_include_dir TKernel INTERFACE_INCLUDE_DIRECTORIES)\n",""),
])
g=root+'/libsrc/occ/occgeom.cpp'
sub(g,[("#include <IGESCAFControl_Reader.hxx>\n#include <IGESControl_Writer.hxx>\n",""),("#include <StlAPI_Writer.hxx>\n","")])
cut(g,"   /* Special IGES File load function including the ability","   // Philippose - 29/01/2009\n   /* Special STEP File load")
cut(g,'    if (ext == ".igs")','    else if (ext == ".stp")')
sub(g,[('    else if (ext == ".stp")\n      {\n          step_utils::WriteSTEP','    if (ext == ".stp")\n      {\n          step_utils::WriteSTEP')])
cut(g,'    else if (ext == ".stl")','    throw NgException ("Unknown target format')
sub(root+'/libsrc/occ/occgeom.hpp',[("  DLL_HEADER OCCGeometry * LoadOCC_IGES (const filesystem::path & filename);\n","")])
sub(root+'/libsrc/occ/python_occ.cpp',[('                    else if(EndsWith(filename, ".iges"))\n                      geo.reset(LoadOCC_IGES(filename));\n','')])
cut(root+'/nglib/nglib_occ.cpp','   // Loads geometry from IGES File','   // Loads geometry from BREP File')
h=rd(root+'/nglib/nglib_occ.h')
i=h.index('Ng_OCC_Load_IGES')
j=h.rindex('\n',0,i)+1
k=h.index(';',i)+2
wr(root+'/nglib/nglib_occ.h',h[:j]+h[k:])
