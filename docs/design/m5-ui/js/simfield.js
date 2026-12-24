/* The Simulation workspace's numbers and shapes. Stands in for the mesher and for
   CalculiX, which run in workers: nothing here solves anything. The stresses and the
   movement are worked by hand from beam theory for one case, the bracket held by its
   back and pushed down on its base, so the pictures have believable numbers to show.
   Loads: MPa, N, mm. The formulas are written out in SIMULATION.md, "Sample numbers". */
(function () {
  const T = THREE;
  const V3 = (x, y, z) => new T.Vector3(x, y, z);

  // ───────── The colour scale ─────────
  // Silico's own ramp: lightness only rises (L* 35 to 95), so it reads in grey and with any
  // colour blindness; blue to yellow, so it never touches the red and green that mean broken
  // and healthy elsewhere. The numbers behind it are in SIMULATION.md, "The colour scale".
  const RAMP = ['#3c4ba2', '#3865b1', '#377fb6', '#4098b8', '#5ab2b5', '#81c5a9', '#a8d28f', '#dadf76', '#fff668'];
  const rgb = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16) / 255);
  const RGB = RAMP.map(rgb);
  function rampAt(t) {
    const x = Math.max(0, Math.min(1, t)) * (RAMP.length - 1); const i = Math.min(RAMP.length - 2, Math.floor(x)); const f = x - i;
    return RGB[i].map((v, k) => v + (RGB[i + 1][k] - v) * f);
  }
  const css = (c) => `rgb(${c.map((v) => Math.round(v * 255)).join(',')})`;

  // ───────── The bracket's skin as triangles ─────────
  // Each face is a region of its own (u, v), with a map onto the solid, so splitting a triangle
  // keeps its corners on the face.
  const HOLE = 2.75;
  function loopOfCircle(c, r, n) { return Array.from({ length: n }, (_, i) => { const a = (i / n) * 2 * Math.PI; return [c[0] + r * Math.cos(a), c[1] + r * Math.sin(a)]; }); }
  function along(a, b, h) { const n = Math.max(1, Math.ceil(Math.hypot(b[0] - a[0], b[1] - a[1]) / h - 1e-6)); return Array.from({ length: n }, (_, i) => [a[0] + (b[0] - a[0]) * i / n, a[1] + (b[1] - a[1]) * i / n]); }
  function inside(p, loops) { let c = false; for (const L of loops) for (let i = 0, j = L.length - 1; i < L.length; j = i++) { const a = L[i], b = L[j]; if ((a[1] > p[1]) !== (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]) c = !c; } return c; }
  function toLoops(p, loops) { let d = Infinity; for (const L of loops) for (let i = 0, j = L.length - 1; i < L.length; j = i++) { const a = L[j], b = L[i]; const dx = b[0] - a[0], dy = b[1] - a[1]; const t = Math.max(0, Math.min(1, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / (dx * dx + dy * dy))); d = Math.min(d, Math.hypot(p[0] - a[0] - t * dx, p[1] - a[1] - t * dy)); } return d; }
  // Delaunay by insertion (Bowyer and Watson), enough for a face of a few hundred points.
  function delaunay(pts) {
    let x0 = 1e9, y0 = 1e9, x1 = -1e9, y1 = -1e9; pts.forEach((p) => { x0 = Math.min(x0, p[0]); y0 = Math.min(y0, p[1]); x1 = Math.max(x1, p[0]); y1 = Math.max(y1, p[1]); });
    const n = pts.length, d = Math.max(x1 - x0, y1 - y0) * 20, cx = (x0 + x1) / 2, cy = (y0 + y1) / 2;
    const P = pts.concat([[cx - d, cy - d], [cx + d, cy - d], [cx, cy + d]]);
    const circ = (a, b, c) => {
      const [ax, ay] = P[a], [bx, by] = P[b], [qx, qy] = P[c]; const D = 2 * (ax * (by - qy) + bx * (qy - ay) + qx * (ay - by)); if (Math.abs(D) < 1e-12) return null;
      const A = ax * ax + ay * ay, B = bx * bx + by * by, C = qx * qx + qy * qy; const ux = (A * (by - qy) + B * (qy - ay) + C * (ay - by)) / D, uy = (A * (qx - bx) + B * (ax - qx) + C * (bx - ax)) / D;
      return { a, b, c, x: ux, y: uy, r: (ax - ux) ** 2 + (ay - uy) ** 2 };
    };
    let tris = [circ(n, n + 1, n + 2)];
    for (let i = 0; i < n; i++) {
      const [px, py] = P[i]; const keep = [], edge = new Map();
      for (const t of tris) {
        if ((t.x - px) ** 2 + (t.y - py) ** 2 < t.r - 1e-9) for (const [u, v] of [[t.a, t.b], [t.b, t.c], [t.c, t.a]]) { const k = u < v ? u * 1e5 + v : v * 1e5 + u; edge.has(k) ? edge.set(k, null) : edge.set(k, [u, v]); }
        else keep.push(t);
      }
      for (const e of edge.values()) if (e) { const t = circ(e[0], e[1], i); if (t) keep.push(t); }
      tris = keep;
    }
    return tris.filter((t) => t.a < n && t.b < n && t.c < n).map((t) => [t.a, t.b, t.c]);
  }
  // A flat region: its loops, points on a triangle grid inside, and a finer ring round each hole.
  function region(outer, holes, h) {
    const nc = (r) => Math.max(14, Math.ceil(2 * Math.PI * r / Math.min(h, 1.3)));
    const H = holes.map((c) => loopOfCircle(c, HOLE, nc(HOLE))); const loops = [outer].concat(H); const pts = [].concat(...loops);
    holes.forEach((c) => { const n = nc(HOLE); let r = HOLE; for (let k = 0; k < 3; k++) { const s = 2 * Math.PI * r / n; r += s * (0.95 + 0.35 * k); if (s > h) break; const ring = loopOfCircle(c, r, n).map((_, i) => { const a = ((i + (k % 2 ? 0 : 0.5)) / n) * 2 * Math.PI; return [c[0] + r * Math.cos(a), c[1] + r * Math.sin(a)]; }); ring.forEach((p) => { if (inside(p, [outer]) && toLoops(p, [outer]) > s * 0.5) pts.push(p); }); } });
    const near = holes.map((c) => ({ c, r: HOLE + (2 * Math.PI * HOLE / nc(HOLE)) * 4.6 }));
    let x0 = 1e9, y0 = 1e9, x1 = -1e9, y1 = -1e9; outer.forEach((p) => { x0 = Math.min(x0, p[0]); y0 = Math.min(y0, p[1]); x1 = Math.max(x1, p[0]); y1 = Math.max(y1, p[1]); });
    const dy = h * Math.sqrt(3) / 2; const rows = Math.max(1, Math.round((y1 - y0) / dy)); const cols = Math.max(1, Math.round((x1 - x0) / h));
    for (let j = 1; j < rows; j++) for (let i = 0; i <= cols; i++) {
      const p = [x0 + (i + (j % 2 ? 0.5 : 0)) * (x1 - x0) / cols, y0 + j * (y1 - y0) / rows];
      if (inside(p, loops) && toLoops(p, loops) > h * 0.5 && near.every((q) => Math.hypot(p[0] - q.c[0], p[1] - q.c[1]) > q.r)) pts.push(p);
    }
    const tris = delaunay(pts).filter((t) => { const [a, b, c] = t.map((i) => pts[i]); return Math.abs((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])) > 1e-6 && inside([(a[0] + b[0] + c[0]) / 3, (a[1] + b[1] + c[1]) / 3], loops); });
    return { pts, tris };
  }
  function grid(u0, u1, nu, v0, v1, nv) {
    const pts = [], tris = []; for (let j = 0; j <= nv; j++) for (let i = 0; i <= nu; i++) pts.push([u0 + (u1 - u0) * i / nu, v0 + (v1 - v0) * j / nv]);
    const at = (i, j) => j * (nu + 1) + i;
    for (let j = 0; j < nv; j++) for (let i = 0; i < nu; i++) (i + j) % 2 ? tris.push([at(i, j), at(i + 1, j), at(i, j + 1)], [at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)]) : tris.push([at(i, j), at(i + 1, j), at(i + 1, j + 1)], [at(i, j), at(i + 1, j + 1), at(i, j + 1)]);
    return { pts, tris };
  }
  // geo: evaluate()'s geoParams. h: the element size. Returns { faces: [{ id, map, pts, tris }] }.
  function skin(geo, h) {
    const { W, H, tb, tu, D } = geo; const r = geo.r > 0 ? geo.r : 0; const fits = (c) => c - HOLE >= 0 && c + HOLE <= D;
    const base = geo.baseHoles ? [[40, 12], [40, 28]].filter((p) => fits(p[1])) : [], up = geo.uprightHoles ? [[12, 35], [28, 35]].filter((p) => fits(p[0])) : [];
    const poly = (c) => [].concat(...c.map((p, i) => along(p, c[(i + 1) % c.length], h)));
    const arcN = Math.max(5, Math.ceil(r * Math.PI / 2 / Math.min(h, 1.6)));
    const arc = r > 0 ? Array.from({ length: arcN }, (_, i) => { const a = -Math.PI / 2 - (i / arcN) * (Math.PI / 2); return [tu + r + r * Math.cos(a), tb + r + r * Math.sin(a)]; }) : [];
    const prof = r > 0
      ? [].concat(along([0, 0], [W, 0], h), along([W, 0], [W, tb], h), along([W, tb], [tu + r, tb], h), arc, along([tu, tb + r], [tu, H], h), along([tu, H], [0, H], h), along([0, H], [0, 0], h))
      : poly([[0, 0], [W, 0], [W, tb], [tu, tb], [tu, H], [0, H]]);
    const rect = (u0, v0, u1, v1) => poly([[u0, v0], [u1, v0], [u1, v1], [u0, v1]]);
    const F = []; const add = (id, map, g) => F.push({ id, map, pts: g.pts, tris: g.tris });
    add('Face1', (u, v) => V3(u, 0, v), region(prof, [], h)); add('Face2', (u, v) => V3(u, D, v), region(prof, [], h));
    add('Face3', (u, v) => V3(u, v, 0), region(rect(0, 0, W, D), base, h)); add('Face4', (u, v) => V3(W, u, v), region(rect(0, 0, D, tb), [], h));
    add('Face5', (u, v) => V3(u, v, tb), region(rect(tu + r, 0, W, D), base, h)); add('Face6', (u, v) => V3(tu, u, v), region(rect(0, tb + r, D, H), up, h));
    add('Face7', (u, v) => V3(u, v, H), region(rect(0, 0, tu, D), [], h)); add('Face8', (u, v) => V3(0, u, v), region(rect(0, 0, D, H), up, h));
    if (r > 0) add('Face9', (u, v) => V3(tu + r + r * Math.cos(-Math.PI / 2 - u), v, tb + r + r * Math.sin(-Math.PI / 2 - u)), grid(0, Math.PI / 2, arcN, 0, D, Math.max(1, Math.ceil(D / h))));
    let k = r > 0 ? 10 : 9; const nc = Math.max(14, Math.ceil(2 * Math.PI * HOLE / Math.min(h, 1.3)));
    base.forEach((c) => add('Face' + k++, (u, v) => V3(c[0] + HOLE * Math.cos(u), c[1] + HOLE * Math.sin(u), v), grid(0, 2 * Math.PI, nc, 0, tb, Math.max(2, Math.ceil(tb / h)))));
    up.forEach((c) => add('Face' + k++, (u, v) => V3(v, c[0] + HOLE * Math.cos(u), c[1] + HOLE * Math.sin(u)), grid(0, 2 * Math.PI, nc, 0, tu, Math.max(2, Math.ceil(tu / h)))));
    return { faces: F };
  }

  // ───────── The sample case, worked by hand ─────────
  // A cantilever of width D from the fillet's toe, its load spread evenly over the base's top.
  // Stress and movement for a downward force F (N) and an elastic modulus E (MPa); both are
  // proportional to F, as a linear study's are.
  function field(geo, E, h) {
    const { W, tb, tu, D } = geo; const r = geo.r > 0 ? geo.r : 0; const toe = tu + r; const L = W - toe; const zc = tb + r;
    const base = geo.baseHoles ? [[40, 12], [40, 28]] : [];
    const thick = (x) => (x >= toe || r === 0 ? tb : x <= tu ? zc : tb + r - Math.sqrt(Math.max(0, r * r - (toe - x) ** 2)));
    const M = (x) => (x >= toe ? (W - x) ** 2 / (2 * L) : (W + toe) / 2 - x); // N·mm for 1 N
    const nominal = (x) => 6 * M(x) / (D * thick(x) ** 2);
    // The corner's own rise: a fillet's settles; a sharp corner's grows as the elements shrink.
    const K = r > 0 ? 1 + 0.18 * Math.sqrt(tb / r) : 1 + 0.55 * (5 / Math.max(h, 0.2)) ** 0.4;
    const reach = r > 0 ? 0.45 * Math.max(r, 1.2) : 1.1; const peak = r > 0 ? toe - 0.04 * r : tu;
    const root = nominal(toe) * K, edge = nominal(tu < toe ? tu : toe);
    function stress(p) {
      const across = 2 * p.y / D - 1; const wide = 1 - 0.015 * across * across - 0.05 * across ** 6;
      const spot = 0.38 * nominal(toe) * Math.exp(-Math.hypot(p.x, p.z) / 1.4); // the held face's lower edge
      if (p.x < tu - 1e-6) {
        const z = Math.min(p.z, zc); const s = (r > 0 ? edge : 0.45 * root) * Math.abs(2 * z / zc - 1) * (0.55 + 0.45 * p.x / tu);
        return (s * Math.exp(-Math.max(0, p.z - zc) / (0.8 * tu)) + spot) * wide;
      }
      if (p.z > tb + 1e-6 && (r === 0 || p.x <= tu + 1e-6)) return (r > 0 ? edge : 0.45 * root) * Math.exp(-Math.max(0, p.z - zc) / (0.8 * tu)) * wide;
      const t = thick(p.x); const zeta = Math.max(-1, Math.min(1, 2 * p.z / t - 1));
      const k = 1 + (K - 1) * Math.exp(-(((p.x - peak) / reach) ** 2)) * Math.max(0, zeta);
      let bend = nominal(p.x) * k * zeta;
      for (const c of base) { // a hole's own rise and shadow, bending along X
        const dx = p.x - c[0], dy = p.y - c[1]; const rho = Math.max(HOLE, Math.hypot(dx, dy)); const q = (HOLE / rho) ** 2; const c2 = (dx * dx - dy * dy) / (dx * dx + dy * dy + 1e-9);
        bend *= 1 + q * (0.8 * -c2 - 0.02);
      }
      const V = p.x >= toe ? (W - p.x) / L : 1; const shear = 1.5 * V / (D * t) * (1 - zeta * zeta);
      return (Math.sqrt(bend * bend + 3 * shear * shear) + spot) * wide;
    }
    const x0 = tu + 0.4 * r, Lb = W - x0, EI = E * D * tb ** 3 / 12, q = 1 / Lb;
    function move(p) {
      const s = p.x - x0; if (s <= 0) return V3(0, 0, 0);
      const w = -q * s * s * (6 * Lb * Lb - 4 * Lb * s + s * s) / (24 * EI), slope = -q * (12 * Lb * Lb * s - 12 * Lb * s * s + 4 * s ** 3) / (24 * EI);
      return V3(-(p.z - tb / 2) * slope, 0, w);
    }
    return { stress, move };
  }

  // The skin split fine enough to colour, each corner with its stress and movement for 1 N.
  function sample(geo, E, h) {
    const sk = skin(geo, h), f = field(geo, E, h); const pos = [], nor = [], st = [], mv = [], face = []; let top = { s: 0 }, far = { u: 0 }, low = { s: Infinity };
    for (const F of sk.faces) {
      const k = Math.max(1, Math.ceil(h / 1.1));
      const flat = new T.Vector3();
      for (const t of F.tris) {
        const [A, B, C] = t.map((i) => F.pts[i]);
        const at = (i, j) => { const a = (k - i - j) / k, b = i / k, c = j / k; return F.map(A[0] * a + B[0] * b + C[0] * c, A[1] * a + B[1] * b + C[1] * c); };
        const put = (P, Q, R) => {
          flat.copy(Q).sub(P).cross(R.clone().sub(P)).normalize();
          for (const p of [P, Q, R]) {
            pos.push(p.x, p.y, p.z); nor.push(flat.x, flat.y, flat.z); const s = f.stress(p), u = f.move(p); st.push(s); mv.push(u.x, u.y, u.z);
            if (s > top.s) top = { s, p, face: F.id }; if (s < low.s) low = { s, p, face: F.id }; const m = u.length(); if (m > far.u) far = { u: m, p, face: F.id };
          }
          face.push(F.id);
        };
        for (let i = 0; i < k; i++) for (let j = 0; j < k - i; j++) { put(at(i, j), at(i + 1, j), at(i, j + 1)); if (j < k - i - 1) put(at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)); }
      }
    }
    return { pos: new Float32Array(pos), nor: new Float32Array(nor), stress: new Float32Array(st), move: new Float32Array(mv), face, top, low, far, field: f, skin: sk };
  }

  // Counts for tetrahedra of that size, for the Mesh dialog's words. A rough rule, not a mesher's.
  function counts(volume, h) { const e = volume / (0.105 * h ** 3) + 900; const round = (n) => { const d = 10 ** Math.max(0, Math.floor(Math.log10(n)) - 1); return Math.round(n / d) * d; }; const nodes = e * 1.62; return { elements: round(e), nodes: round(nodes), unknowns: round(nodes * 3), gb: (nodes * 3) ** 1.32 * 7.5e-8 }; }

  window.SimField = { RAMP, rampAt, css, skin, sample, field, counts, HOLE };
})();
