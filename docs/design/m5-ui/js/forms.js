/* Draft (M6.17), Sweep (M6.22), Loft (M6.30), and Coil (M6.35): four sample parts, their stand-in cores
   (each refusal in docs/ports/draft.md's, sweep.md's, loft.md's, and helix.md's words, the codes and
   parameters theirs), the four dialogs, and their marks in the canvas. The types are as #679 builds the
   draft and #674 and #675 the helix, and as sweep.md §7 and loft.md §7 propose the sweep and the loft. */
(function () {
  const A = () => window.APP;
  const S = () => A().S;
  const esc = (s) => A().esc(s);
  const fmt = (n, d = 6) => A().fmt(n, d);
  const clone = (o) => JSON.parse(JSON.stringify(o));
  const T = THREE;
  const DEG = Math.PI / 180;
  const V3 = (x, y, z) => new T.Vector3(x, y, z);
  const icon = (n, c) => window.icon(n, c);
  let MENU = () => {};

  // ───────── The samples ─────────
  const SAMPLES = {
    tray: { file: 'tray.silico', rev: 6, title: 'Tray', desc: 'A rounded tray, its sides drafted 3° for the mould.' },
    pipe: { file: 'pipe-bend.silico', rev: 8, title: 'Pipe bend', desc: 'A flange and a tube swept up from it round a bend.' },
    transition: { file: 'transition.silico', rev: 11, title: 'Transition', desc: 'A square lofted to two circles on construction planes.' },
    spring: { file: 'spring.silico', rev: 3, title: 'Spring', desc: 'A wire coiled four turns about an axis.' },
  };
  const has = (kind) => !!SAMPLES[kind];
  const sk = (id, name, plane, inputs = []) => ({ id, type: 'sketch', name, plane, inputs });
  function features(kind, bare) {
    if (kind === 'tray') return [sk('s0000001', 'Tray outline', 'XY'), { id: 'p0000001', type: 'pad', name: 'Tray', inputs: ['s0000001'] },
      { id: 'w0000001', type: 'plane', name: 'Parting plane', inputs: [] }]
      .concat(bare ? [] : [{ id: 'd0000001', type: 'draft', name: 'Draft', inputs: ['p0000001'] }]);
    if (kind === 'pipe') return [sk('s0000001', 'Flange outline', 'XY'), { id: 'p0000001', type: 'pad', name: 'Flange', inputs: ['s0000001'] },
      sk('s0000002', 'Tube section', 'XY'), sk('s0000003', 'Bend', 'XZ'), sk('s0000004', 'Sharp bend', 'XZ')]
      .concat(bare ? [] : [{ id: 'e0000001', type: 'sweep', name: 'Tube', inputs: ['p0000001', 's0000002', 's0000003'] }]);
    if (kind === 'transition') return [sk('s0000001', 'Square', 'XY'), { id: 'w0000001', type: 'plane', name: 'Waist plane', inputs: [] }, sk('s0000002', 'Waist', 'Waist plane', ['w0000001']),
      { id: 'w0000002', type: 'plane', name: 'Top plane', inputs: [] }, sk('s0000003', 'Top', 'Top plane', ['w0000002']), sk('s0000004', 'Ring', 'Top plane', ['w0000002'])]
      .concat(bare ? [] : [{ id: 'l0000001', type: 'loft', name: 'Transition', inputs: ['s0000001', 's0000002', 's0000003'] }]);
    if (kind === 'spring') return [sk('s0000001', 'Wire', 'XZ')].concat(bare ? [] : [{ id: 'x0000001', type: 'helix', name: 'Spring', inputs: ['s0000001'] }]);
    return [];
  }
  // Each feature's fields as the document writes them, but `id`, `type`, `v`, and `name` (`written`).
  const TRAY_FACE = (c) => `p0000001.pad.Face(G s0000001.sketch.Edge.${c})`;
  const TRAY_TOP = 'p0000001.pad.Face(G s0000001.sketch.Face1)';
  const TRAY_BOTTOM = 'p0000001.pad.Face(M s0000001.sketch.Face1)';
  function params(kind, bare) {
    if (bare) return {};
    if (kind === 'tray') return { d0000001: { base: 'p0000001', faces: [TRAY_FACE('na000002')], angle: 3, neutral: 'xy', reversed: false } };
    if (kind === 'pipe') return { e0000001: { base: 'p0000001', sketch: 's0000002', path: 's0000003', orientation: 'follow' } };
    if (kind === 'transition') return { l0000001: { sections: ['s0000001', 's0000002', 's0000003'], ruled: false, closed: false } };
    if (kind === 'spring') return { x0000001: { sketch: 's0000001', axis: 'y_axis', extent: { type: 'pitch_turns', pitch: 5, turns: 4, reversed: false }, hand: 'right' } };
    return {};
  }
  // The transition's planes, as planes.js stores them (construction-planes.md §7.1).
  function planes(kind) {
    // The tray's parting plane, halfway up its sides: a draft's Pull Direction may be a construction plane (D7, as taken).
    if (kind === 'tray') return { w0000001: { method: { type: 'offset', from: 'xy', distance: 7.5 }, reversed: false } };
    if (kind !== 'transition') return {};
    return { w0000001: { method: { type: 'offset', from: 'xy', distance: 20 }, reversed: false }, w0000002: { method: { type: 'offset', from: 'xy', distance: 40 }, reversed: false } };
  }
  // What each sketch holds, for the stand-in: its plane, and its profile's region or its path's chain. Not
  // editable here (a prototype limit); in the app they're sketches like any other.
  const ARC = (id, c, r, a0, a1) => ({ id, kind: 'arc', c, r, a0, a1 });
  const LINE = (id, a, b) => ({ id, kind: 'line', a, b });
  const SKETCHES = {
    tray: { s0000001: { plane: 'XY', region: { shape: 'rrect', hw: 30, hh: 20, r: 6 } } },
    pipe: {
      s0000001: { plane: 'XY', region: { shape: 'square', h: 20 } },
      s0000002: { plane: 'XY', region: { shape: 'circle', r: 4, c: [0, 0] } },
      s0000003: { plane: 'XZ', path: { segs: [LINE('na000001', [0, 0], [0, 25]), ARC('na000002', [20, 25], 20, Math.PI, Math.PI / 2), LINE('na000003', [20, 45], [50, 45])], points: ['pa000001', 'pa000002', 'pa000003', 'pa000004'] } },
      s0000004: { plane: 'XZ', path: { segs: [LINE('na000001', [0, 0], [0, 30]), LINE('na000002', [0, 30], [35, 30])], points: ['pa000001', 'pa000002', 'pa000003'], corner: { point: 'pa000002', angle: 90 } } },
    },
    transition: {
      s0000001: { plane: 'XY', region: { shape: 'square', h: 20 } },
      s0000002: { plane: 'w0000001', region: { shape: 'circle', r: 14, c: [0, 0] } },
      s0000003: { plane: 'w0000002', region: { shape: 'circle', r: 10, c: [0, 0] } },
      s0000004: { plane: 'w0000002', region: { shape: 'ring', r: 10, hole: 5, c: [0, 0] } },
    },
    spring: { s0000001: { plane: 'XZ', region: { shape: 'circle', r: 1, c: [10, 0] }, lines: [{ id: 'na000002', a: [20, 0], b: [20, 20], construction: true }] } },
  };
  const sketchOf = (d, id) => (SKETCHES[d.kind] || {})[id] || null;
  const ORIGIN_FRAME = { XY: { o: [0, 0, 0], U: [1, 0, 0], V: [0, 1, 0] }, XZ: { o: [0, 0, 0], U: [1, 0, 0], V: [0, 0, 1] }, YZ: { o: [0, 0, 0], U: [0, 1, 0], V: [0, 0, 1] } };
  function frameOf(K, cplanes) {
    if (ORIGIN_FRAME[K.plane]) return ORIGIN_FRAME[K.plane];
    const p = cplanes && cplanes[K.plane]; return p ? { o: p.o, U: p.x, V: p.y } : null;
  }
  const at3 = (F, u, v) => V3(F.o[0] + F.U[0] * u + F.V[0] * v, F.o[1] + F.U[1] * u + F.V[1] * v, F.o[2] + F.U[2] * u + F.V[2] * v);
  // A region's loops as polylines in its sketch's coordinates (the outer loop counter-clockwise).
  function regionLoop(R, n = 64) {
    const pts = [];
    if (R.shape === 'circle' || R.shape === 'ring') for (let i = 0; i < n; i++) { const t = (i / n) * 2 * Math.PI; pts.push([R.c[0] + R.r * Math.cos(t), R.c[1] + R.r * Math.sin(t)]); }
    else if (R.shape === 'square') pts.push([-R.h, -R.h], [R.h, -R.h], [R.h, R.h], [-R.h, R.h]);
    return pts;
  }
  const holesOf = (K) => (K && K.region && K.region.shape === 'ring' ? 1 : 0);

  // ───────── Mesh helpers ─────────
  function triArea(g) {
    const p = g.attributes.position, idx = g.index; let a = 0; const P = V3(0, 0, 0), Q = V3(0, 0, 0), R = V3(0, 0, 0);
    const n = idx ? idx.count : p.count;
    for (let i = 0; i < n; i += 3) {
      const ia = idx ? idx.getX(i) : i, ib = idx ? idx.getX(i + 1) : i + 1, ic = idx ? idx.getX(i + 2) : i + 2;
      P.fromBufferAttribute(p, ia); Q.fromBufferAttribute(p, ib); R.fromBufferAttribute(p, ic); a += Q.sub(P).cross(R.sub(P)).length() / 2;
    }
    return a;
  }
  // A surface through rows of points, each row as long as the others.
  function grid(rows, closed) {
    const pos = []; const idx = []; const w = rows[0].length;
    for (const r of rows) for (const p of r) pos.push(p.x, p.y, p.z);
    const cols = closed ? w : w - 1;
    for (let i = 0; i < rows.length - 1; i++) for (let j = 0; j < cols; j++) {
      const a = i * w + j, b = i * w + ((j + 1) % w), c = (i + 1) * w + j, e = (i + 1) * w + ((j + 1) % w);
      idx.push(a, b, e, a, e, c);
    }
    const g = new T.BufferGeometry(); g.setAttribute('position', new T.Float32BufferAttribute(pos, 3)); g.setIndex(idx); g.computeVertexNormals();
    return g;
  }
  // A planar face from a polygon (and holes) in a frame o, U, V.
  function flat(outer, holes, o, U, Vv) {
    const s = new T.Shape(outer.map(([x, y]) => new T.Vector2(x, y)));
    for (const h of holes || []) s.holes.push(new T.Path(h.map(([x, y]) => new T.Vector2(x, y))));
    const g = new T.ShapeGeometry(s, 24); const N = V3(0, 0, 0).crossVectors(U, Vv);
    g.applyMatrix4(new T.Matrix4().makeBasis(U, Vv, N).setPosition(o));
    return { geom: g, frame: { o: o.clone(), U: U.clone(), V: Vv.clone(), N } };
  }
  const circle2 = (c, r, n = 48, rev) => { const p = []; for (let i = 0; i < n; i++) { const t = (rev ? -1 : 1) * (i / n) * 2 * Math.PI; p.push([c[0] + r * Math.cos(t), c[1] + r * Math.sin(t)]); } return p; };
  function model() {
    const m = { faces: [], edges: [], verts: [] }; let fi = 1, ei = 1, vi = 1;
    m.face = (stable, maker, kind, geom, extra) => { const f = Object.assign({ id: 'Face' + fi++, stable, maker, kind, geom, area: triArea(geom) }, extra || {}); m.faces.push(f); return f; };
    m.edge = (pts, kind, maker, stable, extra) => { let L = 0; for (let i = 1; i < pts.length; i++) L += pts[i].distanceTo(pts[i - 1]); const e = Object.assign({ id: 'Edge' + ei++, pts, kind, maker, stable, length: L }, extra || {}); m.edges.push(e); return e; };
    m.vert = (p, maker, stable) => m.verts.push({ id: 'Vertex' + vi++, p, maker, stable });
    return m;
  }
  function finish(m, volume) {
    const box = new T.Box3(); for (const f of m.faces) { f.geom.computeBoundingBox(); box.union(f.geom.boundingBox); }
    const sz = box.getSize(V3(0, 0, 0));
    return { faces: m.faces, edges: m.edges, verts: m.verts, volume, area: m.faces.reduce((s, f) => s + f.area, 0), bbox: [sz.x, sz.y, sz.z], hasFillet: false };
  }

  // ───────── The tray, drafted (draft.md §7.2: each face turned about its line on the neutral plane) ─────────
  const TRAY = { hw: 30, hh: 20, r: 6, h: 15, cx: 24, cy: 14 };
  const LINES = { na000001: { n: [0, -1] }, na000002: { n: [1, 0] }, na000003: { n: [0, 1] }, na000004: { n: [-1, 0] } };
  const ARCS = { na000005: { c: [24, -14], a0: -90 }, na000006: { c: [24, 14], a0: 0 }, na000007: { c: [-24, 14], a0: 90 }, na000008: { c: [-24, -14], a0: 180 } };
  const SIDES = Object.keys(LINES).concat(Object.keys(ARCS));
  // The ends of each line, inset by e, in the sketch's (x, y).
  function lineEnds(c, e) {
    const { cx, cy, hw, hh } = TRAY;
    return { na000001: [[-cx, -hh + e], [cx, -hh + e]], na000002: [[hw - e, -cy], [hw - e, cy]], na000003: [[cx, hh - e], [-cx, hh - e]], na000004: [[-hw + e, cy], [-hw + e, -cy]] }[c];
  }
  function rrect(e, n = 12) {
    const pts = []; const r = TRAY.r - e;
    for (const [c, l] of [['na000005', 'na000002'], ['na000006', 'na000003'], ['na000007', 'na000004'], ['na000008', 'na000001']]) {
      const A0 = ARCS[c]; for (let i = 0; i <= n; i++) { const t = (A0.a0 + (90 * i) / n) * DEG; pts.push([A0.c[0] + r * Math.cos(t), A0.c[1] + r * Math.sin(t)]); }
      void l;
    }
    return pts;
  }
  const rrArea = (e) => (2 * (TRAY.hw - e)) * (2 * (TRAY.hh - e)) - (4 - Math.PI) * (TRAY.r - e) ** 2;
  function buildTray(g) {
    const m = model(); const H = TRAY.h; const dr = g.draft;
    const e0 = dr ? dr.e0 : 0, e1 = dr ? dr.e1 : 0;
    const name = (s) => (g.unstable && s === TRAY_FACE('na000002') ? s + '~2' : s);
    for (const c of Object.keys(LINES)) {
      const [a0, b0] = lineEnds(c, e0), [a1, b1] = lineEnds(c, e1);
      const rows = [[V3(a0[0], a0[1], 0), V3(b0[0], b0[1], 0)], [V3(a1[0], a1[1], H), V3(b1[0], b1[1], H)]];
      const n = V3(0, 0, 0).subVectors(rows[0][1], rows[0][0]).cross(V3(0, 0, 0).subVectors(rows[1][0], rows[0][0])).normalize();
      const f = m.face(name(TRAY_FACE(c)), 'p0000001', 'plane', grid(rows), { normal: [n.x, n.y, n.z].map((v) => Math.round(v * 1e9) / 1e9 + 0), frame: { o: rows[0][0].clone(), U: V3(0, 0, 0).subVectors(rows[0][1], rows[0][0]).normalize(), V: V3(0, 0, 1), N: n }, side: c });
      if (g.unstable && c === 'na000002') f.unstable = true;
    }
    for (const c of Object.keys(ARCS)) {
      const A0 = ARCS[c]; const rows = [];
      for (const [z, e] of [[0, e0], [H, e1]]) { const row = []; for (let i = 0; i <= 12; i++) { const t = (A0.a0 + (90 * i) / 12) * DEG; row.push(V3(A0.c[0] + (TRAY.r - e) * Math.cos(t), A0.c[1] + (TRAY.r - e) * Math.sin(t), z)); } rows.push(row); }
      m.face(TRAY_FACE(c), 'p0000001', e0 === e1 ? 'cylinder' : 'cone', grid(rows), { radius: TRAY.r - (e0 + e1) / 2, axis: [0, 0, 1], center: A0.c, side: c });
    }
    const top = flat(rrect(e1, 16), null, V3(0, 0, H), V3(1, 0, 0), V3(0, 1, 0));
    m.face(TRAY_TOP, 'p0000001', 'plane', top.geom, { frame: top.frame, normal: [0, 0, 1], side: 'top' });
    const bot = flat(rrect(e0, 16), null, V3(0, 0, 0), V3(1, 0, 0), V3(0, -1, 0).negate());
    m.face(TRAY_BOTTOM, 'p0000001', 'plane', bot.geom, { frame: bot.frame, normal: [0, 0, -1], side: 'bottom' });
    for (const [z, e, cap] of [[0, e0, 'M s0000001.sketch.Face1'], [H, e1, 'G s0000001.sketch.Face1']]) {
      for (const c of Object.keys(LINES)) { const [a, b] = lineEnds(c, e); m.edge([V3(a[0], a[1], z), V3(b[0], b[1], z)], 'line', 'p0000001', `p0000001.pad.Edge(G s0000001.sketch.Edge.${c}, ${cap})`); }
      for (const c of Object.keys(ARCS)) { const A0 = ARCS[c]; const pts = []; for (let i = 0; i <= 12; i++) { const t = (A0.a0 + (90 * i) / 12) * DEG; pts.push(V3(A0.c[0] + (TRAY.r - e) * Math.cos(t), A0.c[1] + (TRAY.r - e) * Math.sin(t), z)); } m.edge(pts, 'arc', 'p0000001', `p0000001.pad.Edge(G s0000001.sketch.Edge.${c}, ${cap})`, { radius: TRAY.r - e }); }
    }
    // Where each line meets its arcs: the pad's side edges from the sketch's points, tangent edges.
    let k = 1;
    for (const c of Object.keys(LINES)) for (const end of [0, 1]) {
      const p0 = lineEnds(c, e0)[end], p1 = lineEnds(c, e1)[end]; const pid = 'pa' + String(k++).padStart(6, '0');
      m.edge([V3(p0[0], p0[1], 0), V3(p1[0], p1[1], H)], 'line', 'p0000001', `p0000001.pad.Edge(G s0000001.sketch.Vertex.${pid})`, { tangent: true });
      m.vert(V3(p0[0], p0[1], 0), 'p0000001'); m.vert(V3(p1[0], p1[1], H), 'p0000001');
    }
    // The volume: the section's area is quadratic in z, so Simpson's rule is exact.
    const vol = (H / 6) * (rrArea(e0) + 4 * rrArea((e0 + e1) / 2) + rrArea(e1));
    return finish(m, vol);
  }

  // ───────── The pipe: the flange, and the tube swept along Bend ─────────
  function pathPoints(K, F, step = 1.5) {
    // Each curve sampled from the path's start, with its tangent: [{ id, pts: [{p, t}] }] in 3D.
    const out = [];
    for (const s of K.path.segs) {
      const pts = [];
      if (s.kind === 'line') {
        const L = Math.hypot(s.b[0] - s.a[0], s.b[1] - s.a[1]); const n = Math.max(1, Math.ceil(L / 10)); const tu = [(s.b[0] - s.a[0]) / L, (s.b[1] - s.a[1]) / L];
        for (let i = 0; i <= n; i++) { const u = s.a[0] + (s.b[0] - s.a[0]) * (i / n), v = s.a[1] + (s.b[1] - s.a[1]) * (i / n); pts.push({ p: at3(F, u, v), t: at3({ o: [0, 0, 0], U: F.U, V: F.V }, tu[0], tu[1]) }); }
      } else {
        const sweep = s.a1 - s.a0; const n = Math.max(8, Math.ceil(Math.abs(sweep) * s.r / step)); const dir = Math.sign(sweep);
        for (let i = 0; i <= n; i++) { const a = s.a0 + sweep * (i / n); pts.push({ p: at3(F, s.c[0] + s.r * Math.cos(a), s.c[1] + s.r * Math.sin(a)), t: at3({ o: [0, 0, 0], U: F.U, V: F.V }, -Math.sin(a) * dir, Math.cos(a) * dir) }); }
      }
      out.push({ id: s.id, kind: s.kind, pts });
    }
    return out;
  }
  const segLength = (s) => (s.kind === 'line' ? Math.hypot(s.b[0] - s.a[0], s.b[1] - s.a[1]) : Math.abs(s.a1 - s.a0) * s.r);
  const FLANGE = { h: 20, t: 5 };
  const FL_SIDE = { y0: 'na000001', x1: 'na000002', y1: 'na000003', x0: 'na000004' };
  function buildPipe(g) {
    const m = model(); const { h, t } = FLANGE; const sw = g.sweep; const r = sw ? sw.r : 0;
    const flName = (c) => `p0000001.pad.Face(G s0000001.sketch.Edge.${c})`;
    const sq = [[-h, -h], [h, -h], [h, h], [-h, h]];
    const hole = sw ? [circle2([0, 0], r, 48, true)] : null;
    const top = flat(sq, hole, V3(0, 0, t), V3(1, 0, 0), V3(0, 1, 0));
    m.face('p0000001.pad.Face(G s0000001.sketch.Face1)', 'p0000001', 'plane', top.geom, { frame: top.frame, normal: [0, 0, 1] });
    const bot = flat(sq, sw && sw.op === 'cut' ? hole : null, V3(0, 0, 0), V3(1, 0, 0), V3(0, 1, 0));
    m.face('p0000001.pad.Face(M s0000001.sketch.Face1)', 'p0000001', 'plane', bot.geom, { frame: bot.frame, normal: [0, 0, -1] });
    const corners = [V3(-h, -h, 0), V3(h, -h, 0), V3(h, h, 0), V3(-h, h, 0)];
    ['y0', 'x1', 'y1', 'x0'].forEach((k, i) => {
      const a = corners[i], b = corners[(i + 1) % 4];
      const n = [[0, -1, 0], [1, 0, 0], [0, 1, 0], [-1, 0, 0]][i];
      const rows = [[a, b], [V3(a.x, a.y, t), V3(b.x, b.y, t)]];
      m.face(flName(FL_SIDE[k]), 'p0000001', 'plane', grid(rows), { normal: n, frame: { o: a.clone(), U: V3(0, 0, 0).subVectors(b, a).normalize(), V: V3(0, 0, 1), N: V3(...n) } });
      for (const z of [0, t]) m.edge([V3(a.x, a.y, z), V3(b.x, b.y, z)], 'line', 'p0000001', `p0000001.pad.Edge(G s0000001.sketch.Edge.${FL_SIDE[k]}, ${z ? 'G' : 'M'} s0000001.sketch.Face1)`);
      m.edge([a, V3(a.x, a.y, t)], 'line', 'p0000001', `p0000001.pad.Edge(G s0000001.sketch.Vertex.pa00000${i + 1})`);
      m.vert(a, 'p0000001'); m.vert(V3(a.x, a.y, t), 'p0000001');
    });
    let vol = 4 * h * h * t;
    if (sw) {
      const W = (seg) => `e0000001.${sw.word}.Face(G ${sw.sketch}.sketch.Edge.na000001, G ${sw.path}.sketch.Edge.${seg})`;
      if (sw.op === 'cut') {
        const rows = [0, t].map((z) => circle2([0, 0], r, 48).map(([x, y]) => V3(x, y, z)));
        m.face(W('na000001'), 'e0000001', 'cylinder', grid(rows, true), { radius: r, axis: [0, 0, 1], center: [0, 0] });
        for (const z of [0, t]) m.edge(circle2([0, 0], r, 48).concat([[r, 0]]).map(([x, y]) => V3(x, y, z)), 'circle', 'e0000001', `e0000001.sweep_cut.Edge(G ${sw.sketch}.sketch.Edge.na000001, ${z ? 'G' : 'M'} p0000001.pad.Face(${z ? 'G' : 'M'} s0000001.sketch.Face1))`, { radius: r, center: [0, 0, z] });
        vol -= Math.PI * r * r * t;
      } else {
        // The tube, from where it leaves the flange's top, ring by ring along the path (Follow: the profile square
        // to the path, the path's plane's normal its binormal).
        const B = V3(0, 1, 0); let first = true; let last = null;
        for (const seg of sw.segs) {
          const pts = seg.pts.filter((q) => q.p.z >= t - 1e-9 || seg !== sw.segs[0]);
          if (first && pts[0].p.z > t + 1e-9) pts.unshift({ p: V3(0, 0, t), t: V3(0, 0, 1) });
          first = false;
          const rows = pts.map((q) => { const N = V3(0, 0, 0).crossVectors(B, q.t).normalize(); return circle2([0, 0], r, 32).map(([a, b]) => q.p.clone().addScaledVector(N, a).addScaledVector(B, b)); });
          m.face(W(seg.id), 'e0000001', seg.kind === 'line' ? 'cylinder' : 'torus', grid(rows, true), { radius: r });
          last = { q: pts[pts.length - 1], rows };
          const ring = rows[rows.length - 1].concat([rows[rows.length - 1][0]]);
          const k = sw.segs.indexOf(seg);
          if (k < sw.segs.length - 1) m.edge(ring, 'circle', 'e0000001', `e0000001.sweep.Edge(G ${sw.path}.sketch.Vertex.${sw.points[k + 1]}, G ${sw.sketch}.sketch.Edge.na000001)`, { radius: r });
        }
        m.edge(circle2([0, 0], r, 48).concat([[r, 0]]).map(([x, y]) => V3(x, y, t)), 'circle', 'e0000001', `e0000001.sweep.Edge(G ${sw.sketch}.sketch.Edge.na000001, G p0000001.pad.Face(G s0000001.sketch.Face1))`, { radius: r, center: [0, 0, t] });
        // The end face: the profile's region where the path ends, named as a pad's top.
        const q = last.q; const N = V3(0, 0, 0).crossVectors(B, q.t).normalize();
        const end = flat(circle2([0, 0], r, 48), null, q.p, N, B);
        m.face(`e0000001.sweep.Face(G ${sw.sketch}.sketch.Face1)`, 'e0000001', 'plane', end.geom, { frame: end.frame, normal: [q.t.x, q.t.y, q.t.z].map((v) => Math.round(v * 1e9) / 1e9 + 0) });
        m.edge(last.rows[last.rows.length - 1].concat([last.rows[last.rows.length - 1][0]]), 'circle', 'e0000001', `e0000001.sweep.Edge(G ${sw.sketch}.sketch.Edge.na000001)`, { radius: r });
        vol += Math.PI * r * r * (sw.length - t);
      }
    }
    return finish(m, vol);
  }

  // ───────── The transition: the loft, its sections matched by the core (loft.md decision 3) ─────────
  // A section's point at angle θ from its centre, on the ray (a star-shaped loop, as the core cuts it).
  function rayPoint(R, th) {
    if (R.shape === 'square') { const r = R.h / Math.max(Math.abs(Math.cos(th)), Math.abs(Math.sin(th))); return [r * Math.cos(th), r * Math.sin(th)]; }
    return [R.c[0] + R.r * Math.cos(th), R.c[1] + R.r * Math.sin(th)];
  }
  // Where the matching cuts: each section's vertices' angles (a square's corners, a circle's vertex at 0), as columns.
  const vertexAngles = (R) => (R.shape === 'square' ? [45, 135, 225, 315] : [0]);
  const SQ_CORNER = { 45: 'pa000003', 135: 'pa000004', 225: 'pa000001', 315: 'pa000002' };
  const SQ_SIDE = (th) => (th < 45 || th >= 315 ? 'na000002' : th < 135 ? 'na000003' : th < 225 ? 'na000004' : 'na000001');
  function curveAt(sec, th) { return sec.R.shape === 'square' ? `${sec.id}.sketch.Edge.${SQ_SIDE(th)}` : `${sec.id}.sketch.Edge.na000001`; }
  function pointAt(sec, th) { return sec.R.shape === 'square' ? (SQ_CORNER[th] ? `${sec.id}.sketch.Vertex.${SQ_CORNER[th]}` : null) : th === 0 ? `${sec.id}.sketch.Vertex(U ${sec.id}.sketch.Edge.na000001)` : null; }
  function buildTransition(g) {
    const m = model(); const L = g.loft; const secs = L.sections; const n = secs.length;
    const cols = [...new Set(secs.flatMap((s) => vertexAngles(s.R)))].sort((a, b) => a - b);
    const spans = cols.map((a, i) => [a, i + 1 < cols.length ? cols[i + 1] : cols[0] + 360]);
    // The path from section to section: its 3D point, ruled piecewise straight, smooth one curve through them all.
    const P3 = (sec, th) => { const [u, v] = rayPoint(sec.R, th * DEG); return at3(sec.F, u, v); };
    const lag = (pts, s) => { let x = V3(0, 0, 0); for (let i = 0; i < pts.length; i++) { let w = 1; for (let j = 0; j < pts.length; j++) if (j !== i) w *= (s - j) / (i - j); x.addScaledVector(pts[i], w); } return x; };
    const along = (th, s) => { const pts = secs.map((sec) => P3(sec, th)); if (L.ruled || n === 2) { const i = Math.min(n - 2, Math.floor(s)); return pts[i].clone().lerp(pts[i + 1], s - i); } return lag(pts, s); };
    const cause = (th) => { for (const sec of secs) { const p = pointAt(sec, th); if (p) return p; } return null; };
    const walls = L.ruled ? secs.slice(0, -1).map((_, i) => [i, i + 1]) : [[0, n - 1]];
    for (const [i0, i1] of walls) {
      const names = spans.map(([a]) => `G ${curveAt(secs[i0], a + 0.5)}, G ${curveAt(secs[i1], a + 0.5)}`);
      spans.forEach(([a, b], k) => {
        const dup = names.filter((x) => x === names[k]).length > 1;
        const nm = `l0000001.${L.word}.Face(${dup ? `G ${cause(a % 360)}, ` : ''}${names[k]})`;
        const steps = Math.max(2, Math.ceil((b - a) / 5)); const rows = [];
        const s0 = L.ruled ? i0 : 0, s1 = L.ruled ? i1 : n - 1;
        for (let r = 0; r <= 10 * (s1 - s0); r++) { const s = s0 + r / 10; const row = []; for (let j = 0; j <= steps; j++) row.push(along(a + ((b - a) * j) / steps, s)); rows.push(row); }
        m.face(nm, 'l0000001', 'surface', grid(rows));
      });
    }
    // The side edges, one a column (each span ruled, or through every section smooth).
    for (const a of cols) {
      for (const [i0, i1] of walls) {
        const pts = []; const s0 = L.ruled ? i0 : 0, s1 = L.ruled ? i1 : n - 1;
        for (let r = 0; r <= 10 * (s1 - s0); r++) pts.push(along(a, s0 + r / 10));
        const ends = secs.slice(i0, i1 + 1).filter((_, j) => L.ruled || j === 0 || j === i1 - i0 || true).map((sec) => pointAt(sec, a) || curveAt(sec, a + 0.5));
        m.edge(pts, 'curve', 'l0000001', `l0000001.${L.word}.Edge(${ends.map((x) => 'G ' + x).join(', ')})`);
      }
    }
    // The ends: the first section's region (modified), the last's (generated), as a pad's.
    const ring = (sec) => { const out = []; for (const [a, b] of spans) for (let j = 0; j < Math.ceil((b - a) / 5); j++) { const th = (a + ((b - a) * j) / Math.ceil((b - a) / 5)) * DEG; out.push(rayPoint(sec.R, th)); } return out; };
    for (const [sec, kind] of [[secs[0], 'M'], [secs[n - 1], 'G']]) {
      const F = sec.F; const pts = ring(sec);
      const f = flat(pts, null, V3(...F.o), V3(...F.U), V3(...F.V));
      m.face(`l0000001.${L.word}.Face(${kind} ${sec.id}.sketch.Face1)`, 'l0000001', 'plane', f.geom, { frame: f.frame, normal: kind === 'M' ? [0, 0, -1] : [0, 0, 1] });
      m.edge(pts.concat([pts[0]]).map(([u, v]) => at3(F, u, v)), 'curve', 'l0000001', `l0000001.${L.word}.Edge(U l0000001.${L.word}.Face(${kind} ${sec.id}.sketch.Face1))`);
    }
    // The volume: each section's area along the loft's height, by Simpson's rule over its own samples.
    const areaAt = (s) => { const pts = []; for (const [a, b] of spans) for (let j = 0; j < 24; j++) { const p = along(a + ((b - a) * j) / 24, s); pts.push(p); } let A2 = 0; for (let i = 0; i < pts.length; i++) { const p = pts[i], q = pts[(i + 1) % pts.length]; A2 += p.x * q.y - q.x * p.y; } return { A: Math.abs(A2) / 2, z: pts[0].z }; };
    const N2 = 40 * (n - 1); let vol = 0;
    for (let i = 0; i < N2; i += 2) { const s = (x) => (x / N2) * (n - 1); const a = areaAt(s(i)), b = areaAt(s(i + 1)), c = areaAt(s(i + 2)); vol += ((c.z - a.z) / 6) * (a.A + 4 * b.A + c.A); }
    return finish(m, Math.abs(vol));
  }

  // ───────── The spring: the profile turned about its axis and moved along it (helix.md §7.3) ─────────
  function buildSpring(g) {
    const m = model(); const Hx = g.helix; const word = Hx.word;
    const total = Hx.turns; const steps = Math.ceil(total * 48); const spin = (Hx.hand === 'right' ? 1 : -1) * (Hx.reversed ? -1 : 1);
    const place = (phi, rr, z) => V3(Hx.ax + rr * Math.cos(spin * phi), rr * Math.sin(spin * phi), z + (Hx.reversed ? -1 : 1) * Hx.pitch * phi / (2 * Math.PI));
    const ringAt = (phi) => circle2([Hx.rho, 0], Hx.r, 24).map(([rr, z]) => place(phi, rr, z));
    const whole = Math.floor(total + 1e-12); const parts = whole + (total - whole > 1e-9 ? 1 : 0);
    for (let k = 1; k <= parts; k++) {
      const p0 = (k - 1) * 2 * Math.PI, p1 = Math.min(k, total) * 2 * Math.PI; const rows = [];
      const n = Math.max(2, Math.ceil(((p1 - p0) / (2 * Math.PI)) * 48));
      for (let i = 0; i <= n; i++) rows.push(ringAt(p0 + ((p1 - p0) * i) / n));
      m.face(`x0000001.${word}.Face(G turn${k} ${Hx.sketch}.sketch.Edge.na000001)`, 'x0000001', 'surface', grid(rows, true));
      const seam = []; for (let i = 0; i <= n; i++) seam.push(place(p0 + ((p1 - p0) * i) / n, Hx.rho + Hx.r, 0));
      m.edge(seam, 'curve', 'x0000001', `x0000001.${word}.Edge(G turn${k} ${Hx.sketch}.sketch.Vertex(U ${Hx.sketch}.sketch.Edge.na000001))`);
      if (k < parts) { const rg = ringAt(p1); m.edge(rg.concat([rg[0]]), 'circle', 'x0000001', `x0000001.${word}.Edge(G turn${k} ${Hx.sketch}.sketch.Edge.na000001)`, { radius: Hx.r }); }
    }
    void steps;
    for (const [phi, k] of [[0, 'M'], [total * 2 * Math.PI, 'G']]) {
      const c = place(phi, Hx.rho, 0); const U = V3(Math.cos(spin * phi), Math.sin(spin * phi), 0); const Vv = V3(0, 0, 1);
      const f = flat(circle2([0, 0], Hx.r, 48), null, c, U, Vv);
      m.face(`x0000001.${word}.Face(${k} ${Hx.sketch}.sketch.Face1)`, 'x0000001', 'plane', f.geom, { frame: f.frame });
      const rg = ringAt(phi); m.edge(rg.concat([rg[0]]), 'circle', 'x0000001', `x0000001.${word}.Edge(${k} ${Hx.sketch}.sketch.Edge.na000001)`, { radius: Hx.r });
    }
    // Pappus for a screw motion of a profile in its meridian plane: the area times its centroid's circle, per turn.
    return finish(m, Math.PI * Hx.r * Hx.r * 2 * Math.PI * Math.abs(Hx.rho) * total);
  }
  function build(gp) {
    if (!gp) return null;
    if (gp.kind === 'tray') return buildTray(gp);
    if (gp.kind === 'pipe') return buildPipe(gp);
    if (gp.kind === 'transition') return gp.loft ? buildTransition(gp) : null;
    if (gp.kind === 'spring') return gp.helix ? buildSpring(gp) : null;
    return null;
  }

  // ───────── The stand-in core ─────────
  const NANO = (x) => Math.round(x * 1e9);
  // A draft's neutral plane as the stand-in places it: its height and the pull's sense along z.
  // A construction plane's normal is the pull, its height the plane's (the stand-in takes planes square to z only).
  function neutralOf(n, cplanes) {
    if (n === 'xy') return { zn: 0, pz: 1, label: 'XY' };
    const p = cplanes && cplanes[n];
    if (p) return Math.abs(Math.abs(p.n[2]) - 1) < 1e-12 ? { zn: p.d * p.n[2], pz: p.n[2], label: n } : null;
    if (n === TRAY_TOP) return { zn: TRAY.h, pz: 1, label: 'the top' };
    if (n === TRAY_BOTTOM) return { zn: 0, pz: -1, label: 'the bottom' };
    return null;
  }
  // The draft's inset of the sides at height z (positive inward): each face turned about its line on the neutral
  // plane, leaning away from the pull's side, or toward it where reversed (draft.md §7.2, its sense in words).
  const insetAt = (P, N, z) => (P.reversed ? -1 : 1) * (z - N.zn) * N.pz * Math.tan(P.angle * DEG);
  function draftGate(f, P) {
    const out = [];
    if (!P.faces.length) out.push({ code: 'invalid_input', title: `${f.name} drafts no face`, message: `draft ${f.id} drafts no face`, param: 'faces', fix: `name at least one face of ${P.base}'s solid to draft, as query or elements gives it` });
    const nd = NANO(P.angle);
    if (!(nd > 5729577 && nd < 90e9)) out.push({ code: 'invalid_input', title: `${f.name}'s angle is out of range`, message: `draft angle must be above 1e-4 radians (0.005729578°) and below 90°, got ${fmt(P.angle, 9)}`, param: 'angle', fix: 'give the draft an angle between 0.005729578° and 90°; to lean the faces the other way, set reversed' });
    const i = P.faces.indexOf(P.neutral);
    if (i >= 0) out.push({ code: 'invalid_input', title: `${f.name}'s neutral face is among its faces`, message: `draft ${f.id}'s neutral plane, ${P.neutral}, is faces.${i}: a face can't be drafted about its own plane`, elements: [P.neutral], param: 'neutral', fix: 'take the face out of faces, or draft about another plane' });
    return out;
  }
  function evaluate(d, health, problems) {
    const ok = (id) => health[id] === 'healthy';
    // Planes offset from an origin plane are placed first, as the sections and the draft use them; a part with a
    // plane on its solid's elements places its planes after the solid, from it.
    const early = d.features.filter((f) => f.type === 'plane').every((f) => { const m = d.cp[f.id] && d.cp[f.id].method; return m && m.type === 'offset' && ['xy', 'xz', 'yz'].includes(m.from); });
    let cplanes = early ? PL.evaluate(d, health, problems, null) : {};
    const fail = (id, pr) => { health[id] = 'error'; problems.push(Object.assign({ feature: id, severity: 'error', elements: [], param: null }, pr)); };
    const geo = { kind: d.kind, unstable: d.scenario === 'unstable', solid: false, info: {} };
    for (const f of d.features) {
      if (health[f.id] === 'healthy' && f.inputs.some((i) => ['error', 'blocked'].includes(health[i]))) { health[f.id] = 'blocked'; continue; }
      if (!ok(f.id)) continue;
      if (f.type === 'plane') continue;
      if (f.type === 'sketch') { const K = sketchOf(d, f.id); if (K && !frameOf(K, cplanes)) health[f.id] = 'blocked'; continue; }
      if (f.type === 'pad') { geo.solid = true; continue; }
      const P = d.fm[f.id]; if (!P) continue;
      if (f.type === 'draft') {
        const g = draftGate(f, P); if (g.length) { health[f.id] = 'error'; g.forEach((x) => problems.push(Object.assign({ feature: f.id, severity: 'error', elements: [], gate: true }, x))); continue; }
        const N = neutralOf(P.neutral, cplanes);
        const flatOnes = P.faces.map((x, i) => [x, i]).filter(([x]) => x === TRAY_TOP || x === TRAY_BOTTOM);
        if (flatOnes.length) {
          const [x, i] = flatOnes[0];
          fail(f.id, { code: 'kernel_failed', title: `${f.name} can't draft the ${x === TRAY_TOP ? 'top' : 'bottom'}`, message: `the draft can't draft ${x}: it lies parallel to the neutral plane, so there's no line to turn it about`, elements: [x], param: `faces.${i}`, fix: 'leave the face out: a face parallel to the neutral plane has no draft' });
          continue;
        }
        const e0 = insetAt(P, N, 0), e1 = insetAt(P, N, TRAY.h);
        if (Math.max(e0, e1) >= TRAY.r - 1e-9) {
          const z = e1 >= e0 ? TRAY.h : 0;
          fail(f.id, { code: 'kernel_failed', title: `${f.name} can't be built at ${fmt(P.angle)}°`, message: `the draft can't make ${P.base}'s sides ${fmt(P.angle)}° off the pull: OCCT couldn't recompute p0000001.pad.Edge(G s0000001.sketch.Edge.na000005, ${z ? 'G' : 'M'} s0000001.sketch.Face1) (EdgeRecomputation), where faces meet before their ends`, elements: [`p0000001.pad.Edge(G s0000001.sketch.Edge.na000005, ${z ? 'G' : 'M'} s0000001.sketch.Face1)`], param: 'angle', fix: `make the angle smaller: drafted faces that would meet across the part, or shrink a face to nothing, can't be built (below ${fmt(Math.atan(TRAY.r / TRAY.h) / DEG, 3)}° here)` });
          continue;
        }
        // OCCT drafts every face tangent to a named one (decision 4): here, all eight sides go together.
        const named = new Set(P.faces);
        geo.draft = { e0, e1, states: Object.fromEntries(SIDES.map((c) => [TRAY_FACE(c), named.has(TRAY_FACE(c)) ? 'named' : 'tangent'])) };
        geo.info[f.id] = { named: P.faces.length, tangent: SIDES.length - P.faces.length };
        continue;
      }
      if (f.type === 'sweep' || f.type === 'sweep_cut') {
        const word = f.type; const id = f.id;
        if (P.path === P.sketch) { fail(id, { gate: true, code: 'invalid_input', title: `${f.name}'s path is its profile`, message: `sweep ${id}'s path is its profile's sketch, ${P.sketch}: a sweep's path is another sketch`, param: 'path', fix: 'pick another sketch as the path' }); continue; }
        const K = sketchOf(d, P.sketch), Q = sketchOf(d, P.path);
        if (!K.region) { fail(id, { code: 'invalid_input', title: `${A().featName(d, P.sketch)} has no profile`, message: `sketch ${P.sketch} has no profile: its curves end at points ${K.path.points[0]} and ${K.path.points[K.path.points.length - 1]} without closing, so they bound no region`, elements: [K.path.points[0], K.path.points[K.path.points.length - 1]], param: 'sketch', fix: 'pick a sketch whose curves close round a region' }); continue; }
        if (!Q.path) {
          const loop = Q.region.shape === 'square' ? { pt: 'pa000001', why: 'has a corner at point pa000001 (the curves meet at 90°): a sweep follows a smooth path' } : { pt: null, why: 'lies in the profile\'s plane, so it never leaves it' };
          fail(id, { code: 'invalid_input', title: Q.region.shape === 'square' ? `${f.name}'s path has a corner` : `${f.name}'s path doesn't leave its profile`, message: `sweep ${id}'s path, ${P.path}, ${loop.why}`, elements: loop.pt ? [`${P.path}.sketch.Vertex.${loop.pt}`] : [], param: 'path', fix: Q.region.shape === 'square' ? 'round the corner with a sketch fillet, so the path turns along an arc' : 'sketch the path on a plane across the profile\'s, starting at the profile' });
          continue;
        }
        if (Q.path.corner) { fail(id, { code: 'invalid_input', title: `${f.name}'s path has a corner`, message: `sweep ${id}'s path has a corner at point ${Q.path.corner.point} (the curves meet at ${Q.path.corner.angle}°): a sweep follows a smooth path`, elements: [`${P.path}.sketch.Vertex.${Q.path.corner.point}`], param: 'path', fix: 'round the corner with a sketch fillet, so the path turns along an arc' }); continue; }
        // Too tight (decision 6): the profile's reach toward each arc's centre, in its plane, against the radius.
        const reach = K.region.shape === 'circle' ? K.region.r : K.region.h;
        const arc = Q.path.segs.find((s) => s.kind === 'arc');
        if (P.orientation === 'follow' && arc && reach >= arc.r - 1e-9) {
          const along = K.region.shape === 'square' && Math.abs(reach - arc.r) < 1e-9;
          fail(id, { code: 'invalid_input', title: `${f.name} is too tight round ${arc.id}`, message: along ? `sweep ${id} can't follow arc ${arc.id} of its path: the arc's radius is ${fmt(arc.r)} mm, and the profile's side reaches ${fmt(reach)} mm toward its centre, lying along the arc's axis` : `sweep ${id} can't follow arc ${arc.id} of its path: the arc's radius is ${fmt(arc.r)} mm, and the profile reaches ${fmt(reach)} mm toward its centre, so the solid would cross itself`, elements: [`${P.path}.sketch.Edge.${arc.id}`], param: 'path', fix: `make the arc's radius more than ${fmt(reach)} mm, or the profile smaller on that side` });
          continue;
        }
        if (P.orientation === 'fixed') {
          const along = Q.path.segs.find((s) => s.kind === 'line' && Math.abs(s.b[1] - s.a[1]) < 1e-9);
          if (along) { fail(id, { code: 'invalid_input', title: `${f.name} can't stay parallel along ${along.id}`, message: `sweep ${id} can't keep its profile parallel along line ${along.id} of its path: the line runs along the profile's plane, where the profile would slide within its own plane and leave a sheet of no thickness`, elements: [`${P.path}.sketch.Edge.${along.id}`], param: 'orientation', fix: 'use Perpendicular, so the profile turns with the path, or turn the line out of the profile\'s plane' }); continue; }
        }
        const F = frameOf(Q, cplanes);
        geo.sweep = { op: word === 'sweep_cut' ? 'cut' : 'join', word, r: K.region.r, sketch: P.sketch, path: P.path, segs: pathPoints(Q, F), points: Q.path.points, length: Q.path.segs.reduce((s, x) => s + segLength(x), 0) };
        continue;
      }
      if (f.type === 'loft' || f.type === 'loft_cut') {
        // In the core's words (origin/m6-loft-feature: validate.rs's gate, loft_sections.rs's rebuild), `what` its "loft l0000001".
        const id = f.id; const secs = P.sections; const gate = []; const w = `${f.type} ${id}`; const n = secs.length;
        if (n < 2) gate.push({ code: 'invalid_input', title: `${f.name} has ${n} section${n === 1 ? '' : 's'}`, message: `${w} has ${n} section${n === 1 ? '' : 's'}: a loft joins 2 sections or more`, param: 'sections', fix: 'add a sketch to sections' });
        if (P.closed && n < 3) gate.push({ code: 'invalid_input', title: `${f.name} is closed with ${n} section${n === 1 ? '' : 's'}`, message: `${w} is closed with ${n} section${n === 1 ? '' : 's'}: a closed loft joins its last section back to its first, which takes 3 or more`, param: 'closed', fix: 'add a section, or set closed to false' });
        if (P.closed && !P.ruled) gate.push({ code: 'invalid_input', title: `${f.name} is closed and smooth`, message: `${w} is closed and smooth: OCCT smooths a closed loft with a surface that isn't periodic, creased where it closes`, param: 'closed', fix: 'set ruled to true, or set closed to false' });
        if (gate.length) { health[id] = 'error'; gate.forEach((x) => problems.push(Object.assign({ feature: id, severity: 'error', elements: [], gate: true }, x))); continue; }
        const L = secs.map((sid) => { const K = sketchOf(d, sid); return { id: sid, R: K.region, F: frameOf(K, cplanes), K }; });
        const said = (h) => (h === 0 ? 'none' : h === 1 ? '1 hole' : `${h} holes`);
        const h0 = holesOf(L[0].K); const odd = L.findIndex((x) => holesOf(x.K) !== h0);
        if (odd >= 0) { fail(id, { code: 'invalid_input', title: `${f.name}'s sections don't match`, message: `${w}'s sections don't match: ${L[0].id} has ${said(h0)} and ${L[odd].id} has ${said(holesOf(L[odd].K))}, and a loft joins each section's holes to the next's`, param: `sections.${odd}`, fix: 'give every section the same number of holes, or loft the outer shape and cut the hole after' }); continue; }
        const z = (x) => x.F.o[2];
        const pairs = L.slice(1).map((_, k) => [k, k + 1]).concat(P.closed && n > 2 ? [[n - 1, 0]] : []);
        const same = pairs.find(([a, b]) => Math.abs(z(L[a]) - z(L[b])) <= 1e-7);
        if (same) { const [a, b] = same; fail(id, { code: 'invalid_input', title: `${f.name}'s sections ${a} and ${b} lie on one plane`, message: `${w}'s sections ${a} and ${b}, sketches ${L[a].id} and ${L[b].id}, lie on one plane: a loft joins sections across the space between them`, param: `sections.${b}`, fix: 'move one of the sketches onto another plane, or loft between other sections' }); continue; }
        // A section whose two neighbours lie wholly on one side of its plane: the loft doubles back through it (L18).
        const nbOf = (k) => (k > 0 && k < n - 1 ? [k - 1, k + 1] : P.closed && n > 2 ? [(k + n - 1) % n, (k + 1) % n] : null);
        const back = L.findIndex((x, k) => { const nb = nbOf(k); return nb && Math.sign(z(L[nb[0]]) - z(x)) === Math.sign(z(L[nb[1]]) - z(x)); });
        if (back >= 0) { const [b0, b1] = nbOf(back); fail(id, { code: 'invalid_input', title: `${f.name} doubles back through ${A().featName(d, L[back].id)}`, message: `${w}'s section ${back}, sketch ${L[back].id}, has both its neighbours, sketches ${L[b0].id} and ${L[b1].id}, on one side of its plane: the loft would double back through it and overlap itself`, param: `sections.${back}`, fix: 'reorder the sections so the loft runs through them in turn, or move the sketch' }); continue; }
        geo.loft = { sections: L.map(({ id: sid, R, F }) => ({ id: sid, R, F })), ruled: P.ruled, word: f.type };
        continue;
      }
      if (f.type === 'helix' || f.type === 'helix_cut') {
        const id = f.id; const E = P.extent; const gate = [];
        const pitch = E.type === 'height_turns' ? E.height / E.turns : E.pitch;
        const turns = E.type === 'pitch_height' ? E.height / E.pitch : E.turns;
        for (const k of ['pitch', 'height']) if (k in E && !(E[k] > 0 && E[k] <= 1e6)) gate.push({ code: 'invalid_input', title: `${f.name}'s ${k} is out of range`, message: `helix ${id}'s ${k} must be above 0 and at most a kilometre, got ${fmt(E[k], 9)}`, param: `extent.${k}`, fix: `give a ${k} above 0` });
        if ('turns' in E && !(E.turns > 0 && E.turns <= 100)) gate.push({ code: 'invalid_input', title: `${f.name}'s turns are out of range`, message: `helix ${id}'s turns must be above 0 and at most 100, got ${fmt(E.turns, 9)}`, param: 'extent.turns', fix: 'give from a part of a turn to 100 turns' });
        if (E.type === 'pitch_height' && E.pitch > 0 && E.height / E.pitch > 100) gate.push({ code: 'invalid_input', title: `${f.name} makes over 100 turns`, message: `helix ${id}'s height ${fmt(E.height)} at pitch ${fmt(E.pitch)} makes ${fmt(E.height / E.pitch, 3)} turns, past 100`, param: 'extent.height', fix: 'make the height smaller or the pitch larger' });
        if (gate.length) { health[id] = 'error'; gate.forEach((x) => problems.push(Object.assign({ feature: id, severity: 'error', elements: [], gate: true }, x))); continue; }
        const K = sketchOf(d, P.sketch);
        if (!K || !K.region) { fail(id, { code: 'invalid_input', title: `${A().featName(d, P.sketch)} has no profile`, message: `sketch ${P.sketch} has no profile: its curves bound no region`, param: 'sketch', fix: 'pick a sketch whose curves close round a region' }); continue; }
        const line = (K.lines || []).find((l) => l.id === P.axis);
        const axisU = line ? line.a[0] : 0;
        if (P.axis === 'x_axis' || Math.abs(K.region.c[0] - axisU) <= K.region.r) { fail(id, { code: 'invalid_input', title: `${f.name}'s profile reaches its axis`, message: `helix ${id}'s profile reaches its axis: circle na000001 crosses it, and a helix's profile must lie wholly off its axis, or the solid it sweeps is invalid`, elements: ['na000001'], param: 'axis', fix: 'move the profile off the axis, or revolve it instead' }); continue; }
        const tall = 2 * K.region.r; const n = Math.floor(turns + 1e-12);
        if (n >= 1 && pitch <= tall + 1e-7) { fail(id, { code: 'invalid_input', title: `${f.name}'s turns meet`, message: `helix ${id}'s turns meet: its profile is ${fmt(tall)} mm tall along the axis, and its pitch is ${fmt(pitch)} mm, so each turn ${pitch === tall ? 'touches' : 'overlaps'} the next`, param: 'extent.pitch', fix: `make the pitch more than ${fmt(tall)} mm, or the profile shorter along the axis` }); continue; }
        geo.helix = { word: f.type, sketch: P.sketch, ax: axisU, rho: K.region.c[0] - axisU, r: K.region.r, pitch, turns, hand: P.hand, reversed: E.reversed };
        continue;
      }
    }
    const any = geo.solid || geo.loft || geo.helix || (geo.sweep && geo.sweep.op === 'join');
    if (!early) cplanes = PL.evaluate(d, health, problems, () => (any ? build(geo) : null));
    return { gp: any ? geo : null, cplanes };
  }
  function children(d) {
    const ch = {};
    for (const f of d.features) for (const i of f.inputs) (ch[i] = ch[i] || []).push(f.id);
    const out = {};
    for (const f of d.features) { const seen = new Set(); const st = [...(ch[f.id] || [])]; while (st.length) { const x = st.pop(); if (seen.has(x)) continue; seen.add(x); st.push(...(ch[x] || [])); } out[f.id] = [...seen]; }
    return out;
  }
  // A feature as the document writes it, every field in its order (draft.md §7.2, sweep.md §7, loft.md §7, helix.md §7.1).
  function written(d, id) {
    const f = d.features.find((x) => x.id === id); const P = d.fm[id]; if (!f || !P) return null;
    const o = { id, type: f.type, v: 1, name: f.name };
    if (f.type === 'draft') Object.assign(o, { base: P.base, faces: P.faces, angle: P.angle, neutral: P.neutral, reversed: P.reversed });
    if (f.type === 'sweep' || f.type === 'sweep_cut') Object.assign(o, P.base ? { base: P.base } : {}, { sketch: P.sketch, path: P.path, orientation: P.orientation });
    if (f.type === 'loft' || f.type === 'loft_cut') Object.assign(o, P.base ? { base: P.base } : {}, { sections: P.sections, ruled: P.ruled, closed: P.closed });
    if (f.type === 'helix' || f.type === 'helix_cut') {
      const E = P.extent; const ex = { type: E.type };
      for (const k of { pitch_height: ['pitch', 'height'], pitch_turns: ['pitch', 'turns'], height_turns: ['height', 'turns'] }[E.type]) ex[k] = E[k];
      ex.reversed = E.reversed;
      Object.assign(o, P.base ? { base: P.base } : {}, { sketch: P.sketch, axis: P.axis, extent: ex, hand: P.hand });
    }
    return o;
  }

  // ───────── The dialogs ─────────
  const TITLE = { draft: 'draft', sweep: 'sweep', loft: 'loft', coil: 'coil' };
  const TYPE_OF = { draft: 'draft', sweep: 'sweep', sweep_cut: 'sweep', loft: 'loft', loft_cut: 'loft', helix: 'coil', helix_cut: 'coil' };
  const PREFIX = { draft: 'd', sweep: 'e', loft: 'l', coil: 'x' };
  const WORD = { sweep: ['sweep', 'sweep_cut'], loft: ['loft', 'loft_cut'], coil: ['helix', 'helix_cut'] };
  const SAMPLE_OF = { draft: 'tray', sweep: 'pipe', loft: 'transition', coil: 'spring' };
  function nextId(d, c) { let n = 1; while (d.features.some((f) => f.id === c + String(n).padStart(7, '0'))) n++; return c + String(n).padStart(7, '0'); }
  function lastSolid(d, before) {
    const i = before ? d.features.findIndex((f) => f.id === before) : d.features.length;
    return d.features.slice(0, i < 0 ? d.features.length : i).reverse().find((f) => f.type !== 'sketch' && f.type !== 'plane') || null;
  }
  const isSketch = (d, id) => !!d.features.find((f) => f.id === id && f.type === 'sketch');
  // A coil's first pitch and height: FreeCAD 1.1.3's proposal, 1.1 × the profile's diagonal and 3 × that pitch,
  // which never meets itself (helix.md; the M6 plan's M6.35), each to the nanometre.
  function firstPitch(d, sid) { const K = sketchOf(d, sid); if (!K || !K.region) return null; const w = 2 * (K.region.r || K.region.h || 1); return NANO(1.1 * Math.hypot(w, w)) / 1e9; }
  function open(type, featureId) {
    const app = A(); const d = app.doc(); if (!d) return;
    if (S().sketch) { app.toast('Finish or cancel the sketch first'); return; }
    const want = SAMPLE_OF[type];
    if (d.kind !== want) { app.toast(`Open ${SAMPLES[want].file} (Home › Recent) to try ${app.CMD[type].label}: this prototype models it on that part.`); return; }
    if (S().dialog) app.cancelDialog();
    const f = featureId && d.features.find((x) => x.id === featureId);
    const id = f ? f.id : nextId(d, PREFIX[type]);
    const P = f ? clone(d.fm[id]) : null;
    const D = { fm: true, type, featureId: id, isNew: !f, openSnap: app.snap(d), openUndo: d.undo.length, openRev: d.rev, bad: {}, t: {}, typed: {} };
    const count = d.features.filter((x) => TYPE_OF[x.type] === type).length + 1;
    D.name = f ? f.name : app.CMD[type].label + count;
    if (type === 'draft') {
      D.v = P ? { faces: P.faces, neutral: P.neutral, angle: P.angle, reversed: P.reversed } : { faces: [], neutral: null, angle: 1.5, reversed: false };
      // Edit Feature opens with Faces active (fusion.md, *Draft*); a new draft on Pull Direction, its first row.
      D.activeBox = f ? 'faces' : 'neutral';
      if (!f) for (const s of S().sel) { const m = VP.model(); const face = m && s.kind === 'face' && m.faces.find((x) => x.id === s.id); if (face && !face.unstable && !D.v.faces.includes(face.stable)) D.v.faces.push(face.stable); }
      D.t.angle = fmt(D.v.angle);
    } else if (type === 'sweep') {
      D.v = P ? { sketch: P.sketch, path: P.path, orientation: P.orientation } : { sketch: null, path: null, orientation: 'follow' };
      D.op = f && f.type === 'sweep_cut' ? 'cut' : 'join';
      D.activeBox = f ? null : 'sketch';
      if (!f && S().selFeature && isSketch(d, S().selFeature)) { D.v.sketch = S().selFeature; D.activeBox = 'path'; }
    } else if (type === 'loft') {
      D.v = P ? { sections: P.sections.slice(), ruled: P.ruled, closed: P.closed } : { sections: [], ruled: false, closed: false };
      D.op = f && f.type === 'loft_cut' ? 'cut' : 'join';
      D.activeBox = 'sections';
    } else {
      D.v = P ? { sketch: P.sketch, axis: P.axis, type: P.extent.type, pitch: P.extent.pitch, height: P.extent.height, turns: P.extent.turns, reversed: P.extent.reversed, hand: P.hand } : { sketch: null, axis: null, type: 'pitch_height', pitch: null, height: null, turns: null, reversed: false, hand: 'right' };
      D.op = f && f.type === 'helix_cut' ? 'cut' : 'join';
      if (P) derive(D.v);
      D.activeBox = f ? null : 'sketch';
      coilTexts(D);
    }
    S().dialog = D; S().sel = []; S().selFeature = f ? f.id : null;
    app.syncHighlight(); app.render(); app.syncSketchLines();
  }
  // A coil's derived value, the third of pitch, height, and turns (helix.md §7.1: the given two are stored).
  function derive(v) {
    if (v.type === 'pitch_height') v.turns = v.pitch > 0 && v.height > 0 ? v.height / v.pitch : null;
    if (v.type === 'pitch_turns') v.height = v.pitch > 0 && v.turns > 0 ? v.pitch * v.turns : null;
    if (v.type === 'height_turns') v.pitch = v.height > 0 && v.turns > 0 ? v.height / v.turns : null;
  }
  const GIVEN = { pitch_height: ['height', 'pitch'], pitch_turns: ['turns', 'pitch'], height_turns: ['turns', 'height'] };
  function coilTexts(D) { for (const k of ['pitch', 'height', 'turns']) if (!D.typed[k]) D.t[k] = D.v[k] == null ? '' : String(NANO(D.v[k]) / 1e9); }
  function complete(D) {
    const v = D.v;
    if (D.type === 'draft') return !!v.neutral && v.faces.length > 0;
    if (D.type === 'sweep') return !!v.sketch && !!v.path;
    if (D.type === 'loft') return v.sections.length >= 2;
    return !!v.sketch && !!v.axis && GIVEN[v.type].every((k) => v[k] > 0);
  }
  // An edit of a feature emptied below what it can be (a loft's second section, a draft's last face) previews the
  // gate's refusal, as the Shell's emptied Faces does; a new one keeps nothing until complete.
  const emptied = (D) => !D.isNew && ((D.type === 'draft' && !D.v.faces.length && D.v.neutral) || (D.type === 'loft' && D.v.sections.length < 2));
  function paramsOf(D, d) {
    const v = D.v; const base = lastSolid(d, D.featureId);
    if (D.type === 'draft') return { base: base ? base.id : null, faces: v.faces.slice(), angle: v.angle, neutral: v.neutral, reversed: v.reversed };
    const b = D.op === 'cut' || base ? { base: base ? base.id : null } : {};
    if (D.type === 'sweep') return Object.assign(b, { sketch: v.sketch, path: v.path, orientation: v.orientation });
    if (D.type === 'loft') return Object.assign(b, { sections: v.sections.slice(), ruled: v.ruled, closed: v.closed });
    const ex = { type: v.type }; for (const k of GIVEN[v.type].slice().sort((x, y) => ['pitch', 'height', 'turns'].indexOf(x) - ['pitch', 'height', 'turns'].indexOf(y))) ex[k] = v[k];
    ex.reversed = v.reversed;
    return Object.assign(b, { sketch: v.sketch, axis: v.axis, extent: ex, hand: v.hand });
  }
  const inputsOf = (D, P) => [P.base].concat(D.type === 'draft' ? (PL.isPlane(A().doc(), P.neutral) ? [P.neutral] : []) : D.type === 'sweep' ? [P.sketch, P.path] : D.type === 'loft' ? P.sections : [P.sketch]).filter(Boolean);
  function apply() {
    const app = A(); const D = S().dialog; if (!D || !D.fm) return;
    if (Object.values(D.bad).some(Boolean)) { app.render(); return; }
    const want = complete(D) || emptied(D);
    app.edit((d) => {
      const at = d.features.findIndex((f) => f.id === D.featureId);
      if (want) {
        const P = paramsOf(D, d); const type = D.type === 'draft' ? 'draft' : WORD[D.type][D.op === 'cut' ? 1 : 0];
        if (at < 0) { d.features.push({ id: D.featureId, type, name: D.name, inputs: inputsOf(D, P) }); S().selFeature = D.featureId; }
        else { d.features[at].type = type; d.features[at].inputs = inputsOf(D, P); }
        d.fm[D.featureId] = P;
      } else if (at >= 0 && D.isNew) { d.features.splice(at, 1); delete d.fm[D.featureId]; }
    }, { noUndo: true, preview: true });
    app.syncHighlight(); app.render(); app.syncSketchLines();
  }
  function ok() {
    const app = A(); const D = S().dialog; const d = app.doc(); if (!D || !d) return;
    if (!complete(D) || Object.values(D.bad).some(Boolean) || gated(D, d)) return;
    const f = d.features.find((x) => x.id === D.featureId);
    if (f && D.name.trim()) f.name = D.name.trim();
    if (app.snap(d) !== D.openSnap) { d.undo.push({ s: D.openSnap, rev: D.openRev, label: (D.isNew ? 'Add ' : 'Edit ') + D.name }); d.redo = []; }
    S().dialog = null; S().selFeature = D.featureId; app.syncHighlight(); app.render(); app.syncSketchLines();
    app.toast((D.isNew ? 'Added ' : 'Applied ') + D.name + '. ' + app.KEYNAME.Mod + 'Z undoes it as one step.', 'check');
  }

  // ───────── Picks: P8's rule, each refusal in a toast saying why ─────────
  const BOX_LABEL = { neutral: 'Pull Direction', faces: 'Faces', sketch: 'Profile', path: 'Path', sections: 'Profiles', axis: 'Axis' };
  const ORIGIN_WORD = { xy: 'XY plane', xz: 'XZ plane', yz: 'YZ plane' };
  function pick(what) {
    const app = A(); const d = app.doc(); const D = S().dialog; if (!D || !D.fm || !d) return;
    const say = (t) => app.toast(t, 'warn', 'err');
    const fname = (id) => app.featName(d, id);
    if (D.type === 'draft') {
      if (what.word && what.word.length === 1) { say(`The ${what.word.toUpperCase()} axis can't go in ${BOX_LABEL[D.activeBox] || 'a box'}: a draft takes a plane or a flat face for its pull, and faces to draft.`); return; }
      if (what.cplane) {
        // A construction plane goes into Pull Direction (D7, as taken), its bare ID written; refused only where the gate
        // would refuse it, or where it isn't placed.
        const at = d.features.findIndex((x) => x.id === D.featureId), j = d.features.findIndex((x) => x.id === what.cplane);
        const shownName = (id) => `${id} ("${fname(id)}")`;
        if (at >= 0 && j > at) { say(`neutral, ${what.cplane}, is ${shownName(what.cplane)}, a plane after this one: a feature may use only features before it. Move ${what.cplane} before this draft, or use another plane.`); return; }
        const cp = d.next && d.next.cplanes && d.next.cplanes[what.cplane];
        if (!cp) { say(`${fname(what.cplane)} isn't placed: fix it first, or pick another plane.`); return; }
        if (!neutralOf(what.cplane, d.next.cplanes)) { say(`${fname(what.cplane)}: this prototype drafts the tray about planes square to Z. The app takes any construction plane.`); return; }
        D.v.neutral = what.cplane; D.activeBox = 'faces'; apply(); return;
      }
      if (what.feature) { const f = d.features.find((x) => x.id === what.feature); say(`${f ? f.name : what.feature} is a ${(app.FEATURE_KIND[f && f.type] || 'feature').toLowerCase()}: Pull Direction takes a plane or a flat face, and Faces faces of the body.`); return; }
      if (what.word) {
        if (what.word !== 'xy') { say(`${ORIGIN_WORD[what.word]}: this prototype drafts the tray's sides about XY, its top, or its bottom. The app takes any origin plane.`); return; }
        D.v.neutral = 'xy'; D.activeBox = D.v.faces.length ? 'faces' : 'faces'; apply(); return;
      }
      if (what.kind !== 'face') { say(`A${what.kind === 'edge' ? 'n edge' : ' vertex'} can't go in ${BOX_LABEL[D.activeBox]}: a draft's pull is a plane or a flat face, and it drafts faces.`); return; }
      const f = what.ref;
      if (f.unstable) { say(`${what.id} can't go in ${BOX_LABEL[D.activeBox]}: "${f.stable.slice(0, 30)}…" names a face whose name is unstable (it came about as another element did, or is its number), so an edit could make it another face.`); return; }
      const flatFace = f.kind === 'plane';
      let box = D.activeBox;
      if (box === 'neutral' && !flatFace) box = 'faces';
      if (box === 'neutral') {
        if (!neutralOf(f.stable)) { say(`${what.id}: this prototype drafts the tray's sides about XY, its top, or its bottom. The app takes any flat face of the body.`); return; }
        D.v.neutral = f.stable; D.activeBox = 'faces'; apply(); return;
      }
      const i = D.v.faces.indexOf(f.stable);
      if (i >= 0) { D.v.faces.splice(i, 1); app.toast(`${what.id} taken out of Faces`); }
      else D.v.faces.push(f.stable);
      apply(); return;
    }
    if (D.type === 'coil' && D.activeBox === 'axis') {
      if (what.axisPick) { D.v.axis = what.axisPick; D.activeBox = null; apply(); return; }
      say(what.word && what.word.length === 1 ? `The ${what.word.toUpperCase()} axis is the model's: a coil's Axis is its profile sketch's x or y axis, or one of its lines. Pick one in the canvas.` : 'Axis takes the profile sketch\'s x or y axis, or one of its lines: pick one of the dashed lines in the canvas.');
      return;
    }
    // Sweep, Loft, and Coil take sketches, from the browser or the timeline.
    if (!what.feature || !isSketch(d, what.feature)) {
      const f = what.feature && d.features.find((x) => x.id === what.feature);
      say(f ? `${f.name} is a ${(app.FEATURE_KIND[f.type] || 'feature').toLowerCase()}: ${D.type === 'loft' ? 'Profiles take sketches' : 'Profile and Path take sketches'}. Click one in the browser's Sketches or the timeline.` : `${D.type === 'loft' ? 'Profiles take sketches' : D.type === 'coil' ? 'Profile takes a sketch' : 'Profile and Path take sketches'}: click one in the browser's Sketches or the timeline. Picking a sketch's curves in the canvas comes with the app.`);
      return;
    }
    const sid = what.feature; const at = d.features.findIndex((x) => x.id === D.featureId), j = d.features.findIndex((x) => x.id === sid);
    if (at >= 0 && j > at) { say(`${fname(sid)} comes after ${D.name}: a feature may use only features before it.`); return; }
    if (D.type === 'loft') {
      const i = D.v.sections.indexOf(sid);
      if (i >= 0) { say(`${fname(sid)} is profile ${i + 1} already: a loft takes each sketch once. × takes it out.`); return; }
      D.v.sections.push(sid); apply(); return;
    }
    if (D.type === 'coil') {
      if (D.v.sketch !== sid) {
        D.v.sketch = sid;
        // The first pitch and height follow the profile until one is typed (FreeCAD's proposal).
        if (!D.typed.pitch && !D.typed.height && !D.typed.turns) { const p = firstPitch(d, sid); if (p) { D.v.pitch = p; D.v.height = NANO(3 * p) / 1e9; D.v.turns = null; derive(D.v); } }
        if (D.v.axis && !(D.v.axis === 'x_axis' || D.v.axis === 'y_axis')) D.v.axis = null;
        coilTexts(D);
      }
      D.activeBox = D.v.axis ? null : 'axis'; apply(); return;
    }
    let box = D.activeBox && D.activeBox !== 'axis' ? D.activeBox : (!D.v.sketch ? 'sketch' : !D.v.path ? 'path' : null);
    if (!box) { say(`Profile and Path are full. Click one, then pick, to change it.`); return; }
    D.v[box] = sid;
    D.activeBox = !D.v.sketch ? 'sketch' : !D.v.path ? 'path' : null;
    apply();
  }
  function clearBox(k, i) {
    const D = S().dialog; if (!D || !D.fm) return;
    if (k === 'faces') D.v.faces.splice(+i, 1);
    else if (k === 'sections') D.v.sections.splice(+i, 1);
    else D.v[k] = null;
    D.activeBox = k; apply();
  }
  function moveSection(i, by) {
    const D = S().dialog; const L = D.v.sections; const j = +i + by; if (j < 0 || j >= L.length) return;
    [L[+i], L[j]] = [L[j], L[+i]]; apply();
  }
  function seg(k, v) {
    const D = S().dialog; if (!D || !D.fm) return;
    if (k === 'op') { if (v === 'cut' && !cutOk(D)) return; D.op = v; }
    else if (k === 'hand') D.v.hand = v;
    else if (k === 'orientation') D.v.orientation = v;
    apply();
  }
  function check(k) { const D = S().dialog; if (!D || !D.fm) return; D.v[k] = !D.v[k]; apply(); }
  function flip() { const D = S().dialog; if (!D || !D.fm) return; D.v.reversed = !D.v.reversed; apply(); }
  const cutOk = (D) => !!lastSolid(A().doc(), D.featureId);
  function dropMenu(el, k) {
    const D = S().dialog; const r = el.getBoundingClientRect();
    if (k === 'orientation') MENU(r.left, r.bottom + 2, [['follow', 'Perpendicular'], ['fixed', 'Parallel']].map(([v, l]) => ({ label: (D.v.orientation === v ? '✓ ' : '   ') + l, run: () => seg('orientation', v) })));
    if (k === 'ctype') MENU(r.left, r.bottom + 2, [['height_turns', 'Revolution And Height'], ['pitch_turns', 'Revolution And Pitch'], ['pitch_height', 'Height And Pitch']].map(([v, l]) => ({ label: (D.v.type === v ? '✓ ' : '   ') + l, run: () => { D.v.type = v; derive(D.v); D.typed = {}; coilTexts(D); apply(); } })));
  }
  // Numbers, each refused in the field in the gate's words.
  function num(s, what, unit) {
    const t = String(s).trim();
    if (!/^[+-]?(\d+\.?\d*|\.\d+)$/.test(t)) return { err: `"${t}" isn't a number. Type a plain number${unit ? ' in ' + unit : ''}.` };
    const v = Number(t); const dec = (t.split('.')[1] || '').length;
    if (dec > 9) return { err: `${what} takes at most nine decimals, as the file's numbers do.` };
    return { v };
  }
  function input(k, raw) {
    const D = S().dialog; if (!D || !D.fm) return;
    if (k === 'name') { D.name = raw; D.nameTyped = true; return; }
    D.t[k] = raw; D.bad[k] = null;
    const r = num(raw, { angle: 'An angle', pitch: 'A pitch', height: 'A height', turns: 'Revolutions' }[k] || 'A value', k === 'angle' ? 'degrees' : k === 'turns' ? '' : 'mm');
    if (r.err) { D.bad[k] = r.err; A().render(); return; }
    if (k === 'angle') {
      if (!(NANO(r.v) > 5729577 && NANO(r.v) < 90e9)) { D.bad[k] = 'A draft angle is above 0.005729578° (OCCT\'s least, 1e-4 radians) and below 90°. Flip Pull Direction leans the faces the other way.'; A().render(); return; }
      D.v.angle = r.v;
    } else {
      if (k === 'turns' && !(r.v > 0 && r.v <= 100)) { D.bad[k] = 'Revolutions are above 0 and at most 100.'; A().render(); return; }
      if (k !== 'turns' && !(r.v > 0 && r.v <= 1e6)) { D.bad[k] = `A ${k} is above 0 and at most 1,000,000 mm.`; A().render(); return; }
      D.v[k] = r.v; D.typed[k] = true; derive(D.v); coilTexts(D);
    }
    apply();
  }

  // ───────── The dialogs' rows ─────────
  const prop = (k, v) => `<div class="prop"><span class="k">${esc(k)}</span><span class="v">${v}</span></div>`;
  function selbox(D, box, content, empty, tip, extra) {
    return `<div class="prop"><span class="k">${esc(BOX_LABEL[box])}</span><div class="selbox ${extra || ''} ${D.activeBox === box ? 'active' : ''}" data-act="activateBox" data-box="${box}" data-tip="Selection box" data-tipd="${esc(tip)}">${content || `<span class="subdued">${esc(empty)}</span>`}</div></div>`;
  }
  function chip(label, icn, tip, tipd, box, i, extra) {
    return `<span class="chip" data-tip="${esc(tip)}" data-tipd="${esc(tipd)}">${i != null && box === 'sections' ? `<b class="cp-n">${i + 1}</b>` : ''}${icon(icn)} ${esc(label)}${extra || ''}<button class="chip-x" data-act="fmClear" data-k="${box}" ${i != null ? `data-i="${i}"` : ''} aria-label="Remove ${esc(label)}">${icon('close')}</button></span>`;
  }
  function numRow(D, label, k, unit, tipd, opts = {}) {
    const bad = D.bad[k];
    if (opts.derived) return `<div class="prop"><span class="k">${esc(label)}</span><div class="field" data-tip="${esc(label)}" data-tipd="${esc(tipd)}" style="opacity:.6"><input data-key="fm-${k}" value="${esc(D.t[k] || '')}" aria-label="${esc(label)}" disabled>${unit ? `<span class="unit">${unit}</span>` : ''}</div></div>`;
    return `<div class="prop"><span class="k">${esc(label)}</span><div class="field ${bad ? 'bad' : ''}" data-tip="${esc(label)}" data-tipd="${esc(tipd)}"><input data-key="fm-${k}" data-input="fm" data-k="${k}" value="${esc(D.t[k] ?? '')}" aria-label="${esc(label)}" inputmode="decimal">${unit ? `<span class="unit">${unit}</span>` : ''}</div></div>
      ${bad ? `<div class="prop"><span></span><span class="err-text" style="font-size:11px;white-space:normal">${esc(bad)}</span></div>` : ''}`;
  }
  function segRow(label, k, value, options) {
    return `<div class="prop"><span class="k">${esc(label)}</span><div class="seg" role="radiogroup" aria-label="${esc(label)}">${options.map(([v, ic, tip, tipd, dis]) => `<button class="${value === v ? 'on' : ''}" data-act="fmSeg" data-k="${k}" data-v="${v}" role="radio" aria-checked="${value === v}" aria-label="${esc(tip)}" data-tip="${esc(tip)}" data-tipd="${esc(tipd || '')}" ${dis ? 'disabled' : ''}>${icon(ic)}</button>`).join('')}</div></div>`;
  }
  function dropRow(label, k, value, tipd, ic) {
    return `<div class="prop"><span class="k">${esc(label)}</span><button class="field select" data-act="fmDrop" data-k="${k}" aria-haspopup="menu" data-tip="${esc(label)}" data-tipd="${esc(tipd)}">${ic ? `<span style="display:flex;align-items:center;gap:6px">${icon(ic)}${esc(value)}</span>` : esc(value)} ${icon('down')}</button></div>`;
  }
  function checkRow(label, k, on, tipd) {
    return `<div class="prop"><span class="k">${esc(label)}</span><label class="v" style="display:flex;align-items:center;gap:6px;cursor:pointer" data-tip="${esc(label)}" data-tipd="${esc(tipd)}"><input type="checkbox" data-act="fmCheck" data-k="${k}" ${on ? 'checked' : ''} aria-label="${esc(label)}"></label></div>`;
  }
  function opRow(D) {
    const can = cutOk(D);
    return segRow('Operation', 'op', D.op, [['join', 'union', 'Join', 'Adds the solid to the body (writes ' + WORD[D.type][0] + ')'], ['cut', 'subtract', 'Cut', can ? 'Cuts the solid from the body (writes ' + WORD[D.type][1] + ')' : 'Cuts it from a solid before it, and there is none here: add one first', !can]]);
  }
  // A refusal the gate gives from the text alone: the file can't hold the feature, so OK is off (as the Shell's
  // emptied Faces); a rebuild's refusal keeps OK on, the feature kept with its error.
  const gated = (D, d) => (d.next ? d.next.problems : d.problems).some((p) => p.feature === D.featureId && p.gate);
  function status(D, d, what, done) {
    const app = A(); const probs = (d.next ? d.next.problems : d.problems).filter((p) => p.feature === D.featureId);
    if (emptied(D)) return `<div class="dlg-status" style="color:var(--red)">${icon('error')} The preview has an error: ${D.type === 'draft' ? 'a draft drafts at least one face' : 'a loft joins two sections or more'}. OK is off until ${D.type === 'draft' ? 'one is picked' : 'there are two'}.</div>`;
    if (!complete(D)) return `<div class="dlg-status">${icon('info')} ${what} ${d.features.some((f) => f.id === D.featureId) ? 'The preview is the last complete one.' : 'Nothing is previewed until then.'}</div>`;
    if (S().rebuild.state === 'running') return `<div class="dlg-status running"><span class="spinner"></span>Rebuilding the preview · ${S().rebuild.done} of ${S().rebuild.steps}<span style="flex:1"></span><span class="subdued">Esc stops it</span></div>`;
    if (S().rebuild.state === 'stopped') return `<div class="dlg-status">${icon('stop')} Preview stopped. Rebuild ${app.kbd(['Mod', 'B'])} resumes it.</div>`;
    if (probs.some((p) => p.gate)) return `<div class="dlg-status" style="color:var(--red)">${icon('error')} The file can't hold this: the check refuses it before any rebuild. OK is off until it's fixed.</div>`;
    if (probs.some((p) => p.severity === 'error')) return `<div class="dlg-status" style="color:var(--red)">${icon('error')} The preview has an error. OK keeps the feature with it, and what follows it waits.</div>`;
    return `<div class="dlg-status">${icon('check')} ${done} · revision ${d.rev} · ${S().rebuild.ms} ms</div>`;
  }
  function frame(D, d, rows, what, done, hints) {
    const app = A(); const running = S().rebuild.state === 'running';
    const probs = (d.next ? d.next.problems : d.problems).filter((p) => p.feature === D.featureId);
    const okDisabled = !complete(D) || Object.values(D.bad).some(Boolean) || gated(D, d);
    const c = app.CMD[TITLE[D.type]];
    return `<div class="panel-title">${icon(c.icon)}<span>${c.label}</span><span class="grow"></span><button class="ab-btn" data-act="cancelDialog" aria-label="Cancel" data-tip="Cancel" data-tipk="Esc">${icon('close')}</button></div>
      <div class="panel-body">
        <div class="prop"><span class="k">Name</span><div class="field"><input data-key="fm-name" data-input="fm" data-k="name" value="${esc(D.name)}" aria-label="Feature name"></div></div>
        ${rows}
        ${app.sectionHtml('Preview')}${status(D, d, what, done)}
        ${running || !(complete(D) || emptied(D)) ? '' : probs.map((x) => app.errCard(x, { noEdit: true, noShow: true })).join('')}
        ${hints ? `<div class="hint-block">${hints}</div>` : ''}
      </div>
      <div class="dlg-footer"><button class="btn btn-secondary" data-act="cancelDialog">Cancel <span class="kbd">Esc</span></button><button class="btn btn-primary" data-act="okDialog" ${okDisabled ? 'disabled' : ''}>OK <span class="kbd">↵</span></button></div>`;
  }
  const sketchChip = (d, sid, box, i) => chip(A().featName(d, sid), 'sketch', sid, 'A sketch, by its ID', box, i);
  function faceLabel(stable) { const m = VP.model(); const f = m && m.faces.find((x) => x.stable === stable || x.stable === stable + '~2'); return f ? `${f.id} · ${sideWord(f)}` : 'Face'; }
  const SIDE_WORD = { na000001: 'front', na000002: 'right', na000003: 'back', na000004: 'left', na000005: 'front right corner', na000006: 'back right corner', na000007: 'back left corner', na000008: 'front left corner', top: 'top', bottom: 'bottom' };
  const sideWord = (f) => SIDE_WORD[f.side] || f.kind;
  function renderDraft(d, D) {
    const v = D.v; const info = d.next && d.next.geoParams && d.next.geoParams.info && d.next.geoParams.info[D.featureId];
    // Fusion's Type, Angle Mode, Draft Sides, and Tangent Chain aren't drawn until Silico builds what they choose (draft.md §7.8).
    let rows = A().sectionHtml('Inputs');
    const N = v.neutral ? (v.neutral === 'xy' ? chip('XY plane', 'plane', 'xy', 'An origin plane: its normal, +Z, is the pull', 'neutral') : PL.isPlane(d, v.neutral) ? chip(A().featName(d, v.neutral), 'plane', v.neutral, 'A construction plane, by its ID: its normal is the pull', 'neutral') : chip(faceLabel(v.neutral), 'selFace', v.neutral, "The face's stable name, as the draft stores it: its outward normal is the pull", 'neutral')) : '';
    rows += `<div class="prop"><span class="k">Pull Direction</span><div style="display:flex;gap:4px;min-width:0;align-items:center"><div class="selbox ${D.activeBox === 'neutral' ? 'active' : ''}" style="flex:1;min-width:0" data-act="activateBox" data-box="neutral" data-tip="Selection box" data-tipd="The neutral plane: XY, XZ, or YZ under Origin, or a flat face in the canvas. Each face turns about its line on it, and its normal is the pull">${N || '<span class="subdued">Select a plane or a flat face</span>'}</div>
      <button class="ab-btn flip ${v.reversed ? 'on' : ''}" data-act="fmFlip" aria-pressed="${v.reversed}" aria-label="Flip Pull Direction" data-tip="Flip Pull Direction" data-tipd="The faces lean the other way: the part gains material on the pull's side of the plane and loses it on the other (writes reversed). The pull's arrow in the canvas flips it too">${icon('flip')}</button></div></div>`;
    const chips = v.faces.map((s, i) => chip(faceLabel(s), 'selFace', s, "The face's stable name, as the draft stores it", 'faces', i)).join('');
    const tan = info && info.tangent ? `<span style="flex:1"></span><span class="subdued" style="font-size:11px;flex:none" data-tip="Drafted with them" data-tipd="OCCT drafts every face tangent to one picked, as SolidWorks' Along Tangent and Fusion's Tangent Chain do. They're lit in a lighter blue">+${info.tangent} tangent</span>` : '';
    rows += selbox(D, 'faces', chips ? chips + tan : '', 'Select faces to draft', 'Faces of the body in the canvas. A click takes one in, and again takes it out. Every face tangent to one picked is drafted with it', 'multi');
    rows += numRow(D, 'Angle', 'angle', '°', 'Each face ends this far off the pull, whatever its tilt before (SolidWorks\' and OCCT\'s). Above 0.005729578° and below 90°');
    const done = info ? `${info.named + info.tangent} faces drafted: ${info.named} picked, ${info.tangent} tangent to them, ${fmt(v.angle)}° off the pull` : '';
    const what = !v.neutral ? 'Select the plane to draft about.' : 'Select the faces to draft.';
    const hints = !complete(D) ? (D.activeBox === 'neutral' ? '<b>Pull Direction</b> is active (blue). Click XY, XZ, or YZ under Origin, or a flat face in the canvas.' : '<b>Faces</b> is active. Click faces of the body in the canvas; click one again to take it out.') : info ? 'The pull\'s arrow shows which way the part leaves the mould: the faces narrow toward it. Click it to flip.' : '';
    return frame(D, d, rows, what, done, hints);
  }
  function renderSweep(d, D) {
    const v = D.v;
    let rows = `<div class="prop"><span class="k">Type</span><span class="v" data-tip="Type" data-tipd="Fusion's Path + Guide Rail, Path + Guide Surface, and Solid Sweep come later">${icon('sweep')} Single Path</span></div>`;
    rows += A().sectionHtml('Inputs');
    rows += selbox(D, 'sketch', v.sketch ? sketchChip(d, v.sketch, 'sketch') : '', 'Select a sketch', "The profile: a sketch whose curves close round one region. Click it in the browser's Sketches or the timeline");
    rows += selbox(D, 'path', v.path ? sketchChip(d, v.path, 'path') : '', 'Select a sketch', 'The path: another sketch, one smooth chain of curves starting on the profile\'s plane. Click it in the browser or the timeline');
    rows += dropRow('Orientation', 'orientation', v.orientation === 'follow' ? 'Perpendicular' : 'Parallel', 'Perpendicular turns the profile with the path (writes follow); Parallel keeps it parallel to where it starts (writes fixed)');
    rows += opRow(D);
    const K = v.path && sketchOf(d, v.path); const L = K && K.path ? K.path.segs.reduce((s, x) => s + segLength(x), 0) : null;
    const done = L ? `${K.path.segs.length} curves, ${fmt(L, 3)} mm along the path` : '';
    const what = !v.sketch ? 'Select the profile.' : 'Select the path.';
    const hints = !complete(D) ? `<b>${BOX_LABEL[D.activeBox] || 'Profile'}</b> is active (blue). Click a sketch in the browser's Sketches or the timeline.` : '';
    return frame(D, d, rows, what, done, hints);
  }
  function renderLoft(d, D) {
    const v = D.v;
    let rows = A().sectionHtml('Inputs');
    const table = v.sections.map((sid, i) => `<div class="loft-row" style="display:flex;align-items:center;gap:4px;width:100%">${sketchChip(d, sid, 'sections', i)}<span style="flex:1"></span>
      <button class="ab-btn" data-act="fmMove" data-i="${i}" data-by="-1" aria-label="Move ${esc(A().featName(d, sid))} up" data-tip="Reorder" data-tipd="Earlier in the loft" ${i === 0 ? 'disabled' : ''}>${icon('up')}</button><button class="ab-btn" data-act="fmMove" data-i="${i}" data-by="1" aria-label="Move ${esc(A().featName(d, sid))} down" data-tip="Reorder" data-tipd="Later in the loft" ${i === v.sections.length - 1 ? 'disabled' : ''}>${icon('down')}</button></div>`).join('');
    rows += selbox(D, 'sections', table, 'Select sketches, in order', "Each a sketch whose curves close round one region, in the loft's order: click them in the browser's Sketches or the timeline. The arrows reorder them", 'multi');
    rows += checkRow('Ruled', 'ruled', v.ruled, 'Each section joined to the next by straight lines, not one smooth surface through them all (writes ruled)');
    rows += checkRow('Closed', 'closed', v.closed, 'The last section joined back to the first: three sections or more, ruled (writes closed)');
    rows += opRow(D);
    const done = `${v.sections.length} sections, ${v.ruled ? 'ruled' : 'smooth'}${v.closed ? ', closed' : ''}; corners matched by their places, never by drawing order`;
    const what = `Select ${2 - v.sections.length} more sketch${2 - v.sections.length === 1 ? '' : 'es'}.`;
    const hints = !complete(D) ? '<b>Profiles</b> is active (blue). Click sketches in the browser\'s Sketches or the timeline, in the loft\'s order.' : 'The numbers in the canvas are the order. The arrows reorder it.';
    return frame(D, d, rows, what, done, hints);
  }
  const AXIS_LABEL = (d, sid, a) => (a === 'x_axis' ? "The sketch's x axis" : a === 'y_axis' ? "The sketch's y axis" : `Line ${a}`);
  function renderCoil(d, D) {
    const v = D.v;
    let rows = A().sectionHtml('Inputs');
    rows += selbox(D, 'sketch', v.sketch ? sketchChip(d, v.sketch, 'sketch') : '', 'Select a sketch', "The profile: a sketch whose curves close round one region, off the axis. Click it in the browser's Sketches or the timeline");
    const ax = v.axis ? chip(AXIS_LABEL(d, v.sketch, v.axis), 'axis', v.axis, 'Written as axis', 'axis') : '';
    rows += `<div class="prop"><span class="k">Axis</span><div style="display:flex;gap:4px;min-width:0;align-items:center"><div class="selbox ${D.activeBox === 'axis' ? 'active' : ''}" style="flex:1;min-width:0" data-act="activateBox" data-box="axis" data-tip="Selection box" data-tipd="The profile sketch's x or y axis, or one of its lines: pick it among the dashed lines in the canvas">${ax || '<span class="subdued">Select the sketch\'s axis or a line</span>'}</div>
      <button class="ab-btn flip ${v.reversed ? 'on' : ''}" data-act="fmFlip" aria-pressed="${v.reversed}" aria-label="Reverse direction" data-tip="Reverse direction" data-tipd="The coil advances against the axis's direction (writes reversed); its rotation stays. The arrow in the canvas flips it too">${icon('flip')}</button></div></div>`;
    rows += dropRow('Type', 'ctype', { height_turns: 'Revolution And Height', pitch_turns: 'Revolution And Pitch', height_turns_: '', pitch_height: 'Height And Pitch' }[v.type], 'Which two values the coil is given; the third follows from them (writes extent.type)');
    const g = GIVEN[v.type];
    rows += numRow(D, 'Revolutions', 'turns', '', 'Turns, above 0 and at most 100, to nine decimals', { derived: !g.includes('turns') });
    rows += numRow(D, 'Height', 'height', 'mm', 'From the profile at the start to the profile at the end, along the axis', { derived: !g.includes('height') });
    rows += numRow(D, 'Pitch', 'pitch', 'mm', 'How far one turn rises. More than the profile is tall along the axis, or the turns meet', { derived: !g.includes('pitch') });
    rows += segRow('Rotation', 'hand', v.hand, [['right', 'handRight', 'Counterclockwise · right hand', 'Turns counterclockwise as it comes toward you: a right-hand thread (writes hand right)'], ['left', 'handLeft', 'Clockwise · left hand', 'Turns clockwise as it comes toward you: a left-hand thread (writes hand left)']]);
    rows += opRow(D);
    const done = complete(D) ? `${fmt(v.turns, 3)} turns, ${fmt(v.height, 3)} mm high at ${fmt(v.pitch, 3)} mm a turn, ${v.hand} hand` : '';
    const what = !v.sketch ? 'Select the profile.' : 'Select the axis.';
    const hints = !complete(D) ? (D.activeBox === 'axis' ? '<b>Axis</b> is active (blue). Click one of the dashed lines in the canvas: the sketch\'s x or y axis, or a line of it.' : `<b>Profile</b> is active (blue). Click a sketch in the browser's Sketches or the timeline.`) : 'The arrow on the axis shows which way the coil advances. Click it to reverse.';
    return frame(D, d, rows, what, done, hints);
  }
  function renderDialog(d) {
    const D = S().dialog;
    return D.type === 'draft' ? renderDraft(d, D) : D.type === 'sweep' ? renderSweep(d, D) : D.type === 'loft' ? renderLoft(d, D) : renderCoil(d, D);
  }
  // The references lit in the canvas: a draft's picked faces, and its neutral face, as a selection is; the faces
  // OCCT drafts with them, tangent, in a lighter blue (`also`).
  function selected() {
    const D = S().dialog; const m = VP.model(); if (!D || !D.fm || !m || D.type !== 'draft') return [];
    const want = new Set(D.v.faces.concat(D.v.neutral ? [D.v.neutral] : []));
    return m.faces.filter((f) => want.has(f.stable) || want.has(f.stable.replace(/~2$/, ''))).map((f) => ({ kind: 'face', id: f.id }));
  }
  function also() {
    const D = S().dialog; const d = A().doc(); const m = VP.model(); if (!D || !D.fm || D.type !== 'draft' || !m || !d.next || !d.next.geoParams || !d.next.geoParams.draft) return [];
    const st = d.next.geoParams.draft.states; return m.faces.filter((f) => st[f.stable] === 'tangent').map((f) => f.id);
  }

  // ───────── The canvas: the draft's pull, the coil's axes and advance, the loft's order ─────────
  let hits = [];
  function arrowSvg(a, ux, uy, col, len = 46) {
    const tip = { x: a.x + ux * len, y: a.y + uy * len }; const px = -uy, py = ux;
    return { svg: `<line x1="${a.x.toFixed(1)}" y1="${a.y.toFixed(1)}" x2="${tip.x.toFixed(1)}" y2="${tip.y.toFixed(1)}" stroke="#141517" stroke-width="5" opacity=".6"/><line x1="${a.x.toFixed(1)}" y1="${a.y.toFixed(1)}" x2="${tip.x.toFixed(1)}" y2="${tip.y.toFixed(1)}" stroke="${col}" stroke-width="2.5"/>
      <path d="M${(tip.x + ux * 12).toFixed(1)},${(tip.y + uy * 12).toFixed(1)} L${(tip.x + px * 6).toFixed(1)},${(tip.y + py * 6).toFixed(1)} L${(tip.x - px * 6).toFixed(1)},${(tip.y - py * 6).toFixed(1)} Z" fill="${col}"/><circle cx="${a.x.toFixed(1)}" cy="${a.y.toFixed(1)}" r="3.5" fill="${col}"/>`, tip };
  }
  function dirOnScreen(p, dir) { const a = VP.project(p), b = VP.project(p.clone().addScaledVector(dir, 10)); const L = Math.hypot(b.x - a.x, b.y - a.y); return L < 2 ? null : { a, ux: (b.x - a.x) / L, uy: (b.y - a.y) / L }; }
  const tag = (x, y, text, col = '#4676ff') => `<rect x="${(x + 7).toFixed(1)}" y="${(y - 20).toFixed(1)}" width="${8 + text.length * 6.5}" height="16" rx="8" fill="#212121" stroke="${col}"/><text x="${(x + 11 + text.length * 3.25).toFixed(1)}" y="${(y - 8.2).toFixed(1)}" fill="#fff" font-size="10.5" text-anchor="middle" font-family="Inter Silico, Inter">${esc(text)}</text>`;
  function coilAxes(d, D) {
    const K = sketchOf(d, D.v.sketch); if (!K) return [];
    const F = ORIGIN_FRAME[K.plane];
    const list = [{ k: 'x_axis', a: at3(F, -6, 0), b: at3(F, 18, 0), label: 'x axis' }, { k: 'y_axis', a: at3(F, 0, -6), b: at3(F, 0, 26), label: 'y axis' }];
    for (const l of K.lines || []) list.push({ k: l.id, a: at3(F, l.a[0], l.a[1]), b: at3(F, l.b[0], l.b[1]), label: 'line ' + l.id, line: true });
    return list;
  }
  function overlay() {
    hits = [];
    const D = S().dialog; const d = A().doc(); if (!D || !D.fm || !d || S().sketch) return '';
    let s = '';
    if (D.type === 'draft' && D.v.neutral && d.next && d.next.geoParams && d.next.geoParams.draft) {
      const N = neutralOf(D.v.neutral, d.next.cplanes); if (!N) return '';
      const o = V3(0, -TRAY.hh - 6, N.zn); const g = dirOnScreen(o, V3(0, 0, N.pz * (D.v.reversed ? -1 : 1)));
      if (g) { const r = arrowSvg(g.a, g.ux, g.uy, '#4676ff'); s += r.svg + tag(r.tip.x + 4, r.tip.y + 4, 'Pull'); hits.push({ k: 'flip', x: r.tip.x, y: r.tip.y, r: 14 }); }
    }
    if (D.type === 'coil' && D.v.sketch) {
      const axes = coilAxes(d, D);
      for (const ax of axes) {
        const on = D.v.axis === ax.k; if (!on && D.activeBox !== 'axis') continue;
        const a = VP.project(ax.a), b = VP.project(ax.b); const col = on ? '#4676ff' : '#cfcfcf';
        s += `<line x1="${a.x.toFixed(1)}" y1="${a.y.toFixed(1)}" x2="${b.x.toFixed(1)}" y2="${b.y.toFixed(1)}" stroke="${col}" stroke-width="${on ? 2.5 : 2}" stroke-dasharray="6 4"/>`;
        if (D.activeBox === 'axis') { s += tag(b.x, b.y + 4, ax.label, col); hits.push({ k: 'axis', v: ax.k, a, b }); }
        if (on) {
          const dir = V3(0, 0, 0).subVectors(ax.b, ax.a).normalize().multiplyScalar(D.v.reversed ? -1 : 1);
          const g = dirOnScreen(ax.a.clone().lerp(ax.b, 0.5), dir);
          if (g) { const r = arrowSvg(g.a, g.ux, g.uy, '#4676ff', 40); s += r.svg; hits.push({ k: 'flip', x: r.tip.x, y: r.tip.y, r: 14 }); }
        }
      }
    }
    if (D.type === 'loft') {
      const cpl = d.next && d.next.cplanes;
      D.v.sections.forEach((sid, i) => { const K = sketchOf(d, sid); const F = K && frameOf(K, cpl); if (!F) return; const p = VP.project(at3(F, 0, 0)); s += `<circle cx="${p.x.toFixed(1)}" cy="${p.y.toFixed(1)}" r="4.5" fill="#4676ff" stroke="#000"/>` + tag(p.x, p.y, String(i + 1)); });
    }
    return s;
  }
  function hitAt(e) {
    const r = document.getElementById('gl').getBoundingClientRect(); const x = e.clientX - r.left, y = e.clientY - r.top;
    for (const h of hits) {
      if (h.k === 'flip' && Math.hypot(x - h.x, y - h.y) < h.r) return h;
      if (h.k === 'axis') { const dx = h.b.x - h.a.x, dy = h.b.y - h.a.y, L = dx * dx + dy * dy; let t = ((x - h.a.x) * dx + (y - h.a.y) * dy) / L; t = Math.max(0, Math.min(1, t)); if (Math.hypot(x - h.a.x - t * dx, y - h.a.y - t * dy) < 7) return h; }
    }
    return null;
  }
  function pointerDown(e) {
    const D = S().dialog; if (!D || !D.fm) return false; const h = hitAt(e); if (!h) return false;
    if (h.k === 'flip') flip(); else pick({ axisPick: h.v });
    return true;
  }
  const overHit = (e) => !!(S().dialog && S().dialog.fm && hitAt(e));
  // The sketches a dialog uses, drawn in the canvas while it's open (the profile, the path, the sections), and
  // every shown sketch of these parts, as the app's sketch lines are.
  function lines(d) {
    const out = []; const cpl = d.built && d.built.cplanes;
    const D = S().dialog && S().dialog.fm ? S().dialog : null;
    const used = new Map();
    if (D) { for (const k of ['sketch', 'path']) if (D.v[k]) used.set(D.v[k], k === 'path' ? '#4676ff' : '#eeeeed'); for (const sid of D.v.sections || []) used.set(sid, '#4676ff'); }
    for (const f of d.features) {
      if (f.type !== 'sketch') continue;
      const col = used.get(f.id) || (S().vis.sketches[f.id] ? '#7a95ff' : null); if (!col) continue;
      const K = sketchOf(d, f.id); const F = K && frameOf(K, cpl); if (!F) continue;
      if (K.region) {
        const loop = regionLoop(K.region); out.push({ pts: loop.concat([loop[0]]).map(([u, v]) => at3(F, u, v)), color: col });
        if (K.region.hole) { const h = circle2(K.region.c, K.region.hole, 48); out.push({ pts: h.concat([h[0]]).map(([u, v]) => at3(F, u, v)), color: col }); }
      }
      if (K.path) for (const sg of pathPoints(K, F)) out.push({ pts: sg.pts.map((q) => q.p), color: col });
      for (const l of K.lines || []) out.push({ pts: [at3(F, l.a[0], l.a[1]), at3(F, l.b[0], l.b[1])], color: col, dashed: true });
    }
    return out;
  }

  // ───────── Properties ─────────
  function featureRows(d, f) {
    const P = d.fm[f.id]; const app = A(); const link = (id) => `<span class="link" data-act="selectFeature" data-id="${id}">${esc(app.featName(d, id))}</span>`;
    if (f.type === 'sketch') { const K = sketchOf(d, f.id); return prop('Plane', esc(f.plane)) + prop('Holds', K && K.region ? (K.region.shape === 'ring' ? 'A ring: a circle and a hole' : 'One region') : K && K.path ? `A path of ${K.path.segs.length} curves` : '—'); }
    if (f.type === 'pad') return prop('Extent', `Distance · ${d.kind === 'tray' ? 15 : 5} mm`);
    if (!P) return '';
    if (f.type === 'draft') {
      const info = d.built && d.built.geoParams && d.built.geoParams.info && d.built.geoParams.info[f.id];
      return prop('Pull Direction', P.neutral === 'xy' ? 'XY plane' : PL.isPlane(d, P.neutral) ? `<span class="link" data-act="selectFeature" data-id="${P.neutral}">${esc(app.featName(d, P.neutral))}</span>` : esc(faceLabel(P.neutral))) + prop('Faces', `${P.faces.length} picked${info ? ` <span class="subdued">· ${info.tangent} tangent drafted with them</span>` : ''}`) + prop('Angle', fmt(P.angle) + '°') + prop('Flip Pull Direction', P.reversed ? 'On' : 'Off') + prop('Base', link(P.base));
    }
    const op = /_cut$/.test(f.type) ? 'Cut' : 'Join';
    if (TYPE_OF[f.type] === 'sweep') return prop('Profile', link(P.sketch)) + prop('Path', link(P.path)) + prop('Orientation', P.orientation === 'follow' ? 'Perpendicular' : 'Parallel') + prop('Operation', op);
    if (TYPE_OF[f.type] === 'loft') return prop('Profiles', P.sections.map((s, i) => `${i + 1}. ${link(s)}`).join(', ')) + prop('Ruled', P.ruled ? 'Yes' : 'No') + prop('Closed', P.closed ? 'Yes' : 'No') + prop('Operation', op);
    const E = P.extent; const v = { type: E.type, pitch: E.pitch, height: E.height, turns: E.turns }; derive(v);
    return prop('Profile', link(P.sketch)) + prop('Axis', esc(AXIS_LABEL(d, P.sketch, P.axis))) + prop('Type', { height_turns: 'Revolution And Height', pitch_turns: 'Revolution And Pitch', pitch_height: 'Height And Pitch' }[E.type]) + prop('Revolutions', fmt(v.turns, 9)) + prop('Height', fmt(v.height) + ' mm') + prop('Pitch', fmt(v.pitch) + ' mm') + prop('Rotation', P.hand === 'right' ? 'Counterclockwise · right hand' : 'Clockwise · left hand') + (E.reversed ? prop('Direction', 'Reversed') : '') + prop('Operation', op);
  }

  // ───────── Prototype states ─────────
  function openSample(kind, fresh, bare) {
    const S0 = S(); let d = S0.docs.find((x) => x.kind === kind);
    if (d && fresh) { S0.docs = S0.docs.filter((x) => x !== d); d = null; }
    if (!d) { d = A().makeDoc(kind, SAMPLES[kind].file, '~/Desktop/silico-samples/' + SAMPLES[kind].file, { bare }); S0.docs.push(d); }
    window.PROTO.activate(d);
    return d;
  }
  const at = (ms, fn) => setTimeout(fn, ms);
  const faceBy = (stable) => { const m = VP.model(); return m && m.faces.find((f) => f.stable === stable || f.stable === stable + '~2'); };
  const pickFace = (stable) => { const f = faceBy(stable); if (f) pick({ kind: 'face', id: f.id, ref: f }); };
  function protoState(k) {
    if (!/^1[3-6][a-h]?$/.test(k)) return false;
    const menuAt = (act, fn) => at(300, () => { const r = document.querySelector(`[data-act="${act}"]`).getBoundingClientRect(); fn(r); });
    if (k === '13') { openSample('tray', true); menuAt('modifyMenu', (r) => window.PROTO.modifyMenu(r)); return true; }
    if (k === '13a') { openSample('tray', true); at(300, () => open('draft', 'd0000001')); return true; }
    if (k === '13b') { openSample('tray', true, true); at(300, () => open('draft', null)); return true; }
    if (k === '13c') { openSample('tray', true, true); at(300, () => { open('draft', null); pickFace(TRAY_BOTTOM); at(200, () => { pickFace(TRAY_FACE('na000001')); }); }); return true; }
    if (k === '13d') { openSample('tray', true, true); at(300, () => { open('draft', null); pick({ word: 'xy' }); at(200, () => { pickFace(TRAY_FACE('na000002')); pickFace(TRAY_TOP); }); }); return true; }
    if (k === '13e') { openSample('tray', true); at(300, () => { open('draft', 'd0000001'); input('angle', '25'); }); return true; }
    if (k === '13f') { openSample('tray', true, true); at(300, () => { open('draft', null); pickFace(TRAY_BOTTOM); at(200, () => { S().dialog.v.faces.push(TRAY_BOTTOM); apply(); }); }); return true; }
    if (k === '13g') {
      const d = openSample('tray', true, true); d.scenario = 'unstable'; A().evaluate(d); d.built = d.next; d.health = d.next.health; d.problems = d.next.problems; d.saved = A().snap(d); A().publish(d); A().render();
      at(300, () => { open('draft', null); pick({ word: 'xy' }); at(250, () => pickFace(TRAY_FACE('na000002'))); });
      return true;
    }
    if (k === '13h') { openSample('tray', true, true); at(300, () => { open('draft', null); pick({ cplane: 'w0000001' }); at(250, () => { pickFace(TRAY_FACE('na000002')); }); }); return true; }
    if (k === '14') { openSample('pipe', true); menuAt('createMenu', (r) => window.PROTO.createMenu(r)); return true; }
    if (k === '14a') { openSample('pipe', true); at(300, () => open('sweep', 'e0000001')); return true; }
    if (k === '14b') { openSample('pipe', true, true); at(300, () => open('sweep', null)); return true; }
    if (k === '14c') { openSample('pipe', true); at(300, () => { open('sweep', 'e0000001'); seg('op', 'cut'); }); return true; }
    if (k === '14d') { openSample('pipe', true); at(300, () => { open('sweep', 'e0000001'); seg('orientation', 'fixed'); }); return true; }
    if (k === '14e') { openSample('pipe', true); at(300, () => { open('sweep', 'e0000001'); S().dialog.activeBox = 'path'; pick({ feature: 's0000004' }); }); return true; }
    if (k === '14f') { openSample('pipe', true); at(300, () => { open('sweep', 'e0000001'); S().dialog.activeBox = 'sketch'; pick({ feature: 's0000001' }); }); return true; }
    if (k === '15') { openSample('transition', true); at(300, () => open('loft', 'l0000001')); return true; }
    if (k === '15a') { openSample('transition', true, true); at(300, () => open('loft', null)); return true; }
    if (k === '15b') { openSample('transition', true); at(300, () => { open('loft', 'l0000001'); check('ruled'); }); return true; }
    if (k === '15c') { openSample('transition', true); at(300, () => { open('loft', 'l0000001'); moveSection(0, 1); }); return true; }
    if (k === '15d') { openSample('transition', true); at(300, () => { open('loft', 'l0000001'); check('closed'); }); return true; }
    if (k === '15e') { openSample('transition', true); at(300, () => { open('loft', 'l0000001'); clearBox('sections', 2); pick({ feature: 's0000004' }); }); return true; }
    if (k === '16') { openSample('spring', true); at(300, () => open('coil', 'x0000001')); return true; }
    if (k === '16a') { openSample('spring', true, true); at(300, () => { open('coil', null); pick({ feature: 's0000001' }); }); return true; }
    if (k === '16b') { openSample('spring', true, true); at(300, () => { open('coil', null); pick({ feature: 's0000001' }); pick({ axisPick: 'y_axis' }); }); return true; }
    if (k === '16c') { openSample('spring', true); at(300, () => { open('coil', 'x0000001'); input('pitch', '1.5'); }); return true; }
    if (k === '16d') { openSample('spring', true); at(300, () => { open('coil', 'x0000001'); seg('hand', 'left'); flip(); }); return true; }
    if (k === '16e') { openSample('spring', true); at(300, () => { open('coil', 'x0000001'); S().dialog.activeBox = 'axis'; pick({ axisPick: 'x_axis' }); }); return true; }
    return false;
  }

  const thumbModel = (kind) => { const d = A().makeDoc(kind, SAMPLES[kind].file, ''); return build(d.built.geoParams); };
  window.FM = { SAMPLES, has, thumbModel, features, params, planes, evaluate, build, children, written, open, renderDialog, ok, pick, input, seg, check, flip, dropMenu, clearBox, moveSection,
    selected, also, overlay, pointerDown, overHit, lines, featureRows, protoState, openSample, isForm: (t) => !!TYPE_OF[t], typeOf: (t) => TYPE_OF[t], setMenu(fn) { MENU = fn; } };
})();
