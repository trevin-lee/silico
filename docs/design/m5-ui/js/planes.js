/* Construction planes (docs/ports/construction-planes.md, Planes 4): the stand-in core's placement of
   each plane (its normal n and offset d, section 7.3, and its refusals in section 7.5's words), Fusion's
   Construction Geometry dialog with Type Plane and its four Methods, SolidWorks' Flip Normal, the
   planes drawn at the model's box padded 5% and named in the canvas, the browser's Construction
   folder, the manipulators, and a sketch on a plane and a mirror about one. */
(function () {
  const A = () => window.APP;
  const S = () => A().S;
  const esc = (s) => A().esc(s);
  const clone = (o) => JSON.parse(JSON.stringify(o));
  const T = THREE;
  const DEG = Math.PI / 180;
  const fmt = (n, d = 6) => A().fmt(Math.abs(n) < 5e-7 ? 0 : n, d);

  // ───────── Vectors (the core's are f64 arrays; so are these) ─────────
  const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
  const sub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
  const add = (a, b) => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
  const mul = (a, k) => [a[0] * k, a[1] * k, a[2] * k];
  const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
  const len = (a) => Math.hypot(a[0], a[1], a[2]);
  const unit = (a) => mul(a, 1 / len(a));
  const arr = (v) => (Array.isArray(v) ? v : [v.x, v.y, v.z]);
  const vecText = (v) => `(${v.map((c) => fmt(c)).join(', ')})`;

  // ───────── The four methods, as Fusion's Method names them (fusion.md, *Construction planes*) ─────────
  const METHODS = ['offset', 'angle', 'three_points', 'normal_to_edge'];
  const M = {
    offset: { label: 'Offset', icon: 'planeOffset', cmd: 'cpOffset' },
    angle: { label: 'At Angle', icon: 'planeAngle', cmd: 'cpAngle' },
    three_points: { label: 'Through Three Points', icon: 'plane3pt', cmd: 'cp3pt' },
    normal_to_edge: { label: 'Along Path', icon: 'planePath', cmd: 'cpPath' },
  };
  // D6's origin planes and axes.
  const ORIGIN = { xy: { n: [0, 0, 1], d: 0 }, xz: { n: [0, -1, 0], d: 0 }, yz: { n: [1, 0, 0], d: 0 } };
  const AXES = { x: [1, 0, 0], y: [0, 1, 0], z: [0, 0, 1] };
  const LIMIT = 1e-7; // the model's length tolerance, and the hinge's sine (section 7.3)
  const REACH = Math.sqrt(3) * 1e6;

  // F1's default x on a plane: the table for the axis nearest n, in global axes; x that axis projected, y = n × x.
  function defaultX(n) {
    const a = n.map(Math.abs);
    if (a[2] >= a[0] && a[2] >= a[1]) return '+x';
    if (a[0] >= a[1]) return n[0] > 0 ? '+y' : '-y';
    return n[1] > 0 ? '-x' : '+x';
  }
  const TOKEN = { '+x': [1, 0, 0], '-x': [-1, 0, 0], '+y': [0, 1, 0], '-y': [0, -1, 0] };
  function frameOf(n, d) {
    const token = defaultX(n); const t = TOKEN[token];
    const x = unit(sub(t, mul(n, dot(n, t)))); const y = cross(n, x);
    return { n, d, o: mul(n, d), x, y, token };
  }

  // ───────── The stand-in core: each plane placed in timeline order (section 7.3), or refused (7.5) ─────────
  const planes = (d) => d.features.filter((f) => f.type === 'plane');
  const makerOf = (name) => name.slice(0, 8);
  const isName = (r) => typeof r === 'string' && r.includes('.');
  const isId = (r) => typeof r === 'string' && /^w\d{7}$/.test(r);
  function refsOf(P) {
    const m = P.method;
    if (m.type === 'offset') return [['method.from', m.from]];
    if (m.type === 'angle') return [['method.from', m.from], ['method.hinge', m.hinge]];
    if (m.type === 'three_points') return m.points.map((p, i) => ['method.points.' + i, p]);
    return [['method.edge', m.edge]];
  }
  // The features a plane names: planes by ID, and each element's maker.
  function inputsOf(P) { return [...new Set(refsOf(P).map(([, r]) => r).filter((r) => r && (isId(r) || isName(r))).map((r) => (isId(r) ? r : makerOf(r))))]; }
  function err(d, id, code, title, message, param, fix, elements) {
    const f = d.features.find((x) => x.id === id);
    // The card's title names the plane: "Ramp plane's hinge crosses its plane", "Section lost its edge".
    const name = f ? f.name : id;
    return { feature: id, severity: 'error', code, title: title.startsWith("'s") ? name + title : name + ' ' + title, message, elements: elements || [], param, fix };
  }
  // Places every plane of d; build() gives the model's geometry, asked for only when a plane names an element.
  function evaluate(d, health, problems, build) {
    const out = {};
    let geo; const model = () => (geo === undefined ? (geo = build ? build() : null) : geo);
    const ok = (id) => health[id] === 'healthy';
    for (const f of planes(d)) {
      const P = d.cp[f.id]; if (!P || !ok(f.id)) continue;
      // Blocked on a plane it names that isn't placed, or on a feature whose element it names that didn't build.
      const blockedOn = inputsOf(P).find((x) => (isId(x) ? !out[x] && health[x] !== 'suppressed' : !ok(x)));
      if (blockedOn) { health[f.id] = 'blocked'; continue; }
      const r = place(d, f.id, P, out, model());
      if (r.problem) { health[f.id] = 'error'; problems.push(r.problem); continue; }
      out[f.id] = r;
    }
    // What's on a plane that isn't placed is blocked: its sketches (as M2.4 blocks what a failed feature feeds).
    for (const f of d.features) {
      const ns = d.newSketches[f.id];
      if (ns && ns.on && ok(f.id) && !out[ns.on]) health[f.id] = 'blocked';
    }
    return out;
  }
  function place(d, id, P, placed, geo) {
    const m = P.method;
    const elem = (name, kind, param) => {
      const list = !geo ? [] : kind === 'face' ? geo.faces : kind === 'edge' ? geo.edges : geo.verts;
      const e = list.find((x) => x.stable === name);
      if (e) return { e };
      // A name that finds nothing, or finds only by an unstable name: reference_broken (M2.8), never re-pointed.
      const what = { face: 'face', edge: 'edge', vertex: 'vertex' }[kind];
      return { problem: err(d, id, 'reference_broken', `lost its ${what}`, `Its ${what} ${name} no longer exists in ${A().featName(d, makerOf(name))}'s solid. Silico never re-points a reference on its own.`, param, `Pick the ${what} it should use now, or remove the plane.`, [name]) };
    };
    const fromRef = (r) => {
      if (ORIGIN[r]) return ORIGIN[r];
      if (isId(r)) return placed[r];
      const x = elem(r, 'face', 'method.from'); if (x.problem) return x;
      if (x.e.kind !== 'plane') return { problem: err(d, id, 'reference_broken', 'is on a curved face', `method.from, ${r}, isn't a plane: a plane is measured from a plane or a flat face.`, 'method.from', 'Pick a flat face, or an origin or construction plane.', [r]) };
      const n = x.e.normal.slice(); return { n, d: dot(n, arr(x.e.frame.o)) };
    };
    let n, dd;
    if (m.type === 'offset') {
      const fr = fromRef(m.from); if (fr.problem) return fr;
      n = fr.n; dd = fr.d + m.distance;
    } else if (m.type === 'angle') {
      const fr = fromRef(m.from); if (fr.problem) return fr;
      let h, q;
      if (AXES[m.hinge]) { h = AXES[m.hinge]; q = [0, 0, 0]; }
      else {
        const x = elem(m.hinge, 'edge', 'method.hinge'); if (x.problem) return x;
        if (x.e.kind !== 'line') return { problem: err(d, id, 'invalid_input', "'s hinge isn't straight", `plane ${id}'s hinge ${m.hinge} is ${x.e.kind === 'arc' ? 'an arc' : 'a circle'}: a hinge is a straight edge or an origin axis.`, 'method.hinge', 'Pick a straight edge, or X, Y, or Z under Origin.', [m.hinge]) };
        const s = arr(x.e.pts[0]), e = arr(x.e.pts[x.e.pts.length - 1]); h = unit(sub(e, s)); q = s;
      }
      const sine = Math.abs(dot(h, fr.n));
      if (sine > LIMIT) {
        const deg = Math.round(Math.asin(Math.min(1, sine)) / DEG * 1e6) / 1e6;
        return { problem: err(d, id, 'invalid_input', "'s hinge crosses its plane", `plane ${id}'s hinge crosses its plane at ${A().fmt(deg, 6)}°: a hinge must lie in the plane it's measured from or run parallel to it`, 'method.hinge', 'name an edge of the face, or one parallel to it; for a plane square to the edge, use normal_to_edge', AXES[m.hinge] ? [] : [m.hinge]) };
      }
      h = unit(sub(h, mul(fr.n, dot(fr.n, h))));
      const a = m.angle * DEG;
      n = add(mul(fr.n, Math.cos(a)), mul(cross(h, fr.n), Math.sin(a))); dd = dot(n, q);
    } else if (m.type === 'three_points') {
      const p = [];
      for (const [i, name] of m.points.entries()) { const x = elem(name, 'vertex', 'method.points.' + i); if (x.problem) return x; p.push(arr(x.e.p)); }
      const sides = [len(sub(p[1], p[0])), len(sub(p[2], p[1])), len(sub(p[0], p[2]))];
      const c = cross(sub(p[1], p[0]), sub(p[2], p[0]));
      const height = len(c) / Math.max(...sides);
      if (height <= LIMIT) return { problem: err(d, id, 'invalid_input', "'s points lie on one line", `plane ${id}'s three points lie on one line: the triangle they make is ${A().fmt(height, 9)} mm high at most, within 1e-7 mm, so no one plane passes through them`, 'method.points', 'name a point off the line through the other two', m.points.slice()) };
      n = unit(c); dd = dot(n, p[0]);
    } else {
      const x = elem(m.edge, 'edge', 'method.edge'); if (x.problem) return x;
      // A line, an arc, or a circle (decision 5): the point a proportion of its length from its start, and its tangent there.
      const pts = x.e.pts.map(arr); let total = 0; const seg = [];
      for (let i = 1; i < pts.length; i++) { const l = len(sub(pts[i], pts[i - 1])); seg.push(l); total += l; }
      let want = m.at * total, i = 0; while (i < seg.length - 1 && want > seg[i]) { want -= seg[i]; i++; }
      const k = seg[i] ? want / seg[i] : 0; const p = add(pts[i], mul(sub(pts[i + 1], pts[i]), k));
      n = unit(sub(pts[i + 1], pts[i])); dd = dot(n, p);
      if (x.e.kind === 'line') { const s = pts[0], e = pts[pts.length - 1]; n = unit(sub(e, s)); dd = dot(n, add(s, mul(sub(e, s), m.at))); }
    }
    if (P.reversed) { n = mul(n, -1); dd = -dd; }
    n = n.map((c) => (Math.abs(c) < 1e-15 ? 0 : c));
    if (Math.abs(dd) > REACH) return { problem: err(d, id, 'invalid_input', 'is out of reach', `plane ${id} is ${A().fmt(Math.abs(dd), 6)} mm from the model's origin: past √3 · 1e6 mm (a kilometre on each axis), as far as a sketch's plane may be`, 'method', 'build the plane nearer the model\'s origin') };
    return frameOf(n, dd);
  }
  // A plane's placement now, for a mirror's plane: the last rebuild's, or worked out at once from origin planes.
  function placed(d, id) {
    const built = d.next && d.next.cplanes && d.next.cplanes[id] || d.built && d.built.cplanes && d.built.cplanes[id];
    if (built) return built;
    const health = {}; d.features.forEach((f) => { health[f.id] = d.suppressed[f.id] ? 'suppressed' : 'healthy'; });
    return evaluate(d, health, [], null)[id] || null;
  }
  // A mirror's plane, by ID, carried in its reference with the place it has now (patterns.js reads origin and normal).
  function refreshRefs(d) {
    const fix = (r) => { if (r && r.cplane) { const p = placed(d, r.cplane); if (p) { r.origin = p.o; r.normal = p.n; r.vec = p.n; } r.label = A().featName(d, r.cplane); } };
    for (const P of Object.values(d.pat || {})) fix(P.plane);
    const D = S().dialog; if (D && D.pattern && D.draft) fix(D.draft.plane);
  }
  // Who goes with a feature when it's suppressed: a plane with what it names; a plane's sketches, the
  // planes on it, and mirrors about it, with it. Closed over, merged with the part's own children.
  function children(d, base) {
    const ch = {}; const addTo = (k, v) => { (ch[k] = ch[k] || []).push(v); };
    for (const [k, v] of Object.entries(base || {})) v.forEach((x) => addTo(k, x));
    for (const f of planes(d)) { const P = d.cp[f.id]; if (P) inputsOf(P).forEach((x) => addTo(x, f.id)); }
    for (const f of d.features) { const ns = d.newSketches[f.id]; if (ns && ns.on) addTo(ns.on, f.id); }
    for (const [mid, P] of Object.entries(d.pat || {})) if (P.plane && P.plane.cplane) addTo(P.plane.cplane, mid);
    const out = {};
    for (const id of Object.keys(ch)) { const seen = new Set(); const st = [...ch[id]]; while (st.length) { const x = st.pop(); if (seen.has(x)) continue; seen.add(x); st.push(...(ch[x] || [])); } out[id] = [...seen]; }
    return out;
  }

  // ───────── The canvas: each plane at the model's box padded 5% (SolidWorks' automatic sizing) ─────────
  const visible = (id) => S().vis.cp[id] !== false;
  function rectOf(p) {
    const m = VP.model();
    if (!m) return { u0: -4, u1: 46, v0: -4, v1: 46 };
    const b = VP.modelBox(); const us = [], vs = [];
    for (const x of [b.min.x, b.max.x]) for (const y of [b.min.y, b.max.y]) for (const z of [b.min.z, b.max.z]) {
      const r = sub([x, y, z], p.o); us.push(dot(r, p.x)); vs.push(dot(r, p.y));
    }
    const span = (a) => { const lo = Math.min(...a), hi = Math.max(...a); const c = (lo + hi) / 2; const h = Math.max(5, (hi - lo) / 2 * 1.05); return [c - h, c + h]; };
    const [u0, u1] = span(us), [v0, v1] = span(vs);
    return { u0, u1, v0, v1 };
  }
  function drawn() {
    const d = A().doc(); if (!d || !d.built || !d.built.cplanes) return [];
    const D = S().dialog; const pick = S().pickPlane;
    const out = [];
    for (const f of planes(d)) {
      const p = d.built.cplanes[f.id]; if (!p) continue;
      const own = D && D.cp && D.featureId === f.id;
      if (!own && !visible(f.id)) continue;
      const look = own ? 'preview' : (pick && pick.hoverCp === f.id) || S().hoverCp === f.id || S().hoverFeature === f.id ? 'hover' : S().selFeature === f.id ? 'sel' : 'normal';
      out.push(Object.assign({ id: f.id, name: f.name, o: p.o, U: p.x, V: p.y, look, p }, rectOf(p)));
    }
    return out;
  }
  function sync() { VP.setCPlanes(drawn()); }

  // ───────── The dialog: Fusion's Construction Geometry, Type Plane, SolidWorks' behaviour ─────────
  const nextId = (d) => { const n = d.features.filter((f) => f.type === 'plane').map((f) => +f.id.slice(1)); let k = 1; while (n.includes(k)) k++; return 'w' + String(k).padStart(7, '0'); };
  // A new plane's first values (choice C9): FreeCAD 1.1.3's, its AttachmentOffset and MapPathParameter zero.
  const FIRST = { distance: 0, angle: 0, at: 0 };
  function open(method, featureId) {
    const app = A(); const d = app.doc(); if (!d) return;
    if (S().sketch) { app.toast('Finish or cancel the sketch first'); return; }
    if (S().dialog) app.cancelDialog();
    const f = featureId && d.features.find((x) => x.id === featureId);
    const P = f ? clone(d.cp[f.id]) : null;
    const id = f ? f.id : nextId(d);
    const m = P ? P.method : { type: method };
    const v = { from: null, hinge: null, points: [], edge: null, distance: FIRST.distance, angle: FIRST.angle, at: FIRST.at };
    if (P) Object.assign(v, m.type === 'offset' ? { from: m.from, distance: m.distance } : m.type === 'angle' ? { from: m.from, hinge: m.hinge, angle: m.angle } : m.type === 'three_points' ? { points: m.points.slice() } : { edge: m.edge, at: m.at });
    const D = { cp: true, type: 'plane', featureId: id, isNew: !f, openSnap: app.snap(d), openUndo: d.undo.length, openRev: d.rev,
      name: f ? f.name : 'Plane' + (planes(d).length + 1), method: m.type, v, reversed: P ? P.reversed : false, bad: {}, t: {} };
    texts(D);
    D.activeBox = firstEmpty(D) || boxes(D)[0];
    // What's selected before the command goes in, where it fits (Fusion's and SolidWorks' preselection).
    if (!f) { const m0 = VP.model(); for (const s of S().sel) { const ref = m0 && (s.kind === 'face' ? m0.faces : s.kind === 'edge' ? m0.edges : m0.verts).find((x) => x.id === s.id); if (ref) take(D, { kind: s.kind, id: s.id, ref }, true); } if (S().selFeature && d.features.find((x) => x.id === S().selFeature && x.type === 'plane')) take(D, { cplane: S().selFeature }, true); }
    S().dialog = D; S().sel = []; S().selFeature = f ? f.id : null;
    if (!f && complete(D)) apply(); else { app.syncHighlight(); app.render(); }
  }
  function texts(D) { D.t.distance = fmt(D.v.distance); D.t.angle = fmt(D.v.angle); D.t.at = fmt(D.v.at, 9); }
  const boxes = (D) => ({ offset: ['from'], angle: ['hinge', 'from'], three_points: ['points'], normal_to_edge: ['edge'] }[D.method]);
  const BOX_LABEL = { from: 'Plane', hinge: 'Line', points: 'Points', edge: 'Path' };
  const filled = (D, b) => (b === 'points' ? D.v.points.length === 3 : !!D.v[b]);
  const firstEmpty = (D) => boxes(D).find((b) => !filled(D, b)) || null;
  const complete = (D) => boxes(D).every((b) => filled(D, b));
  function draft(D) {
    const v = D.v;
    const method = D.method === 'offset' ? { type: 'offset', from: v.from, distance: v.distance }
      : D.method === 'angle' ? { type: 'angle', from: v.from, hinge: v.hinge, angle: v.angle }
        : D.method === 'three_points' ? { type: 'three_points', points: v.points.slice() } : { type: 'normal_to_edge', edge: v.edge, at: v.at };
    return { method, reversed: D.reversed };
  }
  // Each change is an edit in the dialog's transaction; the preview is the plane the rebuild places.
  function apply() {
    const app = A(); const D = S().dialog; if (!D || !D.cp) return;
    if (Object.values(D.bad).some(Boolean)) { app.render(); return; }
    const want = complete(D);
    app.edit((d) => {
      const at = d.features.findIndex((f) => f.id === D.featureId);
      if (want) {
        const P = draft(D);
        if (at < 0) d.features.push({ id: D.featureId, type: 'plane', name: D.name, inputs: inputsOf(P) });
        else d.features[at].inputs = inputsOf(P);
        d.cp[D.featureId] = P;
      } else if (at >= 0 && D.isNew) { d.features.splice(at, 1); delete d.cp[D.featureId]; }
    }, { noUndo: true, preview: true });
    app.syncHighlight(); app.render();
  }
  function ok() {
    const app = A(); const D = S().dialog; const d = app.doc(); if (!D || !d) return;
    if (!complete(D) || Object.values(D.bad).some(Boolean)) return;
    const f = d.features.find((x) => x.id === D.featureId);
    if (f && D.name.trim()) f.name = D.name.trim();
    if (app.snap(d) !== D.openSnap) { d.undo.push({ s: D.openSnap, rev: D.openRev, label: (D.isNew ? 'Add ' : 'Edit ') + D.name }); d.redo = []; }
    S().dialog = null; S().selFeature = D.featureId; S().vis.cp[D.featureId] = true;
    app.syncHighlight(); app.render(); sync();
    app.toast((D.isNew ? 'Added ' : 'Applied ') + D.name + '. ' + app.KEYNAME.Mod + 'Z undoes it as one step.', 'check');
  }
  const NUM = /^[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?$/;
  function input(k, value) {
    const D = S().dialog; if (!D || !D.cp) return;
    D.t[k] = value;
    if (k === 'name') { D.name = value; return; }
    const s = value.trim(); let e = null, x = Number(s);
    if (!NUM.test(s)) e = `"${s}" isn't a number. Type a plain number${k === 'at' ? ', like 0.25' : k === 'angle' ? ' in degrees, like 30' : ' in mm, like 20 or -12.5'}.`;
    else if (k === 'distance' && Math.abs(x) > 1e6) e = 'The distance must be from −1,000,000 to 1,000,000 mm.';
    else if (k === 'angle' && !(x > -180 && x < 180)) e = 'The angle must be above −180° and below 180°: 180° is 0° with the normal flipped.';
    else if (k === 'at' && !(x >= 0 && x <= 1)) e = "The distance is a proportion of the path's length, from 0 at its start to 1 at its end.";
    else if (k === 'at' && /\.\d{10,}/.test(s.replace(/[eE].*$/, ''))) e = 'A proportion has at most nine decimals.';
    D.bad[k] = e;
    if (!e) D.v[k] = x;
    apply();
  }
  // Switching Method keeps what fits the new one: a plane between Offset and At Angle, a straight edge between At Angle's Line and Along Path's Path.
  function setMethod(mt) {
    const D = S().dialog; if (!D || !D.cp || D.method === mt) return;
    const m = VP.model(); const straight = (name) => { const e = m && m.edges.find((x) => x.stable === name); return e && e.kind === 'line'; };
    if (mt === 'normal_to_edge' && !D.v.edge && D.v.hinge && isName(D.v.hinge) && straight(D.v.hinge)) D.v.edge = D.v.hinge;
    if (mt === 'angle' && !D.v.hinge && D.v.edge && straight(D.v.edge)) D.v.hinge = D.v.edge;
    D.method = mt; D.bad = {}; texts(D);
    D.activeBox = firstEmpty(D) || boxes(D)[0];
    // A new plane that becomes incomplete leaves the timeline; one being edited keeps its last complete preview.
    apply();
  }
  function dropMenu(el) {
    const D = S().dialog; const r = el.getBoundingClientRect();
    MENU(r.left, r.bottom + 2, METHODS.map((mt) => ({ label: (D.method === mt ? '✓ ' : '   ') + M[mt].label, icon: M[mt].icon, run: () => setMethod(mt) })));
  }
  let MENU = () => {};
  function flip() { const D = S().dialog; if (!D || !D.cp) return; D.reversed = !D.reversed; apply(); }
  function clearBox(k, i) {
    const D = S().dialog; if (!D || !D.cp) return;
    if (k === 'points') D.v.points.splice(+i, 1); else D.v[k] = null;
    D.activeBox = k; apply();
  }

  // A pick while the dialog is open: into the active box if it fits there, else into the first empty box it
  // fits (P8's rule, as the patterns' dialogs have it); else refused in a toast saying why, and nothing changes.
  function labelOf(r) {
    const d = A().doc(); if (!r) return '';
    if (ORIGIN[r]) return r.toUpperCase() + ' plane';
    if (AXES[r]) return r.toUpperCase() + ' axis';
    if (isId(r)) return A().featName(d, r);
    const m = VP.model(); const e = m && [...m.faces, ...m.edges, ...m.verts].find((x) => x.stable === r);
    return e ? e.id : r.slice(0, 24) + '…';
  }
  function kindOf(what) {
    if (what.word) return what.word.length === 2 ? 'oplane' : 'axis';
    if (what.cplane) return 'cplane';
    if (what.kind === 'face') return what.ref.kind === 'plane' ? 'flat' : 'curved';
    if (what.kind === 'edge') return what.ref.kind === 'line' ? 'line' : 'curve';
    if (what.kind === 'vertex') return 'vertex';
    return 'feature';
  }
  const FITS = { from: ['oplane', 'cplane', 'flat'], hinge: ['axis', 'line'], points: ['vertex'], edge: ['line', 'curve'] };
  function pick(what) { take(S().dialog, what, false); }
  function take(D, what, quiet) {
    const app = A(); const d = app.doc(); if (!D || !D.cp) return;
    const say = (t) => { if (!quiet) app.toast(t, 'warn', 'err'); };
    const k = kindOf(what);
    const nameOf = (w) => (w.cplane ? app.featName(d, w.cplane) : w.word ? labelOf(w.word) : w.id);
    if (k === 'feature') { const f = d.features.find((x) => x.id === what.feature); say(`${f ? f.name : what.feature} is a ${(app.FEATURE_KIND[f && f.type] || 'feature').toLowerCase()}: a plane is built from planes, faces, edges, and vertices.`); return; }
    let box = FITS[D.activeBox] && FITS[D.activeBox].includes(k) ? D.activeBox : null;
    if (!box) box = boxes(D).find((b) => FITS[b].includes(k) && !filled(D, b)) || null;
    if (!box) {
      const other = boxes(D).find((b) => FITS[b].includes(k));
      if (other) { say(`${BOX_LABEL[other]} holds ${other === 'points' ? 'three vertices. Take one out (×) first' : labelOf(D.v[other]) + `. Click ${BOX_LABEL[other]}, then pick, to change it`}.`); return; }
      const want = { offset: 'Plane takes an origin plane, a construction plane, or a flat face', angle: 'Line takes a straight edge or an axis, and Plane an origin plane, a construction plane, or a flat face', three_points: 'Points takes vertices', normal_to_edge: 'Path takes a straight or circular edge' }[D.method];
      say(k === 'curved' ? `${what.id} is curved: ${want}.` : k === 'curve' && D.method === 'angle' ? `${what.id} is ${what.ref.kind === 'arc' ? 'an arc' : 'a circle'}: a plane at an angle turns about a straight line. ${want}.` : `${k === 'oplane' || k === 'cplane' ? nameOf(what) : k === 'axis' ? nameOf(what) : 'A ' + (what.kind || 'pick')} can't go here: ${want}.`);
      return;
    }
    let ref;
    if (what.word) ref = what.word;
    else if (what.cplane) {
      const at = d.features.findIndex((x) => x.id === D.featureId); const j = d.features.findIndex((x) => x.id === what.cplane);
      if (what.cplane === D.featureId) { say(`${D.name} can't be built on itself.`); return; }
      if (at >= 0 && j > at) { say(`${nameOf(what)} comes after ${D.name}: a feature may use only features before it.`); return; }
      ref = what.cplane;
    } else {
      // references::unstable's words: a name that could find another element after an edit isn't stored.
      if (what.ref.unstable) { say(`${what.id} can't go in ${BOX_LABEL[box]}: "${what.ref.stable.slice(0, 30)}…" names a ${what.kind}, whose name is unstable (it came about as another element did, or is its number): an edit could make it another element.`); return; }
      ref = what.ref.stable;
    }
    if (box === 'points') {
      const i = D.v.points.indexOf(ref);
      if (i >= 0) { D.v.points.splice(i, 1); if (!quiet) app.toast(`${what.id} taken out of Points`); }
      else D.v.points.push(ref);
    } else D.v[box] = ref;
    // A box filled: the first empty one is active next; if none is, the one just filled stays active.
    D.activeBox = firstEmpty(D) || box;
    if (!quiet) apply();
  }
  // The references in the dialog, lit in the canvas as a selection is (the Shell's faces, S6).
  function selected() {
    const D = S().dialog; const m = VP.model(); if (!D || !D.cp || !m) return [];
    const out = [];
    for (const r of [D.v.from, D.v.hinge, D.v.edge, ...D.v.points].filter((x) => x && isName(x))) {
      if (!boxes(D).some((b) => (b === 'points' ? D.v.points.includes(r) : D.v[b] === r))) continue;
      const f = m.faces.find((x) => x.stable === r); if (f) { out.push({ kind: 'face', id: f.id }); continue; }
      const e = m.edges.find((x) => x.stable === r); if (e) { out.push({ kind: 'edge', id: e.id }); continue; }
      const v = m.verts.find((x) => x.stable === r); if (v) out.push({ kind: 'vertex', id: v.id });
    }
    return out;
  }

  // ───────── The dialog's rows ─────────
  const prop = (k, v) => `<div class="prop"><span class="k">${esc(k)}</span><span class="v">${v}</span></div>`;
  function chip(r, box, i) {
    const icn = ORIGIN[r] || isId(r) ? 'plane' : AXES[r] ? 'axis' : box === 'from' ? 'selFace' : box === 'points' ? 'selVertex' : 'selEdge';
    const tipd = isName(r) ? "The element's stable name, as the plane stores it" : isId(r) ? 'A construction plane, by its ID' : 'An origin ' + (AXES[r] ? 'axis' : 'plane');
    return `<span class="chip" data-tip="${esc(isName(r) ? r : isId(r) ? r : r)}" data-tipd="${esc(tipd)}">${i != null ? `<b class="cp-n">${i + 1}</b>` : ''}${window.icon(icn)} ${esc(labelOf(r))}<button class="chip-x" data-act="cpClear" data-k="${box}" ${i != null ? `data-i="${i}"` : ''} aria-label="Remove ${esc(labelOf(r))}">${window.icon('close')}</button></span>`;
  }
  function selRow(D, box, empty, tip) {
    const v = box === 'points' ? D.v.points : D.v[box];
    const content = box === 'points' ? (v.length ? v.map((r, i) => chip(r, box, i)).join('') + `<span style="flex:1"></span><span class="subdued" style="font-size:11px;flex:none">${v.length} of 3</span>` : '') : v ? chip(v, box) : '';
    return `<div class="prop"><span class="k">${esc(BOX_LABEL[box])}</span><div class="selbox ${box === 'points' ? 'multi' : ''} ${D.activeBox === box ? 'active' : ''}" data-act="activateBox" data-box="${box}" data-tip="Selection box" data-tipd="${esc(tip)}">${content || `<span class="subdued">${esc(empty)}</span>`}</div></div>`;
  }
  function numRow(D, label, k, unit, tipd) {
    const bad = D.bad[k];
    return `<div class="prop"><span class="k">${esc(label)}</span><div class="field ${bad ? 'bad' : ''}" data-tip="${esc(label)}" data-tipd="${esc(tipd)}"><input data-key="cp-${k}" data-input="cp" data-k="${k}" value="${esc(D.t[k])}" aria-label="${esc(label)}" inputmode="decimal">${unit ? `<span class="unit">${unit}</span>` : ''}</div></div>
      ${bad ? `<div class="prop"><span></span><span class="err-text" style="font-size:11px;white-space:normal">${esc(bad)}</span></div>` : ''}`;
  }
  function renderDialog(d) {
    const app = A(); const D = S().dialog; const icon = window.icon;
    const running = S().rebuild.state === 'running';
    let rows = `<div class="prop"><span class="k">Name</span><div class="field"><input data-key="cp-name" data-input="cp" data-k="name" value="${esc(D.name)}" aria-label="Feature name"></div></div>`;
    rows += `<div class="prop"><span class="k">Type</span><span class="v" data-tip="Type" data-tipd="Fusion's dialog makes axes and points too. Silico makes planes: Type is Plane until axes and points are built">${icon('plane')} Plane</span></div>`;
    rows += `<div class="prop"><span class="k">Method</span><button class="field select" data-act="cpDrop" aria-haspopup="menu" data-tip="Method" data-tipd="How the plane is made. Switching keeps what fits the new method"><span style="display:flex;align-items:center;gap:6px">${icon(M[D.method].icon)}${esc(M[D.method].label)}</span> ${icon('down')}</button></div>`;
    rows += app.sectionHtml('Inputs');
    if (D.method === 'offset') {
      rows += selRow(D, 'from', 'Select a plane or a flat face', 'XY, XZ, or YZ under Origin, a plane under Construction, or a flat face in the canvas');
      rows += prop('Extent', '<span data-tip="Extent" data-tipd="Fusion\'s To Object, a vertex the plane passes through, comes later">Distance</span>');
      rows += numRow(D, 'Distance', 'distance', 'mm', "Along the reference's normal; negative goes the other side, and 0 lays the plane on it. The arrow in the canvas drags it");
    } else if (D.method === 'angle') {
      rows += selRow(D, 'hinge', 'Select a straight edge or an axis', 'The line the plane turns about: a straight edge in the canvas, or X, Y, or Z under Origin. It lies in Plane or runs parallel to it');
      rows += selRow(D, 'from', 'Select a plane or a flat face', 'What the angle is measured from: XY, XZ, or YZ under Origin, a plane under Construction, or a flat face');
      rows += numRow(D, 'Angle', 'angle', '°', 'Turned right-handed about the line, from Plane. Above −180° and below 180°. The arc in the canvas drags it');
    } else if (D.method === 'three_points') {
      rows += selRow(D, 'points', 'Select three vertices, in order', 'Three vertices in the canvas, in order: the normal follows them by the right-hand rule. Click one again to take it out');
    } else {
      rows += selRow(D, 'edge', 'Select a straight or circular edge', 'A straight edge, an arc, or a circle in the canvas. The plane is square to it, its normal along it from its start');
      rows += prop('Distance Type', '<span data-tip="Distance Type" data-tipd="A proportion of the path\'s length, so the plane keeps its place when the path changes size (Fusion\'s Proportional). Absolute and To Object come later">Proportional</span>');
      rows += numRow(D, 'Distance', 'at', '', "From 0 at the path's start to 1 at its end. The handle in the canvas drags it");
    }
    const p = d.next && d.next.cplanes && d.next.cplanes[D.featureId];
    rows += `<div class="prop"><span class="k">Normal</span><div style="display:flex;gap:4px;min-width:0;align-items:center"><span class="v mono" style="flex:1;min-width:0" data-tip="Normal" data-tipd="The plane's normal, which a sketch on it faces along">${p && complete(D) ? esc(vecText(p.n)) : '<span class="subdued">—</span>'}</span>
      <button class="ab-btn flip ${D.reversed ? 'on' : ''}" data-act="cpFlip" aria-pressed="${D.reversed}" aria-label="Flip Normal" data-tip="Flip Normal" data-tipd="Flips the plane's normal; the plane stays where it is (writes reversed). The normal's arrow in the canvas flips it too">${icon('flip')}</button></div></div>`;
    const probs = (d.next ? d.next.problems : d.problems).filter((x) => x.feature === D.featureId);
    let st;
    const what = { offset: 'Select the plane to offset from.', angle: D.v.hinge ? 'Select the plane the angle is measured from.' : 'Select the line the plane turns about, then the plane the angle is measured from.', three_points: `Select ${3 - D.v.points.length} more verte${3 - D.v.points.length === 1 ? 'x' : 'xes'}.`, normal_to_edge: 'Select the path: a straight or circular edge.' }[D.method];
    if (!complete(D)) st = `<div class="dlg-status">${icon('info')} ${what} ${d.features.some((f) => f.id === D.featureId) ? 'The preview is the last complete one.' : 'Nothing is previewed until then.'}</div>`;
    else if (running) st = `<div class="dlg-status running"><span class="spinner"></span>Rebuilding the preview · ${S().rebuild.done} of ${S().rebuild.steps}<span style="flex:1"></span><span class="subdued">Esc stops it</span></div>`;
    else if (S().rebuild.state === 'stopped') st = `<div class="dlg-status">${icon('stop')} Preview stopped. Rebuild ${app.kbd(['Mod', 'B'])} resumes it.</div>`;
    else if (probs.length) st = `<div class="dlg-status" style="color:var(--red)">${icon('error')} The preview has an error. OK keeps the plane with it, and what's on it waits.</div>`;
    else if (p) st = `<div class="dlg-status">${icon('check')} Normal ${esc(vecText(p.n))}, offset ${fmt(p.d)} mm · revision ${d.rev} · ${S().rebuild.ms} ms</div>`;
    else st = `<div class="dlg-status">${icon('info')} Not placed: what it's built on isn't built.</div>`;
    let hints = '';
    const H = { from: '<b>Plane</b> is active (blue). Click XY, XZ, or YZ under Origin, a plane under Construction, or a flat face in the canvas.', hinge: '<b>Line</b> is active. Click a straight edge in the canvas, or X, Y, or Z under Origin: the plane turns about it.', points: '<b>Points</b> is active. Click three vertices in the canvas, in order; the normal follows them by the right-hand rule. Click one again to take it out.', edge: '<b>Path</b> is active. Click a straight edge, an arc, or a circle in the canvas.' };
    if (!complete(D) && D.activeBox) hints += `<div class="hint-block">${H[D.activeBox]}</div>`;
    else if (complete(D) && p && !probs.length) hints += `<div class="hint-block">${{ offset: 'Drag the arrow in the canvas to change the distance.', angle: 'Drag the handle on the arc to change the angle.', three_points: 'The numbers in the canvas are the order. Flip Normal turns the normal round without reordering them.', normal_to_edge: 'Drag the handle along the path to move the plane.' }[D.method]} Click the normal's arrow to flip it.</div>`;
    const okDisabled = !complete(D) || Object.values(D.bad).some(Boolean);
    return `<div class="panel-title">${icon('plane')}<span>Construction Geometry</span><span class="grow"></span><button class="ab-btn" data-act="cancelDialog" aria-label="Cancel" data-tip="Cancel" data-tipk="Esc">${icon('close')}</button></div>
      <div class="panel-body">
        ${rows}
        ${app.sectionHtml('Preview')}${st}
        ${running || !complete(D) ? '' : probs.map((x) => app.errCard(x, { noEdit: true, noShow: true })).join('')}
        ${hints}
      </div>
      <div class="dlg-footer"><button class="btn btn-secondary" data-act="cancelDialog">Cancel <span class="kbd">Esc</span></button><button class="btn btn-primary" data-act="okDialog" ${okDisabled ? 'disabled' : ''}>OK <span class="kbd">↵</span></button></div>`;
  }

  // ───────── The canvas's overlay: names, the normal, and the manipulators ─────────
  let hits = []; let drag = null;
  const V = (a) => new T.Vector3(...a);
  const at = (p, u, v) => add(add(p.o, mul(p.x, u)), mul(p.y, v));
  function overlay() {
    hits = [];
    const d = A().doc(); if (!d || S().sketch) return '';
    let s = '';
    const list = drawn(); const D = S().dialog; const own = D && D.cp ? D.featureId : null;
    // Each plane's name at its corner, as Fusion shows construction planes' names in the canvas.
    for (const q of list) {
      const c = VP.project(V(at(q.p, q.u0, q.v1))); if (c.z > 1 || c.z < -1) continue;
      const hot = q.look !== 'normal';
      s += `<text x="${(c.x + 6).toFixed(1)}" y="${(c.y + 14).toFixed(1)}" fill="${hot ? '#ffffff' : '#a8a8a8'}" font-size="11" font-family="Inter Silico, Inter" style="paint-order:stroke" stroke="#141517" stroke-width="3">${esc(q.name)}</text>`;
    }
    const q = list.find((x) => x.id === own) || list.find((x) => x.id === S().selFeature && !D);
    if (!q) return s;
    const p = q.p; const uc = (q.u0 + q.u1) / 2, vc = (q.v0 + q.v1) / 2; const c3 = at(p, uc, vc);
    const ppu = VP.pxPerUnit(); const col = (k) => (drag && drag.k === k ? '#ffffff' : '#4676ff');
    // The normal: an arrow from the plane's corner; in the dialog a click on it flips the plane.
    {
      const off = own && D.method === 'offset' ? 0.15 : 0.5;
      const base = at(p, q.u0 + (q.u1 - q.u0) * off, q.v0 + (q.v1 - q.v0) * off);
      const a = VP.project(V(base)), b = VP.project(V(add(base, mul(p.n, 10))));
      const L = Math.hypot(b.x - a.x, b.y - a.y);
      if (L > 2) {
        const ux = (b.x - a.x) / L, uy = (b.y - a.y) / L, tip = { x: a.x + ux * 34, y: a.y + uy * 34 };
        const cl = own ? '#cfcfcf' : '#a8a8a8';
        s += `<line x1="${a.x.toFixed(1)}" y1="${a.y.toFixed(1)}" x2="${tip.x.toFixed(1)}" y2="${tip.y.toFixed(1)}" stroke="${cl}" stroke-width="1.5"/><path d="M${(tip.x + ux * 9).toFixed(1)},${(tip.y + uy * 9).toFixed(1)} L${(tip.x - uy * 4.5).toFixed(1)},${(tip.y + ux * 4.5).toFixed(1)} L${(tip.x + uy * 4.5).toFixed(1)},${(tip.y - ux * 4.5).toFixed(1)} Z" fill="${cl}"/>`;
        if (own) hits.push({ k: 'flip', x: tip.x + ux * 4, y: tip.y + uy * 4, r: 11 });
      }
    }
    if (!own || !complete(D)) return s;
    if (D.method === 'offset') {
      // The Pad's arrow at the plane's centre, along the reference's normal: a positive distance's way.
      const nf = D.reversed ? mul(p.n, -1) : p.n;
      const a = VP.project(V(c3)), b = VP.project(V(add(c3, mul(nf, 10))));
      const L = Math.hypot(b.x - a.x, b.y - a.y); if (L < 6) return s;
      const ux = (b.x - a.x) / L, uy = (b.y - a.y) / L, tip = { x: a.x + ux * 56, y: a.y + uy * 56 };
      hits.push({ k: 'distance', a, tip, ux, uy, ppu: L / 10 });
      const lbl = A().fmt(D.v.distance, 6) + ' mm'; const lx = tip.x + ux * 22 + 6, ly = tip.y + uy * 22;
      s += `<line x1="${a.x}" y1="${a.y}" x2="${tip.x}" y2="${tip.y}" stroke="#141517" stroke-width="5"/><line x1="${a.x}" y1="${a.y}" x2="${tip.x}" y2="${tip.y}" stroke="${col('distance')}" stroke-width="2.5"/>
        <path d="M${tip.x + ux * 12},${tip.y + uy * 12} L${tip.x - uy * 6},${tip.y + ux * 6} L${tip.x + uy * 6},${tip.y - ux * 6} Z" fill="${col('distance')}"/>
        <circle cx="${a.x}" cy="${a.y}" r="3.5" fill="${col('distance')}"/>
        <rect x="${lx}" y="${ly - 10}" width="${lbl.length * 6.6 + 12}" height="20" rx="4" fill="#212121" stroke="${col('distance')}"/><text x="${lx + 6}" y="${ly + 4}" fill="#fff" font-size="11.5" font-family="Inter Silico, Inter">${lbl}</text>`;
    } else if (D.method === 'angle') {
      // An arc about the line's middle, from the reference plane to this one, its handle at the angle.
      const g = angleGeom(d, D, p); if (!g) return s;
      const R = 72 / ppu; const pts = [];
      const steps = 24; for (let i = 0; i <= steps; i++) { const t = g.A * i / steps; pts.push(VP.project(V(add(g.m, add(mul(g.w0, R * Math.cos(t)), mul(g.nf, R * Math.sin(t))))))); }
      const h = pts[pts.length - 1]; const z0 = VP.project(V(g.m)); const e0 = pts[0];
      s += `<line x1="${z0.x.toFixed(1)}" y1="${z0.y.toFixed(1)}" x2="${e0.x.toFixed(1)}" y2="${e0.y.toFixed(1)}" stroke="#cfcfcf" stroke-width="1" stroke-dasharray="4 3"/><line x1="${z0.x.toFixed(1)}" y1="${z0.y.toFixed(1)}" x2="${h.x.toFixed(1)}" y2="${h.y.toFixed(1)}" stroke="#cfcfcf" stroke-width="1"/>`;
      const poly = pts.map((x) => x.x.toFixed(1) + ',' + x.y.toFixed(1)).join(' ');
      s += `<polyline points="${poly}" fill="none" stroke="#141517" stroke-width="5"/><polyline points="${poly}" fill="none" stroke="${col('angle')}" stroke-width="2.5"/><circle cx="${h.x.toFixed(1)}" cy="${h.y.toFixed(1)}" r="6" fill="${col('angle')}" stroke="#141517" stroke-width="1.5"/>`;
      // The tangent at the handle, in pixels per radian, for the drag.
      const t2 = VP.project(V(add(g.m, add(mul(g.w0, R * Math.cos(g.A + 0.05)), mul(g.nf, R * Math.sin(g.A + 0.05))))));
      const tl = Math.hypot(t2.x - h.x, t2.y - h.y) / 0.05; hits.push({ k: 'angle', x: h.x, y: h.y, r: 10, tx: (t2.x - h.x) / (tl * 0.05 || 1), ty: (t2.y - h.y) / (tl * 0.05 || 1), pxPerRad: tl });
      const lbl = A().fmt(D.v.angle, 6) + '°';
      s += `<rect x="${h.x + 10}" y="${h.y - 10}" width="${lbl.length * 6.6 + 12}" height="20" rx="4" fill="#212121" stroke="${col('angle')}"/><text x="${h.x + 16}" y="${h.y + 4}" fill="#fff" font-size="11.5" font-family="Inter Silico, Inter">${lbl}</text>`;
    } else if (D.method === 'three_points') {
      const m = VP.model();
      D.v.points.forEach((r, i) => {
        const v = m && m.verts.find((x) => x.stable === r); if (!v) return; const c = VP.project(v.p);
        s += `<circle cx="${c.x.toFixed(1)}" cy="${c.y.toFixed(1)}" r="4.5" fill="#4676ff" stroke="#000"/><rect x="${(c.x + 7).toFixed(1)}" y="${(c.y - 20).toFixed(1)}" width="16" height="16" rx="8" fill="#212121" stroke="#4676ff"/><text x="${(c.x + 15).toFixed(1)}" y="${(c.y - 8.2).toFixed(1)}" fill="#fff" font-size="10.5" text-anchor="middle" font-family="Inter Silico, Inter">${i + 1}</text>`;
      });
    } else {
      const m = VP.model(); const e = m && m.edges.find((x) => x.stable === D.v.edge); if (!e) return s;
      const pts = e.pts.map((x) => VP.project(x)); const hp = VP.project(V(pointAt(e, D.v.at)));
      hits.push({ k: 'at', x: hp.x, y: hp.y, r: 10, pts });
      const lbl = A().fmt(D.v.at, 9);
      s += `<circle cx="${hp.x.toFixed(1)}" cy="${hp.y.toFixed(1)}" r="6" fill="${col('at')}" stroke="#141517" stroke-width="1.5"/><rect x="${(hp.x + 10).toFixed(1)}" y="${(hp.y - 26).toFixed(1)}" width="${lbl.length * 6.6 + 12}" height="20" rx="4" fill="#212121" stroke="${col('at')}"/><text x="${(hp.x + 16).toFixed(1)}" y="${(hp.y - 12).toFixed(1)}" fill="#fff" font-size="11.5" font-family="Inter Silico, Inter">${lbl}</text>`;
    }
    return s;
  }
  function pointAt(e, t) {
    const pts = e.pts.map(arr); let total = 0; const seg = [];
    for (let i = 1; i < pts.length; i++) { const l = len(sub(pts[i], pts[i - 1])); seg.push(l); total += l; }
    let want = t * total, i = 0; while (i < seg.length - 1 && want > seg[i]) { want -= seg[i]; i++; }
    return add(pts[i], mul(sub(pts[i + 1], pts[i]), seg[i] ? want / seg[i] : 0));
  }
  function angleGeom(d, D, p) {
    const m = VP.model(); const nfRef = D.v.from;
    const fr = ORIGIN[nfRef] || (isId(nfRef) ? placed(d, nfRef) : (() => { const f = m && m.faces.find((x) => x.stable === nfRef); return f && { n: f.normal }; })());
    if (!fr) return null;
    let h, mid;
    if (AXES[D.v.hinge]) { h = AXES[D.v.hinge]; const c = p.o; mid = mul(h, dot(c, h)); }
    else { const e = m && m.edges.find((x) => x.stable === D.v.hinge); if (!e) return null; const s0 = arr(e.pts[0]), s1 = arr(e.pts[e.pts.length - 1]); h = unit(sub(s1, s0)); mid = mul(add(s0, s1), 0.5); }
    const nf = fr.n; const w0 = cross(nf, h);
    return { m: mid, nf, w0, A: D.v.angle * DEG };
  }
  const local = (e) => { const r = document.getElementById('gl').getBoundingClientRect(); return { x: e.clientX - r.left, y: e.clientY - r.top }; };
  function hitAt(e) {
    const m = local(e);
    for (const h of hits) {
      if (h.k === 'distance') { const dx = h.tip.x - h.a.x, dy = h.tip.y - h.a.y, L = dx * dx + dy * dy; let t = ((m.x - h.a.x) * dx + (m.y - h.a.y) * dy) / L; t = Math.max(0, Math.min(1, t)); if (Math.hypot(m.x - h.tip.x, m.y - h.tip.y) < 14 || Math.hypot(m.x - h.a.x - t * dx, m.y - h.a.y - t * dy) < 6) return h; }
      else if (Math.hypot(m.x - h.x, m.y - h.y) < h.r) return h;
    }
    return null;
  }
  function pointerDown(e) {
    const D = S().dialog; if (!D || !D.cp) return false;
    const h = hitAt(e); if (!h) return false;
    if (h.k === 'flip') { flip(); return true; }
    drag = { k: h.k, x: e.clientX, y: e.clientY, v0: D.v[h.k], h }; return true;
  }
  function pointerDrag(e) {
    if (!drag) return false; const D = S().dialog; if (!D || !D.cp) { drag = null; return false; }
    const h = drag.h; let v;
    if (drag.k === 'distance') { const dd = ((e.clientX - drag.x) * h.ux + (e.clientY - drag.y) * h.uy) / h.ppu; v = Math.round((drag.v0 + dd) * 2) / 2; v = Math.max(-1e6, Math.min(1e6, v)); }
    else if (drag.k === 'angle') { const dr = ((e.clientX - drag.x) * h.tx + (e.clientY - drag.y) * h.ty) / h.pxPerRad; v = Math.round(drag.v0 + dr / DEG); v = Math.max(-179, Math.min(179, v)); }
    else {
      // The pointer's nearest place along the path, as a proportion of its length on the screen, in hundredths.
      const m = local(e); let best = { d: Infinity, s: 0 }; let acc = 0; const segs = [];
      for (let i = 1; i < h.pts.length; i++) segs.push(Math.hypot(h.pts[i].x - h.pts[i - 1].x, h.pts[i].y - h.pts[i - 1].y));
      const total = segs.reduce((a, b) => a + b, 0) || 1;
      for (let i = 1; i < h.pts.length; i++) {
        const a = h.pts[i - 1], b = h.pts[i]; const dx = b.x - a.x, dy = b.y - a.y, L = dx * dx + dy * dy;
        let t = L ? ((m.x - a.x) * dx + (m.y - a.y) * dy) / L : 0; t = Math.max(0, Math.min(1, t));
        const dist = Math.hypot(m.x - a.x - t * dx, m.y - a.y - t * dy); if (dist < best.d) best = { d: dist, s: acc + t * segs[i - 1] };
        acc += segs[i - 1];
      }
      v = Math.round(best.s / total * 100) / 100;
    }
    if (v !== D.v[drag.k]) { D.t[drag.k] = String(v); input(drag.k, String(v)); }
    return true;
  }
  function pointerUp() { if (drag) { drag = null; VP.request(); } }
  const overHit = (e) => !!(S().dialog && S().dialog.cp && hitAt(e));

  // ───────── Panels: the browser's Construction folder and a plane's properties ─────────
  function browserRows(d, row) {
    const list = planes(d); const E = S().expanded;
    let body = row({ id: 'construction', depth: 1, caret: E.construction, icon: 'folder', name: 'Construction', meta: list.length ? '' : '0', eye: list.length ? list.some((f) => visible(f.id)) : null });
    if (!E.construction) return body;
    if (!list.length) return body + '<div class="tree-empty">None yet. CONSTRUCT › Offset Plane makes one.</div>';
    for (const f of list) {
      const h = d.health[f.id]; const P = d.cp[f.id];
      body += row({ id: 'cp-' + f.id, feature: f.id, depth: 2, icon: 'plane', name: f.name, meta: P ? M[P.method.type].label : '', eye: visible(f.id), hidden: !visible(f.id), selected: S().selFeature === f.id,
        err: h === 'error', mark: h === 'error' ? 'error' : h === 'blocked' ? 'warn' : d.outside[f.id] ? 'outside' : null, markTip: h === 'blocked' ? 'Not placed: what it is built on failed' : '', act: 'featureRow' });
    }
    return body;
  }
  function featureRows(d, f) {
    const P = d.cp[f.id]; if (!P) return '';
    const app = A(); const m = P.method; const icon = window.icon;
    const ref = (r) => `<span data-tip="${esc(r)}">${esc(labelOf(r))}</span>`;
    let rows = prop('Method', `<span style="display:inline-flex;align-items:center;gap:6px">${icon(M[m.type].icon)}${esc(M[m.type].label)}</span>`);
    if (m.type === 'offset') rows += prop('Plane', ref(m.from)) + prop('Distance', fmt(m.distance) + ' mm');
    if (m.type === 'angle') rows += prop('Line', ref(m.hinge)) + prop('Plane', ref(m.from)) + prop('Angle', fmt(m.angle) + '°');
    if (m.type === 'three_points') rows += prop('Points', m.points.map((r, i) => `${i + 1}. ${ref(r)}`).join(', '));
    if (m.type === 'normal_to_edge') rows += prop('Path', ref(m.edge)) + prop('Distance', fmt(m.at, 9) + ' · proportional');
    rows += prop('Flip Normal', P.reversed ? 'On' : 'Off');
    const p = d.built && d.built.cplanes && d.built.cplanes[f.id];
    // The `plane` read (decision 7): n and d, and the frame a sketch on it takes with no x given (F1, F2).
    rows += app.sectionHtml('Placed');
    if (p) rows += prop('Normal', `<span class="mono">${esc(vecText(p.n))}</span>`) + prop('Offset', fmt(p.d) + ' mm') + prop('Origin', `<span class="mono">${esc(vecText(p.o))}</span>`) + prop('Sketch x', `<span class="mono">${esc(p.token)} · ${esc(vecText(p.x))}</span>`);
    else rows += prop('Placed', '<span class="subdued">No: see the card above</span>');
    return rows;
  }

  // ───────── Uses: a sketch on a plane, and its frame ─────────
  function sketchFrame(d, ns) {
    if (!ns || !ns.on) return null;
    const p = d.built && d.built.cplanes && d.built.cplanes[ns.on]; if (!p) return null;
    return { o: p.o, U: p.x, V: p.y };
  }
  function sketchOn(id) {
    const app = A(); const d = app.doc(); const p = d.built && d.built.cplanes && d.built.cplanes[id];
    if (!p) { app.toast(`${app.featName(d, id)} isn't placed, so a sketch can't go on it: fix it first.`, 'warn', 'err'); return; }
    const n = d.features.filter((f) => f.type === 'sketch').length + 1;
    SK.enter({ plane: app.featName(d, id), frame: { o: p.o, U: p.x, V: p.y }, name: 'Sketch' + n, on: id });
  }

  // ───────── Prototype states ─────────
  const NAMES = {
    top: 'p0000001.pad.Face(G s0000001.na000003)', // the base's top, z = 5
    end: 'p0000001.pad.Face(G s0000001.na000002)', // the base's outer end, x = 60
    rampEdge: 'p0000001.pad.Edge(G s0000001.na000002, G s0000001.na000003)', // the base's outer top edge, (60, 0, 5) to (60, 40, 5)
    upright: 'p0000001.pad.Edge(Start, G s0000001.na000004)', // the upright's inner edge at the front, (5, 0, 10) to (5, 0, 50)
    front: 'p0000001.pad.Edge(Start, G s0000001.na000001)', // the base's bottom front edge, (0, 0, 0) to (60, 0, 0)
    v1: 'p0000001.pad.Vertex(Start, G s0000001.pa000003)', v2: 'p0000001.pad.Vertex(End, G s0000001.pa000003)', v3: 'p0000001.pad.Vertex(Start, G s0000001.pa000006)',
  };
  // The port note's three planes (section 7.1), on the bracket: 20 above XY; at 30° to the base's top about
  // its outer edge; square to the bottom front edge a quarter along it.
  function seed(d, which) {
    const all = {
      w0000001: { name: 'Lid plane', P: { method: { type: 'offset', from: 'xy', distance: 20 }, reversed: false } },
      w0000002: { name: 'Ramp plane', P: { method: { type: 'angle', from: NAMES.top, hinge: NAMES.rampEdge, angle: 30 }, reversed: false } },
      w0000003: { name: 'Section', P: { method: { type: 'normal_to_edge', edge: NAMES.front, at: 0.25 }, reversed: false } },
    };
    for (const id of which || Object.keys(all)) {
      const { name, P } = all[id];
      d.features.push({ id, type: 'plane', name, inputs: inputsOf(P) }); d.cp[id] = P;
    }
    A().evaluate(d); d.built = d.next; d.health = d.next.health; d.problems = d.next.problems; d.saved = A().snap(d);
    A().publish(d); A().render();
  }
  const go = (ms, fn) => setTimeout(fn, ms);
  const faceOf = (stable) => { const m = VP.model(); return m && m.faces.find((x) => x.stable === stable); };
  const edgeOf = (stable) => { const m = VP.model(); return m && m.edges.find((x) => x.stable === stable); };
  const vertOf = (stable) => { const m = VP.model(); return m && m.verts.find((x) => x.stable === stable); };
  function protoState(k, openBracket) {
    if (!/^12[a-k]?$/.test(k)) return false;
    if (k === '12') { openBracket(true); go(300, () => { const r = document.querySelector('[data-act="constructMenu"]').getBoundingClientRect(); window.PROTO.constructMenu(r); }); return true; }
    if (k === '12a') { openBracket(true); go(300, () => open('offset', null)); return true; }
    if (k === '12b') { openBracket(true); go(300, () => { open('offset', null); const f = faceOf(NAMES.top); pick({ kind: 'face', id: f.id, ref: f }); input('distance', '15'); }); return true; }
    if (k === '12c') {
      openBracket(true);
      go(300, () => { open('angle', null); const e = edgeOf(NAMES.rampEdge); pick({ kind: 'edge', id: e.id, ref: e }); const f = faceOf(NAMES.top); pick({ kind: 'face', id: f.id, ref: f }); input('angle', '30'); });
      return true;
    }
    if (k === '12d') {
      openBracket(true);
      go(300, () => { open('angle', null); const e = edgeOf(NAMES.upright); pick({ kind: 'edge', id: e.id, ref: e }); const f = faceOf(NAMES.top); pick({ kind: 'face', id: f.id, ref: f }); input('angle', '30'); });
      return true;
    }
    if (k === '12e') {
      openBracket(true);
      go(300, () => { open('three_points', null); for (const n of [NAMES.v1, NAMES.v2, NAMES.v3]) { const v = vertOf(n); pick({ kind: 'vertex', id: v.id, ref: v }); } });
      return true;
    }
    if (k === '12f') { openBracket(true); go(300, () => { open('normal_to_edge', null); const e = edgeOf(NAMES.front); pick({ kind: 'edge', id: e.id, ref: e }); input('at', '0.25'); }); return true; }
    if (k === '12g') {
      const d = openBracket(true); d.scenario = 'unstable'; A().evaluate(d); d.built = d.next; d.saved = A().snap(d); A().publish(d); A().render();
      go(300, () => { open('offset', null); go(300, () => { const f = faceOf(NAMES.end + '~2'); pick({ kind: 'face', id: f.id, ref: f }); }); });
      return true;
    }
    if (k === '12h') { const d = openBracket(true); S().expanded.construction = true; seed(d); go(300, () => { S().selFeature = 'w0000002'; A().syncHighlight(); A().render(); sync(); }); return true; }
    if (k === '12i') { const d = openBracket(true); seed(d); go(300, () => { window.PROTO.runCmd('createSketch'); S().pickPlane.hoverCp = 'w0000002'; sync(); A().render(); }); return true; }
    if (k === '12j') { const d = openBracket(true); seed(d); go(300, () => sketchOn('w0000002')); return true; }
    if (k === '12k') {
      const d = PAT.openPlate(true);
      d.features.push({ id: 'w0000001', type: 'plane', name: 'Plane1', inputs: [] }); d.cp.w0000001 = { method: { type: 'offset', from: 'yz', distance: -30 }, reversed: false };
      A().evaluate(d); d.built = d.next; d.health = d.next.health; d.problems = d.next.problems; d.saved = A().snap(d); A().publish(d); A().render();
      go(300, () => { PAT.open('mirror', null); PAT.pick({ feature: 'q0000002' }); PAT.pick({ cplane: 'w0000001' }); });
      return true;
    }
    return false;
  }

  window.PL = { METHODS, M, evaluate, refreshRefs, children, placed, sync, drawn, open, ok, input, dropMenu, flip, clearBox, pick, selected, renderDialog, overlay, pointerDown, pointerDrag, pointerUp, overHit,
    browserRows, featureRows, sketchFrame, sketchOn, protoState, isPlane: (d, id) => !!(d && d.features.find((f) => f.id === id && f.type === 'plane')), setMenu(fn) { MENU = fn; } };
})();
