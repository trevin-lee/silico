// A temporary spike (docs/ports/assembly.md): OndselSolver, built with Silico's recipe, on
// mechanisms worked by hand. Built as FreeCAD 1.1.3's AssemblyObject.cpp builds its solver
// assembly: a marker on the assembly and a fixed joint for each grounded part, a marker on
// each part for each joint, runPreDrag to solve, and updateMbDFrom... and runDragStep to
// drag.
//
//   spike list | spike CASE | spike random SEED | spike bench | spike asmt DIR
//
// Each case writes its poses in hex on stdout, everything the solver prints discarded. It ends itself after 20 seconds and says what the solver last logged.

#include <algorithm>
#include <chrono>
#include <cmath>
#include <csignal>
#include <cstdarg>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <functional>
#include <iostream>
#include <map>
#include <memory>
#include <streambuf>
#include <string>
#include <unistd.h>
#include <vector>

#include "ASMTAngleJoint.h"
#include "ASMTAssembly.h"
#include "ASMTCylSphJoint.h"
#include "ASMTCylindricalJoint.h"
#include "ASMTFixedJoint.h"
#include "ASMTGearJoint.h"
#include "ASMTLineInPlaneJoint.h"
#include "ASMTMarker.h"
#include "ASMTParallelAxesJoint.h"
#include "ASMTPart.h"
#include "ASMTPerpendicularJoint.h"
#include "ASMTPlanarJoint.h"
#include "ASMTPointInPlaneJoint.h"
#include "ASMTPrincipalMassMarker.h"
#include "ASMTRackPinionJoint.h"
#include "ASMTRevCylJoint.h"
#include "ASMTRevoluteJoint.h"
#include "ASMTRotationLimit.h"
#include "ASMTRotationalMotion.h"
#include "ASMTScrewJoint.h"
#include "ASMTSimulationParameters.h"
#include "ASMTSphSphJoint.h"
#include "ASMTSphericalJoint.h"
#include "ASMTTranslationLimit.h"
#include "ASMTTranslationalJoint.h"
#include "CREATE.h"
#include "Constraint.h"
#include "ExternalSystem.h"
#include "Joint.h"
#include "System.h"

using namespace MbD;

// --- output -------------------------------------------------------------------------------

static FILE* out = nullptr;
static void say(const char* f, ...) __attribute__((format(printf, 1, 2)));
static void say(const char* f, ...) {
    va_list a;
    va_start(a, f);
    vfprintf(out, f, a);
    va_end(a);
}

// The solver's own printing, counted and its last lines kept, never shown.
struct Sink : std::streambuf {
    std::string line, last[4];
    long lines = 0, redundantChecks = 0, assembling = 0;
    int overflow(int c) override {
        if (c == '\n') {
            if (line.find("redundant constraints") != std::string::npos) redundantChecks++;
            if (line.find("Assembling") != std::string::npos) assembling++;
            for (int i = 3; i > 0; i--) last[i] = last[i - 1];
            last[0] = line;
            line.clear();
            lines++;
        }
        else if (c != EOF && line.size() < 200) {
            line.push_back(char(c));
        }
        return c == EOF ? 0 : c;
    }
};
static Sink sink;

static void onAlarm(int) {
    // Not async-signal-safe, but the process is ending and this is a spike.
    fprintf(out, "HANG after 20 s\n");
    fflush(out);
    fprintf(stderr, "%ld lines logged, %ld redundancy checks, last \"%s\", \"%s\", \"%s\"\n",
            sink.lines, sink.redundantChecks, sink.last[0].c_str(), sink.last[1].c_str(),
            sink.last[2].c_str());
    _exit(124);
}

// --- vectors ------------------------------------------------------------------------------

