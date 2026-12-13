"use strict";
// The live view's stream (specs/010 R6, specs/035 FR-008's one
// exception; ADR 0043 d12): the card itself is drawn and run by the card
// script; this shows the agent's session in the card's image, says how things stand
// in the card's status line, draws the pointer over the picture where
// the gateway says it is (specs/049, ADR 0050 d6: numbers only, and
// nothing in the page itself), and opens the larger window. It runs only
// from events, after the card script has started, and writes text only
// as text.
(() => {
  const secret = location.hash.slice(1);
  if (!secret) return;
  let who = 'the agent', now = null, other = '', last = null;
  const labels = { agent: () => 'Live: ' + who + ' is at work', person: () => 'Someone has taken over', you: () => 'You have taken over', closed: () => 'The session is closed' };
  // The line's text, and its state from the fixed set the style draws an
  // icon for (`agent`, `person`, `you`, `closed`, `ended`, `error`); with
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
  function open() {
    const u = location.pathname.replace(/\/$/, '') + '/control#' + secret;
    window.open(u, 'sesh-live-' + location.pathname.split('/')[4], 'popup,width=1320,height=900');
  }
  // "Open" and the picture open the window; the card script never posts
  // for them.
  document.addEventListener('click', (e) => {
    if (!(e.target instanceof Element) || !e.target.closest('.live, button[data-act=open]')) return;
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
      return;
    }
    const img = document.getElementById('live');
    if (!img) return;
    const u = URL.createObjectURL(e.data);
    img.onload = () => { if (last) URL.revokeObjectURL(last); last = u; tell(); };
    img.src = u;
  };
  ws.onclose = () => { said('Live view ended', 'ended'); unpoint(); };
})();
