// OndselSolver on the comparison's cases, which solver-spike writes (a spike: never merged).
// Built as FreeCAD 1.1.3 builds an assembly (spike.cpp), then given, a rung at a time, all the
// help a small patch or a check in the core could give it:
//
//   SPIKE_PATCHES   the solver's own patches, by Ladder.h's bits
//   SPIKE_HELP      what its caller does, by the bits below
//
//   cases CASES ANSWERS PART PARTS     every PARTSth case from PART
//
// Each case runs in a child of its own, killed after 20 s of processor time (240 for a case
// worked by hand).

#define main spike_main
#include "spike.cpp"
#undef main

#include <fstream>
#include <sstream>
#include <sys/resource.h>
#include <sys/wait.h>

enum Help {
    FIXED_PARTS = 1,  // a grounded part fixed in the solver (ASMTPart::isFixed), not by a joint
    UNIT = 2,         // lengths divided by the assembly's size
    LIMITS = 4,       // limits kept by a drag that goes nowhere, after the solve
    CHECK = 8,        // each joint checked, and solved again from the answer, up to ten times
    PLACED = 16,      // on failing that, each part first placed by the joint that reaches it
};
static int help = 0;

struct Row { int kind, a, b; F ma, mb; double d; bool has[6]; double at[6]; };
struct Pulled { int body; V at, to; };
struct Case {
    std::string name;
    std::vector<bool> fixed;
    std::vector<F> start;
    std::vector<Row> joints;
    std::vector<Pulled> pulls;
};

static double number(std::istream& in, bool* has = nullptr) {
    std::string w;
    in >> w;
    if (has) *has = w != "-";
    if (w == "-") return 0;
    uint64_t u = strtoull(w.c_str(), nullptr, 16);
    double d;
    memcpy(&d, &u, 8);
    return d;
}
static V vec(std::istream& in) { double x = number(in), y = number(in), z = number(in); return {x, y, z}; }
static F frame(std::istream& in) {
    F f;
    f.p = vec(in);
    for (auto& r : f.r.m) for (double& v : r) v = number(in);
    return f;
}
static std::vector<Case> readCases(const char* path) {
    std::ifstream in(path);
    std::vector<Case> all;
    std::string w;
    while (in >> w) {
        Case c;
        size_t bodies, joints, pulls;
        in >> c.name >> bodies >> joints >> pulls;
        while (bodies--) { int f; in >> f; c.fixed.push_back(f); c.start.push_back(frame(in)); }
        while (joints--) {
            Row r;
            in >> r.kind >> r.a >> r.b;
            r.ma = frame(in);
            r.mb = frame(in);
            r.d = number(in);
            for (int i = 0; i < 6; i++) r.at[i] = number(in, &r.has[i]);
            c.joints.push_back(r);
        }
        while (pulls--) { Pulled p; in >> p.body; p.at = vec(in); p.to = vec(in); c.pulls.push_back(p); }
        all.push_back(c);
    }
    return all;
}

static std::string body(size_t i) { char b[16]; snprintf(b, sizeof b, "b%04zu", i); return b; }
static std::string label(size_t i) { char b[16]; snprintf(b, sizeof b, "j%04zu", i); return b; }
static std::string text(double v) { char b[40]; snprintf(b, sizeof b, "%.17g", v); return b; }

