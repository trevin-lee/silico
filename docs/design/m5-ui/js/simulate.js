/* The Simulation workspace: studies of the part in the canvas (docs/study/simulation-ux.md, whose
   U1 to U14 this draws; SIMULATION.md says which is where). It loads last and hooks on from here:
   it wraps the viewport's hooks and the dialogs' OK and Cancel, and app.js asks it for its toolbar,
   browser rows, right pane, canvas chrome, and status through one line each (`window.SIM`).
   A study's inputs live in the document (d.p.sim), so Undo, Cancel, and Save treat them as they
   treat every other edit. Meshes and results don't: they are kept beside it by the key of
   everything that made them, as Silico's rebuild cache keeps solids. */
(function () {
  const A = window.APP, S = A.S, F = window.SimField, T = THREE, esc = A.esc;
  const $ = (s) => document.querySelector(s);
  const doc = A.doc, fmt = A.fmt;
  const V3 = (x, y, z) => new T.Vector3(x, y, z);
  const still = window.matchMedia('(prefers-reduced-motion: reduce)').matches;

  Object.assign(ICONS, {
    simStudy: '<path d="M3 16.5h14M4.5 16.5V8.5M4.5 9.5c5 0 8.5 1 12 3.8"/><path d="M15 3v6M13 7l2 2.2L17 7"/>',
    simMaterial: '<path d="M10 2.5l6.5 3.7v7.6L10 17.5l-6.5-3.7V6.2z"/><path d="M4.5 9.5l5-5M4.2 13.5l8.6-8.6M7 15.3l8.8-8.8M10.5 16.5l5.7-5.7" opacity=".6"/>',
    simFixture: '<path d="M10 4l4.5 7.5h-9z" fill="currentColor" fill-opacity=".3"/><path d="M3 11.5h14M5 15l2-3.5M9 15l2-3.5M13 15l2-3.5"/>',
    simSlider: '<path d="M10 3.5l4 6.5H6z" fill="currentColor" fill-opacity=".3"/><circle cx="7.5" cy="12.3" r="1.6"/><circle cx="12.5" cy="12.3" r="1.6"/><path d="M3 15.5h14"/>',
    simForce: '<path d="M10 2.5v9.5M6.8 9l3.2 3.4L13.2 9"/><path d="M3 15.5h14" /><path d="M3 15.5l3-1.5h11l-3 1.5" opacity=".5"/>',
    simPressure: '<path d="M4 3.5h12M4.5 3.5v7M8.2 3.5v7M11.8 3.5v7M15.5 3.5v7"/><path d="M3.2 9l1.3 1.7L5.8 9M6.9 9l1.3 1.7L9.5 9M10.5 9l1.3 1.7L13.1 9M14.2 9l1.3 1.7L16.8 9"/><path d="M3 14.5h14"/>',
    simGravity: '<circle cx="10" cy="5.5" r="3"/><path d="M10 10.5v6.5M7.5 14.6L10 17l2.5-2.4"/>',
    simMesh: '<path d="M3 5l7-2.5L17 5v9.5l-7 3-7-3z"/><path d="M3 5l7 4.5L17 5M10 9.5v8M3 14.5l7-5 7 5M3 9.8l7-.3 7 .3" opacity=".7"/>',
    simRun: '<path d="M6 3.5l10 6.5-10 6.5z" fill="currentColor" fill-opacity=".35"/>',
    simPause: '<path d="M7 4.5v11M13 4.5v11" stroke-width="2.6"/>',
    simStress: '<path d="M3 13.5c4 0 5-7 7-7s3 7 7 7"/><path d="M3 16.5h14" opacity=".5"/><circle cx="10" cy="6.5" r="1.5" fill="currentColor"/>',
    simMove: '<path d="M3 6h14" stroke-dasharray="2 1.8" opacity=".6"/><path d="M3 6c6 0 10 2 13.5 8.5"/><path d="M16.8 8.5v3" /><path d="M15.5 10.3l1.3 1.5 1.3-1.5" opacity=".8"/>',
    simFactor: '<path d="M3 15a7 7 0 0 1 14 0"/><path d="M10 15l3.5-5.5"/><path d="M3 15h1.5M15.5 15H17M10 8v1.5"/>',
    simOutline: '<path d="M4 7l6-3.5L16 7v7l-6 3.5L4 14z" stroke-dasharray="2.2 1.8"/>',
    simBands: '<rect x="6" y="2.5" width="8" height="15" rx="1"/><path d="M6 6.2h8M6 10h8M6 13.8h8"/>',
    simHigh: '<path d="M3.5 16.5l4-7 3 3.5 6-9"/><path d="M13 4h3.5v3.5"/>',
    simLow: '<path d="M3.5 4l4 7 3-3.5 6 9"/><path d="M13 16.5h3.5V13"/>',
    simLink: '<path d="M3 4.5h9v6H3z"/><path d="M8 10.5h9v6H8z"/><path d="M8 10.5h4" stroke-width="2.6"/>',
    simBolt: '<path d="M6 3.5h8v3H6zM6 14h8v2.5H6z" fill="currentColor" fill-opacity=".3"/><path d="M8.5 6.5V14M11.5 6.5V14"/><path d="M2.5 6.5h15M2.5 10.2h6M11.5 10.2h6M2.5 14h15" opacity=".6"/>',
    simProbe: '<path d="M10 17.5v-6"/><circle cx="10" cy="7.5" r="4"/><circle cx="10" cy="7.5" r="1.2" fill="currentColor"/>',
    simGlyphs: '<path d="M6 3v7M4 8l2 2.2L8 8"/><path d="M14 7l3 5h-6z"/><path d="M10 12h8M3 15h14"/>',
  });

  // ───────── Materials: typical handbook values, each to be checked against the supplier's ─────────
  const MATERIALS = [
    { id: 'al6061', name: 'Aluminium 6061-T6', group: 'Aluminium', E: 68900, nu: 0.33, rho: 2700, sy: 275, su: 310 },
    { id: 'al5052', name: 'Aluminium 5052-H32', group: 'Aluminium', E: 70300, nu: 0.33, rho: 2680, sy: 193, su: 228 },
    { id: 'al7075', name: 'Aluminium 7075-T6', group: 'Aluminium', E: 71700, nu: 0.33, rho: 2810, sy: 503, su: 572 },
    { id: 'a36', name: 'Steel A36', group: 'Steel', E: 200000, nu: 0.26, rho: 7850, sy: 250, su: 400 },
    { id: 'ss304', name: 'Stainless steel 304', group: 'Steel', E: 193000, nu: 0.29, rho: 8000, sy: 215, su: 505 },
    { id: 'ti64', name: 'Titanium Ti-6Al-4V', group: 'Titanium', E: 113800, nu: 0.342, rho: 4430, sy: 880, su: 950 },
    { id: 'pla', name: 'PLA, printed', group: 'Plastic', E: 3500, nu: 0.36, rho: 1240, sy: null, su: null, note: 'A printed part is weaker between layers, so no one yield strength fits it.' },
  ];
  const matById = (id) => MATERIALS.find((m) => m.id === id);

  // ───────── What the workspace shows. A view, as the camera is: never in the document. ─────────
  const V = { ws: 'design', tab: 'setup', show: 'stress', bands: false, outline: true, high: true, low: false, glyphs: true, mesh: false, scale: 'auto', range: 'result', target: null, playing: false, phase: 1, hover: null, probes: [], free: null, flash: -1e9, sight: null, later: false };
  const RUNS = new Map(); // a study's results, the last that were current at the end, each under the key of everything that made it
  const FAILS = new Map();
  let job = null;

  const on = () => V.ws === 'sim' && S.view === 'doc' && !!doc() && !S.sketch && !S.pickPlane;
  const ours = () => !!(S.dialog && S.dialog.sim);
  const sim = (d) => d.p.sim || null;
  const studies = (d) => (d && d.p.sim ? d.p.sim.studies : []);
  const active = (d) => { const s = d && sim(d); return s ? s.studies.find((x) => x.id === s.active) || s.studies[0] || null : null; };
  const slot = (d, st) => d.uid + '/' + st.id;

  // ───────── The body, from the model the app has built ─────────
  let modelMemo = { k: null, g: null };
  function bodyOf(gp) { if (!gp) return null; const k = JSON.stringify(gp); if (modelMemo.k !== k) modelMemo = { k, g: Geo.buildBracket(gp) }; return modelMemo.g; }
  const geoNow = (d) => (d.built && d.built.geoParams) || null;
  const body = (d) => bodyOf(geoNow(d));
  const faceOf = (g, stable) => (g ? g.faces.find((f) => f.stable === stable) : null);
  // The centre of mass, from the body's own triangles.
  function massCentre(g) {
    if (g.com) return g.com; const c = V3(0, 0, 0); let v = 0;
    for (const f of g.faces) {
      const { position: p, normal: m } = f.geom.attributes, ix = f.geom.index, hole = f.radius === F.HOLE; const P = (i, k) => { const q = ix ? ix.getX(i) : i; return V3(k.getX(q), k.getY(q), k.getZ(q)); };
      for (let i = 0; i < (ix ? ix.count : p.count); i += 3) { const a = P(i, p), b = P(i + 1, p), q = P(i + 2, p); const out = f.kind === 'plane' ? V3(...f.normal) : P(i, m).multiplyScalar(hole ? -1 : 1); const w = Math.abs(a.dot(b.clone().cross(q))) * Math.sign(a.dot(out)); v += w; c.addScaledVector(a.add(b).add(q), w / 4); }
    }
    return (g.com = c.divideScalar(v));
  }
  const centre = (g) => V3(g.bbox[0] / 2, g.bbox[1] / 2, g.bbox[2] / 2);
  function lostWhy(d, stable) { const m = stable.split('.')[0]; const f = d.features.find((x) => x.id === m); if (!f) return 'the feature that made it is gone'; const h = d.health[m]; return h === 'suppressed' ? f.name + ' is suppressed' : h === 'healthy' ? f.name + ' no longer makes it' : f.name + " doesn't build"; }

  // ───────── Loads as vectors ─────────
  const AXES = { x: [1, 0, 0], y: [0, 1, 0], z: [0, 0, 1] };
  function faceNormal(f) { return f.kind === 'plane' ? V3(...f.normal) : null; }
  // One load's force on each face, and their sum, in N.
  function loadParts(d, ld, g) {
    const m = d.p.sim.mat; const out = [];
    if (ld.kind === 'gravity') { const w = m && m.rho ? g.volume * 1e-9 * m.rho * ld.size : 0; const dir = V3(...AXES[ld.dir]).multiplyScalar(ld.flip ? 1 : -1); return { parts: [], sum: dir.multiplyScalar(w), weight: w }; }
    const fs = ld.faces.map((s) => faceOf(g, s)).filter(Boolean); const area = fs.reduce((a, f) => a + f.area, 0);
    for (const f of fs) {
      const size = ld.kind === 'pressure' ? ld.size * f.area : ld.per === 'total' ? ld.size * f.area / area : ld.size;
      const n = faceNormal(f); let v;
      if (ld.kind === 'pressure' || ld.dir === 'normal') v = n ? n.clone().multiplyScalar(ld.flip ? size : -size) : V3(0, 0, 0);
      else v = V3(...AXES[ld.dir]).multiplyScalar(ld.flip ? -size : size);
      out.push({ f, v, size });
    }
    return { parts: out, sum: out.reduce((a, p) => a.add(p.v), V3(0, 0, 0)), area };
  }
  const N = (v) => (Math.abs(v) >= 100 ? fmt(v, 0) : Math.abs(v) >= 10 ? fmt(v, 1) : fmt(v, 2)) + ' N';
  function wayOf(v) { const L = v.length(); if (L < 1e-6) return ''; for (const [k, a] of Object.entries(AXES)) { const c = v.dot(V3(...a)) / L; if (Math.abs(c) > 0.9999) return k === 'z' ? (c < 0 ? 'down (−Z)' : 'up (+Z)') : 'along ' + (c < 0 ? '−' : '+') + k.toUpperCase(); } return 'at an angle'; }
  const totalLoad = (d, st, g) => st.loads.reduce((a, l) => a.add(loadParts(d, l, g).sum), V3(0, 0, 0));

  // ───────── What still moves: the six motions of one body against what holds it ─────────
  const MOTIONS = [['Slides along X', 't', 0], ['Slides along Y', 't', 1], ['Slides along Z', 't', 2], ['Turns about X', 'r', 0], ['Turns about Y', 'r', 1], ['Turns about Z', 'r', 2]];
  function freeMotions(st, g) {
    const rows = []; const c = centre(g);
    for (const fx of st.fixtures) for (const s of fx.faces) {
      const f = faceOf(g, s); if (!f) continue; const p = f.geom.attributes.position; const step = Math.max(1, Math.floor(p.count / 12));
      for (let i = 0; i < p.count; i += step) { const r = V3(p.getX(i), p.getY(i), p.getZ(i)).sub(c); if (fx.kind === 'fixed') for (const a of Object.values(AXES)) rows.push([V3(...a), r]); else { const nn = faceNormal(f); if (nn) rows.push([nn, r]); } }
    }
    return MOTIONS.filter(([, kind, i]) => { const a = V3(...Object.values(AXES)[i]); return rows.every(([n, r]) => Math.abs((kind === 't' ? a : a.clone().cross(r)).dot(n)) < 1e-6); }).map(([label, kind, axis]) => ({ label, kind, axis }));
  }

  // ───────── The check: always on, each row with what opens its fix (U4) ─────────
  const AUTO = 3;
  const sizeOf = (st) => (st.mesh.auto ? AUTO : st.mesh.size);
  function check(d, st) {
    const g = body(d), m = d.p.sim.mat; const R = []; const add = (id, state, text, sub, btn) => R.push({ id, state, text, sub, btn });
    if (!g) { add('body', 'stop', 'There is no solid body to study', 'The part has an error, or nothing makes a solid yet', { label: "What's wrong", act: 'whats' }); return R; }
    if (!m) add('material', 'stop', 'Body1 has no material', 'A study needs its elastic modulus', { label: 'Choose…', act: 'dlg', v: 'material' });
    else if (!(m.E > 0)) add('material', 'stop', `${m.name} has no elastic modulus`, 'Nothing can be worked out without it', { label: 'Edit…', act: 'dlg', v: 'material' });
    else if (!(m.nu >= 0 && m.nu < 0.5)) add('material', 'stop', `Poisson's ratio of ${m.nu} is out of range`, 'It must be 0 or more, and less than 0.5', { label: 'Edit…', act: 'dlg', v: 'material' });
    else if (!(m.sy > 0)) add('material', 'warn', `${m.name} has no yield strength`, 'The study runs, but gives no safety factor', { label: 'Edit…', act: 'dlg', v: 'material' });
    else add('material', 'ok', m.name, "Body1's material", null);
    const lost = [].concat(...st.fixtures.map((x) => x.faces.filter((s) => !faceOf(g, s)).map((s) => ({ x, s, w: 'fixture' }))), ...st.loads.map((x) => (x.faces || []).filter((s) => !faceOf(g, s)).map((s) => ({ x, s, w: x.kind }))));
    for (const x of new Set(lost.map((l) => l.x))) { const names = lost.filter((l) => l.x === x).map((l) => l.s); add('lost-' + x.id, 'stop', `${x.name} lost ${names.length === 1 ? 'a face' : names.length + ' faces'}`, lostWhy(d, names[0]), { label: 'Edit…', act: 'edit', v: x.id }); Object.assign(R[R.length - 1], { code: 'reference_broken', names }); }
    const free = freeMotions(st, g);
    if (!st.fixtures.length) add('held', 'stop', 'Nothing holds Body1', 'It would drift off at the first push', { label: 'Add a fixture…', act: 'dlg', v: 'fixture' });
    else if (lost.some((l) => l.w === 'fixture')) free.length = 0;
    else if (free.length) add('held', 'stop', `Body1 can still move ${free.length === 1 ? 'one way' : free.length + ' ways'}`, null, { label: 'Add a fixture…', act: 'dlg', v: 'fixture' });
    else add('held', 'ok', st.fixtures.length === 1 ? `${st.fixtures[0].name} holds Body1 still` : `${st.fixtures.length} fixtures hold Body1 still`, null, null);
    R.free = free;
    const pushes = st.loads.filter((l) => l.kind !== 'gravity' ? l.size !== 0 && l.faces.length : true); const sum = totalLoad(d, st, g);
    if (!pushes.length) add('loads', 'stop', 'Nothing pushes on Body1', 'With no load there is nothing to work out', { label: 'Add a force…', act: 'dlg', v: 'force' });
    else if (st.loads.some((l) => l.kind === 'gravity') && !(m && m.rho > 0)) add('loads', 'stop', 'Gravity needs a density', m ? `${m.name} has none` : 'Body1 has no material', { label: 'Choose…', act: 'dlg', v: 'material' });
    else if (sum.length() < 1e-6 && !lost.length) add('loads', 'warn', 'The loads cancel out', 'They sum to 0 N. The part can still bend between them, and still pull on what holds it', { label: 'Edit…', act: 'edit', v: pushes[0].id });
    else if (!lost.some((l) => l.w !== 'fixture')) add('loads', 'ok', pushes.length === 1 ? pushes[0].name : pushes.length + ' loads', `${N(sum.length())} in all, ${wayOf(sum)}`, null);
    if (!g.hasFillet && geoNow(d)) add('sharp', 'warn', 'The inside corner is sharp', 'The stress there keeps rising as the mesh gets finer, so its number means little', { label: 'Show', act: 'sharp' });
    const have = meshed(d, st), f = failOf(d, st); const n = F.counts(g.volume, sizeOf(st));
    add('mesh', have ? 'ok' : 'todo', have ? `Meshed at ${fmt(sizeOf(st))} mm` : f && f.kind === 'mesh' ? 'Not meshed' : 'Not meshed yet', have ? `${fmt(n.elements, 0)} elements` : f && f.kind === 'mesh' ? 'The last try failed' : 'Run makes the mesh first', null);
    return R;
  }
  const stops = (R) => R.filter((r) => r.state === 'stop').length;
  const warns = (R) => R.filter((r) => r.state === 'warn').length;

  // ───────── Keys: results are current while everything that made them is as it was (U5) ─────────
  const MESHED = new Set(), TOO_BIG = 12; // element sizes the sample's holes can't take, mm
  const meshed = (d, st) => MESHED.has(meshKey(d, st)) || (st === active(d) && mode(d) === 'mesh'); // showing a mesh makes it
  const meshKey = (d, st) => JSON.stringify([geoNow(d), sizeOf(st)]);
  function runKey(d, st) { const m = d.p.sim.mat; return JSON.stringify([geoNow(d), sizeOf(st), m && [m.E, m.nu, m.rho, m.sy], st.fixtures.map((f) => [f.kind, f.faces]), st.loads.map((l) => [l.kind, l.faces, l.size, l.dir, l.flip, l.per])]); }
  function lastRun(d, st) { const L = RUNS.get(slot(d, st)); if (!L || !L.length) return null; const k = runKey(d, st), i = L.findIndex((r) => r.key === k); if (i >= 0) L.push(...L.splice(i, 1)); return L[L.length - 1]; }
  const isStale = (d, st, run) => !!run && run.key !== runKey(d, st);
  const loadWords = (l) => (l.kind === 'pressure' ? fmt(l.size, 4) + ' MPa' : l.kind === 'gravity' ? fmt(l.size, 3) + ' m/s²' : fmt(l.size) + ' N');
  // What changed since a run, in words.
  function changes(d, st, run) {
    const out = [], a = run.inputs, b = { geo: geoNow(d), mat: d.p.sim.mat, st }; const say = (what, from, to) => out.push({ what, text: from == null ? to : `${from} → ${to}` });
    const ga = a.geo || {}, gb = b.geo || {}; const mm = (v) => fmt(v) + ' mm';
    if (ga.D !== gb.D) say('Legs', mm(ga.D), mm(gb.D));
    if (ga.W !== gb.W || ga.H !== gb.H || ga.tb !== gb.tb || ga.tu !== gb.tu) say('Bracket profile', null, 'its sketch changed');
    if (ga.r !== gb.r) say('Inside corner', ga.r ? mm(ga.r) : 'none', gb.r ? mm(gb.r) : 'none');
    if (ga.baseHoles !== gb.baseHoles) say('Base holes', null, gb.baseHoles ? 'back' : 'gone'); if (ga.uprightHoles !== gb.uprightHoles) say('Upright holes', null, gb.uprightHoles ? 'back' : 'gone');
    if ((a.mat && a.mat.name) !== (b.mat && b.mat.name)) say('Material', a.mat ? a.mat.name : 'none', b.mat ? b.mat.name : 'none'); else if (JSON.stringify(a.mat) !== JSON.stringify(b.mat)) say('Material', null, 'its values changed');
    for (const key of ['fixtures', 'loads']) {
      for (const x of st[key]) { const o = a.st[key].find((y) => y.id === x.id); if (!o) say(x.name, null, 'added'); else if (o.size !== x.size) say(x.name, loadWords(o), loadWords(x)); else if (JSON.stringify([o.kind, o.faces, o.dir, o.flip, o.per]) !== JSON.stringify([x.kind, x.faces, x.dir, x.flip, x.per])) say(x.name, null, 'changed'); }
      for (const o of a.st[key]) if (!st[key].some((x) => x.id === o.id)) say(o.name, null, 'removed');
    }
    const ha = a.st.mesh.auto ? AUTO : a.st.mesh.size, hb = sizeOf(st); if (ha !== hb) say('Mesh', mm(ha), mm(hb));
    return out;
  }

  // ───────── Edits: a study's are document edits, one undo step each ─────────
  function change(fn, label) {
    const d = doc(); const before = A.snap(d); fn(d.p.sim, d); if (A.snap(d) === before) return;
    if (!ours()) { d.undo.push({ s: before, rev: d.rev, label, sim: true }); d.redo = []; }
    d.rev++; d.modelRev = d.rev; A.render();
  }
  function ensure(d) { if (!d.p.sim) d.p.sim = { mat: null, studies: [], active: null, seq: 1 }; return d.p.sim; }
  function newId(s, p) { return p + String(s.seq++).padStart(7, '0'); }
  function nextName(list, base) { let n = 1; while (list.some((x) => x.name === base + ' ' + n)) n++; return base + ' ' + n; }
  function find(d, id) { const st = active(d); if (!st) return null; const f = st.fixtures.find((x) => x.id === id); if (f) return { list: st.fixtures, x: f, type: 'fixture' }; const l = st.loads.find((x) => x.id === id); return l ? { list: st.loads, x: l, type: l.kind } : null; }

  // ───────── Dialogs: docked at the right, as Pad's is; live, OK keeps, Cancel takes back ─────────
  const TITLES = { study: 'New Study', material: 'Material', fixture: 'Fixture', force: 'Force', pressure: 'Pressure', gravity: 'Gravity', mesh: 'Mesh' };
  const DICON = { study: 'simStudy', material: 'simMaterial', fixture: 'simFixture', force: 'simForce', pressure: 'simPressure', gravity: 'simGravity', mesh: 'simMesh' };
  function openDialog(type, id) {
    const d = doc(); if (!d) return; if (S.dialog) A.cancelDialog();
    const st = active(d); if (type !== 'study' && type !== 'material' && !st) { A.toast('Make a study first.'); return; }
    const D = { sim: true, type, id: id || null, meshWas: V.mesh, openSnap: A.snap(d), openRev: d.rev, undos: d.undo.length, text: {}, bad: {}, isNew: !id };
    const picked = S.sel.filter((s) => s.kind === 'face').map((s) => { const f = (body(d) || { faces: [] }).faces.find((x) => x.id === s.id); return f && f.stable; }).filter(Boolean);
    if (type === 'study') { ensure(d); D.name = nextName(studies(d), 'Static'); D.copy = ''; }
    if (type === 'material') { ensure(d); D.mat = d.p.sim.mat ? { ...d.p.sim.mat } : null; }
    if (type === 'mesh') { D.text.size = String(sizeOf(st)); }
    if (['fixture', 'force', 'pressure', 'gravity'].includes(type)) {
      const s = d.p.sim; const list = type === 'fixture' ? st.fixtures : st.loads;
      if (!id) {
        if (type === 'gravity') { const g = st.loads.find((l) => l.kind === 'gravity'); if (g) { openDialog('gravity', g.id); return; } }
        const x = type === 'fixture' ? { id: newId(s, 'fx'), name: nextName(list, 'Fixed'), kind: 'fixed', faces: picked }
          : type === 'force' ? { id: newId(s, 'ld'), kind: 'force', name: nextName(list, 'Force'), faces: picked, size: 500, dir: 'normal', flip: false, per: 'item' }
            : type === 'pressure' ? { id: newId(s, 'ld'), kind: 'pressure', name: nextName(list, 'Pressure'), faces: picked, size: 0.2, dir: 'normal', flip: false, per: 'item' }
              : { id: newId(s, 'ld'), kind: 'gravity', name: 'Gravity', faces: [], size: 9.807, dir: 'z', flip: false };
        list.push(x); D.id = x.id;
      }
      const x = find(d, D.id).x; D.name = x.name; if (x.size != null) D.text.size = String(x.size);
    }
    V.tab = 'setup'; V.mesh = type === 'mesh' ? V.mesh : false; S.dialog = D; S.selRow = S.selFeature = null; S.sel = []; S.hover = null; showFaces(d); A.render();
    const inp = document.querySelector('#right [data-key="sim-size"]'); if (inp && type !== 'mesh') { inp.focus(); inp.select(); }
  }
  // The faces the open dialog (or the selected row) holds, lit in the canvas as a selection is.
  function showFaces(d) {
    let faces = []; const g = body(d);
    if (ours()) { const x = S.dialog.id && find(d, S.dialog.id); faces = x ? x.x.faces : []; }
    else if (S.selRow && S.selRow.startsWith('sim-it-')) { const x = find(d, S.selRow.slice(7)); faces = x ? x.x.faces : []; }
    else return;
    const list = faces.map((s) => faceOf(g, s)).filter(Boolean).map((f) => ({ kind: 'face', id: f.id }));
    if (ours()) S.sel = []; VP.setHighlight({ sel: list, hover: S.hover, maker: null });
  }
  // The document without its studies: when that's changed, the features rebuild.
  const part = (s) => { const o = JSON.parse(s); delete o.p.sim; return JSON.stringify(o); };
  const settle = (d, before) => { if (part(before) !== part(A.snap(d))) A.startRebuild(d); else d.modelRev = d.rev; };
  function okDialog() {
    const D = S.dialog, d = doc(); if (Object.values(D.bad).some(Boolean) || blocked(d, D)) return;
    let label = '';
    if (D.type === 'study') {
      const s = ensure(d); const src = D.copy && s.studies.find((x) => x.id === D.copy); const st = src ? JSON.parse(JSON.stringify(src)) : { fixtures: [], loads: [], mesh: { auto: true, size: AUTO } };
      st.id = newId(s, 'st'); st.name = (D.name || '').trim() || nextName(s.studies, 'Static'); st.kind = 'static'; s.studies.push(st); s.active = st.id; label = 'New study ' + st.name; S.expanded['sim-st-' + st.id] = true;
    } else if (D.type === 'material') { d.p.sim.mat = D.mat; label = "Body1's material: " + D.mat.name; } else if (D.type === 'mesh') label = 'Mesh size';
    else { const x = find(d, D.id).x; if (D.name.trim()) x.name = D.name.trim(); label = (D.isNew ? 'Add ' : 'Edit ') + x.name; }
    S.dialog = null; d.undo.length = Math.min(d.undo.length, D.undos); if (A.snap(d) !== D.openSnap) { d.undo.push({ s: D.openSnap, rev: D.openRev, label, sim: true }); d.redo = []; d.rev++; d.modelRev = d.rev; }
    VP.setHighlight({ sel: [], hover: null }); A.render(); A.toast(`${label}. ${A.KEYNAME.Mod}Z undoes it as one step.`, 'check');
  }
  function cancelDialog() { const D = S.dialog, d = doc(); S.dialog = null; if (D.type === 'mesh') V.mesh = D.meshWas; d.undo.length = Math.min(d.undo.length, D.undos); const was = A.snap(d); if (was !== D.openSnap) { A.restore(d, D.openSnap); d.rev++; settle(d, was); } VP.setHighlight({ sel: [], hover: null }); A.render(); }
  // Why OK is off, or null.
  function blocked(d, D) {
    if (D.type === 'material') return D.mat ? null : 'Pick a material.';
    if (['fixture', 'force', 'pressure'].includes(D.type)) { const x = find(d, D.id); if (!x || !x.x.faces.length) return 'Click a face in the canvas to fill the Faces box.'; if (x.x.faces.some((s) => !faceOf(body(d), s))) return 'Take out the missing face, or bring it back.'; const round = x.x.kind === 'slider' && x.x.faces.map((s) => faceOf(body(d), s)).find((f) => f.kind !== 'plane'); if (round) return `A slider needs a flat face. Take ${round.id} out, or choose Fixed.`; }
    return null;
  }
  const ok0 = A.okDialog, cancel0 = A.cancelDialog; A.okDialog = () => (ours() ? okDialog() : ok0()); A.cancelDialog = () => (ours() ? cancelDialog() : cancel0());
  // Undoing a study's edit rebuilds no feature.
  const undo0 = A.undo, redo0 = A.redo;
  const step = (from, to, word) => { const d = doc(), was = A.snap(d); const u = d[from].pop(); d[to].push({ s: was, rev: d.rev, label: u.label, sim: true }); A.restore(d, u.s); d.rev++; settle(d, was); if (S.selRow && S.selRow.startsWith('sim-')) S.selRow = S.selFeature = null; A.render(); A.toast(word + ': ' + u.label); };
  A.undo = () => { const d = doc(); const u = d && d.undo[d.undo.length - 1]; if (ours()) cancelDialog(); else if (!S.dialog && u && u.sim) step('undo', 'redo', 'Undid'); else undo0(); };
  A.redo = () => { const d = doc(); const u = d && d.redo[d.redo.length - 1]; if (!S.dialog && u && u.sim) step('redo', 'undo', 'Redid'); else redo0(); };

  function num(text, what, unit, o = {}) {
    const s = text.trim(); if (!/^[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?$/.test(s)) return { err: `"${s}" isn't a number. Type a plain number${unit ? ' in ' + unit : ''}, like ${o.like || '500'}.` };
    const v = Number(s); if (o.min != null && !(v > o.min)) return { err: `${what} must be more than ${o.min}${unit ? ' ' + unit : ''}.` }; if (o.max != null && v > o.max) return { err: `${what} must be at most ${fmt(o.max)} ${unit}.` }; return { v };
  }
  function input(key, value) {
    const D = S.dialog, d = doc(); if (!D) return; const it = D.id && find(d, D.id);
    if (key === 'name') D.name = value;
    else if (key === 'matq') D.q = value;
    else if (key === 'size') {
      D.text.size = value;
      const r = D.type === 'mesh' ? num(value, 'The element size', 'mm', { min: 0, max: 100, like: '3' }) : D.type === 'force' ? num(value, 'The force', 'N', { min: 0, max: 1e9, like: '500' }) : D.type === 'pressure' ? num(value, 'The pressure', 'MPa', { min: 0, max: 1e6, like: '0.2' }) : num(value, "Gravity's size", 'm/s²', { min: 0, max: 1e6, like: '9.807' });
      D.bad.size = r.err || null; if (!r.err) { if (D.type === 'mesh') { const st = active(d); st.mesh = { auto: false, size: r.v }; } else it.x.size = r.v; }
    } else if (key.startsWith('m-')) {
      const k = key.slice(2); D.text[k] = value; const m = D.mat; const LIM = { E: ['The elastic modulus', 'MPa'], nu: ["Poisson's ratio", ''], rho: ['The density', 'kg/m³'], sy: ['The yield strength', 'MPa'] }[k];
      if (!value.trim()) { m[k] = null; D.bad[k] = null; } else { const r = num(value, LIM[0], LIM[1], { min: k === 'nu' ? null : 0, like: { E: '68900', nu: '0.33', rho: '2700', sy: '275' }[k] }); D.bad[k] = r.err || (k === 'nu' && !(r.v >= 0 && r.v < 0.5) ? "Poisson's ratio must be 0 or more, and less than 0.5." : null); if (!r.err) m[k] = r.v; }
    }
    A.render();
  }

  // ───────── Running: mesh, solve, read back, in the background; the last results stay until it ends ─────────
  const PH = [['mesh', 'Make the mesh', 1000], ['solve', 'Solve', 1700], ['read', 'Read the results', 450]];
  function run() {
    const d = doc(), st = active(d); if (!st) { openDialog('study'); return; } if (job) { A.toast(job.name + ' is still running.'); return; }
    if (S.dialog) { A.toast('Finish or cancel the dialog first.'); return; }
    const R = check(d, st); if (stops(R)) { S.selRow = S.selFeature = null; S.sel = []; VP.setHighlight({ sel: [] }); V.tab = 'setup'; V.flash = performance.now(); A.render(); A.toast(`${st.name} can't run yet: ${R.find((r) => r.state === 'stop').text}.`, 'error', 'err'); return; }
    FAILS.delete(slot(d, st)); const fresh = MESHED.has(meshKey(d, st));
    job = Object.assign(begin(d, st), { at: fresh ? 1 : 0, skipped: fresh });
    job.fail = job.h >= TOO_BIG ? 'mesh' : job.n.gb > 24 ? 'solver' : null; job.slow = S.slow ? 4 : job.fail === 'solver' ? 1.6 : 1;
    V.tab = V.tab === 'results' && lastRun(d, st) ? 'results' : 'setup'; S.selRow = S.selFeature = null; S.sel = []; VP.setHighlight({ sel: [] }); V.mesh = false; tick(); A.render();
  }
  let timer = 0, phaseT0 = 0;
  function tick() {
    clearTimeout(timer); phaseT0 = performance.now();
    const go = () => {
      if (!job) return; if (!S.docs.includes(job.d) || !studies(job.d).some((q) => q.id === job.sid)) { job = null; A.render(); return; } const [id, , ms] = PH[job.at]; // its study is gone, and the run with it
      const el = performance.now() - phaseT0; job.t = Math.min(1, el / (ms * job.slow));
      if (job.fail === 'mesh' && id === 'mesh' && job.t > 0.65) { failed('mesh'); return; } if (job.fail === 'solver' && id === 'solve' && job.t > 0.3) { failed('solver'); return; }
      if (job.t >= 1) { job.took[id] = el / 1000; if (id === 'mesh') MESHED.add(job.mk); job.at++; job.t = 0; if (job.at >= PH.length) { finish(); return; } phaseT0 = performance.now(); }
      progress(); timer = setTimeout(go, 60);
    };
    timer = setTimeout(go, 30);
  }
  function progress() { if (!job) return; if (doc() === job.d && on() && !S.dialog && !S.sel.length && !S.selRow) A.renderRight(); A.renderStatus(); }
  function begin(d, st) {
    const h = sizeOf(st), g = body(d);
    return { d, sid: st.id, name: st.name, t: 0, t0: performance.now(), took: {}, h, n: F.counts(g.volume, h), key: runKey(d, st), mk: meshKey(d, st), inputs: { geo: { ...geoNow(d) }, mat: { ...d.p.sim.mat }, st: JSON.parse(JSON.stringify(st)) }, volume: g.volume, sum: totalLoad(d, st, g), gross: st.loads.reduce((a, l) => { const q = loadParts(d, l, g); return a + (l.kind === 'gravity' ? q.weight : q.parts.reduce((b, x) => b + x.size, 0)); }, 0), parts: st.loads.map((l) => ({ name: l.name, v: loadParts(d, l, g).sum })) };
  }
  // The prototype's states that open on results have them at once.
  function runNow(d) { const j = begin(d, active(d)); j.t0 -= 3150; MESHED.add(j.mk); keep(j); }
  function keep(j) {
    const s = F.sample(j.inputs.geo, j.inputs.mat.E, j.h); const asDrawn = drawnCase(j), f = asDrawn && j.sum.length() > 1e-6 ? j.sum.length() : j.gross, Fz = j.sum.z > 1e-6 ? -f : f;
    const run = { key: j.key, inputs: j.inputs, h: j.h, n: j.n, seconds: (performance.now() - j.t0) / 1000, force: Fz, s, max: s.top.s * f, min: s.low.s * f, far: s.far.u * f, sy: j.inputs.mat.sy, parts: j.parts, sum: j.sum, geom: null };
    run.factor = run.sy ? run.sy / run.max : null; run.where = where(run); run.asDrawn = asDrawn;
    const k = j.d.uid + '/' + j.sid; const L = (RUNS.get(k) || []).filter((r) => r.key !== run.key); L.push(run); RUNS.set(k, L.slice(-6)); return run;
  }
  function finish() {
    const j = job; job = null; const run = keep(j);
    const here = doc() === j.d && on(); const mine2 = here && (active(j.d) || {}).id === j.sid, free = mine2 && !S.dialog && !S.menu && !S.modal && !S.sel.length && !S.selRow;
    if (free) { V.tab = 'results'; S.sel = []; S.selRow = S.selFeature = null; V.show = V.show || 'stress'; V.probes = []; }
    A.render(); A.toast(`${j.name} is done in ${fmt(run.seconds, 1)} s.${free ? '' : !here ? ' Its results are in the Simulation workspace.' : mine2 ? ' Its results are in the Results tab.' : ' Click its row in the browser to open it.'}`, 'check');
  }
  // Whether the study is the one case the sample numbers were worked for: held by its back, pushed straight up or down on its base.
  function drawnCase(j) { const g = bodyOf(j.inputs.geo), st = j.inputs.st, is = (s, id) => { const f = faceOf(g, s); return !!f && f.id === id; }; return st.fixtures.every((x) => x.kind === 'fixed' && x.faces.every((s) => is(s, 'Face8'))) && st.loads.every((l) => l.kind === 'gravity' || l.faces.every((s) => is(s, 'Face5'))) && Math.hypot(j.sum.x, j.sum.y) < 1e-6 * f1(j.sum); }
  const f1 = (v) => v.length() || 1;
  function where(run) { const p = run.s.top.p, r = run.inputs.geo.r, geo = run.inputs.geo; if (!(r > 0) && Math.abs(p.x - geo.tu) < 0.6 && Math.abs(p.z - geo.tb) < 0.6) return { words: 'at a sharp corner', doubt: 'corner' }; const g = bodyOf(geo), held = run.inputs.st.fixtures.some((x) => x.faces.some((s) => { const f = faceOf(g, s); return f && new T.Box3().setFromBufferAttribute(f.geom.attributes.position).distanceToPoint(p) < 0.6; })); if (held) return { words: 'at a fixture', doubt: 'fixture' }; return { words: run.s.top.face === 'Face9' ? 'at Inside corner' : 'on ' + run.s.top.face, doubt: null }; }
  function failed(kind) { const j = job; job = null; const k = j.d.uid + '/' + j.sid; FAILS.set(k, { kind, key: j.key, h: j.h, n: j.n, seconds: (performance.now() - j.t0) / 1000 }); V.tab = 'setup'; A.render(); A.toast(`${j.name} stopped: ${kind === 'mesh' ? "the mesh couldn't be made" : 'the solver ran out of memory'}.`, 'error', 'err'); }
  function cancelQuiet() { clearTimeout(timer); job = null; }
  function cancelRun() { if (!job) return; const n = job.name, [, w] = PH[job.at]; clearTimeout(timer); job = null; A.render(); A.toast(`${n} cancelled during "${w}". Nothing in the document changed.`); }
  const failOf = (d, st) => { const f = FAILS.get(slot(d, st)); return f && f.key === runKey(d, st) ? f : null; };

  // ───────── Numbers in words ─────────
  const sig = (v) => { const a = Math.abs(v); return a === 0 ? '0' : a >= 1000 ? fmt(v, 0) : a >= 100 ? fmt(v, 0) : a >= 10 ? fmt(v, 1) : a >= 1 ? fmt(v, 2) : fmt(v, 3); };
  const MPa = (v) => sig(v) + ' MPa';
  const factorWords = (f) => (f == null ? '–' : f >= 1000 ? 'above 1,000' : f >= 10 ? fmt(Math.floor(f), 0) : f >= 2 ? (Math.floor(f * 10 + 1e-9) / 10).toFixed(1) : (Math.floor(f * 100 + 1e-9) / 100).toFixed(2)); // rounded down, so it's never overstated
  const RES = {
    stress: { name: 'Stress', long: 'von Mises stress', unit: 'MPa', icon: 'simStress', key: (r) => MPa(r.max), end: 'highest' },
    move: { name: 'Displacement', long: 'Displacement', unit: 'mm', icon: 'simMove', key: (r) => sig(r.far) + ' mm', end: 'largest' },
    factor: { name: 'Safety factor', long: 'Safety factor', unit: '', icon: 'simFactor', key: (r) => (r.factor ? factorWords(r.factor) : 'no yield strength'), end: 'smallest' },
  };
  // The browser's rows give a glance, not a reading: whole MPa, hundredths of a millimetre.
  const glance = (r, k) => (k === 'stress' ? (r.max >= 10 ? fmt(r.max, 0) + ' MPa' : MPa(r.max)) : k === 'move' ? (r.far >= 0.005 ? fmt(r.far, 2) + ' mm' : '< 0.01 mm') : r.factor ? factorWords(r.factor) : 'none');
  const TOP = 10; // a factor of 10 and more is one end of its scale
  function shown(d, st) { const r = lastRun(d, st); return r && V.show === 'factor' && !r.factor ? 'stress' : V.show; }
  function span(run, what) {
    if (what === 'move') return { lo: 0, hi: run.far, at: (v) => v / (run.far || 1) };
    if (what === 'factor') { const lo = Math.min(run.factor, TOP * 0.95); return { lo, hi: TOP, at: (v) => 1 - Math.log(Math.max(lo, Math.min(TOP, v)) / lo) / Math.log(TOP / lo) }; }
    const hi = V.range === 'yield' && run.sy ? run.sy : run.max; return { lo: 0, hi, at: (v) => v / (hi || 1) };
  }
  const autoScale = (run) => (0.1 * Math.max(run.inputs.geo.W, run.inputs.geo.H, run.inputs.geo.D)) / (run.far || 1);
  const scaleOf = (run) => (V.scale === 'auto' ? autoScale(run) : V.scale);
  const times = (s) => (s >= 100 ? fmt(Number(s.toPrecision(2)), 0) : s >= 10 ? fmt(s, 0) : fmt(s, 1));
  const scaleWords = (run) => { const s = scaleOf(run); return s === 0 ? 'Shape shown unmoved' : Math.abs(s - 1) < 1e-9 ? 'Movement shown at its true size' : s < 1 ? `Movement shown at ${fmt(s, 2)} of its true size` : `Movement shown ${times(s)} times larger`; };

  // ───────── The canvas: the coloured skin, its edges, the mesh, and what's at fault ─────────
  const G = new T.Group(); VP.addGroup(G); let drawn = { k: null }, mine = false;
  const surfVS = `attribute float aS; varying float vS; varying vec3 vN; varying vec3 vP;
    void main(){ vS = aS; vN = normalize(normalMatrix*normal); vec4 mv = modelViewMatrix*vec4(position,1.0); vP = mv.xyz; gl_Position = projectionMatrix*mv; }`;
  // The value is carried to each pixel and coloured there, so a colour is always one the scale has.
  // The light is held to a twelfth: a face turned away reads at most a tenth of the scale low.
  const surfFS = `uniform vec3 uRamp[9]; uniform float uLo, uHi, uBands, uHatch, uOld, uK, uPx; uniform int uMode; varying float vS; varying vec3 vN; varying vec3 vP;
    vec3 ramp(float t){ float x = clamp(t,0.,1.)*8.; vec3 c = uRamp[0]; for(int i=0;i<8;i++){ c = mix(c, uRamp[i+1], clamp(x-float(i),0.,1.)); } return c; }
    void main(){
      float v = vS; float t; bool hatch = false;
      if (uMode == 2) { float f = uK/max(v, 1e-6); t = 1. - log(clamp(f,uLo,uHi)/uLo)/log(uHi/uLo); hatch = uHatch > 0. && f < uHatch; }
      else { t = (v-uLo)/max(uHi-uLo,1e-9); hatch = uHatch > 0. && v > uHatch; }
      if (uBands > 0.) t = (min(floor(clamp(t,0.,1.)*uBands), uBands-1.) + .5)/uBands;
      vec3 c = ramp(t);
      vec3 n = normalize(vN); vec3 e = isOrthographic ? vec3(0.,0.,1.) : normalize(-vP); if (dot(n,e) < 0.) n = -n;
      float s = clamp(0.2 + clamp(dot(normalize(vec3(1.,2.,3.)),n),0.,1.) + 0.5*clamp(dot(normalize(vec3(-1.,-3.,-5.)),n),0.,1.), 0., 1.);
      c *= mix(0.92, 1.0, s);
      if (hatch) { float d = mod(gl_FragCoord.x + gl_FragCoord.y, 8.*uPx); if (d < 2.6*uPx) c = vec3(0.05); }
      if (uOld > 0.) { float g = dot(c, vec3(.2126,.7152,.0722)); c = mix(c, vec3(g), 0.62*uOld)*(1.-0.30*uOld); }
      gl_FragColor = vec4(c, 1.);
    }`;
  const greyFS = `uniform vec3 uColor; uniform float uA, uH; varying float vS; varying vec3 vN; varying vec3 vP;
    void main(){ vec3 n = normalize(vN); vec3 e = isOrthographic ? vec3(0.,0.,1.) : normalize(-vP); if (dot(n,e) < 0.) n = -n;
      float s = clamp(0.2 + clamp(dot(normalize(vec3(1.,2.,3.)),n),0.,1.) + 0.5*clamp(dot(normalize(vec3(-1.,-3.,-5.)),n),0.,1.), 0., 1.); vec3 c = uColor*s; if (uH > 0. && mod(gl_FragCoord.x + gl_FragCoord.y, 8.*uH) < 2.6*uH) c = vec3(0.05); gl_FragColor = vec4(c, uA); }`;
  function drawResults(run) {
    const s = run.s; const g = new T.BufferGeometry(); const P = new Float32Array(s.pos); g.setAttribute('position', new T.BufferAttribute(P, 3)); g.setAttribute('normal', new T.BufferAttribute(s.nor, 3)); g.setAttribute('aS', new T.BufferAttribute(new Float32Array(s.stress.length), 1));
    const m = new T.ShaderMaterial({ vertexShader: surfVS, fragmentShader: surfFS, side: T.DoubleSide, transparent: true, polygonOffset: true, polygonOffsetFactor: 1, polygonOffsetUnits: 1, uniforms: { uRamp: { value: F.RAMP.map((c) => new T.Color(c)) }, uLo: { value: 0 }, uHi: { value: 1 }, uBands: { value: 0 }, uHatch: { value: 0 }, uOld: { value: 0 }, uK: { value: 0 }, uMode: { value: 0 }, uPx: { value: Math.min(devicePixelRatio || 1, 2) } } });
    const skin = new T.Mesh(g, m); skin.frustumCulled = false; skin.renderOrder = 1.5; const wire = new T.Group(), lines = new T.Group(), ghost = new T.Group(); G.add(skin, wire, lines, ghost);
    const b = Geo.buildBracket(run.inputs.geo); const edges = b.edges.map((e) => { const out = []; for (let i = 0; i < e.pts.length - 1; i++) { const n = Math.max(1, Math.ceil(e.pts[i].distanceTo(e.pts[i + 1]) / 2.5)); for (let k = 0; k < n; k++) out.push(e.pts[i].clone().lerp(e.pts[i + 1], k / n)); } out.push(e.pts[e.pts.length - 1].clone()); return { pts: out, u: out.map((p) => s.field.move(p)) }; });
    drawn = { kind: 'results', run, skin, wire, lines, ghost, edges, P, meshOn: false };
  }
  function wires(faces, move, scale) { const pts = []; const seen = new Set(); for (const f of faces) for (const t of f.tris) for (let i = 0; i < 3; i++) { const a = t[i], b = t[(i + 1) % 3]; const k = f.id + (a < b ? a + '_' + b : b + '_' + a); if (seen.has(k)) continue; seen.add(k); for (const q of [a, b]) { const p = f.map(...f.pts[q]); if (move) p.addScaledVector(move(p), scale); pts.push(p.x, p.y, p.z); } } const g = new T.BufferGeometry(); g.setAttribute('position', new T.Float32BufferAttribute(pts, 3)); return g; }
  // The part as it was, drawn only where it moved: elsewhere the two outlines would fight over the same pixels.
  function outline(D, k) { D.ghost.clear(); for (const e of D.edges) { let part = []; const put = () => { if (part.length > 1) { const l = VP.lineMesh(part, '#cfd3da', 1, 0.42); l.renderOrder = 2; D.ghost.add(l); } part = []; }; e.pts.forEach((p, i) => { if (e.u[i].length() * Math.abs(k) > 0.25) part.push(p); else put(); }); put(); } }
  // Where everything goes for the scale and the moment of the animation.
  function pose() {
    const D = drawn; if (D.kind !== 'results') return; const run = D.run, k = scaleOf(run) * run.force * V.phase, s = run.s;
    if (D.k !== k) { D.k = k; for (let i = 0; i < D.P.length; i++) D.P[i] = s.pos[i] + s.move[i] * k; D.skin.geometry.attributes.position.needsUpdate = true; D.skin.geometry.computeBoundingSphere(); D.lines.clear(); for (const e of D.edges) { const l = VP.lineMesh(e.pts.map((p, i) => p.clone().addScaledVector(e.u[i], k)), '#101010', 1.4, 1); l.renderOrder = 2; D.lines.add(l); } outline(D, k); D.wk = null; }
    D.ghost.visible = V.outline && Math.abs(k) > 0;
    if (V.mesh && D.wk !== k) { D.wk = k; D.wire.clear(); const w = new T.LineSegments(wires(s.skin.faces, s.field.move, k), new T.LineBasicMaterial({ color: '#101010', transparent: true, opacity: 0.45 })); w.renderOrder = 1.6; D.wire.add(w); } D.wire.visible = V.mesh;
  }
  function paint(d, st) {
    const D = drawn, run = D.run, what = shown(d, st), sp = span(run, what), u = D.skin.material.uniforms, a = D.skin.geometry.attributes.aS; const f = Math.abs(run.force);
    if (D.what !== what) { D.what = what; const s = run.s; for (let i = 0; i < a.count; i++) a.array[i] = what === 'move' ? Math.hypot(s.move[3 * i], s.move[3 * i + 1], s.move[3 * i + 2]) * f : s.stress[i] * f; a.needsUpdate = true; }
    u.uMode.value = what === 'factor' ? 2 : 0; u.uLo.value = sp.lo; u.uHi.value = sp.hi; u.uK.value = run.sy || 0; u.uBands.value = V.bands ? 8 : 0; u.uOld.value = isStale(d, st, run) ? 1 : 0;
    u.uHatch.value = what === 'stress' && run.sy ? run.sy : what === 'factor' && V.target ? V.target : 0;
  }
  function drawMesh(geo, h) {
    const sk = F.skin(geo, h); const pos = [], nor = []; for (const f of sk.faces) for (const t of f.tris) { const [a, b, c] = t.map((i) => f.map(...f.pts[i])); const n = b.clone().sub(a).cross(c.clone().sub(a)).normalize(); for (const p of [a, b, c]) { pos.push(p.x, p.y, p.z); nor.push(n.x, n.y, n.z); } }
    const g = new T.BufferGeometry(); g.setAttribute('position', new T.Float32BufferAttribute(pos, 3)); g.setAttribute('normal', new T.Float32BufferAttribute(nor, 3)); g.setAttribute('aS', new T.Float32BufferAttribute(new Float32Array(pos.length / 3), 1));
    G.add(new T.Mesh(g, new T.ShaderMaterial({ vertexShader: surfVS, fragmentShader: greyFS, side: T.DoubleSide, polygonOffset: true, polygonOffsetFactor: 1, polygonOffsetUnits: 1, uniforms: { uColor: { value: new T.Color('#b9c0ca') }, uA: { value: 1 }, uH: { value: 0 } } })), new T.LineSegments(wires(sk.faces), new T.LineBasicMaterial({ color: '#3a4048' })));
    for (const e of Geo.buildBracket(geo).edges) { const l = VP.lineMesh(e.pts, '#101010', 1.4, 1); l.renderOrder = 2; G.add(l); }
    drawn = { kind: 'mesh' };
  }
  const tooTight = (g) => g.faces.filter((x) => x.kind === 'cylinder' && x.radius === F.HOLE);
  function tint(faces, colour, a) { for (const f of faces) { const g = f.geom.clone(); g.setAttribute('aS', new T.Float32BufferAttribute(new Float32Array(g.attributes.position.count), 1)); const m = new T.Mesh(g, new T.ShaderMaterial({ vertexShader: surfVS, fragmentShader: greyFS, side: T.DoubleSide, transparent: true, uniforms: { uColor: { value: new T.Color(colour) }, uA: { value: a }, uH: { value: Math.min(devicePixelRatio || 1, 2) } }, polygonOffset: true, polygonOffsetFactor: 0, polygonOffsetUnits: -1 })); m.renderOrder = 2; G.add(m); } drawn = { kind: 'fault', faces }; }
  // A free motion, shown moving: the body's outline slides or turns along it and comes back.
  function drawGhost(d, mo) { const g = body(d); const c = centre(g); const w = new T.Group(); w.position.copy(c); for (const e of g.edges) { const l = VP.lineMesh(e.pts.map((p) => p.clone().sub(c)), '#ffffff', 1.5, 0.85); l.renderOrder = 5; l.material.depthTest = false; w.add(l); } G.add(w); drawn = { kind: 'ghost', w, c, mo }; swing(); }
  function swing() { const { w, c, mo } = drawn; const k = still ? 1 : Math.sin((performance.now() - (V.free ? V.free.t0 : 0)) / 520); w.position.copy(c); w.rotation.set(0, 0, 0); if (mo.kind === 't') w.position.setComponent(mo.axis, c.getComponent(mo.axis) + 7 * k); else w.rotation[['x', 'y', 'z'][mo.axis]] = 0.16 * k; }

  function mode(d) {
    if (!on() || (S.dialog && !ours())) return 'off'; const st = active(d); if (!st) return 'setup';
    if (V.tab === 'results' && lastRun(d, st) && !ours()) return 'results'; return V.mesh && sizeOf(st) < TOO_BIG ? 'mesh' : 'setup';
  }
  function sync() {
    const d = doc(), md = d ? mode(d) : 'off'; const st = d && active(d); let k = md;
    if (md === 'results') { k += lastRun(d, st).key; } else if (md === 'mesh') k += meshKey(d, st);
    const g = md === 'setup' && st ? body(d) : null; const R = md !== 'off' && st ? check(d, st) : null;
    const f = md === 'setup' && st ? failOf(d, st) : null; const free = R && R.free ? R.free : [];
    if (md === 'setup' && f) k += 'fail' + f.kind; else if (md === 'setup' && g && st.fixtures.length && free.length && !ours()) { if (!V.free || !free.some((m) => m.label === V.free.label)) V.free = { ...free[0], t0: performance.now() }; k += 'free' + V.free.label + geoKey(d); } else if (md === 'setup') V.free = null;
    if (drawn.key !== k) {
      G.clear(); drawn = { kind: null }; if (md === 'results') drawResults(lastRun(d, st)); else if (md === 'mesh') { MESHED.add(meshKey(d, st)); drawMesh(geoNow(d), Math.max(1, sizeOf(st))); } else if (f && f.kind === 'mesh') tint(tooTight(g), '#ff3865', 1); else if (V.free && k.includes('free')) drawGhost(d, V.free);
      drawn.key = k;
    }
    if (md === 'results') { pose(); paint(d, st); } const came = md === 'results' && lastMode !== 'results'; lastMode = md;
    const hide = md === 'results' || md === 'mesh'; if (hide !== mine || hide) { VP.setBodyVisible(S.vis.body && !hide); mine = hide; } VP.setAxesUnder(hide); G.visible = S.vis.body; if (d && on()) showFaces(d); VP.request(); loop(); if (came) clearOfLegend();
  }
  const geoKey = (d) => JSON.stringify(geoNow(d));
  let looping = false, lastMode = 'off';
  function loop() {
    const run = () => (drawn.kind === 'ghost' && !still) || (V.playing && drawn.kind === 'results'); if (looping || !run()) return; looping = true;
    const go = () => { if (!run()) { looping = false; return; } if (drawn.kind === 'ghost') swing(); else { V.phase = Math.sin((performance.now() - V.playT0) / 620); pose(); } VP.request(); requestAnimationFrame(go); }; requestAnimationFrame(go);
  }
  // A fit leaves the legend's side of the canvas free, and opening the results fits again only where the legend would lie on the part.
  const fit0 = VP.fitBox, turn0 = VP.animateTo; const legendW = () => (on() && doc() && ['results', 'mesh'].includes(mode(doc())) ? (VP.size().w < 700 ? 148 : 212) + 20 : 0);
  VP.fitBox = (box, view) => {
    const L = legendW(); if (!L) { fit0(box, view); return; } const size0 = VP.size, S0 = size0(); let to = null; VP.size = () => ({ w: S0.w - L, h: S0.h }); VP.animateTo = (t) => { to = t; }; fit0(box, view); VP.size = size0; VP.animateTo = turn0;
    const right = V3(Math.cos(to.az), Math.sin(to.az), 0); to.target = to.target.clone().addScaledVector(right, (L / 2) * to.height / S0.h); turn0(to);
  };
  function clearOfLegend() {
    const w = VP.size().w, L = legendW(); if (!L) return; if (VP.debug().anim) { setTimeout(clearOfLegend, 120); return; } const b = VP.modelBox(); let far = 0; for (const x of [b.min.x, b.max.x]) for (const y of [b.min.y, b.max.y]) for (const z of [b.min.z, b.max.z]) far = Math.max(far, VP.project(V3(x, y, z)).x); if (far > w - L + 4) VP.fit();
  }
  const box0 = VP.modelBox; VP.modelBox = () => (mine && doc() && S.vis.body ? new T.Box3(V3(0, 0, 0), V3(...((bodyOf((drawn.run && drawn.run.inputs.geo) || geoNow(doc())) || { bbox: [60, 40, 50] }).bbox))) : box0());

  // ───────── Glyphs, labels, and probes over the canvas. Kind is told by shape; colour stays state's. ─────────
  let tags = [];
  const HALO = 'stroke="#0d0d0d" stroke-width="4.5" stroke-linejoin="round" stroke-linecap="round" fill="none"';
  function anchors(f) {
    const out = []; const p = f.geom.attributes.position;
    if (f.kind === 'plane') {
      const fr = f.frame; let u0 = 1e9, v0 = 1e9, u1 = -1e9, v1 = -1e9; const Q = []; for (let i = 0; i < p.count; i++) { const q = V3(p.getX(i), p.getY(i), p.getZ(i)).sub(fr.o); const a = q.dot(fr.U), b = q.dot(fr.V); Q.push([a, b]); u0 = Math.min(u0, a); u1 = Math.max(u1, a); v0 = Math.min(v0, b); v1 = Math.max(v1, b); }
      const ix = f.geom.index; const hit = (a, b) => { for (let i = 0; i < ix.count; i += 3) { const [A0, B0, C0] = [0, 1, 2].map((k) => Q[ix.getX(i + k)]); const s1 = (B0[0] - A0[0]) * (b - A0[1]) - (B0[1] - A0[1]) * (a - A0[0]), s2 = (C0[0] - B0[0]) * (b - B0[1]) - (C0[1] - B0[1]) * (a - B0[0]), s3 = (A0[0] - C0[0]) * (b - C0[1]) - (A0[1] - C0[1]) * (a - C0[0]); if ((s1 >= 0 && s2 >= 0 && s3 >= 0) || (s1 <= 0 && s2 <= 0 && s3 <= 0)) return true; } return false; };
      const nu = Math.max(1, Math.min(4, Math.round((u1 - u0) / 13))), nv = Math.max(1, Math.min(4, Math.round((v1 - v0) / 13)));
      for (let i = 0; i < nu; i++) for (let j = 0; j < nv; j++) { const a = u0 + (i + 0.5) * (u1 - u0) / nu, b = v0 + (j + 0.5) * (v1 - v0) / nv; if (hit(a, b)) out.push({ p: fr.o.clone().addScaledVector(fr.U, a).addScaledVector(fr.V, b), n: V3(...f.normal) }); }
    } else { const nn = f.geom.attributes.normal; for (let i = 0; i < p.count; i += Math.max(1, Math.floor(p.count / 5))) out.push({ p: V3(p.getX(i), p.getY(i), p.getZ(i)), n: V3(nn.getX(i), nn.getY(i), nn.getZ(i)).multiplyScalar(f.radius === F.HOLE ? -1 : 1) }); }
    return out;
  }
  const clear = (g, from, dir) => { if (!g.pickers) g.pickers = g.faces.map((f) => new T.Mesh(f.geom, new T.MeshBasicMaterial({ side: T.DoubleSide }))); return !new T.Raycaster(from, dir.clone(), 0.02, 500).intersectObjects(g.pickers, false).length; };
  // Whether a face's symbol at a point is in view: a face seen edge-on is, unless something stands before it.
  function sees(g, p, n) { const dir = VP.camBasis().dir, k = n.dot(dir); return k > -0.03 && clear(g, p.clone().addScaledVector(n, k < 0.03 ? 0.4 : 0.05), dir); }
  const behind = (g, p) => { const { dir, up, right } = VP.camBasis(), at = p.clone().addScaledVector(dir, 0.4); return [[up, 0], [up, 0.3], [up, -0.3], [right, 0.3], [right, -0.3]].every(([v, k]) => !clear(g, at.clone().addScaledVector(v, k), dir)); }; // a point on the outline is in view
  function arrow(tip, way, len, o) {
    const a = VP.project(tip), b = VP.project(tip.clone().addScaledVector(way, -10)); const px = Math.hypot(a.x - b.x, a.y - b.y); const full = 10 * VP.pxPerUnit(), dim = o.back ? 0.3 : 1; if (px < full * 0.12) return `<g opacity="${dim}"><circle cx="${a.x}" cy="${a.y}" r="6" fill="#0d0d0d" stroke="#fff" stroke-width="1.6"/>${way.dot(VP.camBasis().dir) > 0 ? `<circle cx="${a.x}" cy="${a.y}" r="2.2" fill="#fff"/>` : `<path d="M${a.x - 3} ${a.y - 3}l6 6m0-6l-6 6" stroke="#fff" stroke-width="1.6"/>`}</g>`; // end-on: a dot comes toward you, a cross goes away
    const L = len * Math.max(0.35, px / full), ux = (a.x - b.x) / px, uy = (a.y - b.y) / px; const x1 = a.x - ux * L, y1 = a.y - uy * L, hx = a.x - ux * 9, hy = a.y - uy * 9; const head = `M${a.x} ${a.y}L${hx - uy * 4.6} ${hy + ux * 4.6}L${hx + uy * 4.6} ${hy - ux * 4.6}Z`;
    return `<g opacity="${dim}"><path d="M${x1} ${y1}L${hx} ${hy}${head}" ${HALO}/><path d="M${x1} ${y1}L${hx} ${hy}" stroke="#fff" stroke-width="2.2" stroke-linecap="round"/><path d="${head}" fill="#fff"/></g>`;
  }
  // What holds a face: a cone with its point on it, on a bar where it's fixed, on wheels where it slides. Hollow behind the part.
  function hold(p, n, kind, o) {
    const a = VP.project(p), b = VP.project(p.clone().addScaledVector(n, 10)); let dx = b.x - a.x, dy = b.y - a.y; const L = Math.hypot(dx, dy); if (L < 10 * VP.pxPerUnit() * 0.12) { dx = 0; dy = 1; } else { dx /= L; dy /= L; }
    const q = (f, s) => `${(a.x + dx * f - dy * s).toFixed(1)} ${(a.y + dy * f + dx * s).toFixed(1)}`; const cone = `M${q(0, 0)}L${q(9.5, -5.5)}L${q(9.5, 5.5)}Z`, bar = kind === 'slider' ? `M${q(15.5, -7.5)}L${q(15.5, 7.5)}` : `M${q(12, -7.5)}L${q(12, 7.5)}`;
    const wheels = kind === 'slider' ? [-3.2, 3.2].map((w) => { const [x, y] = q(12, w).split(' '); return [x, y]; }) : []; const dots = (r, more) => wheels.map(([x, y]) => `<circle cx="${x}" cy="${y}" r="${r}" ${more}/>`).join('');
    if (o.back) return `<g opacity=".62"><path d="${cone}${bar}" stroke="#0d0d0d" stroke-width="3" fill="none" stroke-linejoin="round" opacity=".55"/>${dots(1.7, 'fill="none" stroke="#fff"')}<path d="${cone}${bar}" stroke="#fff" stroke-width="1.1" fill="none" stroke-linejoin="round"/></g>`;
    return `<g><path d="${cone}${bar}" stroke="#0d0d0d" stroke-width="4.5" fill="none" stroke-linejoin="round" stroke-linecap="round"/>${dots(3.4, 'fill="#0d0d0d"')}<path d="${cone}" fill="#fff"/><path d="${bar}" stroke="#fff" stroke-width="2.4" stroke-linecap="round"/>${dots(1.9, 'fill="#fff"')}</g>`;
  }
  const pen = document.createElement('canvas').getContext('2d');
  const wide = (t, px) => { pen.font = `${px}px "Inter Silico", Inter`; return pen.measureText(t).width; };
  const boxOf = (text) => { const lines = [].concat(text); return { w: Math.ceil(Math.max(...lines.map((t, i) => wide(t, i ? 10.5 : 11.5)))) + 15, h: 6 + lines.length * 15 }; };
  // A label's place: inside the canvas, and clear of the ones already put down.
  let placed = [];
  function place(x, y, w, h) { const S0 = VP.size(); const X = Math.max(6, Math.min(S0.w - w - 6, x)); let Y = Math.max(6, Math.min(S0.h - h - 6, y)); const hit = (yy) => placed.find((r) => X < r.x + r.w + 4 && X + w + 4 > r.x && yy < r.y + r.h + 4 && yy + h + 4 > r.y); for (let k = 0, r; k < 6 && (r = hit(Y)); k++) Y = r.y - h - 5; Y = Math.max(6, Y); placed.push({ x: X, y: Y, w, h }); return { X, Y }; }
  // A label with, given the point it's about, a line to it.
  function tag(x, y, text, o = {}) {
    const lines = [].concat(text), { w, h } = boxOf(lines), { X, Y } = o.free ? { X: Math.max(6, Math.min(VP.size().w - w - 6, x)), Y: y } : place(x, y, w, h); if (o.id) tags.push({ id: o.id, x: X, y: Y, w, h });
    return (o.at ? leader(o.at, X, Y, w, h, o.back) : '') + `<rect x="${X}" y="${Y}" width="${w}" height="${h}" rx="4" fill="#212121" stroke="${o.stroke || '#525151'}"/>` + lines.map((t, i) => `<text x="${X + 7}" y="${Y + 14.5 + i * 15}" fill="${i ? (t === BEHIND ? '#bfbfbf' : o.sub || '#bfbfbf') : '#fff'}" font-size="${i ? 10.5 : 11.5}" font-family="Inter Silico, Inter">${esc(t)}</text>`).join('');
  }
  const BEHIND = 'Behind the part';
  // The spot a label is about: hollow, on a dashed line, when the part stands before it.
  const spot = (q, r, back) => (back ? `<circle cx="${q.x}" cy="${q.y}" r="${r}" fill="none" stroke="#0d0d0d" stroke-width="4"/><circle cx="${q.x}" cy="${q.y}" r="${r}" fill="none" stroke="#fff" stroke-width="1.5"/>` : `<circle cx="${q.x}" cy="${q.y}" r="${r}" fill="#fff" stroke="#0d0d0d" stroke-width="1.5"/>`);
  function leader(p, tx, ty, w, h, back) { const x = Math.max(tx, Math.min(tx + w, p.x)), y = p.y < ty ? ty : p.y > ty + h ? ty + h : ty + h / 2; return `<path d="M${p.x} ${p.y}L${x} ${y}" stroke="#0d0d0d" stroke-width="3.5"/><path d="M${p.x} ${p.y}L${x} ${y}" stroke="#fff" stroke-width="1.2" ${back ? 'stroke-dasharray="3 3"' : ''}/>`; }
  function overlay() {
    const d = doc(); tags = []; placed = []; if (!d || !on() || !S.vis.body) return ''; const st = active(d); if (!st) return ''; const md = mode(d); if (md === 'off') return ''; const run = md === 'results' ? lastRun(d, st) : null; const src = run ? run.inputs.st : st; const g = run ? bodyOf(run.inputs.geo) : body(d); if (!g) return ''; let s = '';
    const k = run ? drawn.k || 0 : 0; const at = (p) => (run ? p.clone().addScaledVector(run.s.field.move(p), k) : p); const hot = ours() ? S.dialog.id : S.selRow && S.selRow.startsWith('sim-it-') ? S.selRow.slice(7) : null;
    if (V.glyphs && md !== 'mesh') {
      const put = (x, draw, word, up) => {
        let best = null, back = '', front = '';
        for (const fs of x.faces) { const f = faceOf(g, fs); if (!f) continue; for (const a of anchors(f)) { const v = sees(g, a.p, a.n); const t = draw(at(a.p), a.n, { back: !v }, f); if (v) front += t; else back += t; const q = VP.project(at(a.p)); const score = (v ? 0 : 1e4) + (up ? q.y : q.x); if (!best || score < best.score) best = { score, q }; } }
        s += `<g opacity="${dim(x.id)}">${back}${front}</g>`; if (!best || run) return; const { w } = boxOf(word), o = { id: x.id, stroke: hot === x.id ? '#4676ff' : null }; names.push(() => (up ? tag(best.q.x - w / 2, best.q.y - 74, word, { ...o, at: { x: best.q.x, y: best.q.y - 36 } }) : tag(best.q.x - w - 34, best.q.y - 11, word, { ...o, at: { x: best.q.x - 10, y: best.q.y } })));
      };
      const names = []; const dim = (id) => (hot && hot !== id && ours() ? 0.35 : 1); // while one is edited, the rest step back
      for (const fx of src.fixtures) put(fx, (p, n, o) => hold(p, n, fx.kind, o), fx.name, false);
      for (const l of src.loads) {
        if (l.kind === 'gravity') { const m = massCentre(g), c = VP.project(at(m)); const w = V3(...AXES[l.dir]).multiplyScalar(l.flip ? 1 : -1); s += `<g opacity="${dim(l.id)}">` + arrow(at(m).clone().addScaledVector(w, 70 / VP.pxPerUnit()), w, 64, {}) + arrow(at(m).clone().addScaledVector(w, 59 / VP.pxPerUnit()), w, 10, {}) + `<circle cx="${c.x}" cy="${c.y}" r="5" fill="#0d0d0d" stroke="#fff" stroke-width="1.5"/><path d="M${c.x} ${c.y}v-5a5 5 0 0 1 5 5zM${c.x} ${c.y}v5a5 5 0 0 1-5-5z" fill="#fff"/></g>`; if (!run) names.push(() => tag(c.x - 26 - boxOf('Gravity').w, c.y - 34, 'Gravity', { id: l.id, stroke: hot === l.id ? '#4676ff' : null, at: { x: c.x - 5, y: c.y - 3 } })); continue; }
        const parts = loadParts(d, l, g).parts; const word = l.name + ' · ' + loadWords(l);
        put(l, (p, n, o, f) => { const pt = parts.find((q) => q.f === f); const way = l.kind === 'pressure' || l.dir === 'normal' ? n.clone().multiplyScalar(l.flip ? 1 : -1) : pt ? pt.v.clone().normalize() : n.clone().negate(); const pull = way.dot(n) > 0.5; return arrow(pull ? p.clone().addScaledVector(way, 30 / VP.pxPerUnit()) : p, way, l.kind === 'pressure' ? 20 : 34, o); }, word, true);
      }
      s += names.map((f) => f()).join('');
    }
    if (drawn.kind === 'fault') drawn.faces.forEach((f, i) => { const b = new T.Box3().setFromBufferAttribute(f.geom.attributes.position), m = b.getCenter(V3(0, 0, 0)); m.addScaledVector(V3(...f.axis), (f.axis[2] ? b.max.z - b.min.z : b.max.x - b.min.x) / 2); const q = VP.project(m), up = f.axis[2]; s += tag(i % 2 ? q.x + 22 : q.x - 22 - boxOf(f.id).w, q.y + (up ? 14 : -40), f.id, { stroke: '#ff3865', at: q }) + spot(q, 3, behind(g, m)); });
    if (V.free && drawn.kind === 'ghost') { let tip; const c = centre(g), ax = V3(...Object.values(AXES)[V.free.axis]); if (V.free.kind === 't') { const half = g.bbox[V.free.axis] / 2 + 14; const e = [c.clone().addScaledVector(ax, half), c.clone().addScaledVector(ax, -half)], q = e.map((p) => VP.project(p)); tip = q[0]; const l = `M${q[0].x} ${q[0].y}L${q[1].x} ${q[1].y}`; s += `<path d="${l}" ${HALO}/><path d="${l}" stroke="#fff" stroke-width="2" stroke-dasharray="1 5" stroke-linecap="round"/>` + arrow(e[0], ax, 16, {}) + arrow(e[1], ax.clone().negate(), 16, {}); } else { const [u, v] = V.free.axis === 0 ? [V3(0, 1, 0), V3(0, 0, 1)] : V.free.axis === 1 ? [V3(0, 0, 1), V3(1, 0, 0)] : [V3(1, 0, 0), V3(0, 1, 0)]; const pt = (t) => VP.project(c.clone().addScaledVector(u, 22 * Math.cos(t)).addScaledVector(v, 22 * Math.sin(t))); let path = ''; for (let i = 0; i <= 24; i++) { const q = pt(-0.7 + i * 0.09); path += (i ? 'L' : 'M') + q.x.toFixed(1) + ' ' + q.y.toFixed(1); } const e = -0.7 + 24 * 0.09; const tipP = c.clone().addScaledVector(u, 22 * Math.cos(e + 0.12)).addScaledVector(v, 22 * Math.sin(e + 0.12)); const w = u.clone().multiplyScalar(-Math.sin(e)).addScaledVector(v, Math.cos(e)); s += `<path d="${path}" ${HALO}/><path d="${path}" stroke="#fff" stroke-width="2" fill="none"/>` + arrow(tipP, w, 12, {}); tip = VP.project(tipP); } s += tag(tip.x + 14, tip.y - 46, [V.free.label, 'Nothing stops this motion'], { stroke: '#ff3865', at: tip }); }
    if (run) {
      const what = shown(d, st); const f = Math.abs(run.force); const label = (p, text, dx, dy, o) => { const q = VP.project(at(p)), back = behind(g, p), words = back ? [].concat(text, BEHIND) : text, { w } = boxOf(words); return tag(q.x + dx - (dx < 0 ? w : 0), q.y + dy, words, { ...o, at: q, back }) + spot(q, 4, back); };
      if (V.high) { const [p, text] = what === 'move' ? [run.s.far.p, `Largest ${RES.move.key(run)}`] : what === 'factor' ? [run.s.top.p, `Smallest factor ${factorWords(run.factor)}`] : [run.s.top.p, `Highest ${MPa(run.max)}`]; const doubt = what !== 'move' && run.where.doubt; s += label(p, doubt ? [text, doubt === 'corner' ? 'On a sharp inner corner: may keep' : "At the fixture's edge: may keep", 'rising with a finer mesh'] : text, -44, -96, { stroke: doubt ? '#ff7a0c' : '#827f7f', sub: '#ffd28a' }); }
      if (V.low && what !== 'move') s += label(run.s.low.p, what === 'factor' ? 'Factor above 10' : `Lowest ${MPa(run.min)}`, -40, -30, {});
      V.probes.forEach((p, i) => { const v = valueAt(run, what, p.p); const q = VP.project(at(p.p)), back = behind(g, p.p), word = `${i + 1} · ${v}`; s += tag(q.x + 14, q.y - 34, back ? [word, BEHIND] : word, { at: q, back }) + spot(q, 3.5, back); });
      if (V.hover) s += tag(V.hover.x + 14, V.hover.y + 12, valueAt(run, what, V.hover.p), { stroke: '#4676ff', free: true });
    }
    return s;
  }
  function valueAt(run, what, p) { const f = Math.abs(run.force); if (what === 'move') return sig(run.s.field.move(p).length() * f) + ' mm'; const s = run.s.field.stress(p) * f; if (what === 'factor') { const k = run.sy / s; return k > TOP ? 'above 10' : factorWords(k); } return MPa(s); }
  // The point under the pointer, taken back to where it is on the unmoved part.
  function probeAt(e) {
    if (drawn.kind !== 'results') return null; const hit = VP.ray(e.clientX, e.clientY).intersectObject(drawn.skin, false)[0]; if (!hit) return null; const { a, b, c } = hit.face; const s = drawn.run.s.pos; const P = (i, o) => V3(o[3 * i], o[3 * i + 1], o[3 * i + 2]); const w = T.Triangle.getBarycoord(hit.point, P(a, drawn.P), P(b, drawn.P), P(c, drawn.P), V3(0, 0, 0)); return V3(0, 0, 0).addScaledVector(P(a, s), w.x).addScaledVector(P(b, s), w.y).addScaledVector(P(c, s), w.z);
  }

  window.SIMX = { massCentre, A, S, F, V, RES, TITLES, DICON, MATERIALS, matById, AUTO, TOP, PH, RUNS, FAILS, MESHED, TOO_BIG, meshed, on, ours, active, studies, sim, body, faceOf, lostWhy, loadParts, loadWords, wayOf, totalLoad, N, check, stops, warns, sizeOf, meshKey, runKey, lastRun, isStale, changes, change, ensure, newId, nextName, find, openDialog, okDialog, cancelDialog, blocked, input, run, runNow, cancelRun, cancelQuiet, failOf, sig, MPa, factorWords, glance, shown, span, times, tooTight, autoScale, scaleOf, scaleWords, sync, overlay, probeAt, valueAt, mode, geoNow, job: () => job, tags: () => tags, checked: () => { const d = doc(), st = active(d); return st ? check(d, st) : null; }, centre, esc, fmt, $, doc };
})();
