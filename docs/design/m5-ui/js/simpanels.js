/* The Simulation workspace's panes: its toolbar, browser rows, right pane, legend, and status, and
   the prototype's states s1 to s24. Each is drawn from state, in the approved prototype's own
   components (styles.css); simulate.css adds only what those don't have. */
(function () {
  const X = window.SIMX; const { A, S, F, V, RES, MATERIALS, esc, fmt, $, doc } = X;
  const kbd = A.kbd;
  const prop = (k, v) => `<div class="prop"><span class="k">${esc(k)}</span><span class="v">${v}</span></div>`;
  const section = (t) => `<div class="section">${esc(t)}</div>`;
  const btn = (label, act, v, o = {}) => `<button class="btn ${o.cls || 'btn-secondary'}" data-sim="${act}" data-v="${esc(v == null ? '' : v)}" ${o.tip ? `data-tip="${esc(o.tip)}"` : ''} ${o.tipd ? `data-tipd="${esc(o.tipd)}"` : ''}>${o.icon ? icon(o.icon) + ' ' : ''}${esc(label)}</button>`;
  const head = (ic, title, sub) => `<div class="prop-head"><div class="ph-icon">${icon(ic)}</div><div><div class="ph-title">${esc(title)}</div><div class="ph-sub">${sub}</div></div></div>`;

  // ───────── Commands: in the search and the shortcut sheet with the rest ─────────
  const C = {
    simWorkspace: ['Simulation workspace', 'simStudy', 'Studies of the part: what it is made of, what holds it, and what pushes on it'],
    simDesign: ['Design workspace', 'body', 'Back to modeling. The solver goes on working'],
    simStudyNew: ['New Study', 'simStudy', 'A static stress study of the body in the canvas'],
    simMaterial: ['Material', 'simMaterial', "Body1's material, which every study of it uses"],
    simFixture: ['Fixture', 'simFixture', 'Faces that are held: fixed, or sliding in their own plane'],
    simForce: ['Force', 'simForce', 'A force on one or more faces, in newtons'],
    simPressure: ['Pressure', 'simPressure', 'A pressure on faces, in MPa'],
    simGravity: ['Gravity', 'simGravity', "The body's own weight. Needs a density"],
    simMesh: ['Mesh', 'simMesh', 'How small the elements are. Made on its own if you have not'],
    simRun: ['Run Study', 'simRun', 'Meshes, solves, and opens the results, in the background'],
    simCancel: ['Cancel a study', 'stop', 'Stops the solver. The last results stay'],
    simCopy: ['Copy Study', 'copy', 'A second study with the same set-up, to compare loads'],
  };
  for (const [id, [label, ic, desc]] of Object.entries(C)) A.CMD[id] = { label, keys: id === 'simCancel' ? ['Esc'] : [], group: 'Simulation', icon: ic, desc };
  function command(id) {
    const d = doc(); if (!d) { A.toast('Open a part first.'); return; }
    if (id === 'simDesign') { leave(); return; } if (id === 'simCancel') { if (X.job()) X.cancelRun(); else A.toast('No study is running.'); return; } if (V.ws !== 'sim') enter();
    const dlg = { simStudyNew: 'study', simMaterial: 'material', simFixture: 'fixture', simForce: 'force', simPressure: 'pressure', simGravity: 'gravity', simMesh: 'mesh' }[id];
    if (dlg) X.openDialog(dlg); else if (id === 'simRun') X.run(); else if (id === 'simCopy') copyStudy();
  }
  function enter() { if (S.dialog) { A.toast('Finish or cancel the dialog first.'); return; } V.ws = 'sim'; S.sel = []; S.selRow = S.selFeature = null; A.syncHighlight(); A.render(); }
  function leave() { if (S.dialog) { A.toast('Finish or cancel the dialog first.'); return; } V.ws = 'design'; V.playing = false; V.phase = 1; S.sel = []; S.selRow = S.selFeature = null; V.hover = null; A.syncHighlight(); A.render(); }
  function copyStudy() { const d = doc(), st = X.active(d); if (!st) { A.toast('Make a study first.'); return; } let name = ''; X.change((s) => { const c = JSON.parse(JSON.stringify(st)); c.id = X.newId(s, 'st'); c.name = name = X.nextName(s.studies, 'Static'); s.studies.push(c); s.active = c.id; S.expanded['sim-st-' + c.id] = true; }, 'Copy ' + st.name); V.tab = 'setup'; A.render(); A.toast(`${name} is a copy of ${st.name}, ready to change.`, 'check'); }

  // ───────── Toolbar: the workspace's menu, then SETUP and RESULTS (U1) ─────────
  const wsButton = (name) => `<button class="tb-ws sim-ws" data-sim="wsMenu" aria-haspopup="menu" data-tip="Workspace" data-tipd="Design makes the part. Simulation studies it">${name} ${icon('down')}</button>`;
  function tb(id, o = {}) { const [label, ic, desc] = o.def || C[id]; return `<button class="tb-btn ${o.on ? 'on' : ''} ${o.toggle ? 'toggle-on' : ''}" data-sim="${o.act || 'cmd'}" data-v="${o.v || id}" ${o.off ? 'disabled' : ''} aria-label="${esc(label)}" ${o.toggle != null ? `aria-pressed="${!!o.toggle}"` : ''} data-tip="${esc(label)}" data-tipd="${esc(o.why || desc || '')}">${icon(o.icon || ic, 'lg')}</button>`; }
  const panel = (label, html) => `<div class="tb-panel"><div class="tb-row">${html}</div><span class="tb-label">${label}</span></div>`;
  function runButton(d, st) {
    const j = X.job(); if (j) return `<button class="btn-finish sim-run busy" data-sim="cancelRun" data-tip="Cancel the run" data-tipk="Esc" data-tipd="The last results stay as they are"><span class="spinner"></span><span>Cancel ${esc(j.name)}</span></button>`;
    if (!st) return `<button class="btn-finish" data-sim="cmd" data-v="simStudyNew" ${X.ours() ? 'disabled' : ''}>${icon('plus')}<span>New Study</span></button>`;
    const R = X.check(d, st), n = X.stops(R), w = X.warns(R), run = X.lastRun(d, st), now = run && !X.isStale(d, st, run);
    if (!n && X.failOf(d, st)) return `<button class="btn-finish sim-run now" data-sim="run" data-tip="Run again" data-tipd="It stopped on these same inputs, so it will most likely stop again">${icon('simRun')}<span>Run again</span></button>`;
    if (n) return `<button class="btn-finish sim-run stop" data-sim="run" data-tip="${n} thing${n > 1 ? 's stop' : ' stops'} this study" data-tipd="Click to see the list">${icon('error')}<span>Run</span><span class="sim-count">${n}</span></button>`;
    return `<button class="btn-finish sim-run ${now ? 'now' : ''}" data-sim="run" data-tip="${now ? 'Run again' : 'Run ' + esc(st.name)}" data-tipd="${now ? 'The results are current: running again gives the same numbers' : w ? w + ' warning' + (w > 1 ? 's' : '') + ', which won\'t stop it' : 'Nothing stops it. It runs in the background'}">${icon(now ? 'check' : w ? 'warn' : 'simRun')}<span>${now ? 'Up to date' : 'Run'}</span></button>`;
  }
  function toolbar(d) {
    if (!X.on()) return null; const st = X.active(d), run = st && X.lastRun(d, st), res = V.tab === 'results' && run && !X.ours(); const off = !st;
    const tabs = `<div class="tb-tabs" role="tablist">${wsButton('Simulation')}
      <button class="tb-tab ${res ? '' : 'active'}" role="tab" data-sim="tab" data-v="setup">Setup</button><button class="tb-tab ${res ? 'active' : ''}" role="tab" data-sim="tab" data-v="results" ${run ? '' : 'disabled'} data-tip="${run ? 'Results' : 'No results yet'}" data-tipd="${run ? '' : 'Run the study first'}">Results</button></div>`;
    const what = res && X.shown(d, st); const why = 'Make a study first';
    const T = (k, label, ic, desc) => tb(null, { def: [label, ic, desc], act: 'toggle', v: k, toggle: !!V[k] });
    const panels = res
      ? panel('Result', ['stress', 'move', 'factor'].map((k) => tb(null, { def: [RES[k].name, RES[k].icon, k === 'factor' && !run.factor ? 'Needs a yield strength' : 'Shows it on the part'], act: 'show', v: k, toggle: what === k, off: k === 'factor' && !run.factor })).join(''))
        + panel('Shape', T('outline', 'Undeformed outline', 'simOutline', 'The part as it is before the load, in outline') + tb(null, { def: [V.playing ? 'Pause' : 'Play the movement', V.playing ? 'simPause' : 'simRun', 'Back and forth, drawn in between: a static study has no time in it'], act: 'play', v: '', toggle: V.playing }))
        + panel('Show', T('high', what === 'factor' ? 'Smallest value' : 'Highest value', 'simHigh', 'Its label, at its spot') + (what === 'move' ? '' : T('low', what === 'factor' ? 'Largest value' : 'Lowest value', 'simLow', 'Its label, at its spot')) + T('bands', 'Bands', 'simBands', 'Eight flat colours in place of a smooth scale') + T('glyphs', 'Loads and fixtures', 'simGlyphs', 'Their symbols on the part') + T('mesh', 'Mesh', 'simMesh', 'The elements over the result'))
        + panel('Inspect', tb(null, { def: ['Clear probes', 'simProbe', V.probes.length ? 'Takes away the probes on the part' : 'Click the part to leave a probe; this takes them away'], act: 'clearProbes', v: '', off: !V.probes.length }))
      : panel('Study', tb('simStudyNew', { on: X.ours() && S.dialog.type === 'study' }) + tb('simCopy', { off, why: off ? why : null })) + panel('Material', tb('simMaterial', { on: X.ours() && S.dialog.type === 'material' }))
        + panel('Fixtures', tb('simFixture', { off, why: off ? why : null, on: X.ours() && S.dialog.type === 'fixture' })) + panel('Loads', ['simForce', 'simPressure', 'simGravity'].map((c) => tb(c, { off, why: off ? why : null, on: X.ours() && 'sim' + S.dialog.type[0].toUpperCase() + S.dialog.type.slice(1) === c })).join(''))
        + (V.later ? `<div class="tb-panel sim-later"><div class="tb-row">${[['Contact', 'simLink'], ['Bolted joint', 'simBolt']].map(([n, ic]) => tb(null, { def: [n, ic, 'Later. It joins two bodies, and its design comes first'], act: 'noop', off: true })).join('')}</div><span class="tb-label">Connections</span></div>` : '')
        + panel('Mesh', tb('simMesh', { off, why: off ? why : null, on: X.ours() && S.dialog.type === 'mesh' }) + tb(null, { def: ['Show the mesh', 'eye', off ? why : X.sizeOf(st) >= X.TOO_BIG ? 'These elements are too large to follow the holes' : 'The elements a run would use, on the part'], act: 'toggle', v: 'mesh', toggle: V.mesh && !!st && X.sizeOf(st) < X.TOO_BIG, off: off || X.sizeOf(st) >= X.TOO_BIG }))
        + panel('Select', tb(null, { def: ['Faces', 'selFace', 'A study takes faces only: an edge or a corner has no area to push on'], act: 'noop', toggle: true }));
    return tabs + `<div class="tb-panels">${panels}<div class="tb-finish">${runButton(d, st)}</div></div>`;
  }

  const DEEP = 2.6; // a study's own rows, a little less than a level in, so their values fit the browser's 248 px
  // ───────── Browser: the body with its material, then each study with what it holds (U2, U3) ─────────
  function mark(d, st) { const R = X.check(d, st); const run = X.lastRun(d, st), f = X.failOf(d, st); if (f) return ['error', f.kind === 'mesh' ? "Its mesh couldn't be made" : 'The solver stopped']; if (X.stops(R) && (st.fixtures.length || st.loads.length)) return ['error', R.find((r) => r.state === 'stop').text]; if (X.isStale(d, st, run)) return ['warn', 'Its results are from before a change']; return [null, '']; }
  function browser(d, row) {
    const E = S.expanded, m = d.p.sim && d.p.sim.mat, g = X.body(d); let h = '';
    h += row({ id: 'root', depth: 0, caret: E.root, icon: 'doc', name: d.file.replace('.silico', ''), meta: A.dirty(d) ? 'unsaved' : '', mark: d.problems.some((p) => p.severity === 'error') ? 'error' : null, markTip: "Click to see what's wrong", act: 'rootRow', selected: S.selRow === 'root' }); if (!E.root) return h;
    h += row({ id: 'bodies', depth: 1, caret: E.bodies, icon: 'folder', name: 'Bodies', meta: g ? '' : '0' });
    if (E.bodies) { h += g ? row({ id: 'body1', depth: 2, icon: 'body', name: 'Body1', meta: '1 solid', eye: S.vis.body, hidden: !S.vis.body, selected: S.selRow === 'body1', act: 'bodyRow' }) : '<div class="tree-empty">No solid body yet.</div>'; if (g) h += row({ id: 'sim-mat', depth: DEEP, icon: 'simMaterial', name: m ? m.name : 'No material', selected: S.selRow === 'sim-mat' }); }
    const act = X.active(d);
    for (const st of X.studies(d)) {
      const id = 'sim-st-' + st.id, open = E[id] !== false && st === act; const [mk, tip] = mark(d, st); const run = X.lastRun(d, st), stale = X.isStale(d, st, run), j = X.job();
      h += row({ id, depth: 1, caret: st === act ? open : null, icon: 'simStudy', name: st.name, meta: j && j.sid === st.id ? 'running' : st === act ? 'open' : run ? X.glance(run, 'stress') : '', mark: mk, markTip: tip, selected: S.selRow === id });
      if (!open) continue;
      h += row({ id: 'sim-fx', depth: 2, caret: st.fixtures.length ? E['sim-fx'] !== false : null, icon: 'simFixture', name: 'Fixtures', meta: st.fixtures.length ? '' : 'none' });
      if (E['sim-fx'] !== false) for (const f of st.fixtures) h += item(d, row, f, 'simFixture', faceWords(d, f.faces), g);
      h += row({ id: 'sim-ld', depth: 2, caret: st.loads.length ? E['sim-ld'] !== false : null, icon: 'simForce', name: 'Loads', meta: st.loads.length ? '' : 'none' });
      if (E['sim-ld'] !== false) for (const l of st.loads) h += item(d, row, l, X.DICON[l.kind], X.loadWords(l), g);
      if (V.later) h += `<div class="sim-later">${row({ id: 'sim-cn', depth: 2, icon: 'simLink', name: 'Connections', meta: 'later' })}</div>`;
      h += row({ id: 'sim-mesh', depth: 2, icon: 'simMesh', name: 'Mesh', meta: `${fmt(X.sizeOf(st))} mm${X.meshed(d, st) || (j && j.sid === st.id) ? '' : ', not made'}`, selected: S.selRow === 'sim-mesh' });
      h += row({ id: 'sim-res', depth: 2, caret: run ? E['sim-res'] !== false : null, icon: 'simStress', name: 'Results', meta: run ? (stale ? 'out of date' : '') : 'none yet', mark: stale ? 'warn' : null });
      if (run && E['sim-res'] !== false) for (const k of ['stress', 'move', 'factor']) h += row({ id: 'sim-show-' + k, depth: DEEP, icon: RES[k].icon, name: RES[k].name, meta: X.glance(run, k), selected: V.tab === 'results' && !S.selRow && !S.sel.length && X.shown(d, st) === k });
    }
    if (!X.studies(d).length) h += '<div class="tree-empty" style="padding-left:30px">No study yet. New Study starts one.</div>';
    return h;
  }
  function item(d, row, x, ic, meta, g) { const lost = (x.faces || []).some((s) => !X.faceOf(g, s)); return row({ id: 'sim-it-' + x.id, depth: DEEP, icon: x.kind === 'slider' ? 'simSlider' : ic, name: x.name, meta: lost ? '' : esc(meta), err: lost, mark: lost ? 'error' : null, markTip: 'A face it names is gone', selected: S.selRow === 'sim-it-' + x.id || (X.ours() && S.dialog.id === x.id) }); }
  const faceWords = (d, faces) => { const g = X.body(d); const f = faces.map((s) => X.faceOf(g, s)).filter(Boolean); return f.length === 1 ? f[0].id : faces.length + ' faces'; };
  // In Design a document's studies are one row, which opens this workspace on it.
  function designRows(d, row) { const L = X.studies(d); if (!L.length) return ''; const M = L.map((st) => [st, ...mark(d, st)]), bad = M.find((m) => m[1] === 'error') || M.find((m) => m[1] === 'warn'); return row({ id: 'sim-all', depth: 1, icon: 'simStudy', name: 'Studies', meta: bad && bad[1] === 'warn' ? 'out of date' : L.length, mark: bad ? bad[1] : null, markTip: bad ? `${bad[0].name}: ${bad[2]}` : '' }); }

  // ───────── Right pane ─────────
  const MARK = { stop: ['error', 'err-text', 'Stops a run'], warn: ['warn', 'warn-text', "Warns, and doesn't stop a run"], ok: ['check', '', 'In order'], todo: ['info', 'subdued', 'A run does it'] };
  function checkList(d, st, R) {
    return `<div class="sim-check ${performance.now() - V.flash < 1200 ? 'flash' : ''}">` + R.map((r) => {
      const [ic, cls, tip] = MARK[r.state]; let extra = '';
      if (r.id === 'held' && r.state === 'stop') { const free = R.free || []; extra = st.fixtures.length ? `<div class="sim-motions">${free.map((m, i) => `<button class="${m.label === (V.free && free.some((q) => q.label === V.free.label) ? V.free.label : free[0].label) ? 'on' : ''}" data-sim="motion" data-v="${i}" data-tip="Show it moving">${esc(m.label)}</button>`).join('')}</div>` : ''; }
      return `<div class="sim-ck ${r.state}"><span class="${cls}" data-tip="${tip}">${icon(ic)}</span><div class="sim-ck-t"><div>${esc(r.text)}</div>${r.sub ? `<div class="s">${esc(r.sub)}</div>` : ''}</div>${r.btn ? btn(r.btn.label, r.btn.act, r.btn.v) : ''}${extra}</div>`;
    }).join('') + '</div>';
  }
  function studyPanel(d, st) {
    const R = X.check(d, st), j = X.job(), n = X.stops(R), w = X.warns(R), run = X.lastRun(d, st), f = X.failOf(d, st);
    const words = n ? `<span class="err-text">${n} thing${n > 1 ? 's stop' : ' stops'} it</span>` : w ? `<span class="warn-text">Can run, with ${w} warning${w > 1 ? 's' : ''}</span>` : j && j.sid === st.id ? 'Nothing stops it' : f ? 'Nothing else stops it' : 'Ready to run';
    let h = head('simStudy', st.name, 'Static stress · Body1');
    if (j && j.d === d && j.sid === st.id) h += section('Running') + phases(j);
    else if (f) h += failCard(d, st, f);
    h += section('Check') + `<div class="sim-ck-head">${words}</div>` + checkList(d, st, j && j.sid === st.id ? R.filter((r) => r.id !== 'mesh') : R);
    const lost = R.find((r) => r.code === 'reference_broken'); if (lost) h += lostCard(d, st, lost);
    if (run && !j) { const stale = X.isStale(d, st, run); h += section('Last results') + prop('Highest stress', X.MPa(run.max)) + prop('Displacement', X.sig(run.far) + ' mm') + prop('Safety factor', run.factor ? 'smallest ' + X.factorWords(run.factor) : 'needs a yield strength') + prop('Are they current', stale ? '<span class="warn-text">No, from before a change</span>' : 'Yes') + `<div class="sim-acts">${btn('Open the results', 'tab', 'results')}</div>`; }
    return `<div class="panel-title">Study</div><div class="panel-body">${h}<div class="hint-block">The study belongs to ${esc(d.file)} and is saved with it. Meshes and results aren't: a run makes them again.</div></div>`;
  }
  function phases(j) {
    const el = (performance.now() - j.t0) / 1000;
    return `<div class="sim-phases">${X.PH.map(([id, label], i) => { const past = i < j.at, now = i === j.at; const word = id === 'mesh' ? (j.skipped ? 'kept from before' : past ? `${fmt(j.n.elements, 0)} elements` : '') : id === 'solve' && (now || past) ? `${fmt(j.n.unknowns, 0)} unknowns` : ''; return `<div class="sim-ph ${past ? 'past' : now ? 'now' : ''}">${past ? icon('check') : now ? '<span class="spinner"></span>' : '<span class="sim-dot"></span>'}<span>${label}</span><span class="subdued">${word}</span><span class="t">${past && j.took[id] ? fmt(j.took[id], 1) + ' s' : now ? Math.round(j.t * 100) + '%' : ''}</span>${now ? `<span class="progress"><i style="width:${j.t * 100}%"></i></span>` : ''}</div>`; }).join('')}</div>
      <div class="sim-acts"><span class="subdued">${fmt(el, 1)} s so far</span><span style="flex:1"></span><button class="btn btn-danger" data-sim="cancelRun">Cancel ${kbd(['Esc'])}</button></div>
      <div class="hint-block">You can go on working. A change made now puts these results out of date when they arrive.</div>`;
  }
  const json = (o) => `<button class="btn btn-ghost" data-act="copy" data-text="${esc(JSON.stringify(o))}" data-tip="Copies the structured error an agent receives">Copy as JSON</button>`;
  function card(o) { return `<div class="err-card ${o.cls || ''}" role="alert"><div class="ec-head">${icon(o.cls === 'warn' ? 'warn' : 'error')}<span class="t">${esc(o.title)}</span>${o.code ? `<span class="ec-code" data-tip="The error's code, as agents receive it">${o.code}</span>` : ''}</div><div class="ec-body"><p>${esc(o.text)}</p>${o.kv ? `<div class="ec-kv">${o.kv.map(([k, v]) => `<span class="k">${k}</span><span>${v}</span>`).join('')}</div>` : ''}${o.fix ? `<div class="ec-fix">${esc(o.fix)}</div>` : ''}${o.more || ''}<div class="ec-actions">${o.acts || ''}</div></div></div>`; }
  function failCard(d, st, f) {
    const size = fmt(f.h) + ' mm', chip = (t) => `<span class="el-chip">${t}</span>`;
    if (f.kind === 'mesh') { const g = X.body(d); const ids = X.tooTight(g).map((x) => x.id); const text = `Elements of ${size} can't follow the holes, which are 5.5 mm across: the mesh folds over itself there. The faces are marked in the canvas.`, fix = 'Use smaller elements: 3 mm is the automatic size.';
      return card({ title: 'The mesh failed', code: 'mesh_failed', text, kv: [['Study', esc(st.name)], ['Faces', ids.map(chip).join(' ')], ['Parameter', `mesh.size = ${size}`]], fix, acts: btn('Use the automatic size', 'autoMesh') + btn('Mesh…', 'dlg', 'mesh', { cls: 'btn-ghost' }) + json({ code: 'mesh_failed', study: st.id, elements: ids, parameter: 'mesh.size', cause: text, suggestion: fix }) }); }
    const need = fmt(f.n.gb, 0), text = `CalculiX stopped after ${fmt(f.seconds, 1)} s: it asked for ${need} GB of memory, and 16 GB is free. ${fmt(f.n.elements, 0)} elements make ${fmt(f.n.unknowns, 0)} unknowns.`, fix = 'Use larger elements. Halving their size makes about eight times as many.';
    return card({ title: 'Out of memory', code: 'solver_failed', text, kv: [['Study', esc(st.name)], ['Parameter', `mesh.size = ${size}`]], fix, acts: btn('Use the automatic size', 'autoMesh') + btn(V.log ? 'Hide the solver’s log' : 'The solver’s log', 'log', '', { cls: 'btn-ghost' }) + json({ code: 'solver_failed', study: st.id, parameter: 'mesh.size', cause: text, suggestion: fix }) }) + (V.log ? `<pre class="sim-log mono">reading the mesh: ${fmt(f.n.nodes, 0)} nodes, ${fmt(f.n.elements, 0)} C3D10\nnumber of equations: ${fmt(f.n.unknowns, 0)}\nfactoring the system of equations\nallocating ${need}.0 GB\n*ERROR: no memory left\nexit code 201</pre><div class="hint-block">Example text: the solver's real words come with its worker.</div>` : '');
  }
  function lostCard(d, st, r) { const x = X.find(d, r.btn.v); const near = /pocket/.test(r.names[0]) ? X.tooTight(X.body(d)).filter((q) => !x.x.faces.includes(q.stable)).slice(0, 2) : []; const why = X.lostWhy(d, r.names[0]), fid = r.names[0].split('.')[0], f = d.features.find((q) => q.id === fid), many = r.names.length > 1; const text = `${many ? 'These faces no longer exist' : 'This face no longer exists'}: ${why}. Silico keeps ${many ? 'their names' : 'its name'}, and never moves a fixture or a load to another face on its own.`, fix = `${f && d.suppressed[fid] ? `Unsuppress ${f.name}, or pick` : 'Pick'} the ${many ? 'faces' : 'face'} it should hold now.`; return card({ title: r.text, code: 'reference_broken', text, kv: [['Study', esc(st.name)], ['Faces', r.names.map((q) => `<span class="mono">${esc(q)}</span>`).join('<br>')], ['Parameter', `<span class="mono">${x.type === 'fixture' ? 'fixtures' : 'loads'}.${x.x.id}.faces</span>`]], fix, more: near.map((q, i) => `<div class="cand"><div class="c-main"><span class="mono">${esc(q.stable)}</span><span class="why">${i ? '' : 'Closest · '}${q.id}, a hole of the same size</span></div>${btn('Use', 'useFace', JSON.stringify([x.x.id, r.names[0], q.stable]))}</div>`).join(''), acts: btn(`Edit ${x.x.name}…`, 'edit', x.x.id) + (f && d.suppressed[fid] ? btn('Unsuppress ' + f.name, 'unsuppress', fid, { cls: 'btn-ghost' }) : '') + json({ code: 'reference_broken', study: st.id, elements: r.names, candidates: near.map((q) => q.stable), parameter: 'faces', cause: text, suggestion: fix }) }); }

  // Results: the three numbers worth reading, what they're measured against, and whether the loads balance (U6, U9, U12, U13).
  function resultsPanel(d, st, run) {
    const stale = X.isStale(d, st, run); const past = run.sy && run.max > run.sy; let h = head('simStress', st.name, `Static stress · ran in ${fmt(run.seconds, 1)} s`);
    if (stale) h = head('simStress', st.name, `<span class="warn-text">Out of date</span> · ran before ${X.changes(d, st, run).length > 1 ? 'these changes' : 'this change'}`) + `<div class="sim-changes">${X.changes(d, st, run).map((c) => prop(c.what, esc(c.text))).join('')}</div>`;
    if (past) h += card({ cls: 'warn', title: 'Past the yield strength', text: `The highest stress is ${X.MPa(run.max)}, and ${run.inputs.mat.name} yields at ${fmt(run.sy)} MPa. A linear study's numbers don't hold there: the real part would give, so the stress shown is too high and the movement too small.` });
    if (run.where.doubt) h += card({ cls: 'warn', title: "The highest stress won't settle", text: run.where.doubt === 'corner' ? 'It lies on a sharp inner corner, where the number keeps rising as the elements shrink. Read the stress a few elements away, or round the corner.' : "It lies along a fixture's edge, which is stiffer than any real support. Read the stress a few elements away.", acts: btn('Halve the elements and run', 'finer') });
    h += section('Highest and lowest') + prop('Highest stress', `${X.MPa(run.max)} <span class="subdued">${esc(run.where.words)}</span>`) + prop('Lowest stress', X.MPa(run.min)) + prop('Displacement', `${X.sig(run.far)} mm <span class="subdued">at the free end</span>`);
    h += prop('Safety factor', run.factor ? `smallest ${X.factorWords(run.factor)}` : 'no yield strength') + (run.factor ? `<div class="hint-block">${fmt(run.sy)} MPa, the yield strength of ${esc(run.inputs.mat.name)}, over the highest von Mises stress. It says nothing of fatigue, impact, buckling, or a wrong load.</div>` : '');
    h += section('Do the loads balance') + balance(run); const c = run.inputs;
    if (V.probes.length) h += section('Probes') + '<div class="sim-probe sim-probe-h"><span></span><span>Value</span><span>At X, Y, Z in mm</span></div>' + V.probes.map((p, i) => `<div class="sim-probe"><span class="n">${i + 1}</span><span>${X.valueAt(run, X.shown(d, st), p.p)}</span><span class="subdued mono">${p.p.toArray().map((v) => fmt(v, 1)).join(', ')}</span><button class="ab-btn" data-sim="dropProbe" data-v="${i}" aria-label="Remove probe ${i + 1}" data-tip="Remove">${icon('close')}</button></div>`).join('');
    h += section('Worked from') + prop('Material', esc(c.mat.name)) + prop('Elements', `${fmt(run.n.elements, 0)} at ${fmt(run.h)} mm`) + prop('Nodes', fmt(run.n.nodes, 0)) + (V.probes.length ? '' : '<div class="hint-block">Move over the part to read a value. Click to leave a probe there.</div>');
    return `<div class="panel-title">Results</div><div class="panel-body">${h}</div>`;
  }
  function balance(run) {
    const top = Math.max(...run.parts.map((q) => q.v.length()), run.sum.length()), places = top >= 1000 ? 0 : top >= 100 ? 1 : 2; const z = (v) => (Math.abs(v) < 0.5 * 10 ** -places ? '0' : fmt(v, places)); const r = (name, v, cls) => `<tr class="${cls || ''}"><td>${esc(name)}</td>${[v.x, v.y, v.z].map((q) => `<td>${z(q)}</td>`).join('')}</tr>`; const back = run.sum.clone().negate(); const fx = run.inputs.st.fixtures; const g = Geo.buildBracket(run.inputs.geo), held = (x) => x.faces.reduce((a, s) => a + (X.faceOf(g, s) || { area: 0 }).area, 0), all = fx.reduce((a, x) => a + held(x), 0) || 1; // a made-up share, by area
    return `<table class="sim-table"><thead><tr><th>Force, N</th><th>X</th><th>Y</th><th>Z</th></tr></thead><tbody>${run.parts.map((p) => r(p.name, p.v)).join('')}${fx.map((x) => r(x.name + ' holds', back.clone().multiplyScalar(held(x) / all))).join('')}${r('Left over', V0(), 'sum')}</tbody></table>`;
  }
  const V0 = () => new THREE.Vector3();
  function itemPanel(d, st, id) {
    const it = X.find(d, id); if (!it) return null; const x = it.x, g = X.body(d); let h = head(x.kind === 'slider' ? 'simSlider' : X.DICON[it.type], x.name, `${it.type === 'fixture' ? 'Fixture' : X.TITLES[it.type]} · ${esc(st.name)}`) + section('Inputs');
    const names = (x.faces || []).map((s) => { const f = X.faceOf(g, s); return f ? f.id : '<span class="err-text">missing</span>'; }).join(', ');
    if (x.faces && it.type !== 'gravity') h += prop('Faces', names || 'none'); if (it.type === 'fixture') h += prop('Kind', x.kind === 'fixed' ? 'Fixed' : 'Slider'); else { h += prop('Size', X.loadWords(x) + (x.kind === 'force' && x.faces.length > 1 ? (x.per === 'total' ? ' in all' : ' each') : '')); const s = X.loadParts(d, x, g).sum; h += prop('In all', X.N(s.length()) + ' ' + X.wayOf(s)); }
    return `<div class="panel-title">Properties</div><div class="panel-body">${h}<div class="sim-acts">${btn('Edit', 'edit', id, { icon: 'edit' })}${btn('Delete', 'remove', id, { cls: 'btn-ghost' })}</div></div>`;
  }
  const matRows = (m) => section('Properties') + prop('Elastic modulus', m.E ? fmt(m.E, 0) + ' MPa' : '<span class="err-text">missing</span>') + prop("Poisson's ratio", m.nu) + prop('Density', m.rho ? fmt(m.rho) + ' kg/m³' : 'missing') + prop('Yield strength', m.sy ? fmt(m.sy) + ' MPa' : '<span class="warn-text">none given</span>') + (m.su ? prop('Ultimate', fmt(m.su) + ' MPa') : '');
  function materialPanel(d) { const m = d.p.sim && d.p.sim.mat, g = X.body(d); return `<div class="panel-title">Properties</div><div class="panel-body">${head('simMaterial', m ? m.name : 'No material', "Body1's material")}${m ? matRows(m) + (g ? section('Body1') + prop('Mass', fmt(g.volume * 1e-9 * m.rho * 1000, 1) + ' g') : '') : '<div class="hint-block">A material gives Body1 its mass, and every study of it what it needs.</div>'}<div class="sim-acts">${btn(m ? 'Change…' : 'Choose…', 'dlg', 'material')}</div></div>`; }
  function emptyPanel(d) { return `<div class="panel-title">Simulation</div><div class="panel-body">${head('simStudy', d.file, 'No study yet')}<div class="hint-block">A <b>static stress</b> study says how a part held in one place bends under a load, how high its stress goes, and how that compares with its yield strength.</div><div class="sim-acts">${btn('New Study', 'cmd', 'simStudyNew', { cls: 'btn-primary', icon: 'plus' })}</div></div>`; }
  function right(d) {
    if (!X.on() || !d) return null; if (S.dialog) return X.ours() ? dialog(d) : null; if (S.selFeature || (S.sel.length && V.tab !== 'results')) return null;
    const st = X.active(d), r = S.selRow || ''; if (r === 'body1' || r === 'root') return null; if (r === 'sim-mat') return materialPanel(d); if (!st) return emptyPanel(d);
    if (r.startsWith('sim-it-')) { const p = itemPanel(d, st, r.slice(7)); if (p) return p; } const run = X.lastRun(d, st); return V.tab === 'results' && run && !(X.job() && X.job().sid === st.id) ? resultsPanel(d, st, run) : studyPanel(d, st);
  }

  // ───────── The dialogs ─────────
  function field(label, key, value, unit, bad, o = {}) { return `<div class="prop"><span class="k" ${o.tip ? `data-tip="${esc(o.tip)}"` : ''}>${esc(label)}</span><div class="field ${bad ? 'bad' : ''}"><input data-key="sim-${key}" data-simin="${key}" value="${esc(value == null ? '' : value)}" aria-label="${esc(label)}" ${o.off ? 'disabled' : ''} ${o.ph ? `placeholder="${esc(o.ph)}"` : ''}>${unit ? `<span class="unit">${unit}</span>` : ''}</div></div>${bad ? `<div class="prop"><span></span><span class="err-text" style="font-size:11px;white-space:normal">${esc(bad)}</span></div>` : ''}`; }
  const seg = (act, list, cur) => `<div class="seg sim-seg" role="radiogroup">${list.map(([v, label, tip]) => `<button class="${v === cur ? 'on' : ''}" data-sim="${act}" data-v="${v}" role="radio" aria-checked="${v === cur}" ${tip ? `data-tip="${esc(tip)}"` : ''}>${label}</button>`).join('')}</div>`;
  const row2 = (k, html) => `<div class="prop"><span class="k">${esc(k)}</span>${html}</div>`;
  const note = (html, cls) => `<div class="dlg-status ${cls || ''}">${html}</div>`;
  function facesBox(d, x) { const g = X.body(d); return row2('Faces', `<div class="selbox active sim-faces" data-tip="Selection box" data-tipd="Click faces in the canvas. A second click takes one out">${x.faces.length ? x.faces.map((s) => { const f = X.faceOf(g, s); return `<span class="chip ${f ? '' : 'lost'}">${icon(f ? 'selFace' : 'error')} ${f ? f.id : 'missing'}<button data-sim="dropFace" data-v="${esc(s)}" aria-label="Take out" data-tip="Take out">${icon('close')}</button></span>`; }).join('') : '<span class="subdued">Click a face in the canvas</span>'}</div>`); }
  function dialog(d) {
    const D = S.dialog, st = X.active(d), it = D.id && X.find(d, D.id), x = it && it.x, g = X.body(d); let b = '';
    if (D.type !== 'material' && D.type !== 'mesh') b += field('Name', 'name', D.name) + section('Inputs');
    if (D.type === 'study') {
      const L = X.studies(d); b += `<div class="sim-kinds"><button class="choice on" aria-pressed="true">${icon('simStudy', 'lg')}<div><div class="c-t">Static stress</div><div class="c-s">How the part bends and how high its stress goes, under a load that is put on slowly and stays</div></div></button><div class="choice sim-later">${icon('simMove', 'lg')}<div><div class="c-t">Natural frequencies</div><div class="c-s">Prototype: comes here in the next release</div></div></div></div>` + row2('Body', `<div class="selbox"><span class="chip">${icon('body')} Body1</span></div>`);
      if (L.length) b += row2('Start from', `<button class="field sim-pick" data-sim="fromMenu" aria-haspopup="menu"><span>${D.copy ? esc(L.find((s) => s.id === D.copy).name) : 'Nothing'}</span>${icon('down')}</button>`); b += '<div class="hint-block">Every study of Body1 uses its one material. Fixtures, loads, and the mesh are each study’s own.</div>';
    } else if (D.type === 'material') {
      const q = (D.q || '').toLowerCase(); const L = MATERIALS.filter((m) => !q || (m.name + ' ' + m.group).toLowerCase().includes(q)); const m = D.mat;
      b += `<div class="sim-search field">${icon('search')}<input data-key="sim-matq" data-simin="matq" value="${esc(D.q || '')}" placeholder="Search" aria-label="Search materials"></div><div class="sim-mats-h"><span>Material</span><span>Yield strength</span></div><div class="sim-mats" role="listbox">${L.map((q2) => `<button class="${m && m.id === q2.id ? 'on' : ''}" role="option" aria-selected="${!!(m && m.id === q2.id)}" data-sim="pickMat" data-v="${q2.id}"><span>${esc(q2.name)}</span><span class="s">${q2.sy ? fmt(q2.sy) + ' MPa' : 'none given'}</span></button>`).join('') || '<div class="subdued" style="padding:6px 8px">None by that name.</div>'}<button class="${m && m.id === 'own' ? 'on' : ''}" data-sim="pickMat" data-v="own"><span>My own values…</span><span class="s">typed in</span></button></div>`;
      if (m && m.id === 'own') b += section('Properties') + field('Elastic modulus', 'm-E', D.text.E ?? m.E, 'MPa', D.bad.E, { ph: 'needed' }) + field("Poisson's ratio", 'm-nu', D.text.nu ?? m.nu, '', D.bad.nu, { ph: 'needed' }) + field('Density', 'm-rho', D.text.rho ?? m.rho, 'kg/m³', D.bad.rho, { ph: 'for gravity' }) + field('Yield strength', 'm-sy', D.text.sy ?? m.sy, 'MPa', D.bad.sy, { ph: 'for the safety factor' });
      else if (m) b += matRows(m) + (m.note ? `<div class="hint-block">${esc(m.note)}</div>` : ''); if (!m || m.id !== 'own') b += '<div class="hint-block">Typical handbook values, at room temperature. Your supplier’s sheet is the one to trust.</div>';
    } else if (D.type === 'fixture') {
      b += facesBox(d, x) + row2('Kind', seg('fxKind', [['fixed', 'Fixed', 'The face moves in no direction'], ['slider', 'Slider', 'The face slides in its own plane, and never leaves it']], x.kind));
      const free = X.checked() && X.checked().free, why0 = x.faces.some((q) => (X.faceOf(g, q) || { kind: 'plane' }).kind !== 'plane') ? X.blocked(d, D) : null; const gone = x.faces.filter((q) => !X.faceOf(g, q)).length; b += section('What it holds') + (gone ? note(`${icon('error')} <span>${gone === 1 ? 'A face it names is' : gone + ' faces it names are'} missing. Take ${gone === 1 ? 'it' : 'them'} out and click another, or bring back what made ${gone === 1 ? 'it' : 'them'}</span>`, 'err') : x.faces.length ? free && free.length ? note(`${icon('warn')} <span>Body1 can still move: ${free.map((m) => m.label[0].toLowerCase() + m.label.slice(1)).join(', ')}</span>`, 'warn') : note(`${icon('check')} Body1 is held still`) : note('Nothing yet')); if (x.kind === 'slider' && why0 && !gone) b += note(`${icon('error')} <span>${esc(why0)}</span>`, 'err');
      b += `<div class="hint-block">${x.kind === 'fixed' ? 'A fixed face is stiffer than any real support. The stress along its edge reads higher than the part would see.' : 'Three sliders square to each other hold a body without squeezing it.'}</div>`;
    } else if (D.type === 'force' || D.type === 'pressure') {
      const P = x.faces.length ? X.loadParts(d, x, g) : null, L = P ? P.sum.length() : 0; const many = x.faces.length > 1; b += facesBox(d, x);
      if (D.type === 'force') b += row2('Direction', seg('ldDir', [['normal', 'Normal', 'Square to each face'], ['x', 'X'], ['y', 'Y'], ['z', 'Z']], x.dir)); b += row2('Sense', D.type === 'pressure' || x.dir === 'normal' ? seg('ldFlip', [['0', 'Pushes'], ['1', 'Pulls']], x.flip ? '1' : '0') : seg('ldFlip', [['0', '+' + x.dir.toUpperCase()], ['1', '−' + x.dir.toUpperCase()]], x.flip ? '1' : '0'));
      b += field(D.type === 'force' ? 'Force' : 'Pressure', 'size', D.text.size, D.type === 'force' ? 'N' : 'MPa', D.bad.size); if (D.type === 'force' && many) b += row2('The size is', seg('ldPer', [['item', 'Per item', 'Each face gets the whole size'], ['total', 'Total', 'The faces share it, by area']], x.per));
      if (P && !D.bad.size) { const gross = P.parts.reduce((a, p) => a + p.size, 0); b += section('In all'); if (L < 1e-6) b += note(`${icon('warn')} <span>0 N: the pushes cancel out${P.parts.some((p) => p.f.kind !== 'plane') ? '. A push square to a whole hole goes every way at once' : ''}</span>`, 'warn'); else b += note(`<span class="strong">${X.N(L)} ${X.wayOf(P.sum)}</span>${D.type === 'pressure' ? `<span>· ${fmt(x.size, 4)} MPa over ${fmt(P.area, 0)} mm²</span>` : many ? `<span>· ${P.parts.map((p) => `${p.f.id} ${X.N(p.size)}`).join(', ')}</span>` : ''}`, 'sim-sum'); if (many && L > 1e-6 && gross - L > 0.01) b += `<div class="hint-block">The faces point different ways, so ${X.N(gross)} of pushes leave ${X.N(L)}.</div>`; }
    } else if (D.type === 'gravity') {
      const w = X.loadParts(d, x, g).weight, m = d.p.sim.mat; b += row2('Direction', seg('ldDir', [['x', 'X'], ['y', 'Y'], ['z', 'Z']], x.dir)) + row2('Sense', seg('ldFlip', [['1', '+' + x.dir.toUpperCase()], ['0', '−' + x.dir.toUpperCase()]], x.flip ? '1' : '0')) + field('Size', 'size', D.text.size, 'm/s²', D.bad.size, {}) + section('In all') + (w ? note(`<span class="strong">${X.N(w)} ${X.wayOf(X.loadParts(d, x, g).sum)}</span><span>· Body1’s mass is ${fmt(g.volume * 1e-9 * m.rho * 1000, 1)} g</span>`, 'sim-sum') : note(`${icon('error')} <span>Gravity needs a density. ${m ? esc(m.name) + ' has none.' : 'Body1 has no material.'}</span>`, 'err')) + '<div class="hint-block">9.807 m/s² is the Earth’s.</div>';
    } else if (D.type === 'mesh') {
      const h = X.sizeOf(st), n = F.counts(g.volume, h), wall = Math.min(X.geoNow(d).tb, X.geoNow(d).tu); b += section('Element size') + row2('Size', seg('meshAuto', [['1', 'Automatic'], ['0', 'Typed']], st.mesh.auto ? '1' : '0')) + field('Edge length', 'size', st.mesh.auto ? String(X.AUTO) : D.text.size, 'mm', D.bad.size, { off: st.mesh.auto }) + section('What that makes');
      b += prop('Elements', 'about ' + fmt(n.elements, 0)) + prop('Unknowns', 'about ' + fmt(n.unknowns, 0)) + prop('Through a wall', `${fmt(wall / h, 1)} elements in ${fmt(wall)} mm`); if (h >= X.TOO_BIG) b += note(`${icon('warn')} <span>Larger than the holes, 5.5 mm across, so the mesh can’t follow them</span>`, 'warn'); else if (n.gb > 24) b += note(`${icon('warn')} <span>May need about ${fmt(n.gb, 0)} GB of memory to solve</span>`, 'warn'); else if (h > wall) b += note(`${icon('warn')} <span>Less than one element through the thinnest wall. The stress may read low</span>`, 'warn');
      b += `<button class="check ${V.mesh && h < X.TOO_BIG ? 'on' : ''}" style="margin:8px var(--pad) 0" data-sim="toggle" data-v="mesh" ${h < X.TOO_BIG ? '' : 'disabled'}><span class="box"><svg viewBox="0 0 10 10"><path d="M2 5l2 2 4-4"/></svg></span>Show the mesh on the part</button><div class="hint-block">Smaller elements follow the stress better and take longer. Run once more with half the size: if the highest stress barely moves, the mesh is fine enough.</div>`;
    }
    const why = X.blocked(d, D); const bad = Object.values(D.bad).some(Boolean);
    return `<div class="panel-title">${icon(X.DICON[D.type])}<span>${D.isNew || D.type === 'material' || D.type === 'mesh' ? X.TITLES[D.type] : 'Edit ' + X.TITLES[D.type]}</span><span class="grow"></span><button class="ab-btn" data-act="cancelDialog" aria-label="Cancel" data-tip="Cancel" data-tipk="Esc">${icon('close')}</button></div><div class="panel-body">${b}</div>
      <div class="dlg-footer"><button class="btn btn-secondary" data-act="cancelDialog">Cancel <span class="kbd">Esc</span></button><button class="btn btn-primary" data-act="okDialog" ${why || bad ? 'disabled' : ''} ${why ? `data-tip="${esc(why)}"` : ''}>OK <span class="kbd">↵</span></button></div>`;
  }

  // ───────── The canvas: hints, banners, and the legend (U5, U6, U7, U8, U11) ─────────
  function ticks(run, what) {
    const sp = X.span(run, what); if (what === 'factor') { const L = [sp.lo]; for (const v of [1, 1.5, 2, 3, 4, 5, 6, 8]) if (v > sp.lo && v < X.TOP) L.push(v); L.push(X.TOP); return L.map((v, i) => ({ at: sp.at(v), text: i === 0 ? X.factorWords(run.factor) : i === L.length - 1 ? '10 or more' : fmt(v, 1), end: i === 0 || i === L.length - 1 })); }
    const raw = sp.hi / 5, p = 10 ** Math.floor(Math.log10(raw)); const stepv = [1, 2, 2.5, 5, 10].map((k) => k * p).find((k) => k >= raw * 0.95); const L = [{ at: 0, text: '0', end: true }]; for (let v = stepv; v < sp.hi * 0.999; v += stepv) L.push({ at: v / sp.hi, text: fmt(v, 3) }); L.push({ at: 1, text: X.sig(sp.hi), end: true }); return L;
  }
  // The ticks whose words fit: the ends first, the yield mark's before any beside it, the rest where 15 px are free.
  function apart(L, H, mark) { const near = (a, b) => Math.abs(a - b) * H < 15; const kept = L.filter((t) => t.end && !(mark != null && near(t.at, mark))); for (const t of L) if (!t.end && !(mark != null && near(t.at, mark)) && !kept.some((k) => near(k.at, t.at))) kept.push(t); return kept; }
  // In a narrow canvas it leaves the list of results to the toolbar and the browser.
  function legend(d, st, run) {
    const what = X.shown(d, st), sp = X.span(run, what), stale = X.isStale(d, st, run), slim = VP.size().w < 700, H = slim ? 120 : 172; const n = V.bands ? 8 : 0; const stop = (t) => F.css(F.rampAt(t)); const grad = n ? Array.from({ length: n }, (_, i) => `${stop((i + 0.5) / n)} ${(i / n) * 100}% ${((i + 1) / n) * 100}%`).join(',') : Array.from({ length: 17 }, (_, i) => `${stop(i / 16)} ${(i / 16) * 100}%`).join(',');
    let hatch = ''; if (what === 'stress' && run.sy && sp.hi > run.sy) hatch = `<div class="hatch" style="top:0;height:${(1 - run.sy / sp.hi) * H}px"></div>`; if (what === 'factor' && V.target && V.target > sp.lo) hatch = `<div class="hatch" style="top:0;height:${(1 - sp.at(Math.min(V.target, X.TOP))) * H}px"></div>`;
    const yieldMark = what === 'stress' && run.sy && run.sy <= sp.hi * 1.0001 ? `<div class="ymark" style="top:${(1 - run.sy / sp.hi) * H}px"><span>yield ${fmt(run.sy)}</span></div>` : '';
    const rows = ['stress', 'move', 'factor'].map((k) => `<button class="sim-res ${what === k ? 'on' : ''}" data-sim="show" data-v="${k}" role="radio" aria-checked="${what === k}" ${k === 'factor' && !run.factor ? 'disabled data-tip="Needs a yield strength"' : ''}><span class="dot"></span><span>${RES[k].name}</span><span class="v">${k === 'factor' && !run.factor ? '–' : RES[k].key(run)}</span></button>`).join('');
    const foot = what === 'stress' ? `<button class="sim-opt" data-sim="rangeMenu"><span>Scale ends at</span><b>${V.range === 'yield' && run.sy ? 'the yield strength' : 'the highest value'}</b>${icon('down')}</button>` : what === 'factor' ? `<button class="sim-opt" data-sim="targetMenu"><span>Hatch below</span><b>${V.target ? fmt(V.target, 1) : 'nothing'}</b>${icon('down')}</button>` : '';
    const flat = what === 'factor' && run.factor >= X.TOP;
    return `<div class="palette sim-legend ${slim ? 'slim' : ''} ${stale ? 'old' : ''}" aria-label="Legend"><div class="p-title"><span>${esc(st.name)}</span>${stale ? `<span class="warn-text old-word">out of date</span>` : ''}</div>${slim ? '' : `<div class="p-sec sim-results" role="radiogroup" aria-label="Result shown">${rows}</div>`}
      <div class="p-sec"><div class="sim-lg-t">${RES[what].long}${RES[what].unit ? `, ${RES[what].unit}` : ''}</div>${flat ? `<div class="sim-flat"><i style="background:${stop(0)}"></i><span>10 or more everywhere. The smallest is ${X.factorWords(run.factor)}.</span></div></div>` : `<div class="sim-bar" style="height:${H}px"><div class="bar" style="background:linear-gradient(to top,${grad})">${hatch}</div>${apart(ticks(run, what), H, yieldMark ? run.sy / sp.hi : null).map((t) => `<div class="tk ${t.end ? 'end' : ''}" style="top:${(1 - t.at) * H}px"><span>${t.text}</span></div>`).join('')}${yieldMark}</div>${foot}</div>`}
      <div class="p-sec"><button class="sim-opt" data-sim="scaleMenu" data-tip="How much the movement is enlarged"><span class="wrap">${X.scaleWords(run)}</span>${icon('down')}</button></div>
      <div class="sim-fake" title="This prototype has no solver">Prototype: numbers by beam theory, not a solver${run.asDrawn ? '' : '. Drawn as if held by its back and pushed on its base'}</div></div>`;
  }
  function meshCard(d, st) { const h = X.sizeOf(st), g = X.body(d), n = F.counts(g.volume, h); return `<div class="palette sim-legend"><div class="p-title"><span>Mesh</span></div><div class="p-sec"><div class="legend" style="grid-template-columns:1fr auto"><span>Element size</span><span class="strong">${fmt(h)} mm</span><span>Elements</span><span class="strong">${fmt(n.elements, 0)}</span><span>Nodes</span><span class="strong">${fmt(n.nodes, 0)}</span></div></div><div class="sim-fake">Prototype: a picture of a mesh, not a mesher's</div></div>`; }
  function banner(cls, ic, title, text, acts) { return `<div class="canvas-banner ${cls}" role="status" style="right:148px">${icon(ic, 'b-icon')}<div class="b-text"><div class="t">${title}</div>${text ? `<div class="s">${text}</div>` : ''}</div><div class="b-actions">${acts || ''}</div></div>`; }
  function canvasUI(d) {
    X.sync(); if (!d || !X.on()) return ''; const st = X.active(d); if (S.banner) return st && X.mode(d) === 'results' ? legend(d, st, X.lastRun(d, st)) : '';
    if (!st) return X.ours() ? '' : `<div class="canvas-hint" style="top:auto;bottom:64px">${icon('simStudy')}<span>Start with a study: what holds the part, and what pushes on it.</span><button class="btn btn-primary" data-sim="cmd" data-v="simStudyNew">New Study</button></div>`;
    const md = X.mode(d); let h = '';
    if (V.later && !X.ours()) h += '<div class="canvas-hint sim-note">Prototype: where contacts and bolted joints will go, in the toolbar and the browser. Not in the first release.</div>';
    if (md === 'results') {
      const run = X.lastRun(d, st), j = X.job(); if (X.isStale(d, st, run)) { const L = X.changes(d, st, run); const last = d.undo[d.undo.length - 1]; h += banner('warn', 'warn', `These results are from before ${L.length > 1 ? L.length + ' changes' : 'a change'}`, L.map((c) => `${esc(c.what)}: ${esc(c.text)}`).join(' · '), j ? '<span class="subdued">Running…</span>' : btn('Run again', 'run') + (last ? `<button class="btn btn-secondary" data-act="undo" data-tip="Undo: ${esc(last.label)}" data-tipd="Takes the change back. If that restores the study as it was, these results are current again, with nothing run">Undo</button>` : '')); }
      else if (run.sy && run.max > run.sy) h += banner('warn', 'warn', `Past the yield strength of ${fmt(run.sy)} MPa: a linear study's numbers don't hold there`, X.shown(d, st) === 'stress' ? 'The hatched part is past yield.' : X.shown(d, st) === 'factor' && V.target ? `Hatched where the factor is below ${fmt(V.target, 1)}. Below 1 is past yield.` : X.shown(d, st) === 'factor' ? 'Below 1 is past yield.' : '', X.shown(d, st) === 'stress' ? '' : btn('Show the stress', 'show', 'stress')); return h + legend(d, st, run);
    }
    if (X.ours() && ['fixture', 'force', 'pressure'].includes(S.dialog.type)) { const x = X.find(d, S.dialog.id).x; if (!x.faces.length) h += `<div class="canvas-hint">${icon('selFace')}<span>Click the faces ${S.dialog.type === 'fixture' ? 'to hold' : 'to push on'}. A second click takes one out.</span></div>`; }
    const f = X.failOf(d, st); if (f && !X.ours() && !X.job()) h += banner('err', 'error', f.kind === 'mesh' ? `${esc(st.name)} stopped: the mesh couldn't be made` : `${esc(st.name)} stopped: the solver ran out of memory`, f.kind === 'mesh' ? 'The faces at fault are hatched and named.' : 'Nothing in the document changed.', btn('Use the automatic size', 'autoMesh'));
    return h + (md === 'mesh' ? meshCard(d, st) : '');
  }
  function status(d) {
    const j = X.job(); let h = ''; if (j) { const [, w] = X.PH[j.at]; h += `<span class="st-item strong"><span class="spinner"></span>${esc(j.name)} · ${w.toLowerCase()} · ${Math.round(j.t * 100)}%</span><span class="progress" aria-hidden="true"><i style="width:${j.t * 100}%"></i></span><button class="st-btn stop" data-sim="cancelRun" data-tip="Cancel the run" ${X.on() ? 'data-tipk="Esc"' : ''}>${icon('stop')} Cancel run</button>`; }
    return h;
  }

  // ───────── Events ─────────
  function showMenu(el, items, o = {}) { const r = el.getBoundingClientRect(); S.menu = { x: o.x ?? r.left, y: o.y ?? r.bottom + 2, items, kfocus: null }; A.renderFloating(); }
  const tick = (on, t) => (on ? '✓ ' : '   ') + t;
  const cmd = (id, o = {}) => ({ label: C[id][0], icon: C[id][1], run: () => command(id), ...o });
  const DO = {
    noop() {}, cmd: (v) => command(v), run: () => X.run(), cancelRun: () => X.cancelRun(), dlg: (v) => X.openDialog(v), whats: () => { S.modal = { type: 'whatswrong' }; A.render(); },
    edit(id) { const it = X.find(doc(), id); if (it) X.openDialog(it.type, id); },
    remove(id) { const it = X.find(doc(), id); X.change((s, d) => { const q = X.find(d, id); q.list.splice(q.list.indexOf(q.x), 1); }, 'Delete ' + it.x.name); S.selRow = S.selFeature = null; A.render(); },
    tab(v) { const d = doc(), st = X.active(d); if (v === 'results' && !X.lastRun(d, st)) return; if (S.dialog) { A.toast('Finish or cancel the dialog first.'); return; } V.tab = v; V.hover = null; S.selRow = S.selFeature = null; S.sel = []; VP.setHighlight({ sel: [], hover: null }); A.render(); },
    show(v) { V.show = v; V.tab = 'results'; S.selRow = S.selFeature = null; A.render(); },
    toggle(k) { V[k] = !V[k]; A.render(); }, play() { V.playing = !V.playing; V.playT0 = performance.now(); if (!V.playing) V.phase = 1; A.render(); },
    clearProbes() { V.probes = []; A.render(); }, dropProbe(v) { V.probes.splice(+v, 1); A.render(); }, log() { V.log = !V.log; A.render(); },
    motion(v) { const m = X.checked().free[+v]; V.free = { ...m, t0: performance.now() }; A.render(); },
    sharp() { const d = doc(), g = X.body(d), e = g.edges.find((q) => q.lengthwise && q.corner[0] === X.geoNow(d).tu && q.corner[1] === X.geoNow(d).tb); if (e) A.setSel([{ kind: 'edge', id: e.id }]); },
    useFace(v) { const [id, from, to] = JSON.parse(v); const name = X.find(doc(), id).x.name; X.change((s, d) => { const x = X.find(d, id).x; x.faces = x.faces.map((q) => (q === from ? to : q)); }, `Use another face in ${name}`); },
    unsuppress(id) { A.edit((d) => { d.suppressed[id] = false; }, { label: 'Unsuppress ' + A.featName(doc(), id) }); },
    autoMesh() { X.change((s, d) => { X.active(d).mesh = { auto: true, size: X.AUTO }; }, 'Automatic mesh size'); A.toast('The elements are 3 mm again. Run when you are ready.', 'check'); },
    finer() { X.change((s, d) => { const st = X.active(d); st.mesh = { auto: false, size: X.sizeOf(st) / 2 }; }, 'Halve the element size'); X.run(); },
    fromMenu(v, el) { const it = (id, label, sub) => ({ label: tick(S.dialog.copy === id, label), sub, run: () => { S.dialog.copy = id; A.render(); } }); showMenu(el, [{ head: 'Start from' }, it('', 'Nothing'), ...X.studies(doc()).map((q) => it(q.id, q.name, 'its fixtures, loads, and mesh'))]); }, pickMat(v) { const D = S.dialog; D.text = {}; D.bad = {}; D.mat = v === 'own' ? { ...(D.mat || { E: null, nu: null, rho: null, sy: null }), id: 'own', name: 'My material', group: 'Mine', note: null } : { ...X.matById(v) }; A.render(); },
    fxKind(v) { const d = doc(), x = X.find(d, S.dialog.id).x; const was = x.kind === 'fixed' ? 'Fixed' : 'Slider', now = v === 'fixed' ? 'Fixed' : 'Slider'; if (new RegExp(`^${was} \\d+$`).test(S.dialog.name)) { x.name = X.nextName(X.active(d).fixtures.filter((q) => q !== x), now); S.dialog.name = x.name; } x.kind = v; A.render(); },
    ldDir(v) { const x = X.find(doc(), S.dialog.id).x; x.dir = v; if (v === 'z' && x.kind === 'force') x.flip = true; A.render(); }, ldFlip(v) { X.find(doc(), S.dialog.id).x.flip = v === '1'; A.render(); }, ldPer(v) { X.find(doc(), S.dialog.id).x.per = v; A.render(); },
    dropFace(v) { const x = X.find(doc(), S.dialog.id).x; x.faces = x.faces.filter((s) => s !== v); A.render(); }, meshAuto(v) { const d = doc(), D = S.dialog; D.bad = {}; X.active(d).mesh = { auto: v === '1', size: v === '1' ? X.AUTO : Number(D.text.size) || X.AUTO }; A.render(); if (v === '0') { const i = $('[data-key="sim-size"]'); if (i) { i.focus(); i.select(); } } },
    wsMenu(v, el) { showMenu(el, [{ head: 'Workspace' }, { label: tick(V.ws !== 'sim', 'Design'), icon: 'body', sub: 'makes the part', run: leave }, { label: tick(V.ws === 'sim', 'Simulation'), icon: 'simStudy', sub: 'studies it', run: enter }]); },
    scaleMenu(v, el) { const run = X.lastRun(doc(), X.active(doc())), au = X.autoScale(run); const it = (label, k, sub) => ({ label: tick(V.scale === k, label), sub, run: () => { V.scale = k; A.render(); } }); showMenu(el, [{ head: 'The movement, enlarged' }, it('Automatic', 'auto', (au < 1 ? fmt(au, 2) + ' of its true size' : X.times(au) + ' times') + ': a tenth of the part'), it('True size', 1), it('5 times', 5), it('50 times', 50), it('No movement', 0)]); },
    rangeMenu(v, el) { const run = X.lastRun(doc(), X.active(doc())); showMenu(el, [{ head: 'The scale ends at' }, { label: tick(V.range === 'result', 'The highest value'), sub: X.MPa(run.max), run: () => { V.range = 'result'; A.render(); } }, { label: tick(V.range === 'yield', 'The yield strength'), sub: run.sy ? fmt(run.sy) + ' MPa' : 'none given', disabled: !run.sy, run: () => { V.range = 'yield'; A.render(); } }]); },
    targetMenu(v, el) { showMenu(el, [{ head: 'Hatch where the factor is below' }, ...[null, 1, 1.5, 2, 3, 4].map((t) => ({ label: tick(V.target === t, t ? fmt(t, 1) : 'Nothing'), run: () => { V.target = t; A.render(); } }))]); },
  };
  document.addEventListener('click', (e) => {
    const p = e.target.closest('[data-act="proto"]'); if (p) { if (STATES.some(([k]) => k === p.dataset.k)) { e.stopImmediatePropagation(); state(p.dataset.k); } else { reset(); } return; }
    const pal = e.target.closest('[data-act="runPal"]'); if (pal && C[pal.dataset.cmd]) { e.stopImmediatePropagation(); S.palette = null; A.render(); command(pal.dataset.cmd); return; }
    const car = e.target.closest('.row[data-id^="sim-"] button.caret'); if (car) { e.stopImmediatePropagation(); S.expanded[car.dataset.id] = S.expanded[car.dataset.id] === false; A.renderBrowser(); return; }
    const row = e.target.closest('.row[data-id^="sim-"]'); if (row && !e.target.closest('.caret,.eye')) { const rid = row.dataset.id; if (e.detail === 2 && !S.dialog && (rid === 'sim-mat' || rid.startsWith('sim-it-'))) { e.stopImmediatePropagation(); if (rid === 'sim-mat') X.openDialog('material'); else DO.edit(rid.slice(7)); return; } if (rowClick(rid, row)) { e.stopImmediatePropagation(); return; } }
    const el = e.target.closest('[data-sim]'); if (!el || el.disabled) return; e.stopImmediatePropagation(); if (S.menu) { S.menu = null; A.renderFloating(); if (/Menu$/.test(el.dataset.sim)) return; } const f = DO[el.dataset.sim]; if (f) f(el.dataset.v, el);
  }, true);
  // True when the row needs nothing more of app.js's own rows.
  function rowClick(id) {
    const d = doc(); if (S.dialog) { A.toast('Finish or cancel the dialog first.'); return true; }
    if (id === 'sim-all') { enter(); return true; } if (id.startsWith('sim-st-')) { const sid = id.slice(7); if (X.active(d).id !== sid) { d.p.sim.active = sid; V.probes = []; if (!X.lastRun(d, X.active(d))) V.tab = 'setup'; } S.selRow = S.selFeature = null; S.sel = []; A.render(); return true; }
    if (id.startsWith('sim-show-')) { const k = id.slice(9), run = X.lastRun(d, X.active(d)); if (k === 'factor' && !run.factor) { A.toast(`${run.inputs.mat.name} has no yield strength, so there is no safety factor.`); return true; } DO.show(k); S.sel = []; return true; } if (id === 'sim-mesh') { X.openDialog('mesh'); return true; }
    if (id === 'sim-res') { if (X.lastRun(d, X.active(d))) DO.tab('results'); return true; } if (id.startsWith('sim-it-') || id === 'sim-mat') { V.tab = 'setup'; V.mesh = false; return false; } return id === 'sim-fx' || id === 'sim-ld' || id === 'sim-cn';
  }
  document.addEventListener('contextmenu', (e) => {
    const r = e.target.closest('.row[data-id^="sim-"]'); if (!r) return; e.preventDefault(); const id = r.dataset.id, d = doc(); let items = null;
    if (id.startsWith('sim-st-')) { rowClick(id); const st = X.active(d); items = [{ head: st.name }, cmd('simRun'), cmd('simCopy'), { label: 'Rename', run: () => { const n = prompt('Rename ' + st.name, st.name); if (n && n.trim()) X.change((s, dd) => { X.active(dd).name = n.trim(); }, 'Rename ' + st.name); } }, 'sep', { label: 'Delete', danger: true, run: () => X.change((s) => { s.studies = s.studies.filter((q) => q.id !== st.id); s.active = s.studies[0] ? s.studies[0].id : null; }, 'Delete ' + st.name) }]; }
    else if (id.startsWith('sim-it-')) { const it = X.find(d, id.slice(7)); items = [{ head: it.x.name }, { label: 'Edit', icon: 'edit', sub: 'double-click', run: () => DO.edit(it.x.id) }, 'sep', { label: 'Delete', danger: true, run: () => DO.remove(it.x.id) }]; } else if (id === 'sim-fx') items = [cmd('simFixture')]; else if (id === 'sim-ld') items = [cmd('simForce'), cmd('simPressure'), cmd('simGravity')];
    if (items) showMenu(r, items, { x: e.clientX, y: e.clientY });
  });
  document.addEventListener('input', (e) => { const k = e.target.dataset.simin; if (k) X.input(k, e.target.value); });
  document.addEventListener('keydown', (e) => {
    if (S.palette && e.key === 'Enter') { const it = A.paletteItems()[S.palette.idx || 0]; if (it && C[it[0]]) { e.preventDefault(); e.stopImmediatePropagation(); S.palette = null; A.render(); command(it[0]); } return; }
    if (e.key === 'Escape' && X.on() && X.job() && !S.menu && !S.modal && !S.palette && !S.dialog && !S.sel.length && !S.selRow) { e.preventDefault(); e.stopImmediatePropagation(); X.cancelRun(); return; }
    if ((e.key === 'Delete' || e.key === 'Backspace') && X.on() && !S.dialog && e.target.tagName !== 'INPUT' && S.selRow && S.selRow.startsWith('sim-it-')) { e.preventDefault(); e.stopImmediatePropagation(); DO.remove(S.selRow.slice(7)); }
  }, true);

  // The viewport's hooks, wrapped: this workspace takes what is its own and passes the rest on.
  const H = { ...VP.hooks }; const chrome = (e) => e.target && e.target.closest && e.target.closest('#canvas-ui');
  VP.hooks.onPointerDown = (e) => (X.on() && chrome(e) ? true : H.onPointerDown(e));
  VP.hooks.onHover = (e) => {
    if (!X.on() || (S.dialog && !X.ours())) { H.onHover(e); return; } if (e && chrome(e)) e = null; const md = X.mode(doc());
    if (md === 'results') { const p = e && X.probeAt(e); const r = $('#gl').getBoundingClientRect(); const was = V.hover; V.hover = p ? { p, x: e.clientX - r.left, y: e.clientY - r.top } : null; if (was || V.hover) VP.request(); $('#canvas-wrap').style.cursor = p ? 'crosshair' : ''; return; }
    $('#canvas-wrap').style.cursor = ''; if (X.ours() && e) { const f0 = VP.filter; VP.filter = { face: true, edge: false, vertex: false }; const h = VP.pick(e.clientX, e.clientY); VP.filter = f0; const nh = h ? { kind: 'face', id: h.id } : null; if (JSON.stringify(nh) !== JSON.stringify(S.hover)) { S.hover = nh; VP.setHighlight({ hover: nh }); A.renderStatus(); } return; } H.onHover(e);
  };
  VP.hooks.onLeave = () => { if (V.hover) { V.hover = null; VP.request(); } H.onLeave(); };
  const tagAt = (e) => { const r = $('#gl').getBoundingClientRect(), x = e.clientX - r.left, y = e.clientY - r.top; return X.tags().find((t) => x >= t.x && x <= t.x + t.w && y >= t.y && y <= t.y + t.h); };
  VP.hooks.onClick = (e) => {
    if (!X.on() || (S.dialog && !X.ours())) { H.onClick(e); return; } if (S.menu) { H.onClick(e); return; } const d = doc(), md = X.mode(d);
    if (md === 'results') { const p = X.probeAt(e); if (p) { if (V.probes.length >= 8) V.probes.shift(); V.probes.push({ p }); A.render(); } else if (S.selRow || S.sel.length) { S.selRow = S.selFeature = null; S.sel = []; A.render(); } return; } if (md === 'mesh' && !X.ours()) return; const t = tagAt(e);
    if (X.ours()) { if (!['fixture', 'force', 'pressure'].includes(S.dialog.type)) return; const h = VP.pickAll(e.clientX, e.clientY).find((q) => q.kind === 'face'); if (!h) return; const x = X.find(d, S.dialog.id).x, s = h.ref.stable; if (x.kind === 'slider' && h.ref.kind !== 'plane') { A.toast('A slider needs a flat face.'); return; } const i = x.faces.indexOf(s); if (i >= 0) x.faces.splice(i, 1); else x.faces.push(s); A.render(); return; }
    if (t) { S.sel = []; S.selRow = 'sim-it-' + t.id; A.render(); return; } H.onClick(e);
  };
  VP.hooks.onDblClick = (e) => { if (!X.on()) { H.onDblClick(e); return; } if (S.dialog) return; const t = tagAt(e); if (t) DO.edit(t.id); };
  VP.hooks.onBox = (l, o) => { if (!X.on()) H.onBox(l, o); };
  VP.hooks.onContext = (e) => {
    if (!X.on()) { H.onContext(e); return; } if (S.dialog || X.mode(doc()) !== 'setup') return; H.onContext(e); const h = VP.pickAll(e.clientX, e.clientY).find((q) => q.kind === 'face'); if (!S.menu || !h || !X.active(doc())) return; const go = (t) => () => { A.setSel([{ kind: 'face', id: h.id }]); X.openDialog(t); };
    S.menu.items.splice(0, 0, { head: 'On ' + h.id }, { label: 'Fixture…', icon: 'simFixture', run: go('fixture') }, { label: 'Force…', icon: 'simForce', run: go('force') }, { label: 'Pressure…', icon: 'simPressure', run: go('pressure') }, 'sep'); A.renderFloating();
  };
  VP.hooks.overlay = (w, h) => H.overlay(w, h) + X.overlay();

  // ───────── The prototype's states ─────────
  const STATES = [['s1', 'No study yet'], ['s2', 'New Study'], ['s3', 'The check'], ['s4', 'Material'], ['s5', 'Fixture'], ['s6', 'Force'], ['s6t', 'Force on two faces'], ['s7', 'Pressure'], ['s8', 'Gravity'], ['s9', 'Mesh'], ['s10', 'Ready to run'], ['s11', 'Running'], ['s12', 'Stress'], ['s13', 'Displacement'], ['s14', 'Safety factor'], ['s15', 'Probes'], ['s16', 'Out of date'], ['s17', 'Past yield'], ['s18', 'A sharp corner'], ['s19', 'Free to move'], ['s20', 'Mesh failed'], ['s21', 'Solver failed'], ['s22', 'A lost face'], ['s23', 'Two studies'], ['s24', 'Room for connections']];
  const SIGHT = [['protan', 'No red cones'], ['deutan', 'No green cones'], ['tritan', 'No blue cones'], ['grey', 'Grey']];
  function reset() { X.cancelQuiet(); Object.assign(V, { ws: 'design', tab: 'setup', show: 'stress', bands: false, outline: true, high: true, low: false, glyphs: true, mesh: false, scale: 'auto', range: 'result', target: null, playing: false, phase: 1, hover: null, probes: [], free: null, log: false, later: false }); }
  // One state: the bracket opened afresh, then the study as it would stand after the clicks SIMULATION.md lists.
  function state(k) {
    reset(); PROTO.proto('2'); S.proto.current = k; S.proto.collapsed = true; S.slow = k === 's11'; const d = doc(), g = X.body(d); V.ws = 'sim'; const face = (id) => g.faces.find((f) => f.id === id).stable; const n = +k.slice(1).replace('t', '');
    const make = (o = {}) => { const s = X.ensure(d); s.mat = o.mat === null ? null : { ...X.matById(o.mat || 'al6061') }; const st = { id: X.newId(s, 'st'), name: 'Static 1', kind: 'static', fixtures: [], loads: [], mesh: { auto: true, size: X.AUTO } }; if (o.fix !== null) st.fixtures.push({ id: X.newId(s, 'fx'), name: 'Fixed 1', kind: 'fixed', faces: [face('Face8')] }); if (o.force !== null) st.loads.push({ id: X.newId(s, 'ld'), kind: 'force', name: 'Force 1', faces: [face('Face5')], size: o.force || 500, dir: 'normal', flip: false, per: 'item' }); s.studies.push(st); s.active = st.id; d.saved = A.snap(d); d.undo = []; return st; };
    if (n === 2) X.openDialog('study'); if (n === 3) make({ mat: null, fix: null, force: null }); if (n === 4) { make({ mat: null, fix: null, force: null }); X.openDialog('material'); DO.pickMat('al6061'); }
    if (n === 5) { make({ fix: null, force: null }); X.openDialog('fixture'); X.find(d, S.dialog.id).x.faces = [face('Face8')]; VP.fitBox(VP.modelBox(), { az: -0.72, el: 0.42 }); } if (k === 's6') { make({ force: null }); X.openDialog('force'); X.find(d, S.dialog.id).x.faces = [face('Face5')]; } if (k === 's6t') { make({ force: null }); X.openDialog('force'); X.find(d, S.dialog.id).x.faces = [face('Face5'), face('Face4')]; }
    if (n === 7) { make({ force: null }); X.openDialog('pressure'); X.find(d, S.dialog.id).x.faces = [face('Face5')]; } if (n === 8) { make(); X.openDialog('gravity'); } if (n === 9) { make(); X.openDialog('mesh'); V.mesh = true; } if (n === 10 || n === 24) make(); V.later = n === 24; if (n === 11) { make(); A.render(); X.run(); }
    if (n >= 12 && n <= 18) { make({ force: n === 17 ? 2000 : 500 }); if (n === 18) { d.suppressed.f0000001 = true; A.evaluate(d); d.built = d.next; d.health = d.next.health; d.saved = A.snap(d); A.publish(d); } X.runNow(d); V.tab = 'results'; V.show = n === 13 ? 'move' : n === 14 ? 'factor' : 'stress'; if (n === 14) V.target = 4; }
    if (n === 15) V.probes = [[52, 8, 5], [37.25, 12, 5], [20, 0, 1]].map((p) => ({ p: new THREE.Vector3(...p) })); if (n === 16) X.change((s) => { X.active(d).loads[0].size = 800; }, 'Edit Force 1');
    if (n === 19) { const st = make(); st.fixtures[0].kind = 'slider'; st.fixtures[0].name = 'Slider 1'; d.saved = A.snap(d); } if (n === 20 || n === 21) { const st = make(); st.mesh = { auto: false, size: n === 20 ? 15 : 0.4 }; d.saved = A.snap(d); A.render(); X.run(); }
    if (n === 22) { const st = make(); st.fixtures[0].faces = [face('Face10'), face('Face11')]; d.saved = A.snap(d); A.edit((q) => { q.suppressed.h0000001 = true; }, { label: 'Suppress Base holes' }); }
    if (n === 23) { make(); X.runNow(d); X.change((s) => { const c = JSON.parse(JSON.stringify(X.active(d))); c.id = X.newId(s, 'st'); c.name = 'Static 2'; c.loads[0].size = 1500; s.studies.push(c); s.active = c.id; }, 'Copy Static 1'); X.runNow(d); V.tab = 'results'; V.range = 'yield'; d.saved = A.snap(d); d.undo = []; }
    A.render();
  }
  function protoRows(cur) { return `<div class="sep"></div><div class="proto-note">Simulation, under review</div>` + STATES.map(([k, l]) => `<button class="${cur === k ? 'on' : ''}" data-act="proto" data-k="${k}"><span class="pk">${k}</span>${l}</button>`).join('') + `<div class="proto-note">Seen with</div><div class="sim-sight">${SIGHT.map(([k, l]) => `<button class="${V.sight === k ? 'on' : ''}" data-sim="sight" data-v="${k}">${l}</button>`).join('')}</div>`; }
  const stateName = (k) => { const s = STATES.find((x) => x[0] === k); return s ? s[0] + ' ' + s[1] : null; };
  DO.sight = (v) => { V.sight = V.sight === v ? null : v; document.documentElement.dataset.sight = V.sight || ''; A.render(); };
  // Machado, Oliveira, and Fernandes 2009, at full severity, on linear light.
  const M = { protan: '.152286 1.052583 -.204868 0 0 .114503 .786281 .099216 0 0 -.003882 -.048116 1.051998 0 0 0 0 0 1 0', deutan: '.367322 .860646 -.227968 0 0 .280085 .672501 .047413 0 0 -.01182 .04294 .968881 0 0 0 0 0 1 0', tritan: '1.255528 -.076749 -.178779 0 0 -.078411 .930809 .147602 0 0 .004733 .691367 .3039 0 0 0 0 0 1 0', grey: '.2126 .7152 .0722 0 0 .2126 .7152 .0722 0 0 .2126 .7152 .0722 0 0 0 0 0 1 0' };
  document.body.insertAdjacentHTML('beforeend', `<svg width="0" height="0" style="position:absolute" aria-hidden="true">${Object.entries(M).map(([k, v]) => `<filter id="sight-${k}" color-interpolation-filters="linearRGB"><feColorMatrix type="matrix" values="${v}"/></filter>`).join('')}</svg>`);

  window.SIM = { on: X.on, toolbar, wsButton, browser, designRows, right, canvasUI, status, protoRows, stateName, state };
  A.render(); const h0 = (location.hash || '').slice(1); if (STATES.some(([k]) => k === h0)) setTimeout(() => state(h0), 90);
})();
