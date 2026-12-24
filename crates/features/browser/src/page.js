// The gateway's own page script (specs/010 research.md R5). It runs in an
// isolated world the page's scripts can't see or change, and is the only
// script ever evaluated in the agent's browser: the agent supplies none.
// It never returns a field's value (FR-012), except to the gateway's own
// `form` op, whose values go only on the person's submit card (threat
// model F7) and never to the agent; a password's value never leaves the
// page. An error is one of its fixed codes, which the gateway puts in its
// own words.
(function (op, args) {
  const g = globalThis;
  if (!g.__seshEls) g.__seshEls = [];
  const MAX_TEXT = 6000, MAX_ELEMENTS = 150;

  function visible(el) {
    const r = el.getBoundingClientRect();
    if (r.width < 1 || r.height < 1) return false;
    const s = getComputedStyle(el);
    return s.visibility !== 'hidden' && s.display !== 'none' && Number(s.opacity) > 0.05;
  }
  function clean(s, n) {
    s = (s || '').replace(/\s+/g, ' ').trim();
    return s.length > n ? s.slice(0, n) + '…' : s;
  }
  function label(el) {
    const aria = el.getAttribute('aria-label');
    if (aria) return clean(aria, 80);
    if (el.id) {
      const l = document.querySelector('label[for="' + CSS.escape(el.id) + '"]');
      if (l) return clean(l.innerText, 80);
    }
    const wrap = el.closest('label');
    if (wrap) return clean(wrap.innerText, 80);
    if (el.tagName === 'INPUT' && ['submit', 'button', 'reset'].includes(el.type)) return clean(el.value, 80);
    return clean(el.innerText || el.getAttribute('placeholder') || el.getAttribute('name') || el.getAttribute('title') || el.getAttribute('alt') || '', 80);
  }
  function kind(el) {
    const t = el.tagName;
    if (t === 'A') return 'link';
    if (t === 'SELECT') return 'choice';
    if (t === 'TEXTAREA') return 'text field';
    if (t === 'INPUT') {
      const ty = (el.type || 'text').toLowerCase();
      if (ty === 'password') return 'password field';
      if (ty === 'file') return 'file field';
      if (ty === 'checkbox') return 'checkbox';
      if (ty === 'radio') return 'option';
      if (['submit', 'image'].includes(ty)) return 'submit button';
      if (['button', 'reset'].includes(ty)) return 'button';
      return 'text field';
    }
    if (t === 'BUTTON') return submits(el) ? 'submit button' : 'button';
    return 'button';
  }
  // A click that submits a form needs the person's approval (FR-007).
  function submits(el) {
    if (el.tagName === 'BUTTON') {
      const ty = (el.getAttribute('type') || 'submit').toLowerCase();
      return ty === 'submit' && !!(el.form || el.closest('form'));
    }
    if (el.tagName === 'INPUT') return ['submit', 'image'].includes((el.type || '').toLowerCase());
    return false;
  }
  // The host a submitting button's form sends to (its `formaction`, else
  // the form's `action`, else this page), so the person is shown it
  // (threat model F7).
  function sendsTo(e) {
    const f = e.form || e.closest('form');
    const action = e.getAttribute('formaction') || (f && f.getAttribute('action')) || location.href;
    try { return new URL(action, location.href).hostname; } catch (_) { return null; }
  }
  // The form a submitting button sends, and the token that names it
  // until the gateway renews it (specs/072 FR-004): a form put in its
  // place has another.
  function formOf(e) { return e.form || e.closest('form') || e; }
  function token(f) {
    if (!g.__seshForms) g.__seshForms = new WeakMap();
    let t = g.__seshForms.get(f);
    if (!t) {
      const b = new Uint8Array(8);
      crypto.getRandomValues(b);
      t = Array.from(b, x => x.toString(16).padStart(2, '0')).join('');
      g.__seshForms.set(f, t);
    }
    return t;
  }
  // What the form behind button n sends, for the person's card: each
  // field's label and value (a password only whether it is filled), how
  // many hidden fields the page set itself (never their values), and the
  // token.
  const MAX_FORM_FIELDS = 40, MAX_FORM_VALUE = 2000;
  function formView(n) {
    const e = el(n);
    if (!e || !submits(e)) return { error: 'gone' };
    const f = formOf(e);
    const controls = f.tagName === 'FORM' ? Array.from(f.elements) : [];
    const fields = [];
    let hidden = 0;
    for (const x of controls) {
      if (!['INPUT', 'TEXTAREA', 'SELECT'].includes(x.tagName) || x.disabled) continue;
      const ty = (x.type || '').toLowerCase();
      if (['submit', 'button', 'reset', 'image'].includes(ty)) continue;
      if (ty === 'hidden') { hidden++; continue; }
      const one = { label: label(x) || x.name || '', kind: kind(x) };
      if (ty === 'password') one.filled = !!x.value;
      else if (ty === 'checkbox' || ty === 'radio') { if (ty === 'radio' && !x.checked) continue; one.checked = !!x.checked; }
      else if (x.tagName === 'SELECT') one.value = Array.from(x.selectedOptions).map(o => clean(o.text, 200)).join(', ');
      else if (ty === 'file') one.value = Array.from(x.files || []).map(fl => fl.name).join(', ');
      else one.value = String(x.value).slice(0, MAX_FORM_VALUE);
      fields.push(one);
    }
    return { token: token(f), fields: fields.slice(0, MAX_FORM_FIELDS), more: Math.max(0, fields.length - MAX_FORM_FIELDS), hidden };
  }
  function renew(n) {
    const e = el(n);
    if (e && g.__seshForms) g.__seshForms.delete(formOf(e));
    return { ok: true };
  }

  function interactive() {
    const sel = 'a[href], button, input:not([type=hidden]), textarea, select, [role=button], [role=link], summary';
    return Array.from(document.querySelectorAll(sel)).filter(e => !e.disabled && visible(e)).slice(0, MAX_ELEMENTS);
  }
  function el(n) {
    const e = g.__seshEls[n - 1];
    if (!e || !e.isConnected) return null;
    return e;
  }
  function describe(e) {
    const k = kind(e);
    const d = { kind: k, label: label(e) };
    if (k.endsWith('field') || k === 'choice') d.filled = e.tagName === 'SELECT' ? e.selectedIndex > 0 : !!(e.value || (e.files && e.files.length));
    if (k === 'checkbox' || k === 'option') d.checked = !!e.checked;
    if (k === 'link') {
      try { d.to = new URL(e.href, location.href).host; } catch (_) {}
    }
    if (k === 'submit button' && submits(e)) {
      const to = sendsTo(e);
      if (to) d.to = to;
      d.form = token(formOf(e));
    }
    return d;
  }

  function snapshot() {
    g.__seshEls = interactive();
    const body = document.body ? document.body.innerText : '';
    return {
      url: location.href,
      title: clean(document.title, 200),
      text: clean(body, MAX_TEXT),
      elements: g.__seshEls.map((e, i) => Object.assign({ n: i + 1 }, describe(e))),
    };
  }

  function target(n) {
    const e = el(n);
    if (!e) return { error: 'gone' };
    e.scrollIntoView({ block: 'center', inline: 'center' });
    const r = e.getBoundingClientRect();
    const x = r.left + r.width / 2, y = r.top + r.height / 2;
    // What a click there would land on (threat model F1): an overlay or
    // a frame over the element would take it.
    const hit = document.elementFromPoint(x, y);
    const covered = !hit || !(hit === e || e.contains(hit) || (hit.control && hit.control === e) || (e.labels && Array.from(e.labels).some(l => l === hit || l.contains(hit))));
    return Object.assign(describe(e), {
      covered,
      submits: submits(e),
      sends_to: submits(e) ? sendsTo(e) : null,
      x,
      y,
      host: location.host,
      site: location.hostname,
    });
  }

  function focus(n) {
    const e = el(n);
    if (!e) return { error: 'gone' };
    const k = kind(e);
    if (!k.endsWith('field') || k === 'file field') return { error: 'not text' };
    e.focus();
    if (typeof e.select === 'function') e.select();
    // Where the field is, for the live view's pointer: never its value.
    const r = e.getBoundingClientRect();
    return { ok: true, x: r.left + r.width / 2, y: r.top + r.height / 2 };
  }

  // The fields `login(site)` fills, by element number (never values).
  function loginFields() {
    g.__seshEls = interactive();
    const els = g.__seshEls;
    const idx = e => els.indexOf(e) + 1;
    const pass = els.find(e => e.tagName === 'INPUT' && e.type === 'password');
    // Every field is the password's form's, never the page's at large (F5).
    const scope = (pass && pass.form) || document;
    const otp = Array.from(scope.querySelectorAll('input')).find(e => visible(e) && (e.autocomplete === 'one-time-code' || /otp|totp|2fa|mfa|one.?time|verification|code/i.test((e.name || '') + ' ' + (e.id || ''))) && e.type !== 'password');
    if (otp && els.indexOf(otp) < 0) els.push(otp);
    let user = null;
    if (pass) {
      const cands = Array.from(scope.querySelectorAll('input')).filter(e => visible(e) && ['text', 'email', 'tel', ''].includes((e.getAttribute('type') || '').toLowerCase()) && e !== otp);
      const before = cands.filter(e => e.compareDocumentPosition(pass) & Node.DOCUMENT_POSITION_FOLLOWING);
      user = before.length ? before[before.length - 1] : cands[0] || null;
      if (user && els.indexOf(user) < 0) { els.push(user); }
    }
    const submit = pass && pass.form ? Array.from(pass.form.querySelectorAll('button, input[type=submit]')).find(e => submits(e) && visible(e)) : null;
    if (submit && els.indexOf(submit) < 0) els.push(submit);
    // Where the form sends, and whether it is a plain sign-in: a user
    // name and one password, and nothing else to fill but a code or a
    // box (F4, F5). Anything else, such as a password to confirm a
    // change, is filled but sent only through browser.submit.
    const action = submit ? sendsTo(submit) : (pass && pass.form ? sendsTo(pass) : location.hostname);
    const fields = Array.from(scope.querySelectorAll('input, textarea, select')).filter(e => visible(e));
    const passwords = fields.filter(e => e.tagName === 'INPUT' && e.type === 'password');
    const others = fields.filter(e => e !== user && e !== otp && e.type !== 'password' && !['checkbox', 'submit', 'button', 'image', 'hidden'].includes((e.type || '').toLowerCase()));
    const plain = !!(pass && pass.form && user && submit && passwords.length === 1 && others.length === 0);
    return {
      host: location.host,
      url: location.href,
      action,
      plain,
      user: user ? idx(user) : 0,
      pass: pass ? idx(pass) : 0,
      otp: otp ? idx(otp) : 0,
      submit: submit ? idx(submit) : 0,
    };
  }

  // Readable text of the main content as Markdown (specs/010 R5).
  function extract(maxBytes) {
    const skip = new Set(['SCRIPT', 'STYLE', 'NOSCRIPT', 'NAV', 'FOOTER', 'HEADER', 'ASIDE', 'FORM', 'SVG', 'IFRAME']);
    let root = document.querySelector('article') || document.querySelector('main') || document.querySelector('[role=main]');
    if (!root) {
      let best = document.body, score = 0;
      document.querySelectorAll('div, section').forEach(d => {
        const t = d.innerText || '';
        const ps = d.querySelectorAll('p').length;
        const s = t.length * (1 + ps);
        if (s > score && t.length < (document.body.innerText || '').length * 0.95) { best = d; score = s; }
      });
      root = best || document.body;
    }
    const out = [];
    function walk(n) {
      if (n.nodeType === 3) { out.push(n.textContent.replace(/\s+/g, ' ')); return; }
      if (n.nodeType !== 1 || skip.has(n.tagName) || !visible(n)) return;
      const t = n.tagName;
      const h = /^H([1-6])$/.exec(t);
      if (h) { out.push('\n\n' + '#'.repeat(+h[1]) + ' ' + clean(n.innerText, 300) + '\n\n'); return; }
      if (t === 'A') {
        const txt = clean(n.innerText, 200);
        if (txt) out.push('[' + txt + '](' + n.href + ')');
        return;
      }
      if (t === 'LI') out.push('\n- ');
      if (t === 'BR') out.push('\n');
      n.childNodes.forEach(walk);
      if (['P', 'DIV', 'SECTION', 'UL', 'OL', 'TABLE', 'TR', 'BLOCKQUOTE', 'PRE'].includes(t)) out.push('\n\n');
    }
    walk(root);
    let md = out.join('').replace(/[ \t]+\n/g, '\n').replace(/\n{3,}/g, '\n\n').trim();
    let truncated = false;
    const enc = new TextEncoder();
    if (enc.encode(md).length > maxBytes) {
      while (enc.encode(md).length > maxBytes) md = md.slice(0, Math.floor(md.length * 0.9));
      truncated = true;
    }
    return { url: location.href, title: clean(document.title, 200), markdown: md, truncated };
  }

  // Puts a file into a file field (specs/010 R9); the bytes come from the
  // gateway, after the person approved the upload.
  function setFile(n, name, type, b64) {
    const e = el(n);
    if (!e || e.tagName !== 'INPUT' || e.type !== 'file') return { error: 'not file' };
    const bin = atob(b64);
    const bytes = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
    const dt = new DataTransfer();
    dt.items.add(new File([bytes], name, { type }));
    e.files = dt.files;
    e.dispatchEvent(new Event('input', { bubbles: true }));
    e.dispatchEvent(new Event('change', { bubbles: true }));
    return { ok: true };
  }

  switch (op) {
    case 'ready': return { state: document.readyState, url: location.href };
    case 'snapshot': return snapshot();
    case 'target': return target(args.n);
    case 'focus': return focus(args.n);
    case 'login_fields': return loginFields();
    case 'extract': return extract(args.max_bytes);
    case 'set_file': return setFile(args.n, args.name, args.type, args.b64);
    case 'form': return formView(args.n);
    case 'renew': return renew(args.n);
    default: return { error: 'unknown op' };
  }
})
