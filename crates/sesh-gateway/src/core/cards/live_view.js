"use strict";
// The live view's stream (specs/010 R6, specs/035 FR-008's one
// exception; ADR 0043 d12): the card itself is drawn and run by the card
// script; this shows the agent's session in the card's image, says how things stand
// in the card's status line, and opens the larger window. It runs only
// from events, after the card script has started, and writes text only
// as text.
(() => {
  const secret = location.hash.slice(1);
  if (!secret) return;
  let who = 'the agent', now = null, last = null;
  const labels = { agent: () => 'Live: ' + who + ' is at work', person: () => 'Someone has taken over', you: () => 'You have taken over', closed: () => 'The session is closed' };
  const show = () => say(labels[now] ? labels[now]() : now);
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
      if (m.type === 'status') { now = m.state; show(); }
      if (m.type === 'error') say(m.error);
      return;
    }
    const img = document.getElementById('live');
    if (!img) return;
    const u = URL.createObjectURL(e.data);
    img.onload = () => { if (last) URL.revokeObjectURL(last); last = u; tell(); };
    img.src = u;
  };
  ws.onclose = () => say('Live view ended');
})();
