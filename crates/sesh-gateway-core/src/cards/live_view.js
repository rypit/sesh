"use strict";
// The live view's stream (specs/010 R6, specs/035 FR-008's one
// exception; ADR 0043 d12): the card itself is drawn and run by the card
// script; this shows the agent's session in the card's image, says how things stand
// in the card's status line, draws the pointer over the picture where
// the gateway says it is (specs/049, ADR 0050 d6: numbers only, and
// nothing in the page itself), and opens the larger window. It runs only
// from events, after the card script has started, and writes text only
// as text. A session that has ended (specs/126) sends its kept picture
// and `ended`: the card is asked for again, drawn by the gateway as
// ended, and the picture put back into its frame.
(() => {
  const secret = location.hash.slice(1);
  if (!secret) return;
  let who = 'the agent', now = null, other = '', last = null, over = false;
  const labels = { agent: () => 'Live: ' + who + ' is at work', idle: () => 'Live: nobody is driving', person: () => 'Someone has taken over', you: () => 'You have taken over', closed: () => 'The session is closed' };
  // The line's text, and its state from the fixed set the style draws an
  // icon for (`agent`, `idle`, `person`, `you`, `closed`, `ended`, `error`); with
  // none, the icon's slot stays blank.
  const said = (text, state) => {
    say(text);
    const r = document.getElementById('result');
    if (!r) return;
    if (state) r.dataset.state = state;
    else delete r.dataset.state;
  };
  const show = () => (now ? said(labels[now](), now) : said(other, null));
  // The pointer: a point within the picture, and whether it pressed. The
  // agent's glides to where it clicks; a person's follows theirs.
  const point = (m) => {
    const p = document.getElementById('pointer');
    if (!p || typeof m.fx !== 'number' || typeof m.fy !== 'number') return;
    const pc = (f) => Math.min(1, Math.max(0, f)) * 100 + '%';
    p.classList.toggle('near', now !== 'agent');
    p.style.left = pc(m.fx);
    p.style.top = pc(m.fy);
    p.hidden = false;
    if (m.click === true) { p.classList.remove('click'); void p.offsetWidth; p.classList.add('click'); }
  };
  const unpoint = () => { const p = document.getElementById('pointer'); if (p) p.hidden = true; };
  // The larger window has a grant of its own, which the gateway issues
  // for this press (ADR 0077): the window opens first, so that nothing
  // blocks it, then goes to the address the gateway gave, if it is the
  // gateway's own live window.
  async function open() {
    const name = 'sesh-live-' + location.pathname.split('/')[4];
    const w = window.open('about:blank', name, 'popup,width=1320,height=900');
    let t = null;
    try {
      const r = await fetch(location.pathname.replace(/\/$/, '') + '/act', {
        method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ secret, action: 'open' }),
      });
      if (r.ok) t = await r.json();
    } catch (e) { t = null; }
    let u = null;
    try { u = new URL(t && t.control && typeof t.control.address === 'string' ? t.control.address : '', location.href); } catch (e) { u = null; }
    if (!u || u.host !== location.host || !/^\/c\/core\/live\/[0-9a-f]+\/control$/.test(u.pathname) || !u.hash) {
      if (w) w.close();
      said('The window could not be opened', 'error');
      return;
    }
    if (w) w.location.replace(u.href);
    else window.open(u.href, name, 'popup,width=1320,height=900');
  }
  // The card script draws the card again whole: the picture held here
  // goes back into its new frame.
  const put = () => {
    const i = document.getElementById('live');
    if (i && last && i.dataset.shown !== last) { i.dataset.shown = last; i.src = last; }
  };
  new MutationObserver(put).observe(document.body, { childList: true, subtree: true });
  // "Open" and the picture open the window, while the card has "Open";
  // the card script never posts for them.
  document.addEventListener('click', (e) => {
    if (!(e.target instanceof Element) || !e.target.closest('.live, button[data-act=open]')) return;
    if (!document.querySelector('button[data-act=open]')) return;
    e.stopPropagation();
    e.preventDefault();
    open();
  }, true);
  const ws = new WebSocket(location.href.replace(/^http/, 'ws').replace(/#.*$/, '').replace(/\/?$/, '/ws'));
  ws.binaryType = 'blob';
  ws.onopen = () => ws.send(JSON.stringify({ secret }));
  ws.onmessage = (e) => {
    if (typeof e.data === 'string') {
      const m = JSON.parse(e.data);
      if (m.type === 'name' && typeof m.name === 'string' && m.name) {
        who = m.name;
        if (now) show();
      }
      if (m.type === 'status') {
        // A state it doesn't know is shown as text, unmarked.
        now = Object.hasOwn(labels, m.state) ? m.state : null;
        other = m.state;
        show();
        if (m.state === 'closed') unpoint();
      }
      if (m.type === 'pointer') point(m);
      if (m.type === 'error') said(m.error, 'error');
      // The session is over: the gateway draws its card as ended.
      if (m.type === 'ended') { over = true; now = null; unpoint(); load(); }
      return;
    }
    const was = last;
    last = URL.createObjectURL(e.data);
    if (was) setTimeout(() => URL.revokeObjectURL(was), 1000);
    put();
    tell();
  };
  ws.onclose = () => { if (!over) said('Live view ended', 'ended'); unpoint(); };
})();