// How far each joint is from holding at these poses, as solver-spike's judge has it.
static bool allHold(const Case& c, const std::vector<F>& x, double tol) {
    for (auto& j : c.joints) {
        F i = x[j.a] * j.ma, k = x[j.b] * j.mb;
        V d = k.p - i.p, zi = i.r.col(2), zk = k.r.col(2);
        double across = norm(d - dot(d, zi) * zi), axes = norm(cross(zi, zk)), whole = 0, l = 0, a = 0;
        for (int n = 0; n < 3; n++) whole = std::max(whole, norm(i.r.col(n) - k.r.col(n)));
        switch (j.kind) {
            case FIXED: l = norm(d); a = whole; break;
            case REVOLUTE: l = norm(d); a = axes; break;
            case CYLINDRICAL: l = across; a = axes; break;
            case SLIDER: l = across; a = whole; break;
            case BALL: l = norm(d); break;
            case PARALLEL: a = axes; break;
            case PERPENDICULAR: a = std::abs(dot(zi, zk)); break;
            case ANGLE: a = std::abs(dot(zi, zk) - std::cos(j.d)); break;
            case PLANAR: l = std::abs(dot(d, zi) - j.d); a = axes; break;
            case SPH_SPH: l = std::abs(norm(d) - j.d); break;
        }
        double travel = dot(d, zi);
        if (j.has[1]) l = std::max(l, j.at[1] - travel);
        if (j.has[2]) l = std::max(l, travel - j.at[2]);
        if (!(l <= tol && a <= 1e-6)) return false;
    }
    for (size_t b = 0; b < x.size(); b++) {
        if (!c.fixed[b]) continue;
        double turned = 0;
        for (int n = 0; n < 3; n++) turned = std::max(turned, norm(x[b].r.col(n) - c.start[b].r.col(n)));
        if (!(norm(x[b].p - c.start[b].p) <= tol && turned <= 1e-6)) return false;
    }
    return true;
}

static double sizeOf(const Case& c) {
    double s = 0;
    auto far = [&](V v) { s = std::max({s, std::abs(v.x), std::abs(v.y), std::abs(v.z)}); };
    for (auto& f : c.start) far(f.p);
    for (auto& j : c.joints) { far(j.ma.p); far(j.mb.p); if (j.kind != ANGLE) s = std::max(s, std::abs(j.d)); }
    return s;
}

static F scaled(F f, double k) { f.p = k * f.p; return f; }

// The assembly with its parts at `at`. A part pulled has its origin moved to the point pulled,
// since OndselSolver pulls a part by its origin.
struct Built { Asm m; std::vector<F> origin; double unit; };
static Built build(const Case& c, const std::vector<F>& at, double unit) {
    Built b;
    b.unit = unit;
    b.origin.assign(at.size(), F{});
    for (auto& p : c.pulls) b.origin[p.body].p = p.at;
    for (size_t i = 0; i < at.size(); i++) {
        F f = scaled(at[i] * b.origin[i], 1 / unit);
        if (c.fixed[i] && !(help & FIXED_PARTS)) b.m.ground(body(i), f);
        else {
            b.m.part(body(i), f);
            if (c.fixed[i]) b.m.parts[body(i)]->isFixed = true;
        }
    }
    for (size_t i = 0; i < c.joints.size(); i++) {
        Row j = c.joints[i];
        // A held angle or travel: the joint with that freedom gone, its first side moved on.
        if (j.has[3] && j.kind == REVOLUTE) { j.ma = j.ma * F{{}, rot(2, j.at[3] * 180 / PI)}; j.kind = FIXED; }
        if (j.has[0] && j.kind == SLIDER) { j.ma = j.ma * F{{0, 0, j.at[0]}, {}}; j.kind = FIXED; }
        F ma = scaled(inverse(b.origin[j.a]) * j.ma, 1 / unit), mb = scaled(inverse(b.origin[j.b]) * j.mb, 1 / unit);
        double d = j.kind == ANGLE ? j.d : j.d / unit;
        b.m.joint(label(i), Kind(j.kind), body(j.a), ma, body(j.b), mb, d);
        if (j.has[1]) b.m.limit<ASMTTranslationLimit>(label(i), "=>", text(j.at[1] / unit));
        if (j.has[2]) b.m.limit<ASMTTranslationLimit>(label(i), "=<", text(j.at[2] / unit));
        if (j.has[4]) b.m.limit<ASMTRotationLimit>(label(i), "=>", text(j.at[4]));
        if (j.has[5]) b.m.limit<ASMTRotationLimit>(label(i), "=<", text(j.at[5]));
    }
    return b;
}
static std::vector<F> poses(const Built& b) {
    std::vector<F> x;
    for (size_t i = 0; i < b.origin.size(); i++) x.push_back(scaled(b.m.pose(body(i)), b.unit) * inverse(b.origin[i]));
    return x;
}