struct V { double x = 0, y = 0, z = 0; };
static V operator+(V a, V b) { return {a.x + b.x, a.y + b.y, a.z + b.z}; }
static V operator-(V a, V b) { return {a.x - b.x, a.y - b.y, a.z - b.z}; }
static V operator*(double s, V a) { return {s * a.x, s * a.y, s * a.z}; }
static double dot(V a, V b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
static V cross(V a, V b) { return {a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x}; }
static double norm(V a) { return std::sqrt(dot(a, a)); }

struct M {
    double m[3][3] = {{1, 0, 0}, {0, 1, 0}, {0, 0, 1}};
    V col(int j) const { return {m[0][j], m[1][j], m[2][j]}; }
};
static M operator*(const M& a, const M& b) {
    M r;
    for (int i = 0; i < 3; i++)
        for (int j = 0; j < 3; j++)
            r.m[i][j] = a.m[i][0] * b.m[0][j] + a.m[i][1] * b.m[1][j] + a.m[i][2] * b.m[2][j];
    return r;
}
static V operator*(const M& a, V v) {
    return {a.m[0][0] * v.x + a.m[0][1] * v.y + a.m[0][2] * v.z,
            a.m[1][0] * v.x + a.m[1][1] * v.y + a.m[1][2] * v.z,
            a.m[2][0] * v.x + a.m[2][1] * v.y + a.m[2][2] * v.z};
}
static M transpose(const M& a) {
    M r;
    for (int i = 0; i < 3; i++)
        for (int j = 0; j < 3; j++) r.m[i][j] = a.m[j][i];
    return r;
}
static M columns(V x, V y, V z) {
    M r;
    r.m[0][0] = x.x; r.m[1][0] = x.y; r.m[2][0] = x.z;
    r.m[0][1] = y.x; r.m[1][1] = y.y; r.m[2][1] = y.z;
    r.m[0][2] = z.x; r.m[1][2] = z.y; r.m[2][2] = z.z;
    return r;
}
static const double PI = 3.14159265358979323846;
static M rot(int axis, double degrees) {
    double c = std::cos(degrees * PI / 180), s = std::sin(degrees * PI / 180);
    if (axis == 0) return columns({1, 0, 0}, {0, c, s}, {0, -s, c});
    if (axis == 1) return columns({c, 0, -s}, {0, 1, 0}, {s, 0, c});
    return columns({c, s, 0}, {-s, c, 0}, {0, 0, 1});
}
struct F { V p; M r; };
static F operator*(const F& a, const F& b) { return {a.p + a.r * b.p, a.r * b.r}; }
static F inverse(const F& a) { M t = transpose(a.r); return {-1.0 * (t * a.p), t}; }

// --- an assembly, as FreeCAD builds it ------------------------------------------------------

enum Kind { FIXED, REVOLUTE, CYLINDRICAL, SLIDER, BALL, PARALLEL, PERPENDICULAR, ANGLE, PLANAR,
            LINE_IN_PLANE, POINT_IN_PLANE, SPH_SPH, CYL_SPH, REV_CYL, GEAR, RACK, SCREW };
static const char* kindName[] = {"fixed", "revolute", "cylindrical", "slider", "ball", "parallel",
    "perpendicular", "angle", "planar", "line-in-plane", "point-in-plane", "sph-sph", "cyl-sph",
    "rev-cyl", "gear", "rack", "screw"};

struct JointRec { std::string name; Kind kind; std::string a, b; F ma, mb; double d1, d2; };

struct Asm {
    std::shared_ptr<ASMTAssembly> asmt;
    std::map<std::string, std::shared_ptr<ASMTPart>> parts;
    std::map<std::string, F> start;
    std::map<std::string, F> grounded;
    std::vector<JointRec> joints;
    std::vector<std::function<void(Asm&)>> extras;  // limits, for a rebuild

    Asm() {
        asmt = CREATE<ASMTAssembly>::With();
        asmt->setName("OndselAssembly");
    }
    template <typename T>
    static void place(T& item, const F& f) {
        item->setPosition3D(f.p.x, f.p.y, f.p.z);
        item->setRotationMatrix(f.r.m[0][0], f.r.m[0][1], f.r.m[0][2], f.r.m[1][0], f.r.m[1][1],
                                f.r.m[1][2], f.r.m[2][0], f.r.m[2][1], f.r.m[2][2]);
    }
    void part(const std::string& name, F f) {
        auto p = CREATE<ASMTPart>::With();
        p->setName(name);
        auto mass = CREATE<ASMTPrincipalMassMarker>::With();
        mass->setMass(1.0);
        mass->setDensity(1.0);
        mass->setMomentOfInertias(1.0, 1.0, 1.0);
        p->setPrincipalMassMarker(mass);
        place(p, f);
        asmt->addPart(p);
        parts[name] = p;
        start[name] = f;
    }
    static std::shared_ptr<ASMTMarker> marker(const std::string& name, const F& f) {
        auto m = CREATE<ASMTMarker>::With();
        m->setName(name);
        place(m, f);
        return m;
    }
    void ground(const std::string& name, F f = {}) {
        part(name, f);
        grounded[name] = f;
        asmt->addMarker(marker("marker-" + name, f));
        parts[name]->addMarker(marker("FixingMarker", {}));
        auto j = CREATE<ASMTFixedJoint>::With();
        j->setName(name);
        j->setMarkerI("/OndselAssembly/marker-" + name);
        j->setMarkerJ("/OndselAssembly/" + name + "/FixingMarker");
        asmt->addJoint(j);
    }
    std::string side(const std::string& joint, const std::string& part, const F& f, const char* s) {
        std::string m = joint + s;
        parts.at(part)->addMarker(marker(m, f));
        return "/OndselAssembly/" + part + "/" + m;
    }
    void joint(const std::string& name, Kind k, const std::string& a, F ma, const std::string& b,
               F mb, double d1 = 0, double d2 = 0) {
        std::shared_ptr<ASMTJoint> j;
        switch (k) {
            case FIXED: j = CREATE<ASMTFixedJoint>::With(); break;
            case REVOLUTE: j = CREATE<ASMTRevoluteJoint>::With(); break;
            case CYLINDRICAL: j = CREATE<ASMTCylindricalJoint>::With(); break;
            case SLIDER: j = CREATE<ASMTTranslationalJoint>::With(); break;
            case BALL: j = CREATE<ASMTSphericalJoint>::With(); break;
            case PARALLEL: j = CREATE<ASMTParallelAxesJoint>::With(); break;
            case PERPENDICULAR: j = CREATE<ASMTPerpendicularJoint>::With(); break;
            case ANGLE: { auto t = CREATE<ASMTAngleJoint>::With(); t->theIzJz = d1; j = t; break; }
            case PLANAR: { auto t = CREATE<ASMTPlanarJoint>::With(); t->offset = d1; j = t; break; }
            case LINE_IN_PLANE: { auto t = CREATE<ASMTLineInPlaneJoint>::With(); t->offset = d1; j = t; break; }
            case POINT_IN_PLANE: { auto t = CREATE<ASMTPointInPlaneJoint>::With(); t->offset = d1; j = t; break; }
            case SPH_SPH: { auto t = CREATE<ASMTSphSphJoint>::With(); t->distanceIJ = d1; j = t; break; }
            case CYL_SPH: { auto t = CREATE<ASMTCylSphJoint>::With(); t->distanceIJ = d1; j = t; break; }
            case REV_CYL: { auto t = CREATE<ASMTRevCylJoint>::With(); t->distanceIJ = d1; j = t; break; }
            case GEAR: { auto t = CREATE<ASMTGearJoint>::With(); t->radiusI = d1; t->radiusJ = d2; j = t; break; }
            case RACK: { auto t = CREATE<ASMTRackPinionJoint>::With(); t->pitchRadius = d1; j = t; break; }
            case SCREW: { auto t = CREATE<ASMTScrewJoint>::With(); t->pitch = d1; j = t; break; }
        }
        j->setName(name);
        j->setMarkerI(side(name, a, ma, "-I"));
        j->setMarkerJ(side(name, b, mb, "-J"));
        asmt->addJoint(j);
        joints.push_back({name, k, a, b, ma, mb, d1, d2});
    }
    template <typename T>
    void limit(const std::string& joint, const std::string& type, const std::string& value) {
        for (auto& r : joints) {
            if (r.name != joint) continue;
            auto l = T::With();
            l->setName(joint + (type == "=<" ? "-LimitMax" : "-LimitMin"));
            l->setMarkerI("/OndselAssembly/" + r.a + "/" + joint + "-I");
            l->setMarkerJ("/OndselAssembly/" + r.b + "/" + joint + "-J");
            l->settype(type);
            l->setlimit(value);
            l->settol("1.0e-9");
            asmt->addLimit(l);
        }
    }

    F pose(const std::string& name) const {
        auto& p = parts.at(name);
        F f;
        f.p = {p->position3D->at(0), p->position3D->at(1), p->position3D->at(2)};
        for (int i = 0; i < 3; i++)
            for (int j = 0; j < 3; j++) f.r.m[i][j] = p->rotationMatrix->at(i)->at(j);
        return f;
    }

    // How far each joint is from holding, worked from the poses alone: a length in mm and an
    // angle's sine or cosine.
    void residual(const JointRec& j, double& len, double& ang) const {
        F i = pose(j.a) * j.ma, k = pose(j.b) * j.mb;
        V d = i.p - k.p;
        V zi = i.r.col(2), zk = k.r.col(2);
        double across = norm(d - dot(d, zk) * zk), parallel = norm(cross(zi, zk));
        double turned = 0;
        for (int c = 0; c < 3; c++) turned = std::max(turned, norm(i.r.col(c) - k.r.col(c)));
        len = 0;
        ang = 0;
        switch (j.kind) {
            case FIXED: len = norm(d); ang = turned; break;
            case REVOLUTE: len = norm(d); ang = parallel; break;
            case CYLINDRICAL: len = across; ang = parallel; break;
            case SLIDER: len = across; ang = turned; break;
            case BALL: len = norm(d); break;
            case PARALLEL: ang = parallel; break;
            case PERPENDICULAR: ang = std::abs(dot(zi, zk)); break;
            case ANGLE: ang = std::abs(dot(zi, zk) - std::cos(j.d1)); break;
            case PLANAR: len = std::abs(std::abs(dot(d, zk)) - j.d1); ang = parallel; break;
            case LINE_IN_PLANE: len = std::abs(std::abs(dot(d, zk)) - j.d1); ang = std::abs(dot(zi, zk)); break;
            case POINT_IN_PLANE: len = std::abs(std::abs(dot(d, zk)) - j.d1); break;
            case SPH_SPH: len = std::abs(norm(d) - j.d1); break;
            case CYL_SPH: len = std::abs(norm(d - dot(d, zi) * zi) - j.d1); break;
            case REV_CYL: len = std::abs(norm(d - dot(d, zi) * zi) - j.d1); ang = parallel; break;
            case GEAR: case RACK: case SCREW: break;  // judged by each case
        }
    }
    void worst(double& len, double& ang) const {
        len = ang = 0;
        for (auto& j : joints) {
            double l, a;
            residual(j, l, a);
            if (!(l <= len)) len = l;
            if (!(a <= ang)) ang = a;
        }
        // A grounded part that moved is as wrong as a joint that doesn't hold.
        for (auto& [name, f] : grounded) {
            F g = pose(name);
            double l = norm(g.p - f.p), a = 0;
            for (int c = 0; c < 3; c++) a = std::max(a, norm(g.r.col(c) - f.r.col(c)));
            if (!(l <= len)) len = l;
            if (!(a <= ang)) ang = a;
        }
    }

    // Each joint's constraints, how many the solver dropped as redundant, and what's left
    // free: 6 for each part, less each constraint kept.
    int freedom(bool print) const {
        if (!asmt->mbdSystem) return -1;
        int dof = 6 * int(parts.size());
        asmt->mbdSystem->jointsMotionsDo([&](std::shared_ptr<Joint> jt) {
            int all = 0, dropped = 0;
            std::string specs;
            jt->constraintsDo([&](std::shared_ptr<Constraint> c) {
                all++;
                if (c->isRedundant()) { dropped++; specs += " " + c->constraintSpec(); }
            });
            dof -= all - dropped;
            if (print && dropped)
                say("  dropped %s: %d of %d%s\n", jt->name.c_str(), dropped, all, specs.c_str());
        });
        return dof;
    }

    std::string solve() {
        try {
            // SPIKE_KINEMATIC: the solver's own one-shot solve, which FreeCAD used until
            // f67b854aad.
            if (getenv("SPIKE_KINEMATIC")) asmt->solve();
            else asmt->runPreDrag();
            return "ok";
        }
        catch (const std::exception& e) { return std::string("threw: ") + e.what(); }
        catch (...) { return "threw something else"; }
    }
    std::string drag(const std::string& name, const F& f, bool turn = true) {
        auto& p = parts.at(name);
        try {
            p->updateMbDFromPosition3D(f.p.x, f.p.y, f.p.z);
            if (turn)
                p->updateMbDFromRotationMatrix(f.r.m[0][0], f.r.m[0][1], f.r.m[0][2], f.r.m[1][0],
                                               f.r.m[1][1], f.r.m[1][2], f.r.m[2][0], f.r.m[2][1],
                                               f.r.m[2][2]);
            auto v = std::make_shared<std::vector<std::shared_ptr<ASMTPart>>>();
            v->push_back(p);
            asmt->runDragStep(v);
            return "ok";
        }
        catch (const std::exception& e) { return std::string("threw: ") + e.what(); }
        catch (...) { return "threw something else"; }
    }

    void print(const std::string& name) const {
        F f = pose(name);
        say("  part %s p %.15g %.15g %.15g z %.12g %.12g %.12g x %.12g %.12g %.12g\n", name.c_str(),
            f.p.x, f.p.y, f.p.z, f.r.m[0][2], f.r.m[1][2], f.r.m[2][2], f.r.m[0][0], f.r.m[1][0],
            f.r.m[2][0]);
        say("  hex %s %a %a %a", name.c_str(), f.p.x, f.p.y, f.p.z);
        for (int i = 0; i < 3; i++)
            for (int j = 0; j < 3; j++) say(" %a", f.r.m[i][j]);
        say("\n");
    }
    void report(const std::string& status) const {
        double l, a;
        worst(l, a);
        say("  status %s\n  residual %.3g mm %.3g\n  dof %d\n", status.c_str(), l, a, freedom(true));
        for (auto& j : joints) {
            double jl, ja;
            residual(j, jl, ja);
            if (!(jl < 1e-6 && ja < 1e-6))
                say("  unmet %s (%s) %.6g mm %.6g\n", j.name.c_str(), kindName[j.kind], jl, ja);
        }
        for (auto& [name, p] : parts)
            if (!grounded.count(name)) print(name);
    }

    // The same assembly again, its parts at `poses`.
    Asm again(const std::map<std::string, F>& poses) const {
        Asm b;
        for (auto& [name, p] : parts) {
            if (grounded.count(name)) b.ground(name, grounded.at(name));
            else b.part(name, poses.at(name));
        }
        for (auto& j : joints) b.joint(j.name, j.kind, j.a, j.ma, j.b, j.mb, j.d1, j.d2);
        return b;
    }
};

static double farthest(const Asm& a, const Asm& b) {
    double m = 0;
    for (auto& [name, p] : a.parts) {
        F f = a.pose(name), g = b.pose(name);
        m = std::max(m, norm(f.p - g.p));
        for (int c = 0; c < 3; c++) m = std::max(m, norm(f.r.col(c) - g.r.col(c)));
    }
    return m;
}

// Solves, reports, then solves again from what it found, and from that rounded as a file
// would hold it (a length to 1e-6 mm, a direction to 1e-9).
static void solveCase(Asm& a) {
    std::string s = a.solve();
    a.report(s);
    if (s != "ok") return;
    std::map<std::string, F> found, rounded;
    for (auto& [name, p] : a.parts) {
        F f = a.pose(name);
        found[name] = f;
        auto to = [](double v, double g) { return std::round(v / g) * g; };
        f.p = {to(f.p.x, 1e-6), to(f.p.y, 1e-6), to(f.p.z, 1e-6)};
        for (auto& row : f.r.m)
            for (double& v : row) v = to(v, 1e-9);
        rounded[name] = f;
    }
    Asm b = a.again(found), c = a.again(rounded);
    std::string sb = b.solve(), sc = c.solve();
    double db = farthest(a, b), dc = farthest(a, c);
    say("  again %s moved %.3g; rounded %s moved %.3g\n", sb.c_str(), db, sc.c_str(), dc);
}

// --- the cases ------------------------------------------------------------------------------

static const M RAIL = columns({0, 1, 0}, {0, 0, 1}, {1, 0, 0});  // z along the world's x

static Asm fourbar(double a, double b, double c, double d, double crank, double wrong) {
    // A = (0,0), D = (d,0), B on the crank, C where the coupler and rocker meet, above AD.
    double t = crank * PI / 180;
    V B{a * std::cos(t), a * std::sin(t), 0}, D{d, 0, 0};
    V e = D - B;
    double l = norm(e), x = (l * l + b * b - c * c) / (2 * l), h = std::sqrt(b * b - x * x);
    V u = (1 / l) * e, n{-u.y, u.x, 0};
    V C = B + x * u + h * n;
    auto along = [](V from, V to) {
        V u = (1 / norm(to - from)) * (to - from);
        return columns(u, {-u.y, u.x, 0}, {0, 0, 1});
    };
    Asm m;
    m.ground("ground");
    M tilt = rot(0, 3 * wrong) * rot(2, 2 * wrong);
    m.part("crank", {V{wrong, -wrong, wrong / 2}, tilt * along({}, B)});
    m.part("coupler", {B + V{-wrong, wrong, wrong}, along(B, C) * tilt});
    m.part("rocker", {D + V{wrong, wrong, -wrong}, tilt * along(D, C)});
    m.joint("A", REVOLUTE, "ground", {}, "crank", {});
    m.joint("B", REVOLUTE, "crank", {{a, 0, 0}, {}}, "coupler", {});
    m.joint("C", REVOLUTE, "coupler", {{b, 0, 0}, {}}, "rocker", {{c, 0, 0}, {}});
    m.joint("D", REVOLUTE, "rocker", {}, "ground", {D, {}});
    return m;
}

// Turns the crank through a whole turn, a step at a time, as FreeCAD drags a hinged part: its
// placement turned about the hinge.
static void turnCrank(Asm& m, double step, int steps, double from) {
    for (int i = 1; i <= steps; i++) {
        double angle = from + step * i;
        std::string s = m.drag("crank", {{0, 0, 0}, rot(2, angle)});
        double l, a;
        m.worst(l, a);
        F k = m.pose("crank"), r = m.pose("rocker") * F{{80, 0, 0}, {}}, c = m.pose("coupler");
        say("  step %g %s crank %.12g %.12g C %.12g %.12g B %.12g %.12g residual %.3g %.3g\n", angle,
            s.c_str(), k.r.m[0][0], k.r.m[1][0], r.p.x, r.p.y, c.p.x, c.p.y, l, a);
    }
    m.print("crank");
    m.print("coupler");
    m.print("rocker");
}

static Asm chain(int n) {
    Asm m;
    m.ground("ground");
    auto name = [](int i) { char b[16]; snprintf(b, sizeof b, "link%04d", i); return std::string(b); };
    for (int i = 0; i < n; i++) m.part(name(i), {{10.0 * i, 0, 0}, {}});
    for (int i = 0; i < n; i++) {
        char j[16];
        snprintf(j, sizeof j, "J%04d", i);
        if (i == 0) m.joint(j, REVOLUTE, "ground", {}, name(0), {});
        else m.joint(j, REVOLUTE, name(i - 1), {{10, 0, 0}, {}}, name(i), {});
    }
    return m;
}

static std::vector<std::pair<std::string, std::function<void()>>> cases() {
    std::vector<std::pair<std::string, std::function<void()>>> c;
    auto add = [&](const char* n, std::function<void()> f) { c.emplace_back(n, f); };

    // A hinge: by hand, the arm's pin at the pivot and its axis along z; one freedom.
    add("hinge", [] {
        Asm m;
        m.ground("ground");
        m.part("arm", {{3, -2, 5}, rot(2, 30) * rot(0, 10)});
        m.joint("pin", REVOLUTE, "ground", {}, "arm", {});
        solveCase(m);
    });
    // The arm's own origin 50 mm from the pin, turned a degree at a time to 90: at (0, 50, 0).
    add("hinge-drag", [] {
        Asm m;
        m.ground("ground");
        m.part("arm", {{50, 0, 0}, {}});
        m.joint("pin", REVOLUTE, "ground", {}, "arm", {{-50, 0, 0}, {}});
        say("  solve %s\n", m.solve().c_str());
        for (int i = 1; i <= 90; i++) {
            M r = rot(2, i);
            std::string s = m.drag("arm", {r * V{50, 0, 0}, r});
            if (s != "ok") say("  step %d %s\n", i, s.c_str());
        }
        m.report("dragged");
    });
    // The cursor off the arm's circle, 80 mm out, the arm not turned by the caller: the arm's
    // origin should follow at 50 mm toward it.
    add("hinge-drag-free", [] {
        Asm m;
        m.ground("ground");
        m.part("arm", {{50, 0, 0}, {}});
        m.joint("pin", REVOLUTE, "ground", {}, "arm", {{-50, 0, 0}, {}});
        say("  solve %s\n", m.solve().c_str());
        for (int i = 5; i <= 90; i += 5) {
            std::string s = m.drag("arm", {rot(2, i) * V{80, 0, 0}, {}}, false);
            F f = m.pose("arm");
            say("  step %d %s angle %.9g radius %.12g\n", i, s.c_str(),
                std::atan2(f.p.y, f.p.x) * 180 / PI, norm(f.p));
        }
        m.report("dragged");
    });
    // One step of 170 degrees, past which way round is nearest.
    add("hinge-drag-jump", [] {
        Asm m;
        m.ground("ground");
        m.part("arm", {{50, 0, 0}, {}});
        m.joint("pin", REVOLUTE, "ground", {}, "arm", {{-50, 0, 0}, {}});
        say("  solve %s\n", m.solve().c_str());
        M r = rot(2, 170);
        say("  drag %s\n", m.drag("arm", {r * V{50, 0, 0}, r}).c_str());
        m.report("dragged");
    });
    // The arm's axis starts 170 degrees over: a hinge holds with its axes opposite too.
    add("hinge-backwards", [] {
        Asm m;
        m.ground("ground");
        m.part("arm", {{1, 2, 3}, rot(0, 170)});
        m.joint("pin", REVOLUTE, "ground", {}, "arm", {});
        solveCase(m);
    });
    // A slider along x: by hand (10, 0, 0), not turned; one freedom.
    auto slider = [](double x) {
        Asm m;
        m.ground("rail");
        m.part("block", {{x, 4, 3}, rot(2, 20)});
        m.joint("slide", SLIDER, "rail", {{}, RAIL}, "block", {{}, RAIL});
        return m;
    };
    add("slider", [slider] { Asm m = slider(10); solveCase(m); });
    // The same limited to 5 mm: a limit that held would put it at 5.
    add("slider-limit-solve", [slider] {
        Asm m = slider(10);
        m.limit<ASMTTranslationLimit>("slide", "=<", "5.000000");
        m.report(m.solve());
    });
    // Dragged to 20, then to -20, with limits at 5 and -5, in one step and in steps of 1.
    for (int step : {20, 1}) {
        c.emplace_back("slider-limit-drag-" + std::to_string(step), [slider, step] {
            Asm m = slider(0);
            m.limit<ASMTTranslationLimit>("slide", "=<", "5.000000");
            m.limit<ASMTTranslationLimit>("slide", "=>", "-5.000000");
            say("  solve %s\n", m.solve().c_str());
            for (int x = step; x <= 20; x += step) m.drag("block", {{double(x), 0, 0}, {}});
            say("  at %.12g\n", m.pose("block").p.x);
            for (int x = 20; x >= -20; x -= step) m.drag("block", {{double(x), 0, 0}, {}});
            say("  at %.12g\n", m.pose("block").p.x);
            m.report("dragged");
        });
    }
    // A hinge limited to 45 degrees, dragged to 90: at 45, (35.355339, 35.355339, 0).
    add("hinge-limit-drag", [] {
        Asm m;
        m.ground("ground");
        m.part("arm", {{50, 0, 0}, {}});
        m.joint("pin", REVOLUTE, "ground", {}, "arm", {{-50, 0, 0}, {}});
        m.limit<ASMTRotationLimit>("pin", "=<", "45.000000*pi/180.0");
        m.limit<ASMTRotationLimit>("pin", "=>", "-45.000000*pi/180.0");
        say("  solve %s\n", m.solve().c_str());
        for (int i = 5; i <= 90; i += 5) {
            M r = rot(2, i);
            m.drag("arm", {r * V{50, 0, 0}, r});
        }
        m.report("dragged");
    });
    // A four-bar linkage, 40, 100, 80 on 100 (Grashof: its crank turns right round), its
    // parts 2 mm and a few degrees out. By hand: one freedom, three constraints redundant (18
    // for three parts, less 20), C where two circles meet.
    add("fourbar", [] { Asm m = fourbar(40, 100, 80, 100, 60, 2); solveCase(m); });
    add("fourbar-turn", [] {
        Asm m = fourbar(40, 100, 80, 100, 60, 0);
        say("  solve %s\n", m.solve().c_str());
        turnCrank(m, 5, 72, 60);
    });
    // The same turned once through 2 pi in a second by a motion, as FreeCAD's simulation runs.
    add("fourbar-motion", [] {
        Asm m = fourbar(40, 100, 80, 100, 0, 0);
        auto motion = CREATE<ASMTRotationalMotion>::With();
        motion->setName("A-AngularMotion");
        motion->setMarkerI("/OndselAssembly/crank/A-J");
        motion->setMarkerJ("/OndselAssembly/ground/A-I");
        motion->setRotationZ("2*pi*time");
        m.asmt->addMotion(motion);
        auto sim = m.asmt->simulationParameters;
        sim->settstart(0);
        sim->settend(1);
        sim->sethout(1.0 / 72);
        sim->sethmin(1e-9);
        sim->sethmax(1);
        sim->seterrorTol(1e-6);
        try { m.asmt->runKINEMATIC(); say("  returned\n"); }
        catch (const std::exception& e) { say("  threw: %s\n", e.what()); }
        size_t frames = m.asmt->numberOfFrames();
        say("  frames %zu\n", frames);
        for (size_t i = 0; i < frames; i += 6) {
            m.asmt->updateForFrame(i);
            F k = m.pose("crank"), r = m.pose("rocker") * F{{80, 0, 0}, {}}, c = m.pose("coupler");
            double l, a;
            m.worst(l, a);
            say("  frame %zu time %.9g crank %.12g %.12g C %.12g %.12g B %.12g %.12g residual %.3g %.3g\n",
                i, m.asmt->times->at(i), k.r.m[0][0], k.r.m[1][0], r.p.x, r.p.y, c.p.x, c.p.y, l, a);
        }
        m.print("crank"); m.print("coupler"); m.print("rocker");
    });
    // A parallelogram, 40 and 100: at 0 and 180 degrees it can fold into the crossed linkage.
    // By hand C = B + (100, 0) while it stays one.
    add("parallelogram-turn", [] {
        Asm m;
        double t = 60 * PI / 180;
        V B{40 * std::cos(t), 40 * std::sin(t), 0};
        m.ground("ground");
        m.part("crank", {{}, rot(2, 60)});
        m.part("coupler", {B, {}});
        m.part("rocker", {{100, 0, 0}, rot(2, 60)});
        m.joint("A", REVOLUTE, "ground", {}, "crank", {});
        m.joint("B", REVOLUTE, "crank", {{40, 0, 0}, {}}, "coupler", {});
        m.joint("C", REVOLUTE, "coupler", {{100, 0, 0}, {}}, "rocker", {{40, 0, 0}, {}});
        m.joint("D", REVOLUTE, "rocker", {}, "ground", {{100, 0, 0}, {}});
        say("  solve %s dof %d\n", m.solve().c_str(), m.freedom(false));
        for (int i = 65; i <= 420; i += 5) {
            std::string s = m.drag("crank", {{0, 0, 0}, rot(2, i)});
            F k = m.pose("crank"), r = m.pose("rocker"), c = m.pose("coupler");
            double l, a;
            m.worst(l, a);
            say("  step %d %s crank %.12g %.12g rocker %.12g %.12g coupler %.12g %.12g residual %.3g %.3g\n",
                i, s.c_str(), k.r.m[0][0], k.r.m[1][0], r.r.m[0][0], r.r.m[1][0], c.r.m[0][0],
                c.r.m[1][0], l, a);
        }
        m.print("coupler");
    });
    // The parallelogram solved where it lies flat: an instant with one more freedom.
    add("parallelogram-flat", [] {
        Asm m;
        m.ground("ground");
        m.part("crank", {});
        m.part("coupler", {{40, 0, 0}, {}});
        m.part("rocker", {{100, 0, 0}, {}});
        m.joint("A", REVOLUTE, "ground", {}, "crank", {});
        m.joint("B", REVOLUTE, "crank", {{40, 0, 0}, {}}, "coupler", {});
        m.joint("C", REVOLUTE, "coupler", {{100, 0, 0}, {}}, "rocker", {{40, 0, 0}, {}});
        m.joint("D", REVOLUTE, "rocker", {}, "ground", {{100, 0, 0}, {}});
        solveCase(m);
        // Then turned off it: the constraints dropped where it lay flat are still dropped.
        for (int i = 5; i <= 90; i += 5) {
            m.drag("crank", {{0, 0, 0}, rot(2, i)});
            double l, a;
            m.worst(l, a);
            F r = m.pose("rocker");
            say("  step %d rocker %.12g %.12g residual %.3g %.3g\n", i, r.r.m[0][0], r.r.m[1][0], l, a);
        }
    });
    // A door on two hinges, one above the other: over-constrained and sound. By hand, five
    // constraints redundant and one freedom.
    auto door = [](V second, V start) {
        Asm m;
        m.ground("frame");
        m.part("door", {start, rot(2, 25) * rot(1, 4)});
        m.joint("lower", REVOLUTE, "frame", {}, "door", {});
        m.joint("upper", REVOLUTE, "frame", {{0, 0, 100}, {}}, "door", {second, {}});
        return m;
    };
    add("door", [door] { Asm m = door({0, 0, 100}, {2, 1, -3}); solveCase(m); });
    // The door's upper hinge out of line with its lower: no pose holds both.
    add("door-half-mm-out", [door] { Asm m = door({0.5, 0, 100}, {2, 1, -3}); solveCase(m); });
    add("door-10-mm-out", [door] { Asm m = door({10, 0, 100}, {2, 1, -3}); solveCase(m); });
    add("door-10-mm-out-from-shut", [door] {
        Asm m = door({10, 0, 100}, {0, 0, 0});
        solveCase(m);
    });
    add("door-short", [door] { Asm m = door({0, 0, 90}, {2, 1, -3}); solveCase(m); });
    // A block fixed in two places 10 mm apart: impossible.
    add("fixed-twice", [] {
        Asm m;
        m.ground("ground");
        m.part("block", {{4, 1, 0}, {}});
        m.joint("at0", FIXED, "ground", {}, "block", {});
        m.joint("at10", FIXED, "ground", {{10, 0, 0}, {}}, "block", {});
        solveCase(m);
    });
    // The same with the second a hinge, and with the two named the other way round.
    add("fixed-and-hinge", [] {
        Asm m;
        m.ground("ground");
        m.part("block", {{4, 1, 0}, {}});
        m.joint("a-hinge", REVOLUTE, "ground", {{10, 0, 0}, {}}, "block", {});
        m.joint("b-fixed", FIXED, "ground", {}, "block", {});
        solveCase(m);
    });
    // Two grounded parts and a distance between them that isn't theirs.
    add("grounded-both-ends", [] {
        Asm m;
        m.ground("a");
        m.ground("b", {{50, 0, 0}, {}});
        m.joint("gap", SPH_SPH, "a", {}, "b", {}, 30);
        m.report(m.solve());
    });
    // Links of 30 and 40 across 100: impossible, 30 mm short at best.
    auto links = [](double p, double q, double up) {
        Asm m;
        m.ground("ground");
        double h = up;
        auto along = [](V from, V to) {
            V u = (1 / norm(to - from)) * (to - from);
            return columns(u, {-u.y, u.x, 0}, {0, 0, 1});
        };
        m.part("first", {{}, along({}, {50, h, 0})});
        m.part("second", {{50, h, 0}, along({50, h, 0}, {100, 0, 0})});
        m.joint("A", REVOLUTE, "ground", {}, "first", {});
        m.joint("B", REVOLUTE, "first", {{p, 0, 0}, {}}, "second", {});
        m.joint("C", REVOLUTE, "second", {{q, 0, 0}, {}}, "ground", {{100, 0, 0}, {}});
        return m;
    };
    add("links-too-short", [links] { Asm m = links(30, 40, 20); solveCase(m); });
    // 60 and 40 across 100: one pose, stretched straight, where Newton's matrix is singular.
    // By hand, B at (60, 0).
    add("links-just-reach", [links] { Asm m = links(60, 40, 20); solveCase(m); });
    // 70 and 70: two poses, B at (50, 48.989795) or (50, -48.989795), by the side it starts on.
    add("links-elbow-up", [links] { Asm m = links(70, 70, 20); solveCase(m); });
    add("links-elbow-down", [links] { Asm m = links(70, 70, -20); solveCase(m); });
    add("links-elbow-flat", [links] { Asm m = links(70, 70, 0); solveCase(m); });

    // A fixed joint from three starts: its three constraints on turning hold at three more
    // orientations, half a turn about each axis.
    for (int d : {60, 100, 170}) {
        c.emplace_back("fixed-turned-" + std::to_string(d), [d] {
            Asm m;
            m.ground("ground");
            m.part("block", {{1, 2, 3}, rot(2, d)});
            m.joint("fix", FIXED, "ground", {}, "block", {});
            solveCase(m);
        });
    }
    // Two parts already parallel, asked to be perpendicular, or at 30 degrees: the gradient's
    // zero there (FreeCAD turns one by 10 degrees first, JointObject.py's preventParallel).
    add("perpendicular-from-parallel", [] {
        Asm m;
        m.ground("ground");
        m.part("block", {{5, 0, 0}, {}});
        m.joint("square", PERPENDICULAR, "ground", {}, "block", {});
        solveCase(m);
    });
    add("angle-from-parallel", [] {
        Asm m;
        m.ground("ground");
        m.part("block", {{5, 0, 0}, {}});
        m.joint("lean", ANGLE, "ground", {}, "block", {}, PI / 6);
        solveCase(m);
    });
    // Two points together, asked to be 10 mm apart: no direction to go.
    add("distance-from-coincident", [] {
        Asm m;
        m.ground("ground");
        m.part("block", {});
        m.joint("apart", SPH_SPH, "ground", {}, "block", {}, 10);
        solveCase(m);
    });
    // Each joint FreeCAD makes, from a block a little out of place.
    const F BLOCK{{7, -4, 11}, rot(2, 17) * rot(0, 12) * rot(1, -9)};
    for (int k = FIXED; k <= REV_CYL; k++) {
        c.emplace_back(std::string("type-") + kindName[k], [k, BLOCK] {
            Asm m;
            m.ground("ground");
            m.part("block", BLOCK);
            double d = k == ANGLE ? PI / 6 : k >= PLANAR ? 5 : 0;
            m.joint("joint", Kind(k), "ground", {{1, 2, 3}, rot(0, 40)}, "block", {{2, -1, 4}, rot(0, 35)}, d);
            solveCase(m);
        });
    }
    // Gears of 20 and 40 mm on pivots 60 apart: 90 degrees of the first turns the second 45 the
    // other way.
    add("gears", [] {
        Asm m;
        m.ground("ground");
        m.part("small", {});
        m.part("large", {{60, 0, 0}, {}});
        m.joint("A", REVOLUTE, "ground", {}, "small", {});
        m.joint("B", REVOLUTE, "ground", {{60, 0, 0}, {}}, "large", {});
        m.joint("mesh", GEAR, "small", {}, "large", {}, 20, 40);
        say("  solve %s dof %d\n", m.solve().c_str(), m.freedom(true));
        for (int i = 5; i <= 720; i += 5) {
            std::string s = m.drag("small", {{}, rot(2, i)});
            if (i % 90 == 0) {
                F f = m.pose("large"), g = m.pose("small");
                say("  small %d %s at %.9g large at %.9g\n", i, s.c_str(),
                    std::atan2(g.r.m[1][0], g.r.m[0][0]) * 180 / PI,
                    std::atan2(f.r.m[1][0], f.r.m[0][0]) * 180 / PI);
            }
        }
        m.print("large");
    });
    // A pinion of 20 mm on a rack: 90 degrees moves it 31.415927 mm.
    add("rack", [] {
        Asm m;
        m.ground("ground");
        m.part("pinion", {});
        m.part("rack", {{0, -20, 0}, {}});
        m.joint("A", REVOLUTE, "ground", {}, "pinion", {});
        m.joint("S", SLIDER, "ground", {{0, -20, 0}, RAIL}, "rack", {{}, RAIL});
        m.joint("teeth", RACK, "rack", {}, "pinion", {}, 20);
        say("  solve %s dof %d\n", m.solve().c_str(), m.freedom(true));
        for (int i = 5; i <= 360; i += 5) {
            std::string s = m.drag("pinion", {{}, rot(2, i)});
            if (i % 90 == 0) say("  pinion %d %s rack at %.9g\n", i, s.c_str(), m.pose("rack").p.x);
        }
        m.print("rack");
    });
    // A screw of 2 mm pitch: a turn moves it 2 mm.
    add("screw", [] {
        Asm m;
        m.ground("ground");
        m.part("bolt", {});
        m.joint("C", CYLINDRICAL, "ground", {}, "bolt", {});
        m.joint("thread", SCREW, "bolt", {}, "ground", {}, 2);
        say("  solve %s dof %d\n", m.solve().c_str(), m.freedom(true));
        for (int i = 5; i <= 720; i += 5) {
            F f{{0, 0, m.pose("bolt").p.z}, rot(2, i)};
            std::string s = m.drag("bolt", f);
            if (i % 90 == 0) say("  bolt %d %s at z %.9g\n", i, s.c_str(), m.pose("bolt").p.z);
        }
        m.print("bolt");
    });
    // The four-bar at other sizes: the solver's tolerances don't scale.
    for (double s : {1e-3, 1e-2, 1.0, 1e2, 1e4}) {
        char n[40];
        snprintf(n, sizeof n, "fourbar-size-%g", s);
        c.emplace_back(n, [s] { Asm m = fourbar(40 * s, 100 * s, 80 * s, 100 * s, 60, 0.02 * s); solveCase(m); });
    }
    add("chain-20", [] { Asm m = chain(20); solveCase(m); });

    // Bad input.
    auto bad = [&](const char* n, F f) {
        c.emplace_back(n, [f] {
            Asm m;
            m.ground("ground");
            m.part("arm", f);
            m.joint("pin", REVOLUTE, "ground", {}, "arm", {});
            m.report(m.solve());
        });
    };
    bad("bad-nan", {{std::nan(""), 0, 0}, {}});
    bad("bad-infinite", {{INFINITY, 0, 0}, {}});
    bad("bad-huge", {{1e200, 0, 0}, {}});
    bad("bad-far", {{1e9, 0, 0}, {}});
    M flat = columns({1, 0, 0}, {1, 0, 0}, {1, 0, 0}), zero = columns({}, {}, {});
    M mirrored = columns({1, 0, 0}, {0, 1, 0}, {0, 0, -1}), nan = columns({std::nan(""), 0, 0}, {0, 1, 0}, {0, 0, 1});
    bad("bad-flat-rotation", {{1, 2, 3}, flat});
    bad("bad-zero-rotation", {{1, 2, 3}, zero});
    bad("bad-mirrored-rotation", {{1, 2, 3}, mirrored});
    bad("bad-nan-rotation", {{1, 2, 3}, nan});
    add("bad-no-marker", [] {
        Asm m;
        m.ground("ground");
        m.part("arm", {});
        m.joint("pin", REVOLUTE, "ground", {}, "arm", {});
        m.asmt->joints->back()->setMarkerJ("/OndselAssembly/arm/none");
        m.report(m.solve());
    });
    add("bad-joint-to-itself", [] {
        Asm m;
        m.ground("ground");
        m.part("arm", {});
        m.joint("pin", REVOLUTE, "arm", {}, "arm", {{5, 0, 0}, {}});
        m.report(m.solve());
    });
    add("bad-nothing-grounded", [] {
        Asm m;
        m.part("a", {});
        m.part("b", {{3, 0, 0}, {}});
        m.joint("pin", REVOLUTE, "a", {}, "b", {});
        solveCase(m);
    });
    add("bad-empty", [] { Asm m; m.report(m.solve()); });
    add("bad-limit-text", [slider] {
        Asm m = slider(0);
        m.limit<ASMTTranslationLimit>("slide", "=<", "nonsense(");
        m.report(m.solve());
    });
    add("bad-drag-nan", [] {
        Asm m;
        m.ground("ground");
        m.part("arm", {{50, 0, 0}, {}});
        m.joint("pin", REVOLUTE, "ground", {}, "arm", {{-50, 0, 0}, {}});
        say("  solve %s\n", m.solve().c_str());
        say("  drag %s\n", m.drag("arm", {{std::nan(""), 0, 0}, {}}).c_str());
        m.report("dragged");
        say("  drag %s\n", m.drag("arm", {{0, 50, 0}, rot(2, 90)}).c_str());
        m.report("dragged after");
    });
    return c;
}

// --- random assemblies ----------------------------------------------------------------------

struct Rng {
    uint64_t s;
    uint64_t next() {
        uint64_t z = (s += 0x9e3779b97f4a7c15ull);
        z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9ull;
        z = (z ^ (z >> 27)) * 0x94d049bb133111ebull;
        return z ^ (z >> 31);
    }
    double unit() { return double(next() >> 11) * 0x1p-53; }
    double in(double a, double b) { return a + (b - a) * unit(); }
    int below(int n) { return int(next() % uint64_t(n)); }
    V v(double r) { double x = in(-r, r), y = in(-r, r), z = in(-r, r); return {x, y, z}; }
    M m(double spread = 1e9) {  // a unit quaternion near 1, or anywhere
        double w = spread > 1 ? in(-1, 1) : 1, r = spread > 1 ? 1 : spread;
        double x = in(-r, r), y = in(-r, r), z = in(-r, r), n = std::sqrt(w * w + x * x + y * y + z * z);
        if (n < 1e-3) return {};
        w /= n; x /= n; y /= n; z /= n;
        return columns({1 - 2 * (y * y + z * z), 2 * (x * y + z * w), 2 * (x * z - y * w)},
                       {2 * (x * y - z * w), 1 - 2 * (x * x + z * z), 2 * (y * z + x * w)},
                       {2 * (x * z + y * w), 2 * (y * z - x * w), 1 - 2 * (x * x + y * y)});
    }
};

// Even seeds have a solution (each joint made to hold at a true pose, each part then moved a
// little from it); odd seeds have joints between random frames, which often can't all hold.
static void randomCase(uint64_t seed) {
    Rng g{seed * 7919 + 1};
    bool solvable = seed % 2 == 0;
    int n = 1 + g.below(5), extra = g.below(4);
    double off = seed % 4 < 2 ? 5 : 40, turn = seed % 4 < 2 ? 0.05 : 0.6;
    Asm m;
    std::vector<F> truth{F{}};
    std::vector<std::string> names{"p0"};
    m.ground("p0");
    for (int i = 1; i <= n; i++) {
        F t{g.v(100), g.m()};
        truth.push_back(t);
        names.push_back("p" + std::to_string(i));
        m.part(names.back(), {t.p + g.v(off), t.r * g.m(turn)});
    }
    static const Kind kinds[] = {FIXED, REVOLUTE, CYLINDRICAL, SLIDER, BALL, PARALLEL, PLANAR, SPH_SPH};
    for (int j = 0; j < n + extra; j++) {
        int b = j < n ? j + 1 : 1 + g.below(n), a = j < n ? g.below(j + 1) : g.below(n + 1);
        if (a == b) a = 0;
        Kind k = kinds[g.below(8)];
        double d = k == SPH_SPH ? g.in(5, 50) : 0;
        F w{g.v(100), g.m()};
        F ma = inverse(truth[a]) * w, wb = w;
        if (k == SPH_SPH) wb.p = w.p + d * w.r.col(0);
        F mb = inverse(truth[b]) * wb;
        if (!solvable) { ma = {g.v(30), g.m()}; mb = {g.v(30), g.m()}; }
        m.joint("j" + std::to_string(j), k, names[a], ma, names[b], mb, d);
    }
    auto t0 = std::chrono::steady_clock::now();
    std::string s = m.solve();
    double ms = std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - t0).count();
    double l, a;
    m.worst(l, a);
    bool holds = l < 1e-6 && a < 1e-6;
    say("random %llu %s parts %d joints %d %s: %s, worst %.3g mm %.3g, dof %d\n",
        (unsigned long long)seed, solvable ? "solvable" : "arbitrary", n, n + extra,
        s == "ok" ? (holds ? "HOLDS" : "RETURNED-WRONG") : "THREW", s.c_str(), l, a,
        s == "ok" ? m.freedom(false) : -1);
    if (s == "ok") for (auto& name : names) m.print(name);
    fprintf(stderr, "%.3f ms\n", ms);
}

