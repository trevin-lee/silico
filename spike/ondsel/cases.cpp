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
#include "Tally.h"

#include <array>
#include <cxxabi.h>
#include <dlfcn.h>
#include <execinfo.h>
#include <fstream>
#include <limits>
#include <set>
#include <sstream>
#include <sys/time.h>
#include <sys/resource.h>
#include <sys/wait.h>

enum Help {
    FIXED_PARTS = 1,  // a grounded part fixed in the solver (ASMTPart::isFixed), not by a joint
    UNIT = 2,         // lengths divided by the assembly's size
    LIMITS = 4,       // limits kept by a drag that goes nowhere, after the solve
    CHECK = 8,        // each joint checked, and solved again from the answer, up to ten times
    PLACED = 16,      // on failing that, each part first placed by the joint that reaches it
    NUDGED = 32,      // on failing that, off the start by a set way, further each time, four times
    FACED = 64,       // an answer with a part facing the other way from its joint isn't one
    AGAIN = 128,      // a drag's step taken again while the point is still nearing the cursor
    STALLED = 256,    // solving again from the answer given up once its error doesn't halve
    WARM = 512,       // a hinge solved first, untimed, so no case pays for the process's start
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
// A held angle or travel: the joint with that freedom gone, its first side moved on. What's
// left of its limits is of the other coordinate.
static Row lowered(Row j) {
    if (j.has[3]) { j.ma = j.ma * F{{}, rot(2, j.at[3] * 180 / PI)}; j.kind = j.kind == REVOLUTE ? FIXED : SLIDER; j.has[3] = false; }
    if (j.has[0]) { j.ma = j.ma * F{{0, 0, j.at[0]}, {}}; j.kind = j.kind == SLIDER ? FIXED : REVOLUTE; j.has[0] = false; }
    return j;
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
            c.joints.push_back(lowered(r));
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
static bool allHold(const Case& c, const std::vector<F>& x, double tol, bool faced = help & FACED, double* worst = nullptr) {
    double most = 0;  // the worst of them, over what's allowed
    for (auto& j : c.joints) {
        F i = x[j.a] * j.ma, k = x[j.b] * j.mb;
        V d = k.p - i.p, zi = i.r.col(2), zk = k.r.col(2);
        double across = norm(d - dot(d, zi) * zi), axes = faced ? norm(zi - zk) : norm(cross(zi, zk)), whole = 0, l = 0, a = 0;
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
        V xk = k.r.col(0);
        double round = std::atan2(dot(xk, i.r.col(1)), dot(xk, i.r.col(0)));
        if (j.has[4]) a = std::max(a, j.at[4] - round);
        if (j.has[5]) a = std::max(a, round - j.at[5]);
        most = std::max({most, l / tol, a / 1e-6});
        if (worst) *worst = most;
        else if (!(l <= tol && a <= 1e-6)) return false;
    }
    for (size_t b = 0; b < x.size(); b++) {
        if (!c.fixed[b]) continue;
        double turned = 0;
        for (int n = 0; n < 3; n++) turned = std::max(turned, norm(x[b].r.col(n) - c.start[b].r.col(n)));
        most = std::max({most, norm(x[b].p - c.start[b].p) / tol, turned / 1e-6});
        if (worst) *worst = most;
        else if (!(norm(x[b].p - c.start[b].p) <= tol && turned <= 1e-6)) return false;
    }
    return !worst || most <= 1;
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

// Each free part moved and turned a set way, by its place in the list alone: the same four
// nudges, and the same numbers, as the core's solver has (solve.rs, solve_near).
static std::vector<F> nudged(const Case& c, std::vector<F> x, int nudge, double size) {
    double by = std::array{0.02, 0.2, 0.6, 1.5}[nudge - 1];
    size_t n = 0;
    for (size_t i = 0; i < x.size(); i++) {
        if (c.fixed[i]) continue;
        double d[6];
        for (int k = 0; k < 6; k++) {
            double w = double(n * 6 + nudge * 7919 + k + 1) * 0.6180339887498949;
            d[k] = by * 2 * (w - std::floor(w) - 0.5);
        }
        n++;
        V turn{d[3], d[4], d[5]};
        double angle = norm(turn);
        if (angle > 0) x[i].r = aboutAxis((1 / angle) * turn, angle) * x[i].r;
        x[i].p = x[i].p + size * V{d[0], d[1], d[2]};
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
    if (help & WARM) {
        Asm m;
        m.ground("g", F{});
        m.part("p", F{{3, 2, 1}, rot(2, 10)});
        m.joint("h", REVOLUTE, "g", F{}, "p", F{}, 0);
        m.solve();
        m.drag("p", F{{0, 0, 0}, {}}, false);
    }
    double size = sizeOf(c), tol = std::max(1e-6, 1e-9 * size), unit = help & UNIT && size > 0 ? size : 1;
    bool limited = false;
    for (auto& j : c.joints) limited |= j.has[1] || j.has[2] || j.has[4] || j.has[5];
    auto t0 = now();
    std::vector<F> from = c.start, x = c.start;
    std::shared_ptr<Built> b;
    bool ok = false;
    std::string each;  // SPIKE_TRIES: how long each start took, and how many solves it had
    auto attempt = [&] {
        auto began = now();
        int solves = 0;
        struct Told {
            std::string& each; decltype(began) from; int& solves;
            ~Told() {
                char b[64];
                snprintf(b, sizeof b, " %.1f(%d)", std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - from).count(), solves);
                each += b;
            }
        } told{each, began, solves};
        double last = std::numeric_limits<double>::infinity();
        for (int i = 0; i < (help & CHECK ? 10 : 1); i++) {
            b = std::make_shared<Built>(build(c, from, unit));
            solves++;
            if (b->m.solve() != "ok") return false;
            if (help & LIMITS && limited) {
                size_t p = 0;
                while (c.fixed[p]) p++;
                if (b->m.drag(body(p), b->m.pose(body(p)), false) != "ok") return false;
            }
            x = poses(*b);
            if (!(help & CHECK) || allHold(c, x, tol)) return true;
            if (help & FACED && allHold(c, x, tol, false)) return false;  // solved, the wrong way
            if (help & STALLED) {
                double now = 0;
                allHold(c, x, tol, help & FACED, &now);
                if (!(now < 0.5 * last)) return false;
                last = now;
            }
            from = x;
        }
        return false;
    };
    ok = attempt();
    if (!ok && help & PLACED) { from = placed(c, c.start); ok = attempt(); }
    for (int k = 1; !ok && help & NUDGED && k <= 4; k++) {
        from = nudged(c, k <= 2 ? x : c.start, k, size);
        ok = attempt();
    }
    put(ok ? "ok" : "refused", ms(t0, now()), ok ? &x : nullptr);
    if (getenv("SPIKE_TRIES")) fprintf(stderr, "TRIES %s %s, each start's ms (solves):%s\n", c.name.c_str(), ok ? "held" : "refused", each.c_str());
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
        auto away = [&](const std::vector<F>& x) { return norm(x[p.body].p + x[p.body].r * p.at - p.to); };
        double was = away(next);
        for (int k = 0; help & AGAIN && s == "ok" && was > 1e-3 && k < 10; k++) {
            if (b->m.drag(body(p.body), {(1 / unit) * p.to, {}}, false) != "ok") break;
            auto nearer = poses(*b);
            if (!allHold(c, nearer, tol) || !(away(nearer) < was)) break;
            bool enough = away(nearer) > 0.9 * was;
            was = away(nearer), next = nearer;
            if (enough) break;
        }
        double took = ms(t, now());
        if (s == "ok") x = next;
        put(s == "ok" ? "ok" : "refused", took, s == "ok" ? &x : nullptr);
    }
}

// Where the time goes (SPIKE_PROFILE): the stack at every 2 ms of processor time, each
// function counted once a sample wherever it stands in it.
static void* stacks[200000][24];
static int depths[200000];
static volatile size_t samples = 0;
static void sample() {
    void* warm[4];
    backtrace(warm, 4);
    signal(SIGPROF, [](int) { if (samples < 200000) { depths[samples] = backtrace(stacks[samples], 24); samples = samples + 1; } });
    itimerval every{{0, 2000}, {0, 2000}};
    setitimer(ITIMER_PROF, &every, nullptr);
}
static void sampled(const std::string& name) {
    itimerval never{};
    setitimer(ITIMER_PROF, &never, nullptr);
    std::map<void*, std::string> names;
    auto named = [&](void* at) -> const std::string& {
        auto [it, fresh] = names.try_emplace(at);
        if (fresh) {
            Dl_info info{};
            if (dladdr(at, &info) && info.dli_sname) {
                int bad = 0;
                char* plain = abi::__cxa_demangle(info.dli_sname, nullptr, nullptr, &bad);
                it->second = bad ? info.dli_sname : plain;
                free(plain);
            } else it->second = "?";
        }
        return it->second;
    };
    std::map<std::string, std::pair<size_t, size_t>> count;  // on top, anywhere
    for (size_t i = 0; i < samples; i++) {
        std::set<std::string> seen;
        for (int k = 2; k < depths[i]; k++) {  // past the handler and the kernel's frame
            const std::string& n = named(stacks[i][k]);
            if (k == 2) count[n].first++;
            if (seen.insert(n).second) count[n].second++;
        }
    }
    std::vector<std::pair<size_t, std::string>> most, top;
    for (auto& [n, c] : count) most.push_back({c.second, n}), top.push_back({c.first, n});
    fprintf(stderr, "PROFILE of %s, %zu samples\n", name.c_str(), size_t(samples));
    MbD::say_tallies();
    for (auto* list : {&most, &top}) {
        std::sort(list->rbegin(), list->rend());
        fprintf(stderr, list == &most ? "  in it or in what it calls:\n" : "  in it alone:\n");
        for (size_t i = 0; i < std::min<size_t>(24, list->size()); i++)
            fprintf(stderr, "    %5.1f %%  %s\n", 100.0 * double((*list)[i].first) / double(samples), (*list)[i].second.substr(0, 150).c_str());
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
        if (getenv("SPIKE_ONLY") && c.name != getenv("SPIKE_ONLY")) continue;
        int fd[2];
        if (pipe(fd)) return 1;
        pid_t child = fork();
        if (child == 0) {
            close(fd[0]);
            bool random = c.name.rfind("random", 0) == 0 || c.name.rfind("nine", 0) == 0 || c.name.rfind("lim-", 0) == 0;
            rlim_t most = random ? 20 : 240;
            rlimit cpu{most, most + 5}, core{0, 0};
            setrlimit(RLIMIT_CPU, &cpu);
            setrlimit(RLIMIT_CORE, &core);
            if (MbD::profiled()) sample();
            try { runCase(c); }
            catch (const std::exception& e) { put("refused", 0, nullptr); }
            if (MbD::profiled()) sampled(c.name);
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