static M aboutAxis(V u, double angle) {  // u a unit vector
    double c = std::cos(angle), s = std::sin(angle);
    V x{1, 0, 0}, y{0, 1, 0}, z{0, 0, 1};
    auto turn = [&](V v) { return c * v + s * cross(u, v) + (dot(u, v) * (1 - c)) * u; };
    return columns(turn(x), turn(y), turn(z));
}
// Each part moved the least that makes the first joint to reach it hold, outward from the
// grounded parts: what holds an assembly without a loop by itself.
static std::vector<F> placed(const Case& c, std::vector<F> x) {
    std::vector<bool> done = c.fixed;
    for (bool more = true; more;) {
        more = false;
        for (auto& j : c.joints) {
            if (done[j.a] == done[j.b]) continue;
            bool back = done[j.b];
            int q = back ? j.a : j.b, p = back ? j.b : j.a;
            F w = x[p] * (back ? j.mb : j.ma), m = back ? j.ma : j.mb, k = x[q] * m;
            V zw = w.r.col(2), zk = k.r.col(2);
            auto swing = [&](V from, V to, double by) {
                V n = cross(from, to);
                double s = norm(n), t = std::atan2(s, dot(from, to));
                if (s < 1e-12) n = w.r.col(0), s = 1;
                k.r = aboutAxis((1 / s) * n, t - by) * k.r;
            };
            switch (j.kind) {
                case FIXED: case SLIDER: k.r = w.r; break;
                case REVOLUTE: case CYLINDRICAL: case PARALLEL: case PLANAR: swing(zk, zw, 0); break;
                case PERPENDICULAR: swing(zk, zw, PI / 2); break;
                case ANGLE: swing(zk, zw, j.d); break;
                default: break;
            }
            V d = k.p - w.p;
            switch (j.kind) {
                case FIXED: case REVOLUTE: case BALL: k.p = w.p; break;
                case CYLINDRICAL: case SLIDER: k.p = w.p + dot(d, zw) * zw; break;
                case PLANAR: k.p = k.p - (dot(d, zw) - (back ? -j.d : j.d)) * zw; break;
                case SPH_SPH: k.p = w.p + (j.d / std::max(norm(d), 1e-12)) * (norm(d) < 1e-12 ? w.r.col(0) : d); break;
                default: break;
            }
            x[q] = k * inverse(m);
            done[q] = true;
            more = true;
        }
    }
    return x;
}

static std::string result;  // the child's, written in one piece
static void put(const char* how, double ms, const std::vector<F>* x) {
    char b[64];
    snprintf(b, sizeof b, "%s %.4f\n", how, ms);
    result += b;
    if (!x) return;
    for (auto& f : *x) {
        result += "p";
        auto one = [&](double v) { uint64_t u; memcpy(&u, &v, 8); snprintf(b, sizeof b, " %016llx", (unsigned long long)u); result += b; };
        one(f.p.x); one(f.p.y); one(f.p.z);
        for (auto& r : f.r.m) for (double v : r) one(v);
        result += "\n";
    }
}