// --- timing ---------------------------------------------------------------------------------

static void bench() {
    auto now = [] { return std::chrono::steady_clock::now(); };
    auto ms = [](auto a, auto b) { return std::chrono::duration<double, std::milli>(b - a).count(); };
    auto run = [&](const char* name, Asm m, const std::string& part, std::function<F(int)> at, int steps) {
        auto t0 = now();
        std::string s = m.solve();
        double solve = ms(t0, now());
        std::vector<double> t;
        int unmet = 0;
        for (int i = 1; i <= steps; i++) {
            auto a = now();
            m.drag(part, at(i));
            t.push_back(ms(a, now()));
            double l, g;
            m.worst(l, g);
            if (!(l < 1e-5 && g < 1e-5)) unmet++;
        }
        std::sort(t.begin(), t.end());
        say("bench %-14s parts %3zu solve %9.3f ms (%s) drag median %9.3f p95 %9.3f max %9.3f ms, unmet %d of %d\n",
            name, m.parts.size() - 1, solve, s.c_str(), t[t.size() / 2], t[t.size() * 95 / 100], t.back(),
            unmet, steps);
        fflush(out);
    };
    run("fourbar", fourbar(40, 100, 80, 100, 60, 0), "crank", [](int i) { return F{{}, rot(2, 60 + 2 * i)}; }, 180);
    for (int n : {1, 2, 5, 10, 20, 50, 100}) {
        char last[16], name[16];
        snprintf(last, sizeof last, "link%04d", n - 1);
        snprintf(name, sizeof name, "chain-%d", n);
        // The last link drawn in from straight along a curve, 0.5 mm a step.
        run(name, chain(n), last,
            [n](int i) { return F{{10.0 * (n - 1) - 0.3 * i, 0.4 * i, 0}, {}}; }, n > 50 ? 20 : 60);
    }
    // A plate with bolts, each fixed to it, and the plate on a slider: what FreeCAD bundles.
    for (int n : {10, 50}) {
        Asm m;
        m.ground("ground");
        m.part("plate", {});
        m.joint("slide", SLIDER, "ground", {{}, RAIL}, "plate", {{}, RAIL});
        for (int i = 0; i < n; i++) {
            char b[16];
            snprintf(b, sizeof b, "bolt%03d", i);
            m.part(b, {{5.0 * i, 0, 0}, {}});
            m.joint(std::string("fix-") + b, FIXED, "plate", {{5.0 * i, 0, 0}, {}}, b, {});
        }
        run(n == 10 ? "bolted-10" : "bolted-50", m, "plate", [](int i) { return F{{0.5 * i, 0, 0}, {}}; }, 40);
    }
}

