/* Shell and Hole (M6.11, M6.13): the enclosure as a third part, its stand-in core (the box shelled,
   holes drilled at a sketch's points, each refusal in docs/ports/shell.md's and hole.md's words), the
   Shell and Hole dialogs, the hole's positions sketched in sketch mode (the Hole Wizard's Positions
   tab), and their arrows in the canvas. */
(function () {
  const A = () => window.APP;
  const S = () => A().S;
  const esc = (s) => A().esc(s);
  const clone = (o) => JSON.parse(JSON.stringify(o));
  const T = THREE;
  const DEG = Math.PI / 180;
  const fmt = (n, d = 6) => A().fmt(n, d);

  // ───────── hole_sizes, as M6.12's command gives them (its contract's result.json) ─────────
  // ISO 273 clearance holes: size, fine, medium, coarse. ISO 2306 tap drills: size, pitch, drill.
  const CLEARANCE = [['M1', 1.1, 1.2, 1.3], ['M1.2', 1.3, 1.4, 1.5], ['M1.4', 1.5, 1.6, 1.8], ['M1.6', 1.7, 1.8, 2], ['M2', 2.2, 2.4, 2.6], ['M2.5', 2.7, 2.9, 3.1], ['M3', 3.2, 3.4, 3.6], ['M3.5', 3.7, 3.9, 4.2], ['M4', 4.3, 4.5, 4.8], ['M5', 5.3, 5.5, 5.8], ['M6', 6.4, 6.6, 7], ['M7', 7.4, 7.6, 8], ['M8', 8.4, 9, 10], ['M10', 10.5, 11, 12], ['M12', 13, 13.5, 14.5], ['M14', 15, 15.5, 16.5], ['M16', 17, 17.5, 18.5], ['M18', 19, 20, 21], ['M20', 21, 22, 24], ['M22', 23, 24, 26], ['M24', 25, 26, 28], ['M27', 28, 30, 32], ['M30', 31, 33, 35], ['M33', 34, 36, 38], ['M36', 37, 39, 42], ['M39', 40, 42, 45], ['M42', 43, 45, 48], ['M45', 46, 48, 52], ['M48', 50, 52, 56], ['M52', 54, 56, 62], ['M56', 58, 62, 66], ['M60', 62, 66, 70], ['M64', 66, 70, 74]];
  const TAP = [['M1', 0.25, 0.75], ['M1.1', 0.25, 0.85], ['M1.2', 0.25, 0.95], ['M1.4', 0.3, 1.1], ['M1.6', 0.35, 1.25], ['M1.8', 0.35, 1.45], ['M2', 0.4, 1.6], ['M2.2', 0.45, 1.75], ['M2.5', 0.45, 2.05], ['M3', 0.5, 2.5], ['M3.5', 0.6, 2.9], ['M4', 0.7, 3.3], ['M4.5', 0.75, 3.7], ['M5', 0.8, 4.2], ['M6', 1, 5], ['M7', 1, 6], ['M8', 1.25, 6.8], ['M9', 1.25, 7.8], ['M10', 1.5, 8.5], ['M11', 1.5, 9.5], ['M12', 1.75, 10.2], ['M14', 2, 12], ['M16', 2, 14], ['M18', 2.5, 15.5], ['M20', 2.5, 17.5], ['M22', 2.5, 19.5], ['M24', 3, 21], ['M27', 3, 24], ['M30', 3.5, 26.5]];
  // The head cuts M6.13 takes (hole.md §3.3): FreeCAD 1.1.3's iso4762.json (counterbores: diameter, depth)
  // and iso10642.json (90° countersinks: diameter). They join hole_sizes once each row is cross-checked;
  // until then they're shown here as they would fill the head (DESIGN.md, H6).
  const CBORE = [['M1.6', 3.5, 1.7], ['M2', 4.3, 2.1], ['M2.5', 5, 3], ['M3', 6, 3.4], ['M3.5', 6.5, 3.9], ['M4', 8, 4.4], ['M5', 10, 5.4], ['M6', 11, 6.4], ['M8', 15, 8.6], ['M10', 18, 10.6], ['M12', 20, 12.6], ['M14', 24, 14.6], ['M16', 26, 16.6], ['M18', 30, 18.6], ['M20', 33, 20.6], ['M22', 36, 22.8], ['M24', 40, 24.8], ['M30', 50, 31], ['M33', 54, 34], ['M36', 58, 37], ['M42', 69, 43], ['M48', 78, 49], ['M56', 90, 57], ['M64', 103, 65]];
  const CSINK = [['M2', 4.7], ['M2.5', 5.9], ['M3', 6.7], ['M4', 9], ['M5', 11.2], ['M6', 13.4], ['M8', 17.9], ['M10', 22.4], ['M12', 26.9], ['M14', 30.8], ['M16', 33.6], ['M20', 40.3]];
  const FIT_COL = { fine: 1, medium: 2, coarse: 3 };
  // ISO 273's series, with SolidWorks' (and ASME B18.2.8's) names in brackets (hole.md §3.1).
  const FIT_LABEL = { fine: 'Fine (Close)', medium: 'Medium (Normal)', coarse: 'Coarse (Loose)' };
  const FIT_WORD = { fine: 'close', medium: 'normal', coarse: 'loose' };
  const TAP_LABEL = { simple: 'Simple', clearance: 'Clearance', tapped: 'Tapped' };
  const HEAD_LABEL = { none: 'Simple', counterbore: 'Counterbore', countersink: 'Countersink' };
  const sizes = (tap) => (tap === 'tapped' ? TAP : CLEARANCE).map((r) => r[0]);
  const row = (tab, size) => tab.find((r) => r[0] === size) || null;

  // ───────── The enclosure ─────────
  function features(bare) {
    const f = [
      { id: 's0000001', type: 'sketch', name: 'Box outline', plane: 'XY', inputs: [] },
      { id: 'p0000001', type: 'pad', name: 'Box', inputs: ['s0000001'] },
    ];
    if (bare) return f;
    return f.concat([
      { id: 'h0000001', type: 'shell', name: 'Shell', inputs: ['p0000001'] },
      { id: 's0000002', type: 'sketch', name: 'Mount points', plane: 'Face', inputs: ['h0000001'] },
      { id: 'h0000002', type: 'hole', name: 'M3 counterbore, normal fit', inputs: ['h0000001', 's0000002'] },
    ]);
  }
  // Each feature's fields, as the document writes them (shell.md §7, hole.md §7.1); a face by its key here,
  // its stable name in the file (Geo.BOX_FACES).
  function params(bare) {
    if (bare) return {};
    return {
      h0000001: { faces: ['top'], thickness: 5, direction: 'inside', join: 'arc' },
      h0000002: { sketch: 's0000002', diameter: 3.4, head: { type: 'counterbore', diameter: 6, depth: 3.4 }, extent: { type: 'through_all', reversed: false } },
    };
  }
  // A sketch's points, and the face it's on by its stable name (the floor's inside: the shell's offset of the
  // box's bottom face). x follows the global x, as face_plane places a face sketch.
  const FLOOR = 'h0000001.shell.Face(G p0000001.pad.Face(M s0000001.sketch.Face1))';
  function sketches(bare) {
    if (bare) return {};
    return { s0000002: { face: FLOOR, points: { pb000001: { u: -30, v: -15 }, pb000002: { u: 30, v: -15 }, pb000003: { u: 30, v: 15 }, pb000004: { u: -30, v: 15 } } } };
  }
  function children(d) {
    const ids = d.features.map((f) => f.id);
    const ch = {};
    for (const f of d.features) for (const i of f.inputs) (ch[i] = ch[i] || []).push(f.id);
    // The box's sketch and pad carry everything after them.
    ch.s0000001 = ids.filter((x) => x !== 's0000001');
    const out = {};
    for (const id of ids) { const seen = new Set(); const st = [...(ch[id] || [])]; while (st.length) { const x = st.pop(); if (seen.has(x)) continue; seen.add(x); st.push(...(ch[x] || [])); } out[id] = [...seen]; }
    return out;
  }

  // Where a face of the shelled box lies, by its stable name: its axis, its plane's value, and the side its
  // material is on (the normal out of the material), or null if the model has no such face (shell.md §3).
  const BOX = { lo: [-40, -25, 0], hi: [40, 25, 20] };
  const KEY_AX = { x0: [0, -1], x1: [0, 1], y0: [1, -1], y1: [1, 1], bottom: [2, -1], top: [2, 1] };
  const keyOfName = (n) => Object.keys(Geo.BOX_FACES).find((k) => Geo.BOX_FACES[k] === n);
  function facePlane(name, shell) {
    const off = /^h0000001\.shell\.Face\(G (.*)\)$/.exec(name);
    const k = keyOfName(off ? off[1] : name); if (!k) return null;
    const [a, s] = KEY_AX[k]; const side = s < 0 ? BOX.lo[a] : BOX.hi[a];
    if (!shell) return off ? null : { a, value: side, n: s };
    const removed = shell.removed.includes(k);
    if (off) {
      if (removed) return null; // a removed face has no offset
      return shell.dir === 'inside' ? { a, value: side - s * shell.t, n: -s } : { a, value: side + s * shell.t, n: s };
    }
    // The box's own face: inward, the outside (or a rim); outward, the cavity's wall, its material outside it.
    return { a, value: side, n: shell.dir === 'outside' && !removed ? -s : s };
  }

  // ───────── A hole's profile (hole.md §7.3), along s from the sketch's plane into the material ─────────
  function profileOf(P) {
    const r = P.diameter / 2; const head = P.head; const ext = P.extent; const pieces = []; let hd = 0;
    if (head.type === 'counterbore') {
      pieces.push({ kind: 'wall', s0: 0, s1: head.depth, r0: head.diameter / 2, r1: head.diameter / 2, role: 'bore_wall' });
      pieces.push({ kind: 'ring', s0: head.depth, r0: r, r1: head.diameter / 2, role: 'bore_floor' }); hd = head.depth;
    } else if (head.type === 'countersink') {
      const h = (head.diameter / 2 - r) / Math.tan(head.angle / 2 * DEG);
      pieces.push({ kind: 'wall', s0: 0, s1: h, r0: head.diameter / 2, r1: r, role: 'sink' }); hd = h;
    }
    let end = Infinity, shoulder = Infinity;
    if (ext.type === 'blind') {
      const L = ext.depth; const dp = ext.drill_point;
      if (dp.type === 'flat') { shoulder = L; end = L; pieces.push({ kind: 'wall', s0: hd, s1: L, r0: r, r1: r, role: 'wall' }); pieces.push({ kind: 'ring', s0: L, r0: 0, r1: r, role: 'floor' }); }
      else {
        const tip = r / Math.tan(dp.angle / 2 * DEG); shoulder = dp.depth_to === 'shoulder' ? L : L - tip; end = shoulder + tip;
        pieces.push({ kind: 'wall', s0: hd, s1: shoulder, r0: r, r1: r, role: 'wall' });
        pieces.push({ kind: 'wall', s0: shoulder, s1: end, r0: r, r1: 0, role: 'tip' });
      }
    } else pieces.push({ kind: 'wall', s0: hd, s1: Infinity, r0: r, r1: r, role: 'wall' });
    const radAt = (s) => { for (const p of pieces) if (p.kind === 'wall' && s >= p.s0 - 1e-12 && s <= p.s1 + 1e-12) return p.s1 === Infinity ? p.r0 : p.r0 + (p.r1 - p.r0) * (s - p.s0) / Math.max(1e-12, p.s1 - p.s0); return 0; };
    const rmax = Math.max(r, head.type !== 'none' ? head.diameter / 2 : 0);
    return { pieces, radAt, hd, shoulder, end, rmax, r };
  }
  // The profile clipped to one slab of material, [sa, sb] along s: its faces and its circles.
  function clip(pf, sa, sb, head) {
    const segs = [], circles = [];
    for (const p of pf.pieces) {
      if (p.kind === 'ring') { if (p.s0 > sa + 1e-9 && p.s0 < sb - 1e-9) segs.push(p); continue; }
      const a = Math.max(sa, p.s0), b = Math.min(sb, p.s1); if (b - a < 1e-9) continue;
      const at = (s) => (p.s1 === Infinity ? p.r0 : p.r0 + (p.r1 - p.r0) * (s - p.s0) / (p.s1 - p.s0));
      segs.push({ kind: 'wall', s0: a, s1: b, r0: at(a), r1: at(b), role: p.role });
    }
    const ra = pf.radAt(sa + 1e-9), rb = pf.radAt(sb - 1e-9);
    if (ra > 1e-9) circles.push({ s: sa, r: ra, role: sa < 1e-9 ? { none: 'rim', counterbore: 'bore_rim', countersink: 'sink_rim' }[head] : 'rim' });
    if (rb > 1e-9 && sb < pf.end - 1e-9) circles.push({ s: sb, r: rb, role: 'rim' });
    for (const p of pf.pieces) if (p.kind === 'ring' && p.s0 > sa && p.s0 < sb) { circles.push({ s: p.s0, r: p.r1, role: p.role === 'floor' ? 'shoulder' : 'bore_corner' }); if (p.r0 > 0) circles.push({ s: p.s0, r: p.r0, role: 'bore_step' }); }
    if (pf.shoulder < pf.end && pf.shoulder > sa && pf.shoulder < sb) circles.push({ s: pf.shoulder, r: pf.r, role: 'tip_shoulder' });
    // Volume removed, by the profile's radius over the slab (a stand-in's sum, to the display's resolution).
    let vol = 0; const n = 600; const hi = Math.min(sb, pf.end);
    if (hi > sa) for (let i = 0; i < n; i++) { const s = sa + (hi - sa) * (i + 0.5) / n; const r = pf.radAt(s); vol += Math.PI * r * r * (hi - sa) / n; }
    return { segs, circles, volume: vol, ra, rb, sa, sb, through: sb < pf.end - 1e-9 };
  }

  // ───────── The stand-in core: the shell, then each hole, in timeline order ─────────
  const pad = (n) => (n < 10 ? n : n);
  function evaluate(d, health, problems) {
    const ok = (id) => health[id] === 'healthy';
    const geo = { shell: null, holes: [], unstable: d.scenario === 'unstable' ? 'x1' : null };
    for (const K of Object.values(d.skp)) delete K.placed;
    if (!ok('s0000001') || !ok('p0000001')) return null;
    const fail = (id, pr) => { health[id] = 'error'; problems.push(Object.assign({ feature: id, severity: 'error', elements: [], param: null }, pr)); };
    for (const f of d.features) {
      // What uses a failed or blocked feature is blocked (M2.4).
      if (health[f.id] === 'healthy' && f.inputs.some((i) => ['error', 'blocked'].includes(health[i]))) { health[f.id] = 'blocked'; continue; }
      if (!ok(f.id)) continue;
      if (f.type === 'shell') {
        const P = d.sh[f.id]; const base = f.inputs[0];
        if (!P.faces.length) { fail(f.id, { code: 'invalid_input', title: `${f.name} removes no face`, message: `shell ${f.id} removes no face: a shell opens its solid where it removes faces`, param: 'faces', fix: `name at least one face of ${base}'s solid to remove, as query or elements gives it` }); continue; }
        if (P.faces.length >= 6) { fail(f.id, { code: 'invalid_input', title: `${f.name} removes every face`, message: `the shell removes every face of ${base}'s solid (6), leaving none to make a wall of`, param: 'faces', fix: 'keep at least one face of the solid' }); continue; }
        const t = P.thickness; const kept = (k) => !P.faces.includes(k);
        const left = [0, 1, 2].map((a) => (BOX.hi[a] - BOX.lo[a]) - (P.direction === 'inside' ? t * Object.keys(KEY_AX).filter((k) => KEY_AX[k][0] === a && kept(k)).length : 0));
        if (left.some((x) => x <= 1e-7)) {
          fail(f.id, { code: 'kernel_failed', title: `${f.name} offsets no face`, message: `the shell offsets no face of ${base}'s solid: OCCT gave it back unchanged`, fix: "make the wall thinner than half the solid's least width; if a removed face is a blind hole's floor, try the arc join" });
          continue;
        }
        geo.shell = { t, dir: P.direction, removed: P.faces.slice(), join: P.join };
        continue;
      }
      if (f.type === 'sketch' && d.skp[f.id]) {
        const K = d.skp[f.id];
        // On an origin plane (XY here, the stand-in drilling along z), or on a face by its name.
        const pl = K.face ? facePlane(K.face, geo.shell) : { a: 2, value: 0, n: 1 };
        if (!pl) {
          fail(f.id, { code: 'reference_broken', title: `${f.name} lost its face`,
            message: `${f.id}'s plane.face, "${K.face.slice(0, 40)}"…, names no element of ${f.inputs[0]}'s solid: it isn't one of the elements that solid is made from, or an edit before this feature removed or remade it`,
            elements: [K.face], param: 'plane.face', fix: 'name the face as its feature now names it: the candidates are the likeliest, none taken for it' });
          continue;
        }
        K.placed = pl;
        continue;
      }
      if (f.type === 'hole') {
        const P = d.sh[f.id]; const K = d.skp[P.sketch]; const id = f.id;
        const pts = K ? Object.entries(K.points).filter(([, p]) => !p.construction) : [];
        if (!pts.length) { fail(id, { code: 'invalid_input', title: `${f.name}'s sketch has no hole point`, message: `sketch ${P.sketch} has no point a hole goes at: a hole goes at each of its points that isn't construction${K && Object.keys(K.points).length ? ', and all of its points are' : ', and it has none'}`, param: 'sketch', fix: "add a point to the sketch where the hole goes, or switch a point that's construction to a point that isn't" }); continue; }
        const g = gate(f, P); if (g) { fail(id, g); continue; }
        const pl = K.placed; if (!pl || pl.a !== 2) { health[id] = 'blocked'; continue; }
        // Two points at one place (within 1e-7 mm), named both (hole.md §7.2).
        const dup = pts.find(([a, p], i) => pts.slice(i + 1).some(([, q]) => Math.hypot(p.u - q.u, p.v - q.v) < 1e-7));
        if (dup) { const other = pts.find(([b, q]) => b !== dup[0] && Math.hypot(dup[1].u - q.u, dup[1].v - q.v) < 1e-7); fail(id, { code: 'invalid_input', title: `${f.name} would cut one hole twice`, message: `hole ${id}'s sketch ${P.sketch} puts points ${dup[0]} and ${other[0]} at one place, (${fmt(dup[1].u, 3)}, ${fmt(dup[1].v, 3)}), so two holes would be cut there`, elements: [dup[0], other[0]], param: 'sketch', fix: 'merge the points into one (silico fmt --merge-touching, or Coincident in the sketch), or move one of them' }); continue; }
        const pf = profileOf(P);
        // The hole runs against the sketch's normal, or along it reversed (as a pocket's).
        const dir = (P.extent.reversed ? 1 : -1) * pl.n;
        const list = pts.sort((a, b) => (a[0] < b[0] ? -1 : 1)).map(([pid, p]) => {
          const x = p.u, y = pl.n > 0 ? p.v : -p.v; // the frame's y is the normal × x
          return { id: pid, x, y, slabs: slabsAt(x, y, geo.shell), verdict: null };
        });
        const H = { fid: id, sketch: P.sketch, zs: pl.value, dir, head: P.head.type, pf, list };
        for (const h of list) {
          const cut = [];
          for (const [z0, z1] of h.slabs) {
            const sa = dir > 0 ? z0 - pl.value : pl.value - z1, sb = dir > 0 ? z1 - pl.value : pl.value - z0;
            const a = Math.max(0, sa); if (sb <= a + 1e-9 || a >= pf.end - 1e-9) continue;
            cut.push(clip(pf, a, Math.min(sb, pf.end === Infinity ? sb : sb), P.head.type));
          }
          const off = Math.abs(h.x) - pf.rmax >= 40 || Math.abs(h.y) - pf.rmax >= 25;
          h.verdict = off || !cut.length ? 'changed_nothing' : 'built';
          h.cuts = h.verdict === 'built' ? cut : [];
          // The stand-in draws a hole whose widest circle lies inside the floor's flat region (prototype limit).
          const fx = geo.shell ? (geo.shell.dir === 'inside' ? 40 - (geo.shell.removed.includes('x1') ? 0 : geo.shell.t) : 40) : 40;
          const fy = geo.shell ? (geo.shell.dir === 'inside' ? 25 - (geo.shell.removed.includes('y1') ? 0 : geo.shell.t) : 25) : 25;
          h.drawn = h.verdict === 'built' && Math.abs(h.x) + pf.rmax < fx - 1e-6 && Math.abs(h.y) + pf.rmax < fy - 1e-6;
        }
        const none = list.filter((h) => h.verdict === 'changed_nothing');
        if (none.length === list.length) {
          // sweep.rs's words for a change of nothing; the stand-in has no measures to fill its counts with.
          fail(id, { code: 'kernel_failed', title: `${f.name} removes nothing`, message: `hole ${id} removes nothing from its base ${f.inputs[0]}: the result's volume is the base's (its faces, edges, and vertices the base's)`, fix: "flip the hole's direction, or move the sketch's points onto the base" });
          continue;
        }
        if (none.length) {
          const one = none.length === 1;
          problems.push({ feature: id, severity: 'warning', code: 'holes_changed_nothing', title: `${none.length} hole${one ? '' : 's'} of ${f.name} cut${one ? 's' : ''} nothing`,
            message: `hole ${id}: the hole${one ? '' : 's'} at point${one ? '' : 's'} ${none.map((h) => h.id).join(', ')} of sketch ${P.sketch} remove${one ? 's' : ''} nothing (no face of ${one ? 'it' : 'theirs'} is in the result)`,
            elements: none.map((h) => h.id), param: 'sketch', fix: "move the point onto the base, or make it construction if no hole is meant there" });
        }
        geo.holes.push(H);
      }
    }
    // The faces each hole passes through, for the floor's and the box's z faces.
    geo.faceHoles = {};
    for (const H of geo.holes) for (const h of H.list) if (h.drawn) for (const c of h.cuts) {
      for (const [s, r] of [[c.sa, c.ra], [c.through ? c.sb : null, c.rb]]) {
        if (s == null || r <= 1e-9) continue;
        const z = (H.zs + H.dir * s).toFixed(6); (geo.faceHoles[z] = geo.faceHoles[z] || []).push([h.x, h.y, r]);
      }
    }
    return geo;
  }
  // The material along z at (x, y): the floor and the lid, or the whole height in a wall.
  function slabsAt(x, y, sh) {
    if (Math.abs(x) >= 40 || Math.abs(y) >= 25) return [];
    if (!sh) return [[0, 20]];
    if (sh.dir === 'outside') {
      const lo = sh.removed.includes('bottom') ? 0 : -sh.t, hi = sh.removed.includes('top') ? 20 : 20 + sh.t;
      return [lo < 0 ? [lo, 0] : null, hi > 20 ? [20, hi] : null].filter(Boolean);
    }
    const ix = 40 - (sh.removed.includes(x < 0 ? 'x0' : 'x1') ? 0 : sh.t), iy = 25 - (sh.removed.includes(y < 0 ? 'y0' : 'y1') ? 0 : sh.t);
    if (Math.abs(x) >= ix || Math.abs(y) >= iy) return [[0, 20]];
    return [sh.removed.includes('bottom') ? null : [0, sh.t], sh.removed.includes('top') ? null : [20 - sh.t, 20]].filter(Boolean);
  }
  // The gate's refusals of a hole's numbers (hole.md §7.5), first found.
  function gate(f, P) {
    const id = f.id; const r = P.diameter / 2; const h = P.head; const e = P.extent;
    const word = h.type === 'counterbore' ? 'counterbore' : 'countersink';
    if (h.type !== 'none' && !(h.diameter > P.diameter)) return { code: 'invalid_input', title: `The ${word} is no wider than the hole`, message: `hole ${id}'s ${word} is ${fmt(h.diameter)} mm across, not above the hole's ${fmt(P.diameter)} mm`, param: 'head.diameter', fix: `give the ${word} a diameter above the hole's` };
    if (e.type !== 'blind') return null;
    const dp = e.drill_point; const tip = dp.type === 'angle' ? r / Math.tan(dp.angle / 2 * DEG) : 0;
    const shoulder = dp.type === 'angle' && dp.depth_to === 'tip' ? e.depth - tip : e.depth;
    const headBottom = h.type === 'counterbore' ? h.depth : h.type === 'countersink' ? (h.diameter / 2 - r) / Math.tan(h.angle / 2 * DEG) : 0;
    if (h.type !== 'none' && headBottom >= shoulder - 1e-7 && !(dp.type === 'angle' && dp.depth_to === 'tip' && shoulder <= 1e-7)) {
      return h.type === 'counterbore'
        ? { code: 'invalid_input', title: 'The counterbore reaches the hole\'s depth', message: `hole ${id}'s counterbore is ${fmt(h.depth)} mm deep, ${Math.abs(h.depth - shoulder) < 1e-7 ? 'as deep as' : 'deeper than'} the hole's ${fmt(shoulder)} mm: the counterbore must end above the hole's shoulder`, param: 'head.depth', fix: 'make the counterbore shallower than the hole, or the hole deeper' }
        : { code: 'invalid_input', title: 'The countersink reaches the hole\'s depth', message: `hole ${id}'s countersink, ${fmt(h.diameter)} mm across at ${fmt(h.angle)}°, meets the hole's wall ${fmt(headBottom)} mm down, below the hole's ${fmt(shoulder)} mm depth`, param: 'head.diameter', fix: 'give the countersink a smaller diameter or a wider angle, or deepen the hole' };
    }
    if (dp.type === 'angle' && dp.depth_to === 'tip' && shoulder <= headBottom + 1e-7) return { code: 'invalid_input', title: 'The drill point is taller than the depth', message: `hole ${id}'s drill point, ${fmt(tip)} mm tall at ${fmt(dp.angle)}°, leaves its shoulder ${fmt(shoulder)} mm down, at or above ${h.type === 'none' ? "the sketch's plane" : "the head's bottom"}`, param: 'extent.depth', fix: 'deepen the hole, widen the drill point, or measure the depth to the shoulder' };
    return null;
  }

  // ───────── The dialogs ─────────
  const CMD_OF = { shell: 'shell', hole: 'hole' };
  function nextId(d, c) { let n = 1; while (d.features.some((f) => f.id === c + String(n).padStart(7, '0'))) n++; return c + String(n).padStart(7, '0'); }
  // A shell's first values are FreeCAD 1.1.3's Thickness: 1 mm, inward (SolidWorks' too), the arc join
  // (Rounded Offset); a hole's, FreeCAD's Hole: ⌀6, 25 deep, a 118° drill point to the shoulder (DESIGN.md, S7, H9).
  const firstShell = () => ({ faces: [], thickness: 1, direction: 'inside', join: 'arc' });
  const firstHole = () => ({ sketch: null, diameter: 6, head: { type: 'none' }, extent: { type: 'blind', depth: 25, drill_point: { type: 'angle', angle: 118, depth_to: 'shoulder' }, reversed: false } });
  function lastSolid(d, before) {
    const i = before ? d.features.findIndex((f) => f.id === before) : d.features.length;
    return d.features.slice(0, i < 0 ? d.features.length : i).reverse().find((f) => f.type !== 'sketch' && f.type !== 'plane');
  }
  function open(type, featureId, opts = {}) {
    const app = A(); const d = app.doc(); if (!d) return;
    if (S().sketch) { app.toast('Finish or cancel the sketch first'); return; }
    if (d.kind !== 'enclosure') { app.toast('Open enclosure.silico (Home › Recent) to try ' + (type === 'shell' ? 'Shell' : 'Hole') + ': this prototype models them on its box.'); return; }
    if (S().dialog) app.cancelDialog();
    const f = featureId && d.features.find((x) => x.id === featureId);
    const id = f ? f.id : nextId(d, 'h');
    const count = d.features.filter((x) => x.type === type).length + 1;
    const D = { type, sh: true, featureId: id, isNew: !f, openSnap: app.snap(d), openUndo: d.undo.length, openRev: d.rev, bad: {}, t: {} };
    if (type === 'shell') {
      D.draft = f ? clone(d.sh[id]) : firstShell();
      D.name = f ? f.name : 'Shell' + count;
      D.activeBox = 'faces';
      // Faces selected before the command go in, as Fusion's and SolidWorks' preselection does.
      if (!f) for (const s of S().sel) { const m = VP.model(); const face = m && s.kind === 'face' && m.faces.find((x) => x.id === s.id); if (face && face.key && !face.inside && !face.unstable && !D.draft.faces.includes(face.key)) D.draft.faces.push(face.key); }
      D.t.thickness = fmt(D.draft.thickness);
    } else {
      D.draft = f ? clone(d.sh[id]) : firstHole();
      // Edit Feature reopens on Simple with the hole's numbers, and offers the size they match (hole.md §7.8).
      D.ui = { tap: 'simple', size: 'M3', fit: 'medium' };
      D.custom = {};
      D.name = f ? f.name : 'Hole' + count; D.nameTyped = !!f;
      // Positions is the dialog's one box, so it's always active (P8).
      D.activeBox = 'positions';
      if (!f) { const pre = S().selFeature && d.skp[S().selFeature] ? S().selFeature : null; if (pre) D.draft.sketch = pre; }
      texts(D);
    }
    Object.assign(D, opts);
    S().dialog = D; S().sel = []; S().selFeature = f ? f.id : null;
    app.syncHighlight(); highlight(); app.render();
  }
  function texts(D) {
    const P = D.draft;
    D.t.diameter = fmt(P.diameter); D.t.hdia = P.head.type !== 'none' && P.head.diameter != null ? fmt(P.head.diameter) : '';
    D.t.hdepth = P.head.type === 'counterbore' && P.head.depth != null ? fmt(P.head.depth) : ''; D.t.hangle = P.head.type === 'countersink' && P.head.angle != null ? fmt(P.head.angle) : '';
    D.t.depth = P.extent.type === 'blind' ? fmt(P.extent.depth) : (D.t.depth || '25');
    D.t.tip = P.extent.type === 'blind' && P.extent.drill_point.type === 'angle' ? fmt(P.extent.drill_point.angle) : (D.t.tip || '118');
  }
  // The standard and size whose values a hole's are exactly, where one is (hole.md decision 4).
  // Every one, worked from the numbers as they are now: clearance by table order, then tap drills.
  function matchesOf(P) {
    const out = [];
    for (const r of CLEARANCE) for (const fit of ['fine', 'medium', 'coarse']) {
      if (r[FIT_COL[fit]] === P.diameter && (P.head.type === 'none' || headMatches(P.head, r[0]))) out.push({ tap: 'clearance', size: r[0], fit });
    }
    for (const r of TAP) if (r[2] === P.diameter && (P.head.type === 'none' || headMatches(P.head, r[0]))) out.push({ tap: 'tapped', size: r[0] });
    return out;
  }
  function headMatches(h, size) {
    if (h.type === 'counterbore') { const c = row(CBORE, size); return !!c && c[1] === h.diameter && c[2] === h.depth; }
    if (h.type === 'countersink') { const c = row(CSINK, size); return !!c && c[1] === h.diameter && h.angle === 90; }
    return true;
  }
  // Fill the diameter and the head from the tables, keeping what was typed over them (Custom Sizing).
  function fill(D, opts = {}) {
    const P = D.draft; const U = D.ui; if (U.tap === 'simple') return;
    const keep = (k) => D.custom[k] && !opts.restore;
    if (!keep('diameter')) {
      const r = U.tap === 'tapped' ? row(TAP, U.size) : row(CLEARANCE, U.size);
      if (r) P.diameter = U.tap === 'tapped' ? r[2] : r[FIT_COL[U.fit]];
    }
    D.headMissing = null;
    if (P.head.type === 'counterbore') {
      const c = row(CBORE, U.size);
      if (c) { if (!keep('hdia')) P.head.diameter = c[1]; if (!keep('hdepth')) P.head.depth = c[2]; } else D.headMissing = `ISO 4762 has no ${U.size} counterbore: type its diameter and depth.`;
    } else if (P.head.type === 'countersink') {
      const c = row(CSINK, U.size);
      if (c) { if (!keep('hdia')) P.head.diameter = c[1]; if (!keep('hangle')) P.head.angle = 90; } else D.headMissing = `ISO 10642 has no ${U.size} countersink: type its diameter and angle.`;
    }
    if (opts.restore) D.custom = {};
    texts(D);
  }
  // The hole's default name, from the standard and size it was filled from (hole.md §7.8), until one is typed.
  function autoName(D) {
    const U = D.ui; const h = D.draft.head.type; const d = A().doc();
    if (U.tap === 'simple') return 'Hole' + (d.features.filter((x) => x.type === 'hole' && x.id !== D.featureId).length + 1);
    const what = { none: U.tap === 'tapped' ? 'tap drill' : 'clearance hole', counterbore: 'counterbore', countersink: 'countersink' }[h];
    return U.tap === 'tapped' ? `${U.size} ${what}${h === 'none' ? '' : ', tapped'}` : `${U.size} ${what}, ${FIT_WORD[U.fit]} fit`;
  }
  const headComplete = (h) => h.type === 'none' || (h.diameter > 0 && (h.type === 'counterbore' ? h.depth > 0 : h.angle > 0));
  const complete = (D) => (D.type === 'shell' ? D.draft.faces.length > 0 : !!D.draft.sketch && headComplete(D.draft.head));
  // Each change is an edit in the dialog's transaction; the preview is the model it rebuilds.
  function apply() {
    const app = A(); const D = S().dialog; if (!D || !D.sh) return;
    if (D.type === 'hole' && !D.nameTyped) D.name = autoName(D);
    if (Object.values(D.bad).some(Boolean)) { app.render(); return; }
    const want = complete(D);
    app.edit((d) => {
      const at = d.features.findIndex((f) => f.id === D.featureId);
      if (want) {
        if (at < 0) {
          const base = lastSolid(d).id;
          d.features.push({ id: D.featureId, type: D.type, name: D.name, inputs: D.type === 'shell' ? [base] : [base, D.draft.sketch] });
          S().selFeature = D.featureId;
        } else if (D.type === 'hole') d.features[at].inputs = [d.features[at].inputs[0], D.draft.sketch];
        d.sh[D.featureId] = clone(D.draft);
      } else if (at >= 0 && D.isNew) { d.features.splice(at, 1); delete d.sh[D.featureId]; }
      // A shell edited down to no face is previewed as the gate refuses it, never as it was; an incomplete
      // hole (a head's values not typed yet) keeps the last complete preview.
      else if (at >= 0 && D.type === 'shell') d.sh[D.featureId] = clone(D.draft);
    }, { noUndo: true, preview: true });
    highlight(); app.render();
  }
  function ok() {
    const app = A(); const D = S().dialog; const d = app.doc(); if (!D || !d) return;
    if (!complete(D) || Object.values(D.bad).some(Boolean)) return;
    const f = d.features.find((x) => x.id === D.featureId);
    if (f && D.name.trim()) f.name = D.name.trim();
    if (app.snap(d) !== D.openSnap) { d.undo.push({ s: D.openSnap, rev: D.openRev, label: (D.isNew ? 'Add ' : 'Edit ') + D.name }); d.redo = []; }
    S().dialog = null; S().selFeature = D.featureId; app.syncHighlight(); app.render();
    app.toast((D.isNew ? 'Added ' : 'Applied ') + D.name + '. ' + app.KEYNAME.Mod + 'Z undoes it as one step.', 'check');
  }
  // The faces in Faces lit in the canvas: a removed face is its rim, by name (shell.md §3).
  function selected() {
    const D = S().dialog; const m = VP.model();
    if (!D || !D.sh || D.type !== 'shell' || !m) return [];
    return m.faces.filter((f) => f.key && f.rim && D.draft.faces.includes(f.key)).map((f) => ({ kind: 'face', id: f.id }));
  }
  function highlight() { A().syncHighlight(); }

  // ───────── Rows, in the prototype's components ─────────
  const prop = (k, v) => `<div class="prop"><span class="k">${esc(k)}</span><span class="v">${v}</span></div>`;
  function numRow(label, k, D, unit, opts = {}) {
    const bad = D.bad[k];
    return `<div class="prop" ${opts.dim ? `data-dim="${opts.dim}"` : ''}><span class="k">${esc(label)}</span><div class="field ${bad ? 'bad' : ''} ${opts.custom ? 'custom' : ''}" ${opts.custom ? 'data-tip="Custom" data-tipd="Typed over the table\'s value. Restore puts the table\'s back"' : ''}><input data-key="sh-${k}" data-input="sh" data-k="${k}" value="${esc(D.t[k] ?? '')}" placeholder="${esc(opts.placeholder || '')}" aria-label="${esc(opts.aria || label)}" inputmode="decimal">${unit ? `<span class="unit">${unit}</span>` : ''}</div></div>
      ${bad ? `<div class="prop"><span></span><span class="err-text" style="font-size:11px;white-space:normal">${esc(bad)}</span></div>` : ''}`;
  }
  function segRow(label, k, value, options, opts = {}) {
    return `<div class="prop"><span class="k">${esc(label)}</span><div class="seg" role="radiogroup" aria-label="${esc(label)}">${options.map(([v, ic, tip, tipd]) => `<button class="${value === v ? 'on' : ''}" data-act="shSeg" data-k="${k}" data-v="${v}" role="radio" aria-checked="${value === v}" aria-label="${esc(tip)}" data-tip="${esc(tip)}" data-tipd="${esc(tipd || '')}" ${opts.disabled ? 'disabled' : ''}>${icon(ic)}</button>`).join('')}</div></div>`;
  }
  function dropRow(label, k, value, opts = {}) {
    return `<div class="prop"><span class="k">${esc(label)}</span><button class="field select" data-act="shDrop" data-k="${k}" ${opts.disabled ? 'disabled' : ''} aria-haspopup="menu" data-tip="${esc(opts.tip || label)}" data-tipd="${esc(opts.tipd || '')}">${opts.icon ? `<span style="display:flex;align-items:center;gap:6px">${icon(opts.icon)}${esc(value)}</span>` : esc(value)} ${icon('down')}</button></div>`;
  }
  const emptied = (D) => D.type === 'shell' && !D.isNew && !D.draft.faces.length;
  function status(D, d, what) {
    const app = A(); const probs = (d.next ? d.next.problems : d.problems).filter((p) => p.feature === D.featureId);
    if (emptied(D)) return `<div class="dlg-status" style="color:var(--red)">${icon('error')} The preview has an error: a shell removes at least one face. OK is off until one is picked.</div>`;
    if (!complete(D)) return `<div class="dlg-status">${icon('info')} ${what} ${d.features.some((f) => f.id === D.featureId) ? 'The preview is the last complete one.' : 'Nothing is previewed until then.'}</div>`;
    if (S().rebuild.state === 'running') return `<div class="dlg-status running"><span class="spinner"></span>Rebuilding the preview · ${S().rebuild.done} of ${S().rebuild.steps}<span style="flex:1"></span><span class="subdued">Esc stops it</span></div>`;
    if (S().rebuild.state === 'stopped') return `<div class="dlg-status">${icon('stop')} Preview stopped. Rebuild ${app.kbd(['Mod', 'B'])} resumes it.</div>`;
    if (probs.some((p) => p.severity === 'error')) return `<div class="dlg-status" style="color:var(--red)">${icon('error')} The preview has an error. OK keeps the feature with it.</div>`;
    return `<div class="dlg-status">${icon('check')} ${D.type === 'shell' ? `${D.draft.faces.length} face${D.draft.faces.length === 1 ? '' : 's'} removed, walls ${fmt(D.draft.thickness)} mm` : holeCount(d, D)} · revision ${d.rev} · ${S().rebuild.ms} ms</div>`;
  }
  function holeCount(d, D) {
    const K = d.skp[D.draft.sketch]; if (!K) return '';
    const n = Object.values(K.points).filter((p) => !p.construction).length;
    const c = Object.values(K.points).length - n;
    return `${n} hole${n === 1 ? '' : 's'}${c ? `, ${c} construction point${c === 1 ? '' : 's'} skipped` : ''}`;
  }
  function frame(D, d, rows, what) {
    const app = A(); const running = S().rebuild.state === 'running';
    const probs = (d.next ? d.next.problems : d.problems).filter((p) => p.feature === D.featureId);
    const okDisabled = !complete(D) || Object.values(D.bad).some(Boolean);
    const title = A().CMD[CMD_OF[D.type]];
    return `<div class="panel-title">${icon(title.icon)}<span>${title.label}</span><span class="grow"></span><button class="ab-btn" data-act="cancelDialog" aria-label="Cancel" data-tip="Cancel" data-tipk="Esc">${icon('close')}</button></div>
      <div class="panel-body ${D.type === 'hole' ? 'dlg-hole' : ''}">
        <div class="prop"><span class="k">Name</span><div class="field"><input data-key="sh-name" data-input="sh" data-k="name" value="${esc(D.name)}" aria-label="Feature name"></div></div>
        ${rows}
        ${app.sectionHtml('Preview')}${status(D, d, what)}
        ${running || !(complete(D) || emptied(D)) ? '' : probs.map((x) => app.errCard(x, { noEdit: true, noShow: true })).join('')}
        ${D.hints || ''}
      </div>
      <div class="dlg-footer"><button class="btn btn-secondary" data-act="cancelDialog">Cancel <span class="kbd">Esc</span></button><button class="btn btn-primary" data-act="okDialog" ${okDisabled ? 'disabled' : ''}>OK <span class="kbd">↵</span></button></div>`;
  }

  // ── Shell: Faces, Thickness, Direction, Type (fusion.md, *Shell*), SolidWorks' behaviour ──
  function faceChip(d, k, idx) {
    const m = VP.model(); const name = Geo.BOX_FACES[k];
    const f = m && m.faces.find((x) => x.key === k && (x.rim || (!x.inside && x.stable.startsWith(name))));
    return `<span class="chip" data-tip="${esc(name)}" data-tipd="The face's stable name, as the shell stores it">${icon('selFace')} ${esc(f ? f.id : 'Face')} · ${esc(Geo.BOX_SIDE[k])}<button class="chip-x" data-act="shRemoveFace" data-k="${k}" aria-label="Remove ${esc(Geo.BOX_SIDE[k])} face">${icon('close')}</button></span>`;
  }
  function renderShell(d) {
    const app = A(); const D = S().dialog; const P = D.draft;
    let rows = app.sectionHtml('Inputs');
    const chips = P.faces.map((k, i) => faceChip(d, k, i)).join('');
    rows += `<div class="prop"><span class="k">Faces</span><div class="selbox multi ${D.activeBox === 'faces' ? 'active' : ''}" data-act="activateBox" data-box="faces" data-tip="Selection box" data-tipd="Click a face of the body in the canvas to remove it, and again to keep it">${chips ? chips + `<span style="flex:1"></span><span class="subdued" style="font-size:11px">${P.faces.length}</span>` : '<span class="subdued">Select faces to remove</span>'}</div></div>`;
    rows += numRow('Thickness', 'thickness', D, 'mm');
    rows += segRow('Direction', 'direction', P.direction, [['inside', 'dirInside', 'Inside', 'The walls are offset into the body (SolidWorks\' default)'], ['outside', 'dirOutside', 'Outside', 'The walls are offset out of the body (SolidWorks\' Shell outward)']]);
    rows += dropRow('Type', 'join', P.join === 'arc' ? 'Rounded Offset' : 'Sharp Offset', { icon: P.join === 'arc' ? 'joinRound' : 'joinSharp', tipd: 'Where offset faces part (convex edges outward, concave ones inward): Sharp Offset extends them to meet, Rounded Offset rounds between them' });
    let hints = '';
    // A join matters only where offset faces part: convex edges outward, concave ones inward (shell.md §7).
    // Outward, a reference to a base face moves to the other side of the wall (shell.md §3).
    // Any later feature that stores a name of a face of the base the shell keeps, or of its offset (a face
    // sketch here; a fillet's or chamfer's edge between them in the app), moves with its face.
    const kept = Object.keys(Geo.BOX_FACES).filter((k) => !P.faces.includes(k)).map((k) => Geo.BOX_FACES[k]);
    const refs = d.features.filter((f) => d.skp[f.id] && d.skp[f.id].face && kept.some((n) => d.skp[f.id].face === n || d.skp[f.id].face === `${D.featureId}.shell.Face(G ${n})`));
    if (D.featureId === 'h0000001' && refs.length) {
      const was = d.sh.h0000001 && clone(D.openSnap) && JSON.parse(D.openSnap).sh && JSON.parse(D.openSnap).sh.h0000001;
      if (was && was.direction !== P.direction) hints += `<div class="err-card info"><div class="ec-head">${icon('info')}<span class="t">${esc(refs.map((f) => f.name).join(', '))} move${refs.length === 1 ? 's' : ''} with the wall</span></div><div class="ec-body"><p>${esc(refs[0].name)} is sketched on ${/shell\.Face/.test(d.skp[refs[0].id].face) ? "the shell's offset of the box's bottom, the floor's " + (was.direction === 'inside' ? 'inside' : 'outside') : "the box's bottom, the floor's " + (was.direction === 'inside' ? 'outside' : 'inside')}. ${P.direction === 'outside' ? 'Outward' : 'Inward'}, a face the shell keeps and its offset change sides of the wall, so the sketch, and what's made from it, go to the other side.</p></div></div>`;
    }
    if (D.activeBox === 'faces') hints += `<div class="hint-block">The <b>Faces</b> box is active (blue). Click a face of the body in the canvas to remove it; click it again to keep it.</div>`;
    D.hints = hints;
    return frame(D, d, rows, 'Select the faces to remove.');
  }

  // ── Hole: SolidWorks' Hole Wizard laid out as Fusion's Hole dialog ──
  function renderHole(d) {
    const app = A(); const D = S().dialog; const P = D.draft; const U = D.ui; const e = P.extent;
    let rows = app.sectionHtml('Inputs');
    const sk = P.sketch && d.features.find((x) => x.id === P.sketch);
    const nHoles = sk && d.skp[sk.id] ? Object.values(d.skp[sk.id].points).filter((p) => !p.construction).length : 0;
    const chip = sk ? `<span class="chip" data-tip="${esc(holeCount(d, D) || 'No points')}">${icon('sketch')} ${esc(sk.name)}<button class="chip-x" data-act="shClearPositions" aria-label="Clear Positions">${icon('close')}</button></span><span style="flex:1"></span><span class="subdued" style="font-size:11px;flex:none" data-tip="Holes" data-tipd="One at each point that isn't construction">${nHoles}</span>` : '';
    rows += `<div class="prop"><span class="k">Positions</span><div style="display:flex;gap:4px;min-width:0"><div class="selbox ${D.activeBox === 'positions' ? 'active' : ''}" style="flex:1" data-act="activateBox" data-box="positions" data-tip="Selection box" data-tipd="A sketch in the browser or the timeline: a hole at each of its points that isn't construction. Or a flat face, to sketch the points on it">${chip || '<span class="subdued">A sketch, or a flat face</span>'}</div>
      <button class="ab-btn flip" data-act="shEditPositions" ${sk ? '' : 'disabled'} aria-label="Edit positions" data-tip="Edit positions" data-tipd="${sk ? 'Opens ' + esc(sk.name) + ' in sketch mode with the Point tool, as the Hole Wizard\'s Positions tab. Finish comes back here' : 'Pick a sketch or a flat face first'}">${icon('point')}</button></div></div>`;
    rows += `<div class="prop"><span class="k">Extents</span><div style="display:flex;gap:4px;min-width:0"><button class="field select" style="flex:1" data-act="shDrop" data-k="extent" aria-haspopup="menu" data-tip="Extents" data-tipd="Distance: a blind hole, its depth from the sketch's plane. All: through all of the body">${e.type === 'blind' ? 'Distance' : 'All'} ${icon('down')}</button>
      <button class="ab-btn flip ${e.reversed ? 'on' : ''}" data-act="shFlip" aria-pressed="${!!e.reversed}" aria-label="Flip Direction" data-tip="Flip Direction" data-tipd="Turns the hole round to run along the sketch's normal (writes reversed). The arrow in the canvas flips it too">${icon('flip')}</button></div></div>`;
    rows += app.sectionHtml('Hole');
    rows += segRow('Hole Type', 'head', P.head.type, [['none', 'hSimple', 'Simple', 'A hole of one diameter'], ['counterbore', 'hCbore', 'Counterbore', 'A wider, flat-bottomed recess for a socket head'], ['countersink', 'hCsink', 'Countersink', 'A cone for a countersunk head']]);
    rows += dropRow('Hole Tap Type', 'tap', TAP_LABEL[U.tap], { tipd: 'Simple: type the values. Clearance: ISO 273 by size and fit. Tapped: ISO 2306\'s tap drill by size' });
    if (U.tap !== 'simple') {
      rows += prop('Standard', `<span>${U.tap === 'tapped' ? 'ISO 2306' : 'ISO 273'}</span><span class="subdued">· ${U.tap === 'tapped' ? 'tap drills' : 'clearance holes'}</span>`);
      rows += dropRow('Size', 'size', U.size, { tipd: 'The fastener\'s size. Its values fill the diameter' + (P.head.type === 'none' ? '' : ' and the head') });
      if (U.tap === 'clearance') rows += dropRow('Fit', 'fit', FIT_LABEL[U.fit], { tipd: 'ISO 273\'s series, with SolidWorks\' names in brackets' });
      if (P.head.type !== 'none') rows += prop('Head', `<span>${P.head.type === 'counterbore' ? 'ISO 4762' : 'ISO 10642'}</span><span class="subdued">· ${P.head.type === 'counterbore' ? 'socket head' : 'countersunk'}</span>`);
      const nCustom = Object.values(D.custom).filter(Boolean).length;
      if (nCustom) rows += `<div class="prop"><span class="k"></span><span class="v"><span class="subdued">${nCustom} custom</span><button class="btn btn-ghost" style="margin-left:auto;height:20px" data-act="shRestore" data-tip="Restore Default Values" data-tipd="Puts ${esc(U.size)}'s table values back (SolidWorks' Custom Sizing)">Restore</button></span></div>`;
    }
    rows += diagram(D);
    // fusion.md's order: Drill Point, Depth, Diameter, Tip Angle, then the head's (Counterbore Depth before its
    // Diameter); Depth to, SolidWorks', after the Tip Angle it measures with.
    if (e.type === 'blind') {
      rows += segRow('Drill Point', 'dp', e.drill_point.type, [['flat', 'dpFlat', 'Flat', 'A flat floor at the depth'], ['angle', 'dpAngle', 'Angle', "A drill's cone at the Tip Angle"]]);
      rows += numRow('Depth', 'depth', D, 'mm', { dim: 'depth' });
    } else rows += `<div class="prop"><span class="k">Drill Point</span><span class="v subdued" data-tip="No drill point" data-tipd="A hole through all is flat: it has no bottom for a drill point (SolidWorks)">None · through all</span></div>`;
    rows += numRow('Diameter', 'diameter', D, 'mm', { dim: 'dia', custom: D.custom.diameter && U.tap !== 'simple' });
    if (e.type === 'blind' && e.drill_point.type === 'angle') {
      rows += numRow('Tip Angle', 'tip', D, '°', { dim: 'tip' });
      rows += segRow('Depth to', 'to', e.drill_point.depth_to, [['shoulder', 'toShoulder', 'Shoulder', 'The depth ends where the wall ends and the cone begins (SolidWorks\' Depth to Shoulder)'], ['tip', 'toTip', 'Tip', 'The depth ends at the cone\'s point (SolidWorks\' Depth to Tip)']]);
    }
    if (P.head.type === 'counterbore') {
      rows += app.sectionHtml('Counterbore');
      rows += numRow('Depth', 'hdepth', D, 'mm', { dim: 'hdepth', aria: 'Counterbore Depth', custom: D.custom.hdepth && U.tap !== 'simple', placeholder: 'Type it' });
      rows += numRow('Diameter', 'hdia', D, 'mm', { dim: 'hdia', aria: 'Counterbore Diameter', custom: D.custom.hdia && U.tap !== 'simple', placeholder: 'Type it' });
    } else if (P.head.type === 'countersink') {
      rows += app.sectionHtml('Countersink');
      rows += numRow('Diameter', 'hdia', D, 'mm', { dim: 'hdia', aria: 'Countersink Diameter', custom: D.custom.hdia && U.tap !== 'simple', placeholder: 'Type it' });
      rows += numRow('Angle', 'hangle', D, '°', { dim: 'hangle', aria: 'Countersink Angle', custom: D.custom.hangle && U.tap !== 'simple', placeholder: 'Type it' });
    }
    let hints = '';
    // Edit Feature: the sizes whose values the hole's numbers are exactly, as they are now (hole.md §7.8).
    const ms = !D.isNew && U.tap === 'simple' ? matchesOf(P) : [];
    if (ms.length) {
      const said = (m) => (m.tap === 'tapped' ? `ISO 2306's ${m.size} tap drill` : `ISO 273's ${m.size}, ${FIT_LABEL[m.fit].toLowerCase()} fit`);
      const btn = (m, i) => `<button class="btn btn-secondary" data-act="shUseMatch" data-i="${i}" data-tip="Use ${esc(m.size)}" data-tipd="Sets Hole Tap Type, Size${m.fit ? ', and Fit' : ''} to these. No number changes">Use ${esc(m.size)}${m.fit ? ', ' + esc(FIT_WORD[m.fit]) : ', tapped'}</button>`;
      hints += `<div class="err-card info"><div class="ec-head">${icon('info')}<span class="t">${ms.length === 1 ? `These are ${esc(ms[0].size)}'s values` : `These values are ${ms.length} sizes'`}</span></div><div class="ec-body"><p>${ms.length === 1 ? `The diameter is ${esc(said(ms[0]))}${P.head.type === 'none' ? '' : `, and the ${P.head.type} ISO ${P.head.type === 'counterbore' ? '4762' : '10642'}'s`}.` : `The diameter is ${esc(ms.slice(0, 3).map(said).join(', '))}${ms.length > 3 ? ', and more' : ''}.`} The file holds the numbers alone, so the hole reopens on Simple.</p><div class="ec-actions">${ms.slice(0, 3).map(btn).join('')}</div></div></div>`;
    }
    if (D.headMissing) hints += `<div class="hint-block">${esc(D.headMissing)}</div>`;
    if (U.tap === 'simple' && P.head.type !== 'none' && !headComplete(P.head)) hints += `<div class="hint-block">Simple fills nothing: type the ${P.head.type}'s values, or pick <b>Clearance</b> or <b>Tapped</b> to fill them from a size.</div>`;
    if (!sk) hints += `<div class="hint-block"><b>Positions</b> is active (blue). Click a sketch in the browser or the timeline: a hole goes at each of its points that isn't construction. Or click a flat face to sketch the points on it, as the Hole Wizard's Positions tab.</div>`;
    else hints += `<div class="hint-block">Each point of <b>${esc(sk.name)}</b> that isn't construction is a hole. <b>Edit positions</b> ${icon('point')} opens it with the Point tool; Finish comes back here.</div>`;
    D.hints = hints;
    const what = !P.sketch ? 'Select the positions: a sketch, or a flat face to sketch on.' : `Type the ${P.head.type}'s values.`;
    return frame(D, d, rows, what);
  }
  // The section of the hole, its dimensions marked, as Fusion's dialog draws one (fusion.md, *Hole*). A row
  // hovered or focused lights its dimension (styles.css, .dlg-hole). Values are the draft's.
  function diagram(D) {
    const P = D.draft; const e = P.extent; const h = P.head;
    const W = 248, H = 132, cx = 124, top = 22;
    const blind = e.type === 'blind'; const ang = blind && e.drill_point.type === 'angle';
    const r = 16, R = h.type === 'none' ? r : 30;
    const hd = h.type === 'counterbore' ? 24 : h.type === 'countersink' ? (R - r) : 0;
    const bottom = blind ? (ang ? 92 : 104) : 116;
    const tipY = ang ? bottom + r * 0.6 : bottom;
    // The block's two halves, the hole between them.
    const L = (x) => cx - x, Rr = (x) => cx + x;
    let cut = `M${L(R)},${top}`;
    if (h.type === 'counterbore') cut += ` V${top + hd} H${L(r)}`; else if (h.type === 'countersink') cut += ` L${L(r)},${top + hd}`;
    cut += ` V${bottom}`;
    if (blind) cut += ang ? ` L${cx},${tipY} L${Rr(r)},${bottom}` : ` H${Rr(r)}`; else cut += ` M${Rr(r)},${bottom}`;
    cut += ` V${top + hd}`;
    if (h.type === 'counterbore') cut += ` H${Rr(R)} V${top}`; else if (h.type === 'countersink') cut += ` L${Rr(R)},${top}`;
    const blockL = `M12,${top} H${L(R)}${h.type === 'counterbore' ? ` V${top + hd} H${L(r)}` : h.type === 'countersink' ? ` L${L(r)},${top + hd}` : ''} V${blind ? bottom : 116} ${blind ? (ang ? `L${cx},${tipY} V124` : `H${cx} V124`) : 'V124'} H12 Z`;
    const blockR = `M${W - 12},${top} H${Rr(R)}${h.type === 'counterbore' ? ` V${top + hd} H${Rr(r)}` : h.type === 'countersink' ? ` L${Rr(r)},${top + hd}` : ''} V${blind ? bottom : 116} ${blind ? (ang ? `L${cx},${tipY} V124` : `H${cx} V124`) : 'V124'} H${W - 12} Z`;
    const v = (k, d = 6) => esc(D.t[k] || '—');
    const dim = (cls, d) => `<g class="dim dim-${cls}">${d}</g>`;
    const text = (x, y, s, anchor = 'middle') => `<text x="${x}" y="${y}" text-anchor="${anchor}">${s}</text>`;
    let s = `<path d="${blockL}" class="blk"/><path d="${blockR}" class="blk"/>`;
    if (!blind) s += `<path d="M12,116 H${L(r)} M${Rr(r)},116 H${W - 12}" class="brk"/>`;
    s += `<path d="M${cx},10 V${H - 4}" class="axis"/>`;
    // Diameter, across the bore below the head.
    const yd = top + hd + (bottom - top - hd) * 0.55;
    s += dim('dia', `<path d="M${L(r)},${yd} H${Rr(r)}"/><path d="M${L(r) + 4},${yd - 3} L${L(r)},${yd} L${L(r) + 4},${yd + 3} M${Rr(r) - 4},${yd - 3} L${Rr(r)},${yd} L${Rr(r) - 4},${yd + 3}"/>${text(cx, yd - 4, '⌀' + v('diameter'))}`);
    if (h.type !== 'none') s += dim('hdia', `<path d="M${L(R)},12 H${Rr(R)}"/><path d="M${L(R) + 4},9 L${L(R)},12 L${L(R) + 4},15 M${Rr(R) - 4},9 L${Rr(R)},12 L${Rr(R) - 4},15"/>${text(cx, 9, '⌀' + v('hdia'))}`);
    if (h.type === 'counterbore') s += dim('hdepth', `<path d="M${Rr(R) + 8},${top} V${top + hd} M${Rr(R) + 5},${top} H${Rr(R) + 11} M${Rr(R) + 5},${top + hd} H${Rr(R) + 11}"/>${text(Rr(R) + 14, top + hd / 2 + 3, v('hdepth'), 'start')}`);
    if (h.type === 'countersink') s += dim('hangle', `<path d="M${L(R) - 6},${top - 6} L${L(r)},${top + hd}" class="ext"/>${text(L(R) - 10, top + hd + 4, v('hangle') + '°', 'end')}`);
    if (blind) {
      const to = ang && e.drill_point.depth_to === 'tip' ? tipY : bottom;
      s += dim('depth', `<path d="M${L(R) - 18},${top} V${to} M${L(R) - 21},${top} H${L(R) - 15} M${L(R) - 21},${to} H${L(r) - 2}"/>${text(L(R) - 22, (top + to) / 2 + 3, v('depth'), 'end')}`);
      if (ang) s += dim('tip', `<path d="M${cx - 10},${bottom + 2} Q${cx},${tipY + 6} ${cx + 10},${bottom + 2}" class="ext"/>${text(cx + 16, tipY + 2, v('tip') + '°', 'start')}`);
    } else s += `<text x="${L(R) - 22}" y="${(top + 116) / 2 + 3}" text-anchor="end" class="note">All</text>`;
    if (e.reversed) s += `<text x="${W - 14}" y="${H - 2}" text-anchor="end" class="note">reversed</text>`;
    return `<div class="hole-diagram" aria-label="Section of the hole, with its dimensions"><svg viewBox="0 0 ${W} ${H}" width="${W}" height="${H}">${s}</svg></div>`;
  }

  // ───────── Inputs ─────────
  function num(s, what, unit, opts = {}) {
    const t = s.trim();
    if (!/^[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?$/.test(t)) return { err: `"${t}" isn't a number. Type a plain number${unit === '°' ? ' of degrees, like 90' : ' in mm, like 3.4'}.` };
    const v = Number(t);
    if (unit === '°') { if (!(v > 0 && v < 180)) return { err: `${what} must be above 0° and below 180°.` }; return { v }; }
    if (!(v > 0)) return { err: `${what} must be more than 0 mm.` };
    if (v > 1e6) return { err: `${what} must be at most 1,000,000 mm.` };
    return { v };
  }
  function input(k, v) {
    const D = S().dialog; if (!D || !D.sh) return;
    D.t[k] = v;
    if (k === 'name') { D.name = v; D.nameTyped = true; return; }
    const P = D.draft;
    const spec = { thickness: ['The thickness', 'mm'], diameter: ['The diameter', 'mm'], depth: ['The depth', 'mm'], tip: ['The tip angle', '°'], hdia: [`The ${P.head && P.head.type}'s diameter`, 'mm'], hdepth: ["The counterbore's depth", 'mm'], hangle: ["The countersink's angle", '°'] }[k];
    const r = num(v, spec[0], spec[1]); D.bad[k] = r.err || null;
    if (r.err) { A().render(); return; }
    if (k === 'thickness') P.thickness = r.v;
    if (k === 'diameter') P.diameter = r.v;
    if (k === 'depth') P.extent.depth = r.v;
    if (k === 'tip') P.extent.drill_point.angle = r.v;
    if (k === 'hdia') P.head.diameter = r.v;
    if (k === 'hdepth') P.head.depth = r.v;
    if (k === 'hangle') P.head.angle = r.v;
    // A value typed over the table's is custom (SolidWorks' Custom Sizing), until Restore.
    if (D.type === 'hole' && D.ui.tap !== 'simple' && ['diameter', 'hdia', 'hdepth', 'hangle'].includes(k)) D.custom[k] = true;
    apply();
  }
  function seg(k, v) {
    const D = S().dialog; if (!D || !D.sh) return; const P = D.draft;
    if (k === 'direction') P.direction = v;
    if (k === 'head') {
      if (P.head.type === v) return;
      P.head = v === 'none' ? { type: 'none' } : v === 'counterbore' ? { type: 'counterbore', diameter: null, depth: null } : { type: 'countersink', diameter: null, angle: null };
      delete D.custom.hdia; delete D.custom.hdepth; delete D.custom.hangle; D.bad.hdia = D.bad.hdepth = D.bad.hangle = null;
      fill(D); texts(D);
    }
    if (k === 'dp') { P.extent.drill_point = v === 'flat' ? { type: 'flat' } : { type: 'angle', angle: Number(D.t.tip) > 0 && Number(D.t.tip) < 180 ? Number(D.t.tip) : 118, depth_to: 'shoulder' }; texts(D); }
    if (k === 'to') P.extent.drill_point.depth_to = v;
    apply();
  }
  function dropMenu(el, k) {
    const D = S().dialog; const P = D.draft; const r = el.getBoundingClientRect();
    const tick = (on) => (on ? '✓ ' : '   ');
    let items = [];
    if (k === 'join') items = [['intersection', 'Sharp Offset', 'joinSharp'], ['arc', 'Rounded Offset', 'joinRound']].map(([v, l, ic]) => ({ label: tick(P.join === v) + l, icon: ic, run: () => { P.join = v; apply(); } }));
    if (k === 'extent') items = [['blind', 'Distance'], ['through_all', 'All']].map(([v, l]) => ({ label: tick(P.extent.type === v) + l, run: () => {
      if (P.extent.type === v) return;
      const rev = P.extent.reversed;
      P.extent = v === 'blind' ? { type: 'blind', depth: Number(D.t.depth) > 0 ? Number(D.t.depth) : 25, drill_point: { type: 'angle', angle: 118, depth_to: 'shoulder' }, reversed: rev } : { type: 'through_all', reversed: rev };
      D.bad.depth = D.bad.tip = null; texts(D); apply();
    } }));
    if (k === 'tap') items = ['simple', 'clearance', 'tapped'].map((t) => ({ label: tick(D.ui.tap === t) + TAP_LABEL[t], run: () => {
      D.ui.tap = t; if (t !== 'simple' && !sizes(t).includes(D.ui.size)) D.ui.size = 'M3';
      D.custom = {}; fill(D); apply();
    } }));
    if (k === 'size') items = sizes(D.ui.tap).map((z) => ({ label: tick(D.ui.size === z) + z, sub: D.ui.tap === 'tapped' ? '⌀' + row(TAP, z)[2] : '⌀' + row(CLEARANCE, z)[FIT_COL[D.ui.fit]], run: () => { D.ui.size = z; fill(D); apply(); } }));
    if (k === 'fit') items = ['fine', 'medium', 'coarse'].map((f) => ({ label: tick(D.ui.fit === f) + FIT_LABEL[f], sub: '⌀' + row(CLEARANCE, D.ui.size)[FIT_COL[f]], run: () => { D.ui.fit = f; fill(D); apply(); } }));
    MENU(r.left, r.bottom + 2, items, k === 'size' ? { cls: 'tall' } : undefined);
  }
  let MENU = () => {};
  function flip() { const D = S().dialog; if (!D || !D.sh) return; D.draft.extent.reversed = !D.draft.extent.reversed; apply(); }
  function restoreValues() { const D = S().dialog; fill(D, { restore: true }); apply(); }
  function useMatch(i) { const D = S().dialog; const m = matchesOf(D.draft)[+i || 0]; if (!m) return; D.ui = { tap: m.tap, size: m.size, fit: m.fit || 'medium' }; D.custom = {}; fill(D); apply(); }
  function removeFace(k) { const D = S().dialog; D.draft.faces = D.draft.faces.filter((x) => x !== k); D.activeBox = 'faces'; apply(); }
  function clearPositions() { const D = S().dialog; D.draft.sketch = null; apply(); }

  // A pick while a Shell or Hole dialog is open: into its one box, or refused in a toast saying why.
  function pick(what) {
    const app = A(); const D = S().dialog; const d = app.doc(); const P = D.draft;
    if (D.type === 'shell') {
      if (what.feature && what.kind == null) { app.toast('Faces takes faces of the body: click them in the canvas.', 'warn', 'err'); return; }
      if (what.word) { app.toast(`${what.word.toUpperCase()} can't go in Faces: a shell removes faces of the body.`, 'warn', 'err'); return; }
      if (what.kind !== 'face') { app.toast(`An ${what.kind} can't go in Faces: a shell removes faces. Pick a face of the body.`, 'warn', 'err'); return; }
      const f = what.ref;
      // The shell's own faces, the inside it makes, aren't its base's (shell.md §3).
      if (f.maker === D.featureId && !f.key || (f.inside && f.stable.startsWith(D.featureId))) { app.toast(`${what.id} is a face ${D.name} makes (${f.stable.slice(0, 34)}…), not one of its base's. Pick a face of Box.`, 'warn', 'err'); return; }
      if (f.maker.startsWith('h') && f.maker !== D.featureId) { app.toast(`${what.id} is a face a later feature makes, not one of Box's. Pick a face of Box.`, 'warn', 'err'); return; }
      // references::unstable's words.
      if (f.unstable) { app.toast(`${what.id} can't go in Faces: "${f.stable.slice(0, 30)}…" names a face, whose name is unstable (it came about as another element did, or is its number): an edit could make it another element.`, 'warn', 'err'); return; }
      if (!f.key) return;
      if (D.activeBox !== 'faces') D.activeBox = 'faces';
      const has = P.faces.includes(f.key);
      P.faces = has ? P.faces.filter((x) => x !== f.key) : [...P.faces, f.key];
      if (has) app.toast(`${what.id} (${Geo.BOX_SIDE[f.key]}) taken out of Faces`);
      apply(); return;
    }
    // Hole: Positions takes a sketch, or a flat face (or an origin plane) to sketch on.
    if (what.feature && what.kind == null) {
      const f = d.features.find((x) => x.id === what.feature);
      if (!f || f.type !== 'sketch') { app.toast(`${f ? f.name : what.feature} is a ${(A().FEATURE_KIND[f && f.type] || 'feature').toLowerCase()}: Positions takes a sketch, its points the holes.`, 'warn', 'err'); return; }
      const at = d.features.findIndex((x) => x.id === D.featureId);
      if (at >= 0 && d.features.findIndex((x) => x.id === f.id) > at) { app.toast(`${f.name} comes after ${D.name}: a hole's sketch is before it.`, 'warn', 'err'); return; }
      if (!d.skp[f.id]) { app.toast(`${f.name} isn't on the floor: this prototype drills from the sketches it places on the box (Mount points, or one you sketch here).`, 'warn', 'err'); return; }
      if (P.sketch && P.sketch !== f.id) app.toast(`Positions holds ${f.name} now, in place of ${A().featName(d, P.sketch)}.`);
      P.sketch = f.id; apply(); return;
    }
    // A face or a plane opens a new positions sketch; while Positions holds one, it's refused (P8.5's words).
    if (P.sketch && (what.kind === 'face' || (what.word && what.word.length === 2))) { app.toast(`Positions holds ${A().featName(d, P.sketch)}. Clear it (×) to sketch on another face, or Edit positions to change its points.`, 'warn', 'err'); return; }
    if (what.word && what.word.length === 2) { if (what.word !== 'xy') { app.toast('This prototype drills along z: sketch the positions on XY or a flat face across z.', 'warn', 'err'); return; } startPositions({ plane: 'XY' }); return; }
    if (what.kind === 'face') {
      if (what.ref.kind !== 'plane') { app.toast(`${what.id} is curved: hole positions are sketched on a flat face.`, 'warn', 'err'); return; }
      if (Math.abs(what.ref.normal[2]) < 0.5) { app.toast('This prototype drills along z: sketch the positions on the floor or another flat face across z.', 'warn', 'err'); return; }
      if (what.ref.unstable) { app.toast(`${what.id}'s name is unstable, so a sketch can't be placed on it: an edit could make it another element.`, 'warn', 'err'); return; }
      startPositions({ face: what.ref }); return;
    }
    app.toast(`An ${what.kind || 'axis'} can't go in Positions: pick a sketch, or a flat face to sketch on.`, 'warn', 'err');
  }

  // ───────── Positions: sketch mode with the Point tool, the Hole Wizard's Positions tab ─────────
  // The dialog is held while the sketch is open; Finish brings it back with the sketch in Positions,
  // and both stay in the dialog's transaction, so Cancel drops the sketch too (M6.13: Cancel restores the text).
  let held = null;
  function startPositions(on) {
    const D = S().dialog; const d = A().doc();
    held = D; S().dialog = null;
    let fr, faceName, plane;
    if (on.sketch) { const K = d.skp[on.sketch]; const pl = K.placed; fr = frameOf(pl); faceName = K.face; plane = 'Face'; }
    else if (on.face) { const f = on.face; fr = frameOf({ a: 2, value: f.frame.o.z, n: f.normal[2] }); faceName = f.stable; plane = 'Face'; }
    else { fr = { o: [0, 0, 0], U: [1, 0, 0], V: [0, 1, 0] }; faceName = null; plane = on.plane; }
    const n = d.features.filter((f) => f.type === 'sketch').length + 1;
    // Named as Create Sketch names a sketch, by count (P19).
    const name = on.sketch ? d.features.find((x) => x.id === on.sketch).name : 'Sketch' + n;
    SK.enter({ plane: plane === 'Face' ? 'Face' : plane, frame: plane === 'Face' ? fr : null, name, holeFor: { dialog: D, sketch: on.sketch || null, face: faceName, frame: fr, preview: previewOf(D) }, points: on.sketch ? clone(d.skp[on.sketch].points) : null });
  }
  function frameOf(pl) { return { o: [0, 0, pl.value], U: [1, 0, 0], V: [0, pl.n > 0 ? 1 : -1, 0] }; }
  // The hole drawn at each point and under the pointer: its widest circle, and its bore's.
  function previewOf(D) { const P = D.draft; return { r: P.diameter / 2, R: P.head.type === 'none' ? null : (P.head.diameter || 0) / 2 }; }
  function afterSketch(K, finished) {
    const app = A(); const d = app.doc(); const D = held; held = null; if (!D) return;
    S().dialog = D;
    if (finished) {
      const pts = Object.fromEntries(Object.entries(K.points).filter(([, p]) => !p.origin).map(([k, p], i) => [k.startsWith('pt') ? 'pc' + String(i + 1).padStart(6, '0') : k, p.construction ? { u: p.u, v: p.v, construction: true } : { u: p.u, v: p.v }]));
      const H = K.holeFor;
      app.edit((dd) => {
        if (H.sketch) { dd.skp[H.sketch].points = pts; return; }
        const n = dd.features.filter((f) => f.type === 'sketch').length + 1;
        const id = 's' + String(n).padStart(7, '0');
        const at = dd.features.findIndex((f) => f.id === D.featureId);
        const sk = { id, type: 'sketch', name: K.name, plane: H.face ? 'Face' : K.plane, inputs: H.face ? [lastSolid(dd, at >= 0 ? D.featureId : null).id] : [] };
        if (at >= 0) dd.features.splice(at, 0, sk); else dd.features.push(sk);
        dd.skp[id] = H.face ? { face: H.face, points: pts } : { plane: K.plane, points: pts };
        dd.sketchState[id] = 'under';
        D.draft.sketch = id;
      }, { noUndo: true, preview: true });
      apply();
      const n = Object.values(pts).filter((p) => !p.construction).length;
      app.toast(`${n} hole${n === 1 ? '' : 's'} at the points of ${K.name}.`, 'check');
    } else app.render();
  }

  // ───────── The canvas: the shell's thickness arrow and the hole's depth arrow ─────────
  let drag = null;
  function arrow() {
    const D = S().dialog; const d = A().doc(); if (!D || !D.sh || !d || !complete(D)) return null;
    const m = VP.model(); if (!m) return null;
    let base, dir, label, k;
    if (D.type === 'shell') {
      const P = D.draft; if (!P.faces.length) return null;
      // Across the first wall the shell keeps, at its middle (at its top edge when the top is open), from the
      // box's face to its offset: inward into the box, outward out of it.
      const k0 = ['y0', 'y1', 'x0', 'x1', 'bottom', 'top'].find((x) => !P.faces.includes(x)); if (!k0) return null;
      const [a, s] = KEY_AX[k0]; const pt = [0, 0, P.faces.includes('top') ? BOX.hi[2] : (BOX.lo[2] + BOX.hi[2]) / 2]; pt[a] = s < 0 ? BOX.lo[a] : BOX.hi[a];
      const v = [0, 0, 0]; v[a] = P.direction === 'inside' ? -s : s;
      base = new T.Vector3(...pt); dir = new T.Vector3(...v);
      label = fmt(P.thickness) + ' mm'; k = 'thickness';
    } else {
      const P = D.draft; const K = d.skp[P.sketch]; if (!K || !K.placed || P.extent.type !== 'blind') return null;
      const [pid, p] = Object.entries(K.points).filter(([, q]) => !q.construction).sort((x, y) => (x[0] < y[0] ? -1 : 1))[0] || [];
      if (!p) return null;
      const pl = K.placed; base = new T.Vector3(p.u, pl.n > 0 ? p.v : -p.v, pl.value);
      dir = new T.Vector3(0, 0, (P.extent.reversed ? 1 : -1) * pl.n);
      label = fmt(P.extent.depth) + ' mm'; k = 'depth'; void pid;
    }
    const a = VP.project(base), b = VP.project(base.clone().addScaledVector(dir, 10));
    const ppu = Math.hypot(b.x - a.x, b.y - a.y) / 10; if (ppu < 0.6) return null;
    const ux = (b.x - a.x) / (ppu * 10), uy = (b.y - a.y) / (ppu * 10);
    return { a, ux, uy, ppu, tip: { x: a.x + ux * 56, y: a.y + uy * 56 }, label, k };
  }
  // A hole that cuts nothing is marked at its point, as a pattern's instance is (P11), with the point's ID in a
  // tag: while the hole's dialog is open, or the hole is selected or hovered in the timeline.
  function marks() {
    const d = A().doc(); if (!d || d.kind !== 'enclosure' || !d.next || !d.next.geoParams) return '';
    const D = S().dialog; const id = D && D.sh && D.type === 'hole' ? D.featureId : S().selFeature || S().hoverFeature;
    const H = (d.next.geoParams.holes || []).find((x) => x.fid === id); if (!H) return '';
    let s = '';
    for (const h of H.list) {
      if (h.verdict !== 'changed_nothing') continue;
      const p = VP.project(new T.Vector3(h.x, h.y, H.zs)); if (p.z > 1 || p.z < -1) continue;
      const w = 6 * h.id.length + 6;
      s += `<g transform="translate(${(p.x - 8).toFixed(1)},${(p.y - 8).toFixed(1)})"><rect width="16" height="16" rx="3" fill="#2a1d0b" stroke="#ff7a0c"/><g transform="translate(2,2) scale(0.6)" stroke="#ff7a0c" fill="none" stroke-width="2.4" stroke-linecap="round">${ICONS.warn}</g></g>`
        + `<rect x="${(p.x - w / 2).toFixed(1)}" y="${(p.y + 11).toFixed(1)}" width="${w}" height="13" rx="3" fill="#212121" fill-opacity=".9"/><text x="${p.x.toFixed(1)}" y="${(p.y + 20.6).toFixed(1)}" fill="#cfcfcf" font-size="10" text-anchor="middle" font-family="JetBrains Mono, monospace">${h.id}</text>`;
    }
    return s;
  }
  function overlay() {
    const g = arrow(); if (!g) return marks();
    const col = drag ? '#ffffff' : '#4676ff'; const px = -g.uy, py = g.ux;
    const lx = g.tip.x + g.ux * 22 + 6, ly = g.tip.y + g.uy * 22;
    return `<line x1="${g.a.x}" y1="${g.a.y}" x2="${g.tip.x}" y2="${g.tip.y}" stroke="${col}" stroke-width="2.5"/>
      <path d="M${g.tip.x + g.ux * 12},${g.tip.y + g.uy * 12} L${g.tip.x + px * 6},${g.tip.y + py * 6} L${g.tip.x - px * 6},${g.tip.y - py * 6} Z" fill="${col}"/>
      <circle cx="${g.a.x}" cy="${g.a.y}" r="3.5" fill="${col}"/>
      <rect x="${lx}" y="${ly - 10}" width="${g.label.length * 6.6 + 12}" height="20" rx="4" fill="#212121" stroke="${col}"/><text x="${lx + 6}" y="${ly + 4}" fill="#fff" font-size="11.5" font-family="Inter Silico, Inter">${g.label}</text>` + marks();
  }
  function hit(e) {
    const g = arrow(); if (!g) return null;
    const r = document.getElementById('gl').getBoundingClientRect(); const m = { x: e.clientX - r.left, y: e.clientY - r.top };
    const dx = g.tip.x - g.a.x, dy = g.tip.y - g.a.y, L = dx * dx + dy * dy; let t = ((m.x - g.a.x) * dx + (m.y - g.a.y) * dy) / L; t = Math.max(0, Math.min(1, t));
    return Math.hypot(m.x - g.tip.x, m.y - g.tip.y) < 14 || Math.hypot(m.x - g.a.x - t * dx, m.y - g.a.y - t * dy) < 6 ? g : null;
  }
  function pointerDown(e) { const g = hit(e); if (!g) return false; const D = S().dialog; drag = { x: e.clientX, y: e.clientY, v0: g.k === 'thickness' ? D.draft.thickness : D.draft.extent.depth, g }; return true; }
  function pointerDrag(e) {
    if (!drag) return false; const g = drag.g;
    const dd = ((e.clientX - drag.x) * g.ux + (e.clientY - drag.y) * g.uy) / g.ppu;
    const v = Math.max(0.5, Math.round((drag.v0 + dd) * 2) / 2);
    const D = S().dialog; D.t[g.k] = String(v); input(g.k, String(v)); return true;
  }
  function pointerUp() { if (drag) { drag = null; VP.request(); } }
  const overHit = (e) => !!hit(e);

  // ───────── Panels: a shell's and a hole's properties ─────────
  function featureRows(d, f) {
    const P = d.sh[f.id];
    if (f.type === 'shell' && P) return prop('Faces', P.faces.map((k) => Geo.BOX_SIDE[k]).join(', ') + ` <span class="subdued">· ${P.faces.length}</span>`) + prop('Thickness', fmt(P.thickness) + ' mm') + prop('Direction', P.direction === 'inside' ? 'Inside' : 'Outside') + prop('Type', P.join === 'arc' ? 'Rounded Offset' : 'Sharp Offset') + prop('Base', esc(A().featName(d, f.inputs[0])));
    if (f.type === 'hole' && P) {
      const K = d.skp[P.sketch]; const n = K ? Object.values(K.points).filter((p) => !p.construction).length : 0;
      const h = P.head; const e = P.extent;
      return prop('Positions', `<span class="link" data-act="selectFeature" data-id="${P.sketch}">${esc(A().featName(d, P.sketch))}</span> · ${n} hole${n === 1 ? '' : 's'}`)
        + prop('Hole Type', HEAD_LABEL[h.type] + (h.type === 'counterbore' ? ` · ⌀${fmt(h.diameter)} × ${fmt(h.depth)} mm` : h.type === 'countersink' ? ` · ⌀${fmt(h.diameter)} × ${fmt(h.angle)}°` : ''))
        + prop('Diameter', fmt(P.diameter) + ' mm')
        + prop('Extents', e.type === 'blind' ? `Distance · ${fmt(e.depth)} mm${e.drill_point.type === 'angle' ? ` to the ${e.drill_point.depth_to}, ${fmt(e.drill_point.angle)}° point` : ', flat'}` : 'All') + (e.reversed ? prop('Direction', 'Reversed') : '')
        + prop('Base', esc(A().featName(d, f.inputs[0])));
    }
    if (f.type === 'sketch') { const K = d.skp[f.id]; return prop('Plane', K ? (K.face ? 'Face · ' + (/shell\.Face/.test(K.face) ? "the floor's offset" : 'the box') : K.plane) : f.plane) + prop('Definition', '<span style="color:var(--sk-under)">Under defined</span>') + prop('Points', K ? Object.keys(K.points).length : '4 lines') + prop('Dimensions', 'None'); }
    if (f.type === 'pad') return prop('Profile', `<span class="link" data-act="selectFeature" data-id="s0000001">Box outline</span> · 1 region`) + prop('Extent', 'Distance · 20 mm') + prop('Direction', 'Normal (+Z)');
    return '';
  }

  // ───────── Prototype states ─────────
  function openEnclosure(fresh, bare) {
    const S0 = S(); const kind = 'enclosure'; let d = S0.docs.find((x) => x.kind === kind);
    if (d && fresh) { S0.docs = S0.docs.filter((x) => x !== d); d = null; }
    if (!d) { d = A().makeDoc(kind, 'enclosure.silico', '~/Desktop/silico-samples/enclosure.silico', { bare }); S0.docs.push(d); }
    window.PROTO.activate(d);
    return d;
  }
  const at = (ms, fn) => setTimeout(fn, ms);
  // A steeper view than the iso one, so the floor's holes show past the walls (the user would orbit).
  const steep = () => VP.fitBox(VP.modelBox(), { az: 45 * DEG, el: 62 * DEG });
  const faceOf = (key, pred) => { const m = VP.model(); return m.faces.find((f) => f.key === key && (pred ? pred(f) : !f.inside)); };
  function protoState(k) {
    const app = A();
    if (k === '10') { openEnclosure(true); at(300, () => { const r = document.querySelector('[data-act="modifyMenu"]').getBoundingClientRect(); window.PROTO.modifyMenu(r); }); return true; }
    if (k === '10a') { openEnclosure(true); at(300, () => open('shell', 'h0000001')); return true; }
    if (k === '10b') { openEnclosure(true, true); at(300, () => open('shell', null)); return true; }
    if (k === '10c') {
      openEnclosure(true, true);
      at(300, () => { open('shell', null); const D = S().dialog; D.draft.faces = ['top', 'y0']; D.draft.direction = 'outside'; D.draft.join = 'intersection'; D.draft.thickness = 3; D.t.thickness = '3'; apply(); });
      return true;
    }
    if (k === '10d') {
      openEnclosure(true, true); A().doc().scenario = 'unstable'; A().evaluate(A().doc()); A().doc().built = A().doc().next; A().publish(A().doc());
      at(300, () => { open('shell', null); const D = S().dialog; D.draft.faces = ['top']; apply(); at(400, () => { const f = faceOf('x1'); pick({ kind: 'face', id: f.id, ref: f }); }); });
      return true;
    }
    if (k === '10e') { openEnclosure(true); at(300, () => { open('shell', 'h0000001'); seg('direction', 'outside'); }); return true; }
    if (k === '10f') { openEnclosure(true); at(300, () => { open('shell', 'h0000001'); input('thickness', '26'); }); return true; }
    if (k === '11a') { openEnclosure(true); steep(); at(300, () => open('hole', 'h0000002')); return true; }
    if (k === '11b') { openEnclosure(true); steep(); at(300, () => { open('hole', null); }); return true; }
    if (k === '11c') {
      openEnclosure(true);
      at(300, () => {
        open('hole', null); const D = S().dialog; D.ui = { tap: 'clearance', size: 'M4', fit: 'medium' }; seg('head', 'counterbore'); fill(D); apply();
        at(250, () => { const f = faceOf('bottom', (x) => x.inside); startPositions({ face: f }); at(350, () => SK.seedPoints([[-20, 0], [20, 0]], [0, 8])); });
      });
      return true;
    }
    if (k === '11d') {
      openEnclosure(true); steep();
      at(300, () => {
        open('hole', null); const D = S().dialog; D.ui = { tap: 'clearance', size: 'M4', fit: 'medium' }; D.draft.extent = { type: 'through_all', reversed: false }; seg('head', 'counterbore'); fill(D); apply();
        at(250, () => { const f = faceOf('bottom', (x) => x.inside); startPositions({ face: f }); at(350, () => { SK.seedPoints([[-20, 0], [20, 0]]); SK.finish(); }); });
      });
      return true;
    }
    if (k === '11e') {
      // A new hole at Mount points, the counterbores removed first: Tapped, M3, blind, its drill point to the tip.
      openEnclosure(true); steep();
      at(300, () => {
        A().edit((dd) => { dd.features = dd.features.filter((f) => f.id !== 'h0000002'); delete dd.sh.h0000002; }, { label: 'Delete M3 counterbore, normal fit' });
        at(300, () => { open('hole', null); const D = S().dialog; D.draft.sketch = 's0000002'; D.ui = { tap: 'tapped', size: 'M3', fit: 'medium' }; fill(D); D.draft.extent = { type: 'blind', depth: 3, drill_point: { type: 'angle', angle: 118, depth_to: 'tip' }, reversed: false }; texts(D); apply(); });
      });
      return true;
    }
    if (k === '11f') {
      openEnclosure(true); steep();
      at(300, () => { open('hole', 'h0000002'); useMatch(); const D = S().dialog; D.draft.extent = { type: 'blind', depth: 3, drill_point: { type: 'flat' }, reversed: false }; texts(D); apply(); input('hdia', '6.5'); D.t.hdia = '6.5'; app.render(); });
      return true;
    }
    if (k === '11g') {
      openEnclosure(true); steep();
      at(300, () => { A().edit((dd) => { dd.skp.s0000002.points.pb000005 = { u: 52, v: 0 }; }, { label: 'Mount points: a point off the box' }); at(300, () => open('hole', 'h0000002')); });
      return true;
    }
    return false;
  }

  window.SH = { features, params, sketches, children, evaluate, open, renderDialog: (d) => (S().dialog.type === 'shell' ? renderShell(d) : renderHole(d)), ok, input, seg, dropMenu, flip, restoreValues, useMatch, removeFace, clearPositions, pick,
    startPositions, afterSketch, selected, overlay, pointerDown, pointerDrag, pointerUp, overHit, featureRows, protoState, openEnclosure, highlight, profileOf,
    editPositions() { const D = S().dialog; if (D && D.draft.sketch) startPositions({ sketch: D.draft.sketch }); },
    setMenu(fn) { MENU = fn; }, get held() { return held; },
    defaultGeo() { const d = { kind: 'enclosure', features: features(), sh: params(), skp: sketches(), scenario: null }; const health = {}; d.features.forEach((f) => { health[f.id] = 'healthy'; }); return evaluate(d, health, []); } };
  void pad;
})();