static void runCase(const Case& c) {
    auto now = [] { return std::chrono::steady_clock::now(); };
    auto ms = [](auto a, auto b) { return std::chrono::duration<double, std::milli>(b - a).count(); };
    double size = sizeOf(c), tol = std::max(1e-6, 1e-9 * size), unit = help & UNIT && size > 0 ? size : 1;
    bool limited = false;
    for (auto& j : c.joints) limited |= j.has[1] || j.has[2] || j.has[4] || j.has[5];
    auto t0 = now();
    std::vector<F> from = c.start, x = c.start;
    std::shared_ptr<Built> b;
    bool ok = false;
    auto attempt = [&] {
        for (int i = 0; i < (help & CHECK ? 10 : 1); i++) {
            b = std::make_shared<Built>(build(c, from, unit));
            if (b->m.solve() != "ok") return false;
            if (help & LIMITS && limited) {
                size_t p = 0;
                while (c.fixed[p]) p++;
                if (b->m.drag(body(p), b->m.pose(body(p)), false) != "ok") return false;
            }
            x = poses(*b);
            if (!(help & CHECK) || allHold(c, x, tol)) return true;
            from = x;
        }
        return false;
    };
    ok = attempt();
    if (!ok && help & PLACED) { from = placed(c, c.start); ok = attempt(); }
    put(ok ? "ok" : "refused", ms(t0, now()), ok ? &x : nullptr);
    if (!ok) return;
    for (auto& p : c.pulls) {
        auto t = now();
        std::string s = b->m.drag(body(p.body), {(1 / unit) * p.to, {}}, false);
        std::vector<F> next = poses(*b);
        // Checked, and a step that breaks a joint solved again from where it left the parts.
        if (help & CHECK && s == "ok" && !allHold(c, next, tol)) {
            from = next;
            if (attempt()) next = x;
            else { b = std::make_shared<Built>(build(c, x, unit)); b->m.solve(); s = "broke"; }
        }
        double took = ms(t, now());
        if (s == "ok") x = next;
        put(s == "ok" ? "ok" : "refused", took, s == "ok" ? &x : nullptr);
    }
}

int main(int argc, char** argv) {
    if (argc < 5) return 2;
    help = getenv("SPIKE_HELP") ? atoi(getenv("SPIKE_HELP")) : 0;
    auto all = readCases(argv[1]);
    std::string answers = argv[2];
    size_t part = strtoull(argv[3], nullptr, 10), parts = strtoull(argv[4], nullptr, 10);
    out = fopen("/dev/null", "w");
    std::cout.rdbuf(&sink);
    std::ofstream file(answers + "." + argv[3]), times(answers + ".times." + argv[3]);
    for (size_t i = part; i < all.size(); i += parts) {
        const Case& c = all[i];
        int fd[2];
        if (pipe(fd)) return 1;
        pid_t child = fork();
        if (child == 0) {
            close(fd[0]);
            bool random = c.name.rfind("random", 0) == 0 || c.name.rfind("nine", 0) == 0;
            rlim_t most = random ? 20 : 240;
            rlimit cpu{most, most + 5}, core{0, 0};
            setrlimit(RLIMIT_CPU, &cpu);
            setrlimit(RLIMIT_CORE, &core);
            try { runCase(c); }
            catch (const std::exception& e) { put("refused", 0, nullptr); }
            for (size_t n = 0; n < result.size();) {
                ssize_t w = ::write(fd[1], result.data() + n, result.size() - n);
                if (w <= 0) _exit(3);
                n += size_t(w);
            }
            _exit(0);
        }
        close(fd[1]);
        std::string got;
        char buffer[65536];
        for (ssize_t n; (n = ::read(fd[0], buffer, sizeof buffer)) > 0;) got.append(buffer, size_t(n));
        close(fd[0]);
        int status = 0;
        waitpid(child, &status, 0);
        file << "case " << c.name << " " << c.pulls.size() << "\n";
        times << c.name;
        std::istringstream lines(got);
        for (std::string l; std::getline(lines, l);) {
            if (l[0] == 'p') { file << l << "\n"; continue; }
            size_t s = l.find(' ');
            file << l.substr(0, s) << "\n";
            times << l.substr(s);
        }
        if (WIFSIGNALED(status)) file << (WTERMSIG(status) == SIGXCPU || WTERMSIG(status) == SIGKILL ? "hang" : "crash") << "\n";
        else if (WEXITSTATUS(status)) file << "crash\n";
        times << "\n";
        file.flush();
    }
    return 0;
}
