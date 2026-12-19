/* Parameters and expressions (M7.8, under review): the Parameters dialog, a value box's fx
   and its expression, a dimension driven by an expression and its Modify box, and a
   parameter made on the fly. It stands in for M7.1's `expr` and M7.2–M7.5's gate and
   commands: the language is docs/design/m7.0-parameters.md section 2 (its grammar, units,
   bare literals, functions, and rounding), and every refusal is section 4's words. The
   app ports the look; the core gives the words and the values. */
(function () {
  const A = () => window.APP;
  const S = () => window.APP.S;
  const esc = (s) => A().esc(s);

  // ───────── The language (M7.0 section 2) ─────────
  // Unit words: [factor to the held unit, length exponent, angle exponent] (section 2.3).
  const UNITS = { mm: [1, 1, 0], cm: [10, 1, 0], m: [1000, 1, 0], in: [25.4, 1, 0], ft: [304.8, 1, 0], deg: [1, 0, 1], rad: [180 / Math.PI, 0, 1] };
  const FUNCS = ['sin', 'cos', 'tan', 'asin', 'acos', 'atan', 'atan2', 'sqrt', 'abs', 'min', 'max', 'floor', 'ceil', 'round', 'exp', 'ln', 'log10', 'pow', 'hypot'];
  const LATER = ['e', 'tau', 'true', 'false', 'if', 'and', 'or', 'not', 'mod'];
  const NAME_RE = /^[A-Za-z_][A-Za-z0-9_]*$/;
  // What a reserved word is, as "(…)" says it: section 4's {what it is} (matched ignoring case).
  function reservedWhat(w) {
    const l = w.toLowerCase();
    if (l in UNITS) return 'a unit';
    if (FUNCS.includes(l)) return 'a function';
    if (l === 'pi') return 'the constant pi';
    if (l === 'e' || l === 'tau') return 'not a constant';
    if (LATER.includes(l)) return 'kept for later';
    return null;
  }
  // Section 4.1's suggestion for a reserved word in an expression: e and tau's, and a word the
  // grammar takes written in another case; none otherwise.
  function reservedFix(w) {
    const l = w.toLowerCase();
    if (l === 'e') return 'write exp(1)';
    if (l === 'tau') return 'write 2 * pi';
    if (w !== l && (l in UNITS || FUNCS.includes(l) || l === 'pi')) return `write ${l}`;
    return null;
  }
  // Each function's arguments (section 2.4): min and max two or more.
  const ARITY = { atan2: 2, pow: 2, hypot: 2, min: -2, max: -2 };
  function fail(message, o = {}) { const e = new Error(message); e.silico = Object.assign({ code: 'invalid_input', message, suggestion: null, cause: null, candidates: [] }, o); return e; }
  const read = (t, col, what, sug) => fail(`"=${t}" can't be read at column ${col}: ${what}`, { suggestion: sug || null });

  function lex(t) {
    const toks = [];
    for (let i = 0; i < t.length;) {
      const cp = t.codePointAt(i); const c = String.fromCodePoint(cp); const col = i + 1;
      if (cp > 127 || (/\s/.test(c) && c !== ' ') || !/[0-9A-Za-z_.+\-*/^(), ]/.test(c)) {
        const hex = cp.toString(16).toUpperCase().padStart(4, '0');
        const ascii = { 0x2212: ['-', '002D'], 0xd7: ['*', '002A'], 0xf7: ['/', '002F'] }[cp];
        throw fail(`"=${t}" has ${c} (U+${hex}) at column ${col}, which no expression may hold`, { suggestion: ascii ? `write ${ascii[0]} (U+${ascii[1]})` : null });
      }
      if (c === ' ') { i++; continue; }
      if (/[0-9.]/.test(c)) {
        const m = /^(\d+(\.\d*)?|\.\d+)([eE][+-]?\d+)?/.exec(t.slice(i));
        if (!m) throw read(t, col, 'a point that starts no number');
        const sig = m[1].replace('.', '').replace(/^0+/, '').replace(/0+$/, '');
        if (sig.length > 17) throw fail(`"=${t}" writes ${m[0]}, with more than the 17 significant digits a number may have`);
        toks.push({ type: 'num', text: m[0], col }); i += m[0].length; continue;
      }
      if (/[A-Za-z_]/.test(c)) { const m = /^[A-Za-z_][A-Za-z0-9_]*/.exec(t.slice(i)); toks.push({ type: 'word', text: m[0], col }); i += m[0].length; continue; }
      toks.push({ type: c, text: c, col }); i++;
    }
    return toks;
  }
  // Section 2.2's grammar, by recursive descent; each refusal at its column.
  function parse(t) {
    if (t.trim() === '') throw read(t, 1, 'nothing after =');
    const toks = lex(t); let k = 0; const opens = [];
    const peek = () => toks[k]; const next = () => toks[k++];
    const unclosed = () => { const c = opens[opens.length - 1]; return read(t, c, 'an unclosed parenthesis', `close the parenthesis at column ${c}`); };
    const reserved = (p) => fail(`"=${t}" reads ${p.text} at column ${p.col}, which is reserved (${reservedWhat(p.text)})`, { suggestion: reservedFix(p.text) });
    function sum() { let a = product(); while (peek() && (peek().type === '+' || peek().type === '-')) { const op = next(); a = { t: 'bin', op: op.type, a, b: product(), col: op.col }; } return a; }
    function product() { let a = unary(); while (peek() && (peek().type === '*' || peek().type === '/')) { const op = next(); a = { t: 'bin', op: op.type, a, b: unary(), col: op.col }; } return a; }
    function unary() { if (peek() && peek().type === '-') { const op = next(); return { t: 'neg', a: unary(), col: op.col }; } return power(); }
    function power() { const a = atom(); if (peek() && peek().type === '^') { const op = next(); return { t: 'pow', a, b: unary(), col: op.col }; } return a; }
    function unitAfter(node, can) {
      const p = peek();
      if (!(p && p.type === 'word' && Object.prototype.hasOwnProperty.call(UNITS, p.text))) return node;
      if (!can) throw read(t, p.col, node.t === 'name' ? `a unit after a name: write ${node.name} * 1 ${p.text}, or give the parameter the unit` : `a unit after pi: write pi * 1 ${p.text}`);
      next();
      const q = peek(); if (q && q.type === 'word' && Object.prototype.hasOwnProperty.call(UNITS, q.text)) throw read(t, q.col, 'a unit after a unit');
      return { t: 'unit', a: node, u: p.text, col: p.col };
    }
    function close() { const c = next(); if (!c) throw unclosed(); if (c.type !== ')') throw read(t, c.col, c.type === ',' ? "a comma outside a function's arguments" : `${c.text} where an operator should be`); opens.pop(); return c; }
    function atom() {
      const p = next();
      if (!p) { if (opens.length) throw unclosed(); const last = toks[toks.length - 1]; throw read(t, last.col, `nothing after ${last.text}`); }
      if (p.type === 'num') return unitAfter({ t: 'num', text: p.text, v: Number(p.text), col: p.col }, true);
      if (p.type === '(') { opens.push(p.col); const a = sum(); close(); return unitAfter({ t: 'paren', a, col: p.col }, true); }
      if (p.type === 'word') {
        if (FUNCS.includes(p.text) && !(peek() && peek().type === '(')) throw read(t, p.col, `${p.text} without its arguments: write ${p.text}(…)`);
        if (FUNCS.includes(p.text)) {
          opens.push(next().col); const args = [sum()];
          while (peek() && peek().type === ',') { next(); args.push(sum()); }
          close();
          const k = ARITY[p.text] || 1; const n = args.length;
          if (k > 0 ? n !== k : n < -k) throw read(t, p.col, `${p.text} takes ${k > 0 ? `${k} argument${k === 1 ? '' : 's'}` : `${-k} or more arguments`}, and has ${n}`);
          return unitAfter({ t: 'call', fn: p.text, args, col: p.col }, true);
        }
        if (p.text === 'pi') return unitAfter({ t: 'pi', col: p.col }, false);
        if (reservedWhat(p.text)) throw reserved(p);
        return unitAfter({ t: 'name', name: p.text, col: p.col }, false);
      }
      if (p.type === ',') throw read(t, p.col, "a comma outside a function's arguments");
      if (p.type === ')') throw read(t, p.col, 'a ) with nothing open');
      throw read(t, p.col, `${p.text} where a value should be`);
    }
    const tree = sum();
    const p = peek();
    if (p) {
      if (p.type === ',') throw read(t, p.col, "a comma outside a function's arguments");
      if (p.type === ')') throw read(t, p.col, 'a ) with nothing open');
      if (p.type === 'word' && reservedWhat(p.text)) throw reserved(p);
      throw read(t, p.col, `${p.text} where an operator should be`);
    }
    return tree;
  }
  // Section 3.3: spelling, never structure. A literal keeps the user's digits, as a plain decimal.
  function plain(s) {
    const [m, e] = s.toLowerCase().split('e'); const [ip, fp = ''] = m.split('.');
    let digits = ip + fp; let point = ip.length + (e ? parseInt(e, 10) : 0);
    while (digits.length > 1 && digits[0] === '0' && point > 1) { digits = digits.slice(1); point--; }
    let out = point <= 0 ? '0.' + '0'.repeat(-point) + digits : point >= digits.length ? digits + '0'.repeat(point - digits.length) : digits.slice(0, point) + '.' + digits.slice(point);
    if (out.includes('.')) out = out.replace(/0+$/, '').replace(/\.$/, '');
    out = out.replace(/^0+(?=\d)/, '');
    return out === '' ? '0' : out;
  }
  function pr(n) {
    switch (n.t) {
      case 'num': return plain(n.text);
      case 'pi': return 'pi';
      case 'name': return n.name;
      case 'paren': return '(' + pr(n.a) + ')';
      case 'unit': return pr(n.a) + ' ' + n.u;
      case 'neg': return '-' + pr(n.a);
      case 'bin': return pr(n.a) + ' ' + n.op + ' ' + pr(n.b);
      case 'pow': return pr(n.a) + ' ^ ' + pr(n.b);
      case 'call': return n.fn + '(' + n.args.map(pr).join(', ') + ')';
    }
    return '';
  }
  function names(n, out = new Set()) {
    if (!n) return out;
    if (n.t === 'name') out.add(n.name);
    for (const c of [n.a, n.b, ...(n.args || [])]) if (c) names(c, out);
    return out;
  }
  const unitless = (q) => q.L === 0 && q.A === 0;
  const plainUnit = (q) => (q.L === 1 && q.A === 0) || (q.L === 0 && q.A === 1);
  // Section 4's {unit}: mm^L then deg^A, an exponent of 1 unwritten and a zero exponent's unit left out.
  const unitSpell = (q) => [q.L ? (q.L === 1 ? 'mm' : 'mm^' + q.L) : '', q.A ? (q.A === 1 ? 'deg' : 'deg^' + q.A) : ''].filter(Boolean).join(' ');
  function unitName(q) {
    if (unitless(q)) return 'a number with no unit';
    if (q.L === 1 && q.A === 0) return 'a length';
    if (q.L === 0 && q.A === 1) return 'an angle';
    return 'a quantity in ' + unitSpell(q);
  }
  function fmtQ(q) {
    if (!q) return '?';
    const v = q.L === 1 && q.A === 0 ? Math.round(q.v * 1e6) / 1e6 : q.L === 0 && q.A === 1 ? Math.round(q.v * 1e9) / 1e9 : q.v;
    if (q.L === 1 && q.A === 0) return A().fmt(v, 6).replace(/,/g, '') + ' mm';
    if (q.L === 0 && q.A === 1) return A().fmt(v, 9).replace(/,/g, '') + '°';
    if (unitless(q)) return String(v);
    return String(v) + ' ' + unitSpell(q);
  }
  // Section 2.3's rule: a bare literal takes the other operand's plain unit, never the field's.
  function agree(t, a, b, n, verb) {
    if (a.L === b.L && a.A === b.A) return { L: a.L, A: a.A };
    if (a.bare && unitless(a) && plainUnit(b)) return { L: b.L, A: b.A };
    if (b.bare && unitless(b) && plainUnit(a)) return { L: a.L, A: a.A };
    throw fail(`"=${t}" ${verb(unitName(a), unitName(b))} at column ${n.col}`);
  }
  function ev(n, t, look) {
    const fin = (v) => { if (!Number.isFinite(v)) throw fail(`"=${t}" overflows at column ${n.col}`); return v; };
    switch (n.t) {
      case 'num': return { v: n.v, L: 0, A: 0, bare: true };
      case 'pi': return { v: Math.PI, L: 0, A: 0 };
      case 'name': return look(n);
      case 'paren': { const q = ev(n.a, t, look); return { v: q.v, L: q.L, A: q.A }; }
      case 'unit': { const q = ev(n.a, t, look); const [f, L, An] = UNITS[n.u]; return { v: fin(q.v * f), L: q.L + L, A: q.A + An }; }
      case 'neg': { const q = ev(n.a, t, look); return { v: -q.v, L: q.L, A: q.A, bare: n.a.t === 'num' }; }
      case 'bin': {
        const a = ev(n.a, t, look), b = ev(n.b, t, look);
        if (n.op === '+') { const u = agree(t, a, b, n, (x, y) => `adds ${x} to ${y}`); return { v: fin(a.v + b.v), ...u }; }
        if (n.op === '-') { const u = agree(t, a, b, n, (x, y) => `takes ${y} from ${x}`); return { v: fin(a.v - b.v), ...u }; }
        if (n.op === '*') return { v: fin(a.v * b.v), L: a.L + b.L, A: a.A + b.A };
        if (b.v === 0) throw fail(`"=${t}" divides by 0 at column ${n.col}`);
        return { v: fin(a.v / b.v), L: a.L - b.L, A: a.A - b.A };
      }
      case 'pow': {
        const a = ev(n.a, t, look), b = ev(n.b, t, look);
        if (!unitless(b)) throw fail(`"=${t}" takes the exponent of ${unitName(b)}`);
        if (!unitless(a) && !Number.isInteger(b.v)) throw fail(`"=${t}" raises ${unitName(a)} to ${b.v}, which isn't whole`);
        if (a.v < 0 && !Number.isInteger(b.v)) throw fail(`"=${t}" takes the ^ of ${pr(n.a)}, outside its domain`);
        return { v: fin(Math.pow(a.v, b.v)), L: a.L * b.v, A: a.A * b.v };
      }
      case 'call': {
        const q = n.args.map((x) => ev(x, t, look)); const f = n.fn; const x0 = pr(n.args[0]);
        const arity = { atan2: 2, pow: 2, hypot: 2 }[f] || (f === 'min' || f === 'max' ? -2 : 1);
        if ((arity > 0 && q.length !== arity) || (arity === -2 && q.length < 2)) throw fail(`"=${t}" gives ${f} ${q.length} argument${q.length === 1 ? '' : 's'}`);
        if (['sin', 'cos', 'tan'].includes(f)) {
          if (unitless(q[0])) throw fail(`"=${t}" takes the ${f} of ${x0}, which has no unit`, { suggestion: `give the angle a unit, as in ${f}(${x0} deg)` });
          if (!(q[0].L === 0 && q[0].A === 1)) throw fail(`"=${t}" takes the ${f} of ${unitName(q[0])}`);
          return { v: Math[f](q[0].v * (Math.PI / 180)), L: 0, A: 0 };
        }
        if (['asin', 'acos', 'atan', 'exp', 'ln', 'log10'].includes(f)) {
          if (!unitless(q[0])) throw fail(`"=${t}" takes the ${f} of ${unitName(q[0])}`);
          const v = q[0].v;
          if ((f === 'asin' || f === 'acos') && (v < -1 || v > 1)) throw fail(`"=${t}" takes the ${f} of ${x0}, outside its domain`);
          if ((f === 'ln' || f === 'log10') && v <= 0) throw fail(`"=${t}" takes the ${f} of ${x0}, outside its domain`);
          if (f === 'exp') return { v: fin(Math.exp(v)), L: 0, A: 0 };
          if (f === 'ln') return { v: Math.log(v), L: 0, A: 0 };
          if (f === 'log10') return { v: Math.log10(v), L: 0, A: 0 };
          return { v: Math[f](v) * (180 / Math.PI), L: 0, A: 1 };
        }
        if (f === 'sqrt') { if (q[0].L % 2 || q[0].A % 2) throw fail(`"=${t}" takes the square root of ${unitName(q[0])}`); if (q[0].v < 0) throw fail(`"=${t}" takes the sqrt of ${x0}, outside its domain`); return { v: Math.sqrt(q[0].v), L: q[0].L / 2, A: q[0].A / 2 }; }
        if (f === 'abs' || f === 'floor' || f === 'ceil') return { v: Math[f](q[0].v), L: q[0].L, A: q[0].A };
        if (f === 'round') return { v: Math.sign(q[0].v) * Math.round(Math.abs(q[0].v)), L: q[0].L, A: q[0].A };
        if (f === 'pow') return ev({ t: 'pow', a: n.args[0], b: n.args[1], col: n.col }, t, look);
        if (f === 'min' || f === 'max' || f === 'hypot' || f === 'atan2') {
          const verb = { min: 'compares', max: 'compares', hypot: 'takes the hypot of', atan2: 'takes the atan2 of' }[f];
          let u = q[0]; for (let i = 1; i < q.length; i++) u = Object.assign(agree(t, u, q[i], n, (x, y) => `${verb} ${x} and ${y}`), { bare: false });
          if (f === 'hypot') return { v: Math.hypot(q[0].v, q[1].v), L: u.L, A: u.A };
          if (f === 'atan2') { if (q[0].v === 0 && q[1].v === 0) throw fail(`"=${t}" takes the atan2 of 0 and 0, outside its domain`); return { v: Math.atan2(q[0].v, q[1].v) * (180 / Math.PI), L: 0, A: 1 }; }
          return { v: Math[f](...q.map((x) => x.v)), L: u.L, A: u.A };
        }
      }
    }
    throw fail(`"=${t}" can't be evaluated`);
  }
  // Candidates for a name not found: within two edits after lower-casing, nearest first, at most 5.
  function lev(a, b) {
    a = a.toLowerCase(); b = b.toLowerCase();
    const d = Array.from({ length: a.length + 1 }, (_, i) => [i, ...Array(b.length).fill(0)]);
    for (let j = 1; j <= b.length; j++) d[0][j] = j;
    for (let i = 1; i <= a.length; i++) for (let j = 1; j <= b.length; j++) d[i][j] = Math.min(d[i - 1][j] + 1, d[i][j - 1] + 1, d[i - 1][j - 1] + (a[i - 1] === b[j - 1] ? 0 : 1));
    return d[a.length][b.length];
  }
  function candidates(name, params) {
    return params.map((p, i) => ({ n: p.name, d: lev(name, p.name), i })).filter((x) => x.d <= 2).sort((x, y) => x.d - y.d || x.i - y.i).slice(0, 5).map((x) => x.n);
  }

  // ───────── The bracket's parameters and the fields that read them ─────────
  // M7.0 section 3.1's block, and section 3.2's fields, the bracket's dimensions among them.
  const FIELDS = [
    // `form`: a sketch dimension's form, whose range the core's sketch gate words (a distance_y is signed).
    { key: 's0000001:constraints.ka000007.value', feature: 's0000001', path: 'constraints.ka000007.value', kind: 'length', p: 'W', dim: 'W', form: 'length' },
    { key: 's0000001:constraints.ka000008.value', feature: 's0000001', path: 'constraints.ka000008.value', kind: 'length', p: 'H', dim: 'H', form: 'length' },
    { key: 's0000001:constraints.ka000009.value', feature: 's0000001', path: 'constraints.ka000009.value', kind: 'length', p: 'tb', dim: 'tb', form: 'length' },
    { key: 's0000001:constraints.ka00000a.value', feature: 's0000001', path: 'constraints.ka00000a.value', kind: 'length', p: 'tu', dim: 'tu', form: 'length' },
    { key: 'p0000001:extent.length', feature: 'p0000001', path: 'extent.length', kind: 'length', p: 'D', what: 'pad' },
    { key: 's0000002:constraints.kb000001.value', feature: 's0000002', path: 'constraints.kb000001.value', kind: 'length', p: 'hd', form: 'diameter' },
    { key: 's0000002:constraints.kb000004.value', feature: 's0000002', path: 'constraints.kb000004.value', kind: 'length', p: 'hy', form: 'distance_y' },
    { key: 's0000002:constraints.kb000006.value', feature: 's0000002', path: 'constraints.kb000006.value', kind: 'length', p: 'pitch', form: 'distance_y' },
    { key: 's0000003:constraints.kc000001.value', feature: 's0000003', path: 'constraints.kc000001.value', kind: 'length', p: 'hd', form: 'diameter' },
    { key: 's0000003:constraints.kc000004.value', feature: 's0000003', path: 'constraints.kc000004.value', kind: 'length', p: 'hy', form: 'distance_y' },
    { key: 's0000003:constraints.kc000006.value', feature: 's0000003', path: 'constraints.kc000006.value', kind: 'length', p: 'pitch', form: 'distance_y' },
    { key: 'f0000001:radius', feature: 'f0000001', path: 'radius', kind: 'length', p: 'r', what: 'fillet' },
  ];
  const FIELD = Object.fromEntries(FIELDS.map((f) => [f.key, f]));
  const DIMKEY = { W: FIELDS[0].key, H: FIELDS[1].key, tb: FIELDS[2].key, tu: FIELDS[3].key };
  // The approved states (1 to 7) open the bracket as M5 drew it, with no parameters; states 17 to 19d open
  // M7.0 section 3.1's parametric bracket, so the screens under review don't change the approved ones.
  let seeded = false;
  function setSeeded(v) { seeded = !!v; }
  function seed(d) {
    d.params = []; d.fx = {};
    Object.assign(d.p, { hd: 5.5, hy: 12, pitch: 16 });
    if (d.kind !== 'bracket' || !seeded) return;
    d.params = [
      { name: 'thickness', kind: 'length', value: 5 },
      { name: 'width', kind: 'length', value: 40, note: 'Along y' },
      { name: 'pitch', kind: 'length', value: 16 },
      { name: 'hole_d', kind: 'length', value: 5.5, note: 'M5 clearance, ISO 273 medium' },
      { name: 'hole_y', kind: 'length', value: '=(width - pitch) / 2' },
      { name: 'holes', kind: 'number', value: 2 },
    ];
    d.fx = {
      [DIMKEY.W]: '=width * 1.5', [DIMKEY.tb]: '=thickness', [DIMKEY.tu]: '=thickness',
      'p0000001:extent.length': '=width',
      's0000002:constraints.kb000001.value': '=hole_d', 's0000002:constraints.kb000004.value': '=hole_y', 's0000002:constraints.kb000006.value': '=pitch',
      's0000003:constraints.kc000001.value': '=hole_d', 's0000003:constraints.kc000004.value': '=hole_y', 's0000003:constraints.kc000006.value': '=pitch',
      'f0000001:radius': '=thickness',
    };
  }
  const KIND_UNIT = { length: { L: 1, A: 0 }, angle: { L: 0, A: 1 }, number: { L: 0, A: 0 } };
  const textOf = (v) => (typeof v === 'string' ? v : plain(String(v)));
  const fieldWhat = (path, kind) => `${path} is ${kind === 'length' ? 'a length' : kind === 'angle' ? 'an angle' : 'a number'}`;

  // Section 4.3's kind rule: a result has exactly its field's kind.
  function kindCheck(t, q, kind, path) {
    const want = KIND_UNIT[kind];
    if (q.L === want.L && q.A === want.A) return;
    if (kind === 'length' && unitless(q)) throw fail(`"=${t}" has no unit, and ${path} is a length`, { suggestion: `give it a unit, as in "=(${t}) mm"; a fixed value can be the number alone, which is millimetres` });
    if (kind === 'angle' && unitless(q)) throw fail(`"=${t}" has no unit, and ${path} is an angle`, { suggestion: `give it a unit, as in "=(${t}) deg"; a fixed value can be the number alone, which is degrees` });
    if (kind === 'number') throw fail(`"=${t}" is ${unitName(q)}, and ${path} is a number with no unit`);
    throw fail(`"=${t}" is ${unitName(q)}, and ${fieldWhat(path, kind)}`);
  }
  // One expression evaluated against the parameters' values: its quantity, or its refusal with
  // section 4.3's cause (each parameter it read, with its value, in list order).
  function evalText(text, params, vals, kind, path) {
    const t = text.slice(1); let tree;
    tree = parse(t);
    const used = [...names(tree)];
    const readList = () => params.filter((p) => used.includes(p.name) && vals[p.name]).map((p) => `${p.name} = ${fmtQ(vals[p.name])}`).join(', ');
    let q;
    try {
      q = ev(tree, t, (n) => {
        if (!params.some((p) => p.name === n.name)) {
          const r = readList();
          throw fail(`"=${t}" reads ${n.name}, which no parameter is named`, { code: 'reference_broken', candidates: candidates(n.name, params), cause: r ? `"=${t}" reads ${r}` : null, missing: n.name });
        }
        const v = vals[n.name]; if (!v) throw fail(`"=${t}" reads ${n.name}, which has no value`, { cause: null });
        return { v: v.v, L: v.L, A: v.A };
      });
    } catch (e) { if (e.silico && e.silico.cause == null && readList()) e.silico.cause = `"=${t}" reads ${readList()}`; throw e; }
    const from = readList();
    const cause = `"=${t}" is ${fmtQ(q)}${from ? ', from ' + from : ''}`;
    try { kindCheck(t, q, kind, path); } catch (e) { e.silico.cause = cause; throw e; }
    return { q, cause, canon: '=' + pr(tree), used };
  }

  // ───────── The gate (M7.2, M7.3): every refusal at once, from the text alone ─────────
  function gate(params, fx, d) {
    const errors = [];
    const push = (o) => errors.push(Object.assign({ code: 'invalid_input', feature: null, cause: null, suggestion: null, candidates: [] }, o));
    const seen = new Map();
    const at = params.map((p) => p.name); // each parameter's path segment: its name, or its index (section 4)
    params.forEach((p, i) => {
      if (!NAME_RE.test(p.name) || p.name.length > 64) { at[i] = String(i); push({ row: p.name, parameter: `parameters.${i}.name`, message: `parameter ${i}'s name "${p.name}" isn't a name: a letter or _, then letters, digits, or _, at most 64 bytes`, col: 'name' }); return; }
      const what = reservedWhat(p.name);
      if (what) { push({ row: p.name, parameter: `parameters.${p.name}.name`, message: `"${p.name}" is reserved (${what}), and can't name a parameter`, col: 'name' }); return; }
      const twin = seen.get(p.name.toLowerCase());
      if (twin && twin.name === p.name) { at[i] = String(i); push({ row: p.name, rowIndex: i, parameter: `parameters.${i}.name`, message: `two parameters are named "${p.name}"`, col: 'name' }); }
      else if (twin) {
        const message = `two parameters are named "${twin.name}" and "${p.name}", which differ only in case`;
        push({ row: twin.name, parameter: `parameters.${twin.name}.name`, message, col: 'name' });
        push({ row: p.name, parameter: `parameters.${p.name}.name`, message, col: 'name' });
      } else seen.set(p.name.toLowerCase(), p);
    });
    if (params.length > 1000) push({ parameter: 'parameters', message: `the document has ${params.length} parameters, more than the 1000 it may have` });
    // Each value read; an expression's names noted for the cycle check.
    const trees = {};
    params.forEach((p, i) => {
      if (typeof p.value !== 'string') return;
      const vp = `parameters.${at[i]}.value`;
      if (p.value[0] !== '=') { push({ row: p.name, parameter: vp, col: 'value', ...stringRefusal(vp, p.kind) }); return; }
      try { const t = [...names(parse(p.value.slice(1)))]; if (at[i] === p.name) trees[p.name] = t; } catch (e) { push(Object.assign({ row: p.name, parameter: vp, col: 'value' }, e.silico)); }
    });
    // A cycle, named whole from its member first in list order, round it once.
    const inCycle = new Set();
    for (const p of params) {
      if (inCycle.has(p.name) || !trees[p.name]) continue;
      const path = findCycle(p.name, trees);
      if (!path) continue;
      path.forEach((n) => inCycle.add(n));
      const order = [...path];
      const first = params.find((x) => order.includes(x.name)).name; while (order[0] !== first) order.push(order.shift());
      if (order.length === 1) { push({ row: first, rows: order, parameter: `parameters.${first}.value`, col: 'value', message: `parameter ${first} reads itself: ${first} = "${params.find((x) => x.name === first).value}"`, suggestion: "give it a value that doesn't read it" }); continue; }
      const list = order.length === 2 ? `${order[0]} and ${order[1]}` : order.join(', ');
      const val = (n) => params.find((x) => x.name === n).value;
      push({ row: first, rows: order, parameter: `parameters.${first}.value`, col: 'value', message: `parameters ${list} read each other: ${order.map((n) => `${n} = "${val(n)}"`).join(', ')}`, suggestion: order.length === 2 ? 'give one of them a value that reads neither' : 'give one of them a value that reads none of the others' });
    }
    // Evaluate in the order their reads give, never rounded (section 2.7).
    const vals = {}; const failed = new Set(errors.map((e) => e.row).filter(Boolean));
    const visit = (name, stack) => {
      if (name in vals) return vals[name];
      const p = params.find((x) => x.name === name); if (!p || failed.has(name) || inCycle.has(name) || stack.has(name)) return (vals[name] = null);
      stack.add(name);
      if (typeof p.value === 'number') { vals[name] = { v: p.value, ...KIND_UNIT[p.kind] }; return vals[name]; }
      for (const n of trees[name] || []) visit(n, stack);
      try { vals[name] = evalText(p.value, params, vals, p.kind, `parameters.${name}.value`).q; } catch (e) { vals[name] = null; if (!(trees[name] || []).some((n) => failed.has(n) || inCycle.has(n))) push(Object.assign({ row: name, parameter: `parameters.${name}.value`, col: 'value' }, e.silico)); failed.add(name); }
      return vals[name];
    };
    params.forEach((p) => visit(p.name, new Set()));
    // Each field: evaluated, rounded once, then its own range (section 5.1).
    const fields = {};
    for (const [key, text] of Object.entries(fx || {})) {
      const f = FIELD[key]; if (!f) continue;
      try {
        const r = evalText(text, params, vals, f.kind, f.path);
        const v = Math.round(r.q.v * 1e6) / 1e6;
        const re = rangeErr(f, v); if (re) throw fail(re.message, { suggestion: re.suggestion, cause: r.cause });
        fields[key] = { v, cause: r.cause };
      } catch (e) { if (!e.silico) throw e; fields[key] = null; const usesBad = [...names(safeTree(text))].some((n) => failed.has(n) || inCycle.has(n)); if (!usesBad) push(Object.assign({ feature: f.feature, field: key, parameter: f.path }, e.silico)); }
    }
    return { vals, fields, errors };
  }
  function safeTree(text) { try { return parse(text.slice(1)); } catch (e) { return null; } }
  function findCycle(start, trees) {
    const stack = [[start, [start]]]; const seenAt = new Set();
    while (stack.length) {
      const [n, path] = stack.pop();
      for (const m of trees[n] || []) {
        if (m === start) return path;
        if (!seenAt.has(m) && trees[m]) { seenAt.add(m); stack.push([m, [...path, m]]); }
      }
    }
    return null;
  }
  function stringRefusal(path, kind) {
    const k = { length: ['a length in millimetres', 'write a number, such as 10.5, or an expression starting with =, such as "=width / 2"'], angle: ['an angle in degrees', 'write a number, such as 45, or an expression starting with =, such as "=360 deg / n"'], number: ['a number', 'write a number, such as 2.5, or an expression starting with =, such as "=n * 2"'] }[kind];
    return { message: `${path} is a string, not ${k[0]} or an expression`, suggestion: k[1] };
  }
  function featName(d, id) { return d ? A().featName(d, id) : id; }
  // The app's reader (read_typed) takes one form the commands refuse (M7.0 section 7): an optional
  // -, a number, and one unit word of the field's kind, sent as the plain number it evaluates to,
  // rounded as the kind is written; a unit word of another kind refused in section 4.3's words.
  function unitNumber(s, kind, path, feature) {
    const m = /^(-?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?) *([a-z]+)$/.exec(s);
    if (!m || !Object.prototype.hasOwnProperty.call(UNITS, m[2])) return null;
    const [f, L, An] = UNITS[m[2]]; const q = { v: Number(m[1]) * f, L, A: An };
    const want = KIND_UNIT[kind];
    if (q.L !== want.L || q.A !== want.A) {
      // Quoted as typed, outer spaces trimmed, with no "=": the "=" belongs only to an expression (M7.0 section 7).
      const message = kind === 'number' ? `"${s}" is ${unitName(q)}, and ${path} is a number with no unit` : `"${s}" is ${unitName(q)}, and ${path} is ${kind === 'length' ? 'a length' : 'an angle'}`;
      return { err: { code: 'invalid_input', feature: feature || null, parameter: path, message, cause: null, suggestion: null, candidates: [] } };
    }
    const r = kind === 'angle' ? 1e9 : 1e6;
    return { v: Math.round(q.v * r) / r, unit: m[2] };
  }
  // What a cell, a value box, or the Modify box holds, as the document would write it: a
  // number, an "=…" (canonical), a bare name read as "=name" (M7.0 section 7), or the string
  // refusal (section 4.1).
  function cellValue(text, kind, path) {
    const s = text.trim();
    if (/^[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?$/.test(s)) return { value: Number(s) };
    if (s[0] === '=') { try { return { value: '=' + pr(parse(s.slice(1))) }; } catch (e) { return { err: e.silico }; } }
    if (NAME_RE.test(s) && !reservedWhat(s)) return { value: '=' + s, bare: s };
    const u = unitNumber(s, kind, path); if (u) return u.err ? { err: u.err } : { value: u.v };
    return { err: Object.assign({ code: 'invalid_input' }, stringRefusal(path, kind)) };
  }

  // Applied on every rebuild (app.js's evaluate): each field's evaluated value reaches the model.
  function apply(d) {
    if (!d.params) return;
    const g = gate(d.params, d.fx, d);
    for (const [key, r] of Object.entries(g.fields)) if (r) d.p[FIELD[key].p] = r.v;
    d.paramGate = g;
  }
  // Each place that reads a parameter directly: parameters first, in list order, then each
  // feature's field in timeline order (M7.0 section 6.1).
  function readers(d, name) {
    const out = [];
    for (const p of d.params) if (typeof p.value === 'string' && p.value[0] === '=' && safeTree(p.value) && names(safeTree(p.value)).has(name)) out.push({ feature: null, param: p.name, field: `parameters.${p.name}.value`, text: p.value });
    for (const f of d.features) for (const fl of FIELDS) if (fl.feature === f.id && d.fx[fl.key] && safeTree(d.fx[fl.key]) && names(safeTree(d.fx[fl.key])).has(name)) out.push({ feature: f.id, field: fl.path, key: fl.key, text: d.fx[fl.key] });
    return out;
  }
  const readerName = (d, r) => (r.feature ? featName(d, r.feature) : r.param);
  function rewrite(text, from, to) { return text.replace(new RegExp(`(^|[^A-Za-z0-9_])${from}(?![A-Za-z0-9_])`, 'g'), `$1${to}`); }

  // ───────── The structured error, as an agent receives it ─────────
  function errJson(e) {
    return JSON.stringify({ code: e.code, message: e.message, feature: e.feature || null, elements: [], elements_total: 0, parameter: e.parameter || null, cause: e.cause || null, suggestion: e.suggestion || null, candidates: e.candidates || [], ranking: [], advice: null });
  }
  function card(e, o = {}) {
    const d = A().doc();
    const narrow = o.where && o.where !== 'cell' ? ' narrow' : '';
    return `<div class="err-card pcard${narrow}" role="alert"><div class="ec-head">${icon('error')}<span class="t">${esc(e.message)}</span><span class="ec-code" data-tip="The error's code, as agents receive it">${esc(e.code)}</span></div>
      <div class="ec-body"><div class="ec-kv">${e.feature ? `<span class="k">Feature</span><span>${esc(featName(d, e.feature))} <span class="mono" style="opacity:.7">${esc(e.feature)}</span></span>` : ''}
        ${e.parameter ? `<span class="k">Parameter</span><span class="mono">${esc(e.parameter)}</span>` : ''}
        ${e.cause ? `<span class="k">Cause</span><span>${esc(e.cause)}</span>` : ''}</div>
      ${e.suggestion ? `<div class="ec-fix">${esc(e.suggestion)}</div>` : ''}
      ${e.code === 'reference_broken' ? (e.candidates.length ? `<div class="cand-h">Candidates, closest first</div>` + e.candidates.map((c) => `<div class="cand"><div class="c-main"><span class="mono">${esc(c)}</span></div><button class="btn btn-secondary" data-pact="useName" data-from="${esc(e.missing || '')}" data-to="${esc(c)}" data-where="${esc(o.where || '')}">Use</button></div>`).join('') : '<div class="cand-h">No parameter is named within two letters of it</div>') : ''}
      <div class="ec-actions">${o.make && e.missing ? `<button class="btn btn-secondary" data-pact="offerMake" data-name="${esc(e.missing)}" data-where="${esc(o.where || '')}">${icon('plus')} Make ${esc(e.missing)}</button>` : ''}<button class="btn btn-ghost" data-act="copy" data-text="${esc(errJson(e))}" data-tip="Copies the structured error an agent receives">Copy as JSON</button></div></div></div>`;
  }

  // ───────── The Parameters dialog (Fusion's layout; M7.0 sections 6 and 12) ─────────
  let P = null; // S.params while it's open
  function open() {
    const d = A().doc(); if (!d) return;
    if (S().sketch) { A().toast('Finish or cancel the sketch first'); return; }
    if (S().dialog) A().cancelDialog();
    S().menu = null;
    P = S().params = { openSnap: A().snap(d), undoLen: d.undo.length, redo: d.redo.slice(), steps: [], pend: null, errs: [], expanded: null, add: null, q: '', info: null, refusal: null, hot: null };
    A().render();
  }
  function close() { P = S().params = null; A().syncHighlight(); A().render(); }
  function step(label, fn) {
    const d = A().doc(); const before = A().snap(d);
    fn(d); apply(d);
    if (A().snap(d) === before) return false;
    // Each change is an undo step at once, as the status bar counts it; Cancel takes them back.
    P.steps.push(label); d.undo.push({ s: before, rev: d.rev, label }); d.redo = [];
    A().edit(() => {}, { noUndo: true, preview: true, before });
    return true;
  }
  function ok() {
    if (!P) return;
    if (P.pend && P.errs.length) return;
    if (P.pend) commit();
    if (P && P.errs.length) return;
    const d = A().doc(); const n = P.steps.length;
    close();
    if (n) A().toast(n === 1 ? `${d.undo[d.undo.length - 1].label}. ${A().KEYNAME.Mod}Z undoes it.` : `${n} changes to the parameters. ${A().KEYNAME.Mod}Z undoes each, newest first.`, 'check');
  }
  function cancel() {
    const d = A().doc(); const snap = P.openSnap;
    d.undo.length = P.undoLen; d.redo = P.redo; close();
    if (A().snap(d) !== snap) { A().restore(d, snap); d.rev++; A().startRebuild(d); A().toast('Parameters unchanged'); }
  }
  // A cell's text committed: one command, or refused with every reason at once.
  function commit() {
    const d = A().doc(); const e = P.pend; if (!e) return;
    const p = d.params.find((x) => x.name === e.name); if (!p) { P.pend = null; return; }
    if (e.col === 'value') {
      if (textOf(p.value) === e.text.trim()) { P.pend = null; P.errs = []; A().render(); return; }
      const cv = cellValue(e.text, p.kind, `parameters.${p.name}.value`);
      if (cv.err) { P.errs = [Object.assign({ parameter: `parameters.${p.name}.value` }, cv.err)]; A().render(); return; }
      const params = d.params.map((x) => (x === p ? Object.assign({}, x, { value: cv.value }) : x));
      const g = gate(params, d.fx, d);
      if (g.errors.length) { P.errs = g.errors; A().render(); return; }
      P.pend = null; P.errs = []; P.info = null;
      step(`Set ${p.name}`, () => { p.value = cv.value; });
    } else if (e.col === 'name') {
      const to = e.text.trim(); if (to === p.name) { P.pend = null; P.errs = []; A().render(); return; }
      const params = d.params.map((x) => (x === p ? Object.assign({}, x, { name: to }) : x));
      const g = gate(params, {}, d); const errs = g.errors.filter((x) => x.col === 'name' && x.row === to);
      if (errs.length) { P.errs = errs; A().render(); return; }
      const rs = readers(d, p.name); const from = p.name;
      P.pend = null; P.errs = [];
      step(`Rename ${from} to ${to}`, (dd) => {
        for (const x of dd.params) if (typeof x.value === 'string') x.value = rewrite(x.value, from, to);
        for (const k of Object.keys(dd.fx)) dd.fx[k] = rewrite(dd.fx[k], from, to);
        p.name = to;
      });
      P.info = { kind: 'rename', from, to, rewritten: rs };
    } else if (e.col === 'note') {
      const note = e.text.trim(); P.pend = null; P.errs = [];
      step(`Set ${p.name}`, () => { if (note) p.note = note; else delete p.note; });
    }
    A().render();
  }
  function remove(name) {
    const d = A().doc(); const rs = readers(d, name);
    if (rs.length) { P.refusal = { name, readers: rs }; P.expanded = name; A().render(); return; }
    P.refusal = null; P.info = null;
    step(`Remove ${name}`, (dd) => { dd.params = dd.params.filter((x) => x.name !== name); });
    A().render();
  }
  // Add Parameter (Fusion's own small dialog): name, kind, value, note; refused as the gate refuses.
  function addCheck(a) {
    const d = A().doc(); const errs = [];
    if (a.name.trim()) {
      const params = [...d.params, { name: a.name.trim(), kind: a.kind, value: 0 }];
      gate(params, {}, d).errors.filter((x) => x.col === 'name' && x.row === a.name.trim()).forEach((x) => errs.push(x)); // the new row's own (a case twin is refused at each)
    }
    if (a.value.trim()) {
      // A name that can't be the path is named by its index (M7.0 section 4).
      const at = errs.length || !a.name.trim() ? String(d.params.length) : a.name.trim();
      const cv = cellValue(a.value, a.kind, `parameters.${at}.value`);
      if (cv.err) errs.push(Object.assign({ col: 'value', parameter: `parameters.${at}.value` }, cv.err));
      else if (!errs.length && a.name.trim()) {
        const g = gate([...d.params, { name: a.name.trim(), kind: a.kind, value: cv.value }], d.fx, d);
        g.errors.forEach((x) => errs.push(x));
        a.preview = g.vals[a.name.trim()];
      }
    }
    a.errs = errs; return errs;
  }
  function addOk() {
    const a = P.add; const d = A().doc();
    if (!a.name.trim() || !a.value.trim() || addCheck(a).length) { A().render(); return; }
    const cv = cellValue(a.value, a.kind, '');
    const np = { name: a.name.trim(), kind: a.kind, value: cv.value }; if (a.note.trim()) np.note = a.note.trim();
    P.add = null;
    step(`Add parameter ${np.name}`, (dd) => { dd.params.push(np); });
    P.hot = np.name; P.info = null;
    A().render();
  }

  function kindLabel(k) { return { length: ['Length', 'mm'], angle: ['Angle', '°'], number: ['Number', 'no unit'] }[k]; }
  function renderDialog() {
    const d = A().doc(); if (!d) return '';
    const g = d.paramGate || gate(d.params, d.fx, d);
    const q = P.q.trim().toLowerCase();
    const shown = d.params.filter((p) => !q || p.name.toLowerCase().includes(q) || (p.note || '').toLowerCase().includes(q) || textOf(p.value).toLowerCase().includes(q));
    const fieldsRead = Object.keys(d.fx).length;
    let rows = '';
    for (const p of shown) {
      const rs = readers(d, p.name);
      const pend = P.pend && P.pend.name === p.name ? P.pend : null;
      const bad = pend && P.errs.length ? P.errs.some((e) => e.row === p.name || (e.rows || []).includes(p.name) || e.feature || e.field || !e.row) : false;
      const badCol = bad ? pend.col : null;
      const cycleMate = P.errs.some((e) => (e.rows || []).includes(p.name)) && !(pend && pend.name === p.name);
      const val = g.vals[p.name];
      const [kl, ku] = kindLabel(p.kind);
      const vText = pend && pend.col === 'value' ? pend.text : textOf(p.value);
      const isExpr = String(vText).trim()[0] === '=';
      const nText = pend && pend.col === 'name' ? pend.text : p.name;
      const oText = pend && pend.col === 'note' ? pend.text : (p.note || '');
      const open = P.expanded === p.name || (bad && pend);
      const rsum = rs.length ? `<span class="pr-n">${rs.length}</span><span class="pr-who">${esc([...new Set(rs.map((r) => readerName(d, r)))].join(', '))}</span>` : '<span class="subdued">None</span>';
      rows += `<div class="prow ${P.hot === p.name ? 'hot' : ''} ${bad || cycleMate ? 'bad' : ''} ${open ? 'open' : ''}" role="row" data-name="${esc(p.name)}">
        <div class="pc"><input class="pin ${badCol === 'name' ? 'badin' : ''}" data-pkey="n:${esc(p.name)}" value="${esc(nText)}" aria-label="Name of ${esc(p.name)}" spellcheck="false"></div>
        <div class="pc pkind" data-tip="${kl}" data-tipd="A parameter's kind is fixed once it's made (set_parameter refuses kind, M7.0 section 6.2). Every value of it is ${p.kind === 'number' ? 'a number with no unit' : 'in ' + ku}.">${kl}<span class="subdued"> · ${ku}</span></div>
        <div class="pc"><div class="pexpr ${badCol === 'value' || cycleMate ? 'badin' : ''}">${isExpr ? `<span class="pfx" aria-hidden="true">${icon('fx')}</span>` : ''}<input class="pin mono" data-pkey="v:${esc(p.name)}" value="${esc(vText)}" aria-label="Value or expression of ${esc(p.name)}" spellcheck="false"></div></div>
        <div class="pc pval ${val ? '' : 'err-text'}" data-tip="${val ? esc(fmtQ(val)) : 'No value'}" data-tipd="${val ? (typeof p.value === 'string' ? esc(evalCause(d, p)) : 'A plain value') : 'It didn’t evaluate: an outline prints (?) here'}">${val ? esc(fmtQ(val)) : '?'}</div>
        <div class="pc"><button class="preaders" data-pact="readers" data-name="${esc(p.name)}" aria-expanded="${P.expanded === p.name}" ${rs.length ? '' : 'disabled'} data-tip="${rs.length ? 'Readers' : 'Nothing reads it'}" data-tipd="${rs.length ? 'Each place that reads it directly. Click to list them.' : 'Remove takes it out at once.'}">${rsum}</button></div>
        <div class="pc"><input class="pin" data-pkey="o:${esc(p.name)}" value="${esc(oText)}" placeholder="—" aria-label="Note of ${esc(p.name)}"></div>
        <div class="pc pact"><button class="ab-btn" data-pact="remove" data-name="${esc(p.name)}" aria-label="Remove ${esc(p.name)}" data-tip="Remove" data-tipd="${rs.length ? 'Refused while anything reads it' : 'Nothing reads it'}">${icon('trash')}</button></div>
      </div>`;
      if (open) rows += `<div class="pdetail">${detail(d, p, rs, pend, bad)}</div>`;
    }
    if (!d.params.length) rows = `<div class="pempty">No parameters yet. A parameter names a value that drives the part, and any length, angle, or count can read it: <b>${icon('plus')} Parameter</b> makes one.</div>`;
    else if (!shown.length) rows = `<div class="pempty">No parameter matches "${esc(P.q)}".</div>`;
    const R = S().rebuild; const running = R.state === 'running';
    const st = running ? `<span class="spinner"></span>Rebuilding what reads them · ${R.done} of ${R.steps}<span style="flex:1"></span><span class="subdued">The model updates behind this dialog</span>`
      : `${icon('check')} ${P.steps.length ? `${P.steps.length} change${P.steps.length > 1 ? 's' : ''} · revision ${d.rev} · ${R.ms} ms` : 'No changes yet'}<span style="flex:1"></span><span class="subdued">${P.steps.length ? 'Each is its own undo step; Cancel takes them all back' : 'Each change rebuilds its readers at once'}</span>`;
    const info = P.info && P.info.kind === 'rename' ? `<div class="pinfo">${icon('check')}<span>Renamed <span class="mono">${esc(P.info.from)}</span> to <span class="mono">${esc(P.info.to)}</span>${P.info.rewritten.length ? `, rewriting ${P.info.rewritten.length} reader${P.info.rewritten.length > 1 ? 's' : ''}: ${P.info.rewritten.map((r) => `${esc(readerName(d, r))} <span class="mono subdued">${esc(r.field)}</span>`).join(', ')}` : ''}</span><button class="ab-btn" data-pact="dismissInfo" aria-label="Dismiss">${icon('close')}</button></div>` : '';
    const okOff = !!(P.pend && P.errs.length);
    return `<div class="backdrop params-back" data-pact="backdrop"><div class="modal params-win" role="dialog" aria-modal="true" aria-label="Parameters" data-pstop="1">
      <div class="m-head">${icon('fx')}<span>Parameters</span><span class="subdued" style="font-size:12px">${esc(d.file)}</span><span class="grow"></span>
        <div class="field" style="width:200px;height:24px">${icon('search')}<input data-pkey="pq" placeholder="Search" value="${esc(P.q)}" aria-label="Search parameters"></div>
        <button class="ab-btn" data-pact="cancel" aria-label="Cancel" data-tip="Cancel" data-tipk="Esc">${icon('close')}</button></div>
      <div class="ptools"><button class="btn btn-secondary" data-pact="add" data-tip="Add a parameter" data-tipd="A name, a kind, and a value or an expression (add_parameter)">${icon('plus')} Parameter</button>
        <span class="subdued">${d.params.length} parameter${d.params.length === 1 ? '' : 's'} · ${fieldsRead} field${fieldsRead === 1 ? '' : 's'} read them</span><span style="flex:1"></span>
        <span class="subdued">Click a name, value, or note to edit it. ${A().kbd(['Enter'])} applies it</span></div>
      ${info}
      <div class="ptable" role="table" aria-label="Parameters">
        <div class="prow phead" role="row"><div>Name</div><div>Kind</div><div>Value or expression</div><div style="text-align:right">Value</div><div>Readers</div><div>Note</div><div></div></div>
        <div class="pbody">${rows}</div>
      </div>
      <div class="pstatus ${running ? 'running' : ''}">${st}</div>
      <div class="m-foot"><span class="subdued pfoot-note">Cancel puts every parameter back as it was when this opened.</span><span style="flex:1"></span><button class="btn btn-secondary" data-pact="cancel">Cancel <span class="kbd">Esc</span></button><button class="btn btn-primary" data-pact="ok" ${okOff ? 'disabled' : ''} data-tip="${okOff ? 'Fix or Esc the red value first' : 'OK'}">OK <span class="kbd">↵</span></button></div>
      ${P.add ? renderAdd(d) : ''}
    </div></div>`;
  }
  function evalCause(d, p) { try { return evalText(p.value, d.params, d.paramGate.vals, p.kind, `parameters.${p.name}.value`).cause; } catch (e) { return ''; } }
  function detail(d, p, rs, pend, bad) {
    let h = '';
    if (bad && pend) h += P.errs.map((e) => card(e, { where: 'cell', make: true })).join('') + `<div class="pnote">${A().kbd(['Esc'])} puts the cell back. Nothing changes until it reads.</div>`;
    if (P.refusal && P.refusal.name === p.name) {
      const rr = P.refusal.readers;
      // remove_parameter's refusal (M7.0 section 6.2): a summary, then one error for each reader, the first 100.
      const n = rr.length; const head = `${p.name} is read by ${n} ${n === 1 ? 'field' : 'fields'}, so it can't be removed`;
      const errs = [{ code: 'invalid_input', message: head, feature: null, parameter: `parameters.${p.name}`, cause: null, suggestion: `write each of them without ${p.name} first` }]
        .concat(rr.slice(0, 100).map((r) => ({ code: 'invalid_input', message: `"${r.text}" reads ${p.name}`, feature: r.feature, parameter: r.field, cause: null, suggestion: null })));
      h += `<div class="err-card pcard" role="alert"><div class="ec-head">${icon('error')}<span class="t">${esc(head)}</span><span class="ec-code">invalid_input</span></div>
        <div class="ec-body"><div class="ec-kv">${errs.slice(1).map((e, i) => `<span class="k">${rr[i].feature ? esc(featName(d, rr[i].feature)) : 'Parameter'}</span><span><span class="mono">${esc(e.parameter)}</span> <span class="subdued">${esc(e.message)}</span></span>`).join('')}</div>
        <div class="ec-fix">${esc(errs[0].suggestion)}</div>
        <div class="ec-actions"><button class="btn btn-ghost" data-act="copy" data-text="${esc(JSON.stringify(errs))}" data-tip="Copies the structured errors an agent receives">Copy as JSON</button><button class="btn btn-ghost" data-pact="dismissRefusal">Dismiss</button></div></div></div>`;
    } else if (P.expanded === p.name && rs.length) {
      h += `<div class="preadlist"><div class="cand-h" style="color:var(--g550)">Read directly by</div>${rs.map((r) => `<div class="prd" ${r.feature ? `data-phover="${r.feature}"` : ''}><span class="r-icon">${icon(r.feature ? ({ s: 'sketch', p: 'pad', h: 'pocket', f: 'fillet' }[r.feature[0]] || 'box') : 'fx')}</span><span class="prd-n">${esc(readerName(d, r))}</span><span class="mono subdued">${esc(r.field)}</span><span class="mono prd-t">${esc(r.text)}</span></div>`).join('')}
        <div class="pnote">A feature that reads it through another parameter is that parameter's reader.</div></div>`;
    }
    return h;
  }
  function renderAdd(d) {
    const a = P.add; const [, ku] = kindLabel(a.kind);
    const nameErr = (a.errs || []).filter((e) => e.col === 'name');
    const valErr = (a.errs || []).filter((e) => e.col !== 'name');
    const okOff = !a.name.trim() || !a.value.trim() || (a.errs || []).length;
    return `<div class="padd-back"><div class="modal padd" role="dialog" aria-modal="true" aria-label="Add Parameter">
      <div class="m-head">${icon('plus')}<span>Add Parameter</span><span class="grow"></span><button class="ab-btn" data-pact="addCancel" aria-label="Cancel">${icon('close')}</button></div>
      <div class="m-body">
        <div class="lbl">Name</div><div class="field ${nameErr.length ? 'bad' : ''}"><input class="mono" data-pkey="a:name" value="${esc(a.name)}" placeholder="width" spellcheck="false" aria-label="Name"></div>
        ${nameErr.map((e) => `<div class="pmsg err-text">${esc(e.message)}</div>`).join('')}
        <div class="lbl">Kind</div><div class="seg" role="radiogroup">${['length', 'angle', 'number'].map((k) => `<button class="${a.kind === k ? 'on' : ''}" data-pact="addKind" data-k="${k}" role="radio" aria-checked="${a.kind === k}" style="height:22px">${kindLabel(k)[0]}</button>`).join('')}</div>
        <div class="lbl">Value or expression</div><div class="field ${valErr.length ? 'bad' : ''}">${a.value.trim()[0] === '=' ? `<span class="pfx" style="padding-left:6px">${icon('fx')}</span>` : ''}<input class="mono" data-pkey="a:value" value="${esc(a.value)}" placeholder="${a.kind === 'angle' ? '45, or =360 deg / n' : a.kind === 'number' ? '4, or =n * 2' : '10, or =width / 2'}" spellcheck="false" aria-label="Value or expression"><span class="unit">${a.preview ? esc(fmtQ(a.preview)) : ku}</span></div>
        ${valErr.map((e) => card(e, { where: 'add' })).join('')}
        <div class="lbl">Note <span class="subdued">· optional</span></div><div class="field"><input data-pkey="a:note" value="${esc(a.note)}" placeholder="What it is for, as the table shows it" aria-label="Note"></div>
        <div class="hint-block" style="margin:12px 0 0">A name is a letter or _, then letters, digits, or _. Names are case-sensitive, and two can't differ only in case. It goes at the end of the list; the order is only for reading.</div>
      </div>
      <div class="m-foot"><button class="btn btn-secondary" data-pact="addCancel">Cancel <span class="kbd">Esc</span></button><button class="btn btn-primary" data-pact="addOk" ${okOff ? 'disabled' : ''}>Add <span class="kbd">↵</span></button></div></div></div>`;
  }
  function render() {
    let host = document.getElementById('params');
    if (!host) { host = document.createElement('div'); host.id = 'params'; document.body.appendChild(host); }
    const fk = document.activeElement && document.activeElement.dataset && document.activeElement.dataset.pkey;
    const s0 = fk && document.activeElement.selectionStart, s1 = fk && document.activeElement.selectionEnd;
    host.innerHTML = P && A().doc() ? renderDialog() : '';
    if (fk) { const el = host.querySelector(`[data-pkey="${CSS.escape(fk)}"]`); if (el) { el.focus(); try { el.setSelectionRange(s0, s1); } catch (e) { /* not text */ } } }
  }

  // ───────── A value box's fx (feature dialogs) and the Modify box (sketch dimensions) ─────────
  // What a box's text does (M7.0 section 7): an expression or a parameter's name is read and
  // evaluated; a number on a box an expression drives is refused unless the user chooses to
  // replace it; a number on a dimension equal to a bare parameter (whose own value is a number)
  // goes to that parameter; a name no parameter has offers to make it.
  function readBox(d, text, o) {
    const s = text.trim(); const params = d.params || [];
    const vals = (d.paramGate || gate(params, d.fx, d)).vals;
    // The box's text is text, never JSON: empty text, spaces alone, and `true` (reserved) fall through
    // to the string refusal below; `null` is a name like any other (M7.0 section 7).
    // "6 mm": read as the plain number it is, then as a number typed (section 7).
    const un = unitNumber(s, o.kind, o.path, o.feature);
    if (un && un.err) return { kind: 'error', errs: [un.err] };
    if (un) { const r = readBox(d, String(un.v), o); return Object.assign(r, { from: s }); }
    if (/^[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?$/.test(s)) {
      const v = Number(s);
      if (o.current) {
        const bare = bareParam(d, o.current);
        if (bare && o.dimension) {
          const g = gate(params.map((x) => (x === bare ? Object.assign({}, x, { value: v }) : x)), d.fx, d);
          if (g.errors.length) return { kind: 'error', errs: g.errors, setParam: bare.name };
          return { kind: 'setParam', name: bare.name, v, others: readers(d, bare.name).filter((r) => r.key !== o.key).length, readersList: readers(d, bare.name).filter((r) => r.key !== o.key) };
        }
        if (!o.replace) return { kind: 'refuse', v, expr: o.current };
      }
      const re = rangeErr(fieldOf(o), v); if (re) return { kind: 'error', errs: [re] };
      return { kind: 'number', v };
    }
    let t = s; let bare = null;
    if (s[0] !== '=') {
      if (NAME_RE.test(s) && !reservedWhat(s)) {
        if (!params.some((p) => p.name === s)) return { kind: 'offer', name: s };
        t = '=' + s; bare = s;
      } else return { kind: 'error', errs: [Object.assign({ code: 'invalid_input', parameter: o.path, feature: o.feature }, stringRefusal(o.path, o.kind))] };
    }
    try {
      const r = evalText(t, params, vals, o.kind, o.path);
      const v = Math.round(r.q.v * 1e6) / 1e6;
      const re = rangeErr(fieldOf(o), v); if (re) return { kind: 'error', errs: [Object.assign(re, { cause: r.cause })] };
      return { kind: 'expr', text: r.canon, v, cause: r.cause, bare };
    } catch (e) {
      if (!e.silico) throw e;
      return { kind: 'error', errs: [Object.assign({ feature: o.feature, parameter: o.path }, e.silico)] };
    }
  }
  // A field's own range, in the words the core gives today (M7.0 section 4.3: "the field's message as
  // today"): the pad's (pattern_gate's), the fillet's (silico-protocol's check_length), and a sketch
  // dimension's (sketch_gate's, a distance_x or distance_y signed). Null when the value is in range.
  function rangeErr(o, v) {
    const g = A().fmt(v, 6).replace(/,/g, '');
    const base = { code: 'invalid_input', feature: o.feature, parameter: o.path, cause: null, suggestion: null, candidates: [] };
    if (o.what === 'pad') return v > 0 && v <= 1e6 ? null : Object.assign(base, { message: `pad ${o.path} must be a length above 0 mm and at most 1000000 mm (a kilometre), got ${g}`, suggestion: `give the pad a valid ${o.path}` });
    if (o.what === 'fillet') return v > 1e-7 && v <= 1e6 ? null : Object.assign(base, { message: `the fillet's radius must be a length above 1e-7 mm and at most 1e6 mm (a kilometre), got ${g}` });
    const form = o.form || 'length'; const signed = form === 'distance_x' || form === 'distance_y';
    const most = form === 'diameter' ? 2e6 : 1e6;
    if (signed ? Math.abs(v) <= most : v > 0 && v <= most) return null;
    const range = signed ? `at most ${most} mm either way` : `above 0 and at most ${most} mm`;
    return Object.assign(base, { message: `a ${form}'s value is ${g} mm, but it must be ${range}`, suggestion: `give the ${form} a value ${range}` });
  }
  const fieldOf = (o) => (o.key && FIELD[o.key]) || { feature: o.feature, path: o.path, form: 'length' };
  // "=width", "width" a parameter whose own value is a number (M7.0 section 7's exception).
  function bareParam(d, expr) {
    const tr = safeTree(String(expr)); if (!tr || tr.t !== 'name') return null;
    const p = (d.params || []).find((x) => x.name === tr.name);
    return p && typeof p.value === 'number' ? p : null;
  }
  // The suggestions under a box: parameters whose names start with the word being typed.
  function suggest(d, text) {
    const s = text; if (!(s.trim()[0] === '=' || NAME_RE.test(s.trim()))) return [];
    const m = /[A-Za-z_][A-Za-z0-9_]*$/.exec(s); if (!m) return [];
    const w = m[0].toLowerCase();
    return (d.params || []).filter((p) => p.name.toLowerCase().startsWith(w) && p.name !== m[0]).slice(0, 6);
  }
  function suggestList(d, text, where) {
    const g = d.paramGate || { vals: {} };
    const ss = suggest(d, text); if (!ss.length) return '';
    return `<div class="psuggest" role="listbox">${ss.map((p, i) => `<button class="mi ${i === 0 ? 'kfocus' : ''}" data-pact="suggest" data-where="${where}" data-name="${esc(p.name)}" role="option">${icon('fx')}<span class="strong mono">${esc(p.name)}</span><span class="subdued" style="margin-left:8px">${esc(fmtQ(g.vals[p.name]))}</span><span class="sc subdued" style="font-size:10.5px">${i === 0 ? A().kbd(['Tab']) : esc(kindLabel(p.kind)[0])}</span></button>`).join('')}</div>`;
  }
  function completeName(text, name) { return text.replace(/[A-Za-z_][A-Za-z0-9_]*$/, name); }

  // Pad's Distance and Fillet's Radius: the field, its fx, and what follows it in the dialog.
  const DIALOG_FIELD = { dist: 'p0000001:extent.length', rad: 'f0000001:radius' };
  function dialogOpen(D) {
    const d = A().doc(); const key = D.featureId ? DIALOG_FIELD[D.type === 'pad' ? 'dist' : 'rad'] : null;
    D.fxKey = key && d.fx && d.fx[key] ? key : null; D.openExpr = D.fxKey ? d.fx[key] : null;
    if (D.openExpr) D.text = D.openExpr;
    D.fxView = false; D.res = null; D.errs = null; D.offer = null; D.refuse = null;
    if (D.openExpr) D.res = readBox(d, D.text, boxOpts(D, D.type === 'pad' ? 'dist' : 'rad'));
  }
  function boxOpts(D, input) {
    const key = DIALOG_FIELD[input]; const f = FIELD[key];
    return { key, feature: f.feature, path: f.path, kind: 'length', what: f.what, range: f.range || [0, 1e6], current: D.replaced ? null : D.openExpr, replace: !!D.replaced };
  }
  function dialogInput(D, input, value) {
    if (!(input in DIALOG_FIELD) || !D.featureId) return false;
    const d = A().doc(); D.text = value; D.offer = null; D.refuse = null; D.errs = null; D.bad = null;
    const o = boxOpts(D, input); const r = readBox(d, value, o); D.res = r;
    const key = DIALOG_FIELD[input]; const pk = FIELD[key].p;
    if (r.kind === 'number') A().edit((dd) => { delete dd.fx[key]; dd.p[pk] = r.v; }, { noUndo: true, preview: true });
    else if (r.kind === 'expr') A().edit((dd) => { dd.fx[key] = r.text; dd.p[pk] = r.v; }, { noUndo: true, preview: true });
    else {
      if (r.kind === 'error') { D.errs = r.errs; D.bad = r.errs[0].message; }
      if (r.kind === 'refuse') { D.refuse = r; D.bad = 'refused'; }
      if (r.kind === 'offer') { D.offer = r; D.bad = 'offer'; }
      A().render();
    }
    return true;
  }
  function dialogRows(D, label, input, unit, disabled) {
    const d = A().doc(); const text = D.text; const r = D.res;
    const isExpr = String(text).trim()[0] === '=' || (r && r.kind === 'expr');
    const val = r && r.kind === 'expr' ? A().fmt(r.v, 6) + ' ' + unit : null;
    const shownText = D.fxView && val ? val : text;
    let h = `<div class="prop"><span class="k">${label}</span><div class="field fxfield ${D.errs || D.refuse || (D.offer && false) ? 'bad' : ''} ${D.fxView ? 'valview' : ''}">
      <input class="${isExpr ? 'mono' : ''}" data-key="dlg-${input}" data-input="${input}" value="${esc(shownText)}" aria-label="${label}: a number in millimetres, an expression starting with =, or a parameter's name" ${disabled || D.fxView ? 'readonly' : ''} spellcheck="false">
      ${isExpr && val && !D.fxView ? `<span class="fxval" data-tip="${esc(val)}" data-tipd="${esc(r.cause)}">${esc(val)}</span>` : isExpr ? '' : `<span class="unit">${unit}</span>`}
      ${isExpr ? `<button class="fxbtn ${D.fxView ? 'on' : ''}" data-pact="fxView" aria-pressed="${!!D.fxView}" data-tip="${D.fxView ? 'Show the expression' : 'Show the value'}" data-tipd="Switches the box between the expression and the value it gives. The value can't be edited.">${icon('fx')}</button>` : ''}</div></div>`;
    // While the text can still become a parameter's name, the names it could be come first and a refusal waits.
    const sug = !D.fxView && !disabled ? suggestList(d, text, 'dlg-' + input) : '';
    if (sug) h += `<div class="prop prow-sub"><span></span><div style="min-width:0;position:relative">${sug}</div></div>`;
    if (D.fxView) h += `<div class="prop prow-sub"><span></span><span class="subdued pmsg">The value ${esc(val)} is the expression's. ${icon('fx')} shows the expression to edit it.</span></div>`;
    else if (r && r.kind === 'expr') h += `<div class="prop prow-sub"><span></span><span class="subdued pmsg">${esc(r.cause)}${r.bare ? ` · read as <span class="mono">=${esc(r.bare)}</span>` : ''}</span></div>`;
    else if (r && r.from && r.kind === 'number') h += `<div class="prop prow-sub"><span></span><span class="subdued pmsg">${esc(r.from)} is ${esc(A().fmt(r.v, 6).replace(/,/g, ''))} mm, sent as the number ${esc(String(r.v))}</span></div>`;
    if (D.refuse) {
      h += `<div class="pboxnote err"><div class="pmsg-t">${icon('error')}<span>${esc(FIELD[DIALOG_FIELD[input]].path)} is driven by "${esc(D.refuse.expr)}"</span></div>
        <div class="pmsg subdued">A number here replaces the expression only if you choose it. Or write it as an expression.</div>
        <div class="ec-actions"><button class="btn btn-secondary" data-pact="replaceExpr" data-input="${input}">Replace it with ${esc(A().fmt(D.refuse.v, 6))} ${unit}</button><button class="btn btn-ghost" data-pact="keepExpr" data-input="${input}">Keep "${esc(D.refuse.expr)}"</button></div></div>`;
    }
    if (D.offer) {
      h += `<div class="pboxnote info"><div class="pmsg-t">${icon('fx')}<span>No parameter is named <span class="mono">${esc(D.offer.name)}</span></span></div>
        <div class="pmsg">Make it, a length of ${esc(A().fmt(A().doc().p[FIELD[DIALOG_FIELD[input]].p], 6))} ${unit} (${label}'s value now), and read it here?</div>
        <div class="ec-actions"><button class="btn btn-secondary" data-pact="makeParam" data-input="${input}" data-name="${esc(D.offer.name)}">${icon('plus')} Make ${esc(D.offer.name)}</button></div></div>`;
    }
    if (D.errs && !sug) h += D.errs.map((e) => card(e, { where: 'dlg-' + input, make: true })).join('');
    return h;
  }

  // ── Sketch: a dimension driven by an expression, and its Modify box ──
  function dimExpr(K, dim) { return K.fx ? K.fx[dim] : null; }
  function modifyOpen(K, dim, value) {
    const expr = dimExpr(K, dim);
    K.modify = { target: 'dim', dim, text: expr || A().fmt(value, 6).replace(/,/g, ''), fresh: true, expr, fxView: false };
    modifyInput(K, K.modify.text);
  }
  function modifyOpts(K, M) {
    // Smart Dimension's new dimension on a line (the over-define prompt's ka00000d) has no expression yet;
    // its path is the ID drawn for its sketch_add when the box opens, kept while it's open, and the add
    // carries it (M7.0 section 7).
    if (M.target === 'line') return { key: null, feature: 's0000001', path: 'constraints.ka00000d.value', kind: 'length', current: null, dimension: true };
    const f = FIELD[DIMKEY[M.dim || 'tu']];
    return { key: f.key, feature: 's0000001', path: f.path, kind: 'length', current: M.replaced ? null : M.expr, dimension: true };
  }
  function modifyInput(K, v) {
    const M = K.modify; if (!M) return; M.text = v; M.err = null;
    const d = A().doc();
    M.res = readBox(d, v, modifyOpts(K, M));
  }
  // Enter in the Modify box. True when it's handled here.
  function modifyAccept(K) {
    const M = K.modify; const d = A().doc(); if (!M) return true;
    const r = M.res || readBox(d, M.text, modifyOpts(K, M));
    if (r.kind === 'error' || r.kind === 'refuse' || r.kind === 'offer') { M.shown = true; A().render(); return true; }
    if (M.target === 'line') return r.v; // sketch.js's own flow places it, or asks about over-defining
    if (r.kind === 'setParam') {
      const p = d.params.find((x) => x.name === r.name); p.value = r.v; apply(d); syncK(K, d);
      K.modify = null; K.touched = true; A().render();
      A().toast(`Set ${r.name} to ${A().fmt(r.v, 6)} mm${r.others ? `: ${r.others} other field${r.others > 1 ? 's' : ''} that read it follow` : ''}.`, 'check');
      return true;
    }
    const dim = M.dim || 'tu';
    if (r.kind === 'expr') K.fx[dim] = r.text; else delete K.fx[dim];
    setDim(K, dim, r.v);
    const placed = M.target === 'tu'; if (placed) K.placed.tu = true;
    K.modify = null; K.touched = true; A().render();
    if (r.kind === 'expr') A().toast(`${placed ? 'Dimension placed, ' : 'Dimension '}driven by "${r.text}" (${A().fmt(r.v, 6)} mm).`, 'check');
    else if (placed) A().toast('Dimension placed. Bracket profile is fully defined.', 'check');
    return true;
  }
  function setDim(K, dim, v) { if (dim === 'tu') K.tu = v; else K.dims[dim] = v; }
  function syncK(K, d) { for (const dim of ['W', 'H', 'tb', 'tu']) if (K.fx[dim]) { const g = gate(d.params, { [DIMKEY[dim]]: K.fx[dim] }, d).fields[DIMKEY[dim]]; if (g) setDim(K, dim, g.v); } }
  function dimLabel(K, dim, value) {
    const e = dimExpr(K, dim);
    return { text: K.opts.expressions && e ? e : A().fmt(value), fx: !!e };
  }
  function dimCause(K, dim) {
    const e = dimExpr(K, dim); const d = A().doc(); if (!e) return null;
    try { return evalText(e, d.params, d.paramGate.vals, 'length', FIELD[DIMKEY[dim]].path).cause; } catch (x) { return e; }
  }
  function modifyBox(K, x, y) {
    const M = K.modify; const d = A().doc(); const r = M.res;
    const isExpr = M.text.trim()[0] === '=' || (r && r.kind === 'expr');
    const val = r && (r.kind === 'expr') ? A().fmt(r.v, 6) + ' mm' : null;
    const w = Math.max(72, Math.min(230, M.text.length * 7 + 18));
    const shownText = M.fxView && val ? val : M.text;
    let h = `<div class="modify-box ${isExpr ? 'fxmod' : ''}" style="left:${x}px;top:${y}px" role="dialog" aria-label="Modify dimension">
      ${M.expr ? `<button class="fxbtn ${M.fxView ? 'on' : ''}" data-pact="modFx" data-tip="${M.fxView ? 'Show the expression' : 'Show the value'}" data-tipd="This dimension is driven by an expression. Its value can't be edited">${icon('fx')}</button>` : ''}
      <input data-key="sk-mod" data-input="skmod" class="${isExpr ? 'mono' : ''} ${M.shown && r && (r.kind === 'error' || r.kind === 'refuse') ? 'bad' : ''}" style="width:${w}px;text-align:${isExpr ? 'left' : 'right'}" value="${esc(shownText)}" aria-label="Value in millimetres, an expression starting with =, or a parameter's name" ${M.fxView ? 'readonly' : ''} spellcheck="false">
      <span class="unit">${val && !M.fxView ? esc(val) : 'mm'}</span>
      <button class="ab-btn" data-act="skModOk" aria-label="Accept" data-tip="Accept" data-tipk="Enter">${icon('check')}</button><button class="ab-btn" data-act="skModCancel" aria-label="Cancel" data-tip="Cancel" data-tipk="Esc">${icon('close')}</button></div>`;
    let note = '';
    const sug = !M.fxView ? suggestList(d, M.text, 'sk-mod') : '';
    note += sug;
    if (r && r.kind === 'setParam') note += `<div class="pboxnote info pset">${icon('fx')}<div><div>Sets <span class="mono">${esc(r.name)}</span> to ${esc(A().fmt(r.v, 6))} mm. ${r.others ? `${r.others} other field${r.others > 1 ? 's' : ''} read${r.others > 1 ? '' : 's'} it` : 'Nothing else reads it'}${r.others ? `: ${esc(r.readersList.map((x) => readerName(d, x) + ' ' + x.field.replace(/^constraints\./, '').replace(/\.value$/, '')).join(', '))}` : ''}.</div><div class="subdued">${A().kbd(['Enter'])} sets it · the dimension stays <span class="mono">=${esc(r.name)}</span></div></div></div>`;
    else if (r && r.kind === 'refuse' && M.shown) note += `<div class="pboxnote err"><div class="pmsg-t">${icon('error')}<span>${esc(modifyOpts(K, M).path.replace(/\.value$/, ''))} is driven by "${esc(r.expr)}"</span></div><div class="pmsg subdued">A number replaces the expression only if you choose it.</div><div class="ec-actions"><button class="btn btn-secondary" data-pact="modReplace">Replace it with ${esc(A().fmt(r.v, 6))} mm</button><button class="btn btn-ghost" data-pact="modKeep">Keep "${esc(r.expr)}"</button></div></div>`;
    else if (r && r.kind === 'offer') note += `<div class="pboxnote info"><div class="pmsg-t">${icon('fx')}<span>No parameter is named <span class="mono">${esc(r.name)}</span></span></div><div class="pmsg">Make it, a length of ${esc(A().fmt(currentDim(K, M), 6))} mm (the dimension's value now), and drive the dimension by it?</div><div class="ec-actions"><button class="btn btn-secondary" data-pact="modMake" data-name="${esc(r.name)}">${icon('plus')} Make ${esc(r.name)}</button></div></div>`;
    else if (r && r.kind === 'error' && !sug && (M.shown || M.text.trim()[0] === '=')) note += `<div class="pboxcards">${r.errs.map((e) => card(e, { where: 'sk-mod', make: true })).join('')}</div>`;
    else if (r && r.kind === 'expr') note += `<div class="modify-hint" style="position:static">${esc(r.cause)} · Enter accepts</div>`;
    else note += `<div class="modify-hint" style="position:static">${M.expr ? `Driven by "${esc(M.expr)}" · edit the expression, or ${icon('fx')} for its value` : 'A number in mm, an expression starting with =, or a parameter’s name · Enter accepts'}</div>`;
    h += `<div class="modify-note" style="left:${x}px;top:${y + 34}px">${note}</div>`;
    return h;
  }
  function currentDim(K, M) { const dim = M.dim || 'tu'; return dim === 'tu' ? K.tu : K.dims[dim]; }

  // ───────── Clicks and keys of this file's controls ─────────
  const ACT = {
    backdrop(el, e) { if (!e.target.closest('[data-pstop]')) { /* a modal: the click outside does nothing */ } },
    cancel() { cancel(); }, ok() { ok(); },
    add() { P.add = { name: '', kind: 'length', value: '', note: '', errs: [] }; A().render(); setTimeout(() => { const i = document.querySelector('[data-pkey="a:name"]'); i && i.focus(); }, 0); },
    addCancel() { P.add = null; A().render(); },
    addOk() { addOk(); },
    addKind(el) { P.add.kind = el.dataset.k; addCheck(P.add); A().render(); },
    readers(el) { const n = el.dataset.name; P.expanded = P.expanded === n ? null : n; if (P.refusal && P.refusal.name !== n) P.refusal = null; A().render(); },
    remove(el) { remove(el.dataset.name); },
    dismissRefusal() { P.refusal = null; A().render(); },
    dismissInfo() { P.info = null; A().render(); },
    useName(el) {
      const from = el.dataset.from, to = el.dataset.to, where = el.dataset.where;
      if (where === 'cell' && P && P.pend) { P.pend.text = rewrite(P.pend.text, from, to); P.errs = []; commit(); return; }
      if (where.startsWith('dlg-')) { const D = S().dialog; const inp = where.slice(4); A().dialogInput(inp, rewrite(D.text, from, to)); return; }
      if (where === 'sk-mod' && window.SK && SK.K && SK.K.modify) { modifyInput(SK.K, rewrite(SK.K.modify.text, from, to)); SK.K.modify.shown = false; A().render(); }
    },
    offerMake(el) {
      const name = el.dataset.name, where = el.dataset.where;
      if (where.startsWith('dlg-')) return ACT.makeParam({ dataset: { input: where.slice(4), name, keepText: true } });
      if (where === 'sk-mod') return ACT.modMake({ dataset: { name, keepText: true } });
      if (where === 'cell' && P && P.pend) { const d = A().doc(); P.add = { name, kind: 'length', value: '', note: '', errs: [] }; void d; A().render(); }
    },
    fxView() { const D = S().dialog; D.fxView = !D.fxView; A().render(); if (D.fxView && document.activeElement && document.activeElement.matches('[data-input]')) document.activeElement.blur(); },
    replaceExpr(el) { const D = S().dialog; D.replaced = true; A().dialogInput(el.dataset.input, String(D.refuse.v)); },
    keepExpr(el) { const D = S().dialog; A().dialogInput(el.dataset.input, D.openExpr); },
    makeParam(el) {
      const D = S().dialog; const d = A().doc(); const input = el.dataset.input; const key = DIALOG_FIELD[input];
      const name = el.dataset.name; const v = d.p[FIELD[key].p];
      const text = el.dataset.keepText ? D.text.replace(/^(?!=)/, '=') : '=' + name;
      const before = A().snap(d);
      d.params.push({ name, kind: 'length', value: v });
      apply(d);
      A().edit(() => {}, { noUndo: true, preview: true, before });
      A().toast(`Made ${name}, a length of ${A().fmt(v, 6)} mm. ${A().KEYNAME.Mod}Z after OK takes it out again.`, 'check');
      A().dialogInput(input, text);
    },
    suggest(el) {
      const where = el.dataset.where, name = el.dataset.name;
      if (where.startsWith('dlg-')) { const D = S().dialog; const t = completeName(D.text, name); A().dialogInput(where.slice(4), t[0] === '=' ? t : '=' + t); focusEnd('[data-key="' + where + '"]'); }
      else if (where === 'sk-mod' && SK.K && SK.K.modify) { const t = completeName(SK.K.modify.text, name); modifyInput(SK.K, t[0] === '=' ? t : '=' + t); A().render(); focusEnd('[data-key="sk-mod"]'); }
    },
    modFx() { const M = SK.K && SK.K.modify; if (M) { M.fxView = !M.fxView; A().render(); } },
    modReplace() { const K = SK.K; const M = K.modify; M.replaced = true; modifyInput(K, String(M.res.v)); modifyAccept(K); },
    modKeep() { const K = SK.K; const M = K.modify; M.shown = false; modifyInput(K, M.expr); A().render(); },
    modMake(el) {
      const K = SK.K; const M = K.modify; const d = A().doc(); const name = el.dataset.name; const v = currentDim(K, M);
      d.params.push({ name, kind: 'length', value: v }); apply(d); K.touched = true;
      modifyInput(K, '=' + name); M.shown = false; modifyAccept(K);
      A().toast(`Made ${name}, a length of ${A().fmt(v, 6)} mm, and drove the dimension by it.`, 'check');
    },
  };
  function focusEnd(sel) { setTimeout(() => { const i = document.querySelector(sel); if (i) { i.focus(); const n = i.value.length; try { i.setSelectionRange(n, n); } catch (e) { /* */ } } }, 0); }
  document.addEventListener('click', (e) => {
    const el = e.target.closest('[data-pact]'); if (!el || el.disabled) return;
    const fn = ACT[el.dataset.pact]; if (fn) { e.stopPropagation(); fn(el, e); }
  }, true);
  document.addEventListener('mouseover', (e) => {
    if (!P) return; const h = e.target.closest('[data-phover]'); const f = h ? h.dataset.phover : null;
    if (f !== S().hoverFeature) { S().hoverFeature = f; A().syncHighlight(); }
  });
  document.addEventListener('input', (e) => {
    const k = e.target.dataset.pkey; if (!k || !P) return;
    if (k === 'pq') { P.q = e.target.value; render(); return; }
    if (k.startsWith('a:')) { P.add[k.slice(2)] = e.target.value; addCheck(P.add); A().render(); return; }
    const col = { n: 'name', v: 'value', o: 'note' }[k[0]]; const name = k.slice(2);
    P.pend = { name, col, text: e.target.value }; P.errs = []; P.refusal = null;
    if (col === 'value') {
      // A refusal shows as it's typed, as Fusion turns an unparseable value red; the edit
      // waits for Enter.
      const d = A().doc(); const p = d.params.find((x) => x.name === name);
      const cv = cellValue(e.target.value, p.kind, `parameters.${name}.value`);
      if (cv.err) P.errs = [Object.assign({ row: name, parameter: `parameters.${name}.value` }, cv.err)];
      else { const g = gate(d.params.map((x) => (x === p ? Object.assign({}, x, { value: cv.value }) : x)), d.fx, d); P.errs = g.errors; }
    }
    render();
  }, true);
  // Keys: the dialog is modal, so nothing behind it hears them.
  window.addEventListener('keydown', (e) => {
    const t = e.target;
    if (t && t.dataset && (t.dataset.key === 'dlg-dist' || t.dataset.key === 'dlg-rad' || t.dataset.key === 'sk-mod') && e.key === 'Tab') {
      const d = A().doc(); const text = t.value; const ss = d ? suggest(d, text) : [];
      if (ss.length) { e.preventDefault(); e.stopPropagation(); ACT.suggest({ dataset: { where: t.dataset.key, name: ss[0].name } }); }
      return;
    }
    if (!P) return;
    const typing = t.tagName === 'INPUT';
    e.stopPropagation();
    if (P.add) {
      if (e.key === 'Escape') { e.preventDefault(); P.add = null; A().render(); }
      if (e.key === 'Enter') { e.preventDefault(); addOk(); }
      return;
    }
    if (e.key === 'Escape') {
      e.preventDefault();
      if (P.pend) { P.pend = null; P.errs = []; if (typing) t.blur(); A().render(); return; }
      if (P.refusal) { P.refusal = null; A().render(); return; }
      cancel(); return;
    }
    if (e.key === 'Enter') {
      e.preventDefault();
      if (typing && t.dataset.pkey && t.dataset.pkey !== 'pq' && P.pend) { commit(); return; }
      ok(); return;
    }
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'z' && !typing) { e.preventDefault(); A().toast('Undo works after OK: each change is its own step. Cancel puts everything back.'); }
  }, true);
  document.addEventListener('focusout', (e) => {
    const k = e.target.dataset && e.target.dataset.pkey; if (!k || !P || k === 'pq' || k.startsWith('a:')) return;
    // A cell left with text that reads is applied, as Enter applies it; one that's refused stays red.
    setTimeout(() => { if (P && P.pend && !P.errs.length && !document.activeElement.closest('[data-pact]')) commit(); }, 0);
  });

  // Inline marks for properties: a field's expression and its value.
  function show(d, key, value, unit = 'mm') {
    const e = d.fx && d.fx[key];
    if (!e) return `${A().fmt(value)} ${unit}`;
    return `<span class="fx-inline" data-tip="${esc(e)}" data-tipd="${esc((d.paramGate && d.paramGate.fields[key] && d.paramGate.fields[key].cause) || '')}">${icon('fx')}<span class="mono">${esc(e)}</span></span><span class="subdued">${A().fmt(value)} ${unit}</span>`;
  }
  function locked(key) { const d = A().doc(); const D = S().dialog; return !!(d && d.fx && d.fx[key] && !(D && D.replaced)); }

  // ───────── The prototype's states 17 to 19d (not part of the app) ─────────
  function typeCell(name, col, text) {
    const el = document.querySelector(`[data-pkey="${col[0]}:${name}"]`); if (!el) return;
    el.focus(); el.value = text; el.dispatchEvent(new Event('input', { bubbles: true }));
    const n = document.querySelector(`[data-pkey="${col[0]}:${name}"]`); if (n) { n.focus(); n.setSelectionRange(text.length, text.length); }
  }
  function typeDialog(input, text) { A().dialogInput(input, text); setTimeout(() => { const i = document.querySelector(`[data-key="dlg-${input}"]`); if (i) { i.focus(); i.setSelectionRange(i.value.length, i.value.length); } }, 0); }
  function typeModify(text, enter) {
    const K = window.SK && SK.K; if (!K || !K.modify) return;
    SK.modifyInput(text); if (enter) SK.modifyAccept(); else A().render();
    setTimeout(() => { const i = document.querySelector('[data-key="sk-mod"]'); if (i) { i.focus(); i.setSelectionRange(i.value.length, i.value.length); } }, 0);
  }
  function proto(k, h) {
    const T = (f, ms) => setTimeout(f, ms);
    const withDialog = (f) => { h.openBracket(true); T(() => { open(); if (f) T(f, 60); }, 300); };
    const withPad = (f) => { h.openBracket(true); T(() => { h.editFeature('p0000001'); if (f) T(f, 60); }, 300); };
    const withSketch = (f) => { h.openBracket(true); T(() => { SK.enter({ featureId: 's0000001', plane: 'XZ', mode: 'edit' }); T(() => { VP.fitBox(new THREE.Box3(new THREE.Vector3(-15, 0, -15), new THREE.Vector3(107, 0, 65)), VP.VIEWS.front); if (f) T(f, 420); }, 300); }, 300); };
    switch (k) {
      case '17': withDialog(); return true;
      case '17a': withDialog(() => { ACT.add(); Object.assign(P.add, { name: 'slot_w', value: '=hole_d + 0.5 mm', note: 'A slot for an M5 bolt' }); addCheck(P.add); A().render(); }); return true;
      case '17b': withDialog(() => { typeCell('width', 'name', 'depth'); commit(); P.expanded = 'depth'; A().render(); }); return true;
      case '17c': withDialog(() => remove('width')); return true;
      case '17d': withDialog(() => typeCell('pitch', 'value', '=hole_y * 2')); return true;
      case '17e': withDialog(() => typeCell('hole_y', 'value', '=(widht - pitch) / 2')); return true;
      case '17f': withDialog(() => typeCell('hole_d', 'value', '=holes * 2.75')); return true;
      case '17g': withDialog(() => typeCell('hole_y', 'value', '=(width - pitch / 2')); return true;
      case '17h': withDialog(() => { ACT.add(); Object.assign(P.add, { name: '2nd hole', value: '6 mm + 1', note: '' }); addCheck(P.add); A().render(); }); return true;
      case '17j': withDialog(() => typeCell('holes', 'value', '6 mm')); return true;
      case '17i': withDialog(() => { ACT.add(); Object.assign(P.add, { name: 'Width', kind: 'length', value: '50', note: '' }); addCheck(P.add); A().render(); }); return true;
      case '18': withPad(); return true;
      case '18a': withPad(() => ACT.fxView()); return true;
      case '18b': withPad(() => typeDialog('dist', '45')); return true;
      case '18c': withPad(() => typeDialog('dist', '=holes * 2')); return true;
      case '18d': withPad(() => typeDialog('dist', '=width - 40')); return true;
      case '18e': withPad(() => typeDialog('dist', '=widht')); return true;
      case '18f': withPad(() => typeDialog('dist', 'depth')); return true;
      case '18h': withPad(() => typeDialog('dist', '1 in')); return true;
      case '18g': withPad(() => typeDialog('dist', '=w')); return true;
      case '19': withSketch(); return true;
      case '19a': withSketch(() => { SK.openDim('W'); }); return true;
      case '19b': withSketch(() => { SK.openDim('W'); T(() => typeModify('70', true), 60); }); return true;
      case '19c': withSketch(() => { SK.openDim('tb'); T(() => typeModify('6'), 60); }); return true;
      case '19e': withSketch(() => { SK.openDim('H'); T(() => typeModify('Width=50', true), 60); }); return true;
      case '19d': withSketch(() => { SK.openDim('H'); T(() => typeModify('height', true), 60); }); return true;
    }
    return false;
  }

  window.PARAMS = { setSeeded, on: () => seeded, proto, seed, apply, gate, open, close, render, readers, dialogOpen, dialogInput, dialogRows, modifyOpen, modifyInput, modifyAccept, modifyBox, dimLabel, dimCause, show, locked, DIMKEY, FIELD, parse, pr, fmtQ, readBox, syncK,
    get P() { return P; }, set pend(v) { if (P) P.pend = v; }, commit, ACT, addCheck, remove, cellValue };
})();