// FreeCAD's own recorded drags of a backhoe (OndselSolver/testapp): the last pose of each part.
static void asmtLogs(const std::string& dir) {
    for (int i = 1; i <= 3; i++) {
        std::string n = std::to_string(i);
        say("case backhoe-%d\n", i);
        try {
            auto a = ASMTAssembly::assemblyFromFile(dir + "/runPreDragBackhoe" + n + ".asmt");
            auto t0 = std::chrono::steady_clock::now();
            a->runDraggingLog(dir + "/draggingBackhoe" + n + ".log");
            double ms = std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - t0).count();
            fprintf(stderr, "backhoe-%d %.1f ms, %zu parts, %zu joints, %zu updates\n", i, ms, a->parts->size(),
                    a->joints->size(), a->times->size());
            for (auto& p : *a->parts) {
                say("  hex %s", p->name.c_str());
                for (int k = 0; k < 3; k++) say(" %a", p->position3D->at(k));
                for (int r = 0; r < 3; r++)
                    for (int k = 0; k < 3; k++) say(" %a", p->rotationMatrix->at(r)->at(k));
                say("\n");
            }
        }
        catch (const std::exception& e) { say("  threw: %s\n", e.what()); }
        fflush(out);
    }
}

int main(int argc, char** argv) {
    out = stdout;
    setvbuf(out, nullptr, _IOLBF, 1 << 16);
    std::cout.rdbuf(&sink);
    std::string what = argc > 1 ? argv[1] : "list";
    if (what != "bench" && what != "asmt") {
        signal(SIGALRM, onAlarm);
        alarm(20);
    }
    if (what == "list") {
        for (auto& [n, f] : cases()) say("%s\n", n.c_str());
    }
    else if (what == "random") randomCase(strtoull(argv[2], nullptr, 10));
    else if (what == "bench") bench();
    else if (what == "asmt") asmtLogs(argv[2]);
    else {
        for (auto& [n, f] : cases())
            if (n == what) {
                say("case %s\n", n.c_str());
                fflush(out);
                f();
                say("  logged %ld lines, %ld redundancy checks\n", sink.lines, sink.redundantChecks);
            }
    }
    fflush(out);
    _exit(0);
}
