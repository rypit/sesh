// times.js: the gateway's moments in the browser's zone (specs/123,
// research R12), and the swipe that shows each message's time.
//
// The gateway sends every time as an RFC 9557 moment, its offset and its
// zone (`2026-12-27T14:05:00-05:00[America/New_York]`, specs/124); the
// page reads the moment and writes it with Intl.DateTimeFormat in the
// browser's own zone and clock style. A browser that gives no zone gets UTC, and Account says so.
// Every function takes `o` ({zone, locale}) so tests can pick both.

/** The browser's zone if it names a real one, otherwise UTC. */
export function resolveZone(z) {
  if (typeof z !== "string" || !z) return { zone: "UTC", given: false };
  try {
    new Intl.DateTimeFormat("en-US", { timeZone: z });
    return { zone: z, given: true };
  } catch {
    return { zone: "UTC", given: false };
  }
}

let current = { ...resolveZone(new Intl.DateTimeFormat().resolvedOptions().timeZone), locale: undefined };

/** Sets (for tests) or reads the zone and locale the page writes times in. */
export function settings(o) {
  if (o) current = { ...resolveZone(o.zone), locale: o.locale };
  return current;
}

const opts = (o) => ({ zone: resolveZone(o?.zone ?? current.zone).zone, locale: o?.locale ?? current.locale });

/** An RFC 3339 or RFC 9557 time's moment; its `[Zone]` names, not moves, it. */
export function moment(iso) {
  if (typeof iso !== "string" && !(iso instanceof Date)) return null;
  const d = new Date(typeof iso === "string" ? iso.replace(/\[[^\]]*\]$/, "") : iso);
  return Number.isNaN(d.getTime()) ? null : d;
}

const formats = new Map();
function fmt(o, f) {
  const { zone, locale } = opts(o);
  const key = JSON.stringify([zone, locale ?? null, f]);
  let x = formats.get(key);
  if (!x) formats.set(key, (x = new Intl.DateTimeFormat(locale, { ...f, timeZone: zone })));
  return x;
}

/** A moment's time of day, in the zone's clock style: "7:05 PM", "19:05". */
export function clock(iso, o) {
  const d = moment(iso);
  return d ? fmt(o, { hour: "numeric", minute: "2-digit" }).format(d) : "";
}

/** The calendar day a moment falls on in the zone, as YYYY-MM-DD. */
export function dayKey(iso, o) {
  const d = moment(iso);
  if (!d) return "";
  const p = Object.fromEntries(fmt({ ...o, locale: "en-US" }, { year: "numeric", month: "2-digit", day: "2-digit" }).formatToParts(d).map((x) => [x.type, x.value]));
  return `${p.year}-${p.month}-${p.day}`;
}

function dayBefore(key) {
  const [y, m, d] = key.split("-").map(Number);
  return new Date(Date.UTC(y, m - 1, d - 1)).toISOString().slice(0, 10);
}

function relative(iso, now, o) {
  const k = dayKey(iso, o);
  const today = dayKey(now ?? new Date(), o);
  if (!k || !today) return null;
  if (k === today) return "today";
  if (k === dayBefore(today)) return "yesterday";
  return k.slice(0, 4) === today.slice(0, 4) ? "year" : "older";
}

/** A day's name for the chat: "Today", "Yesterday", "Tue, Dec 22", "Dec 22, 2025". */
export function dayName(iso, now, o) {
  const r = relative(iso, now, o);
  if (!r) return "";
  if (r === "today") return "Today";
  if (r === "yesterday") return "Yesterday";
  const d = moment(iso);
  return r === "year" ? fmt(o, { weekday: "short", month: "short", day: "numeric" }).format(d) : fmt(o, { month: "short", day: "numeric", year: "numeric" }).format(d);
}

/** A chat list group: "Today", "Yesterday", "December", "November 2025". */
export function group(iso, now, o) {
  const r = relative(iso, now, o);
  if (!r) return "";
  if (r === "today") return "Today";
  if (r === "yesterday") return "Yesterday";
  const d = moment(iso);
  return r === "year" ? fmt(o, { month: "long" }).format(d) : fmt(o, { month: "long", year: "numeric" }).format(d);
}

/** "Dec 27". */
export function shortDate(iso, o) {
  const d = moment(iso);
  return d ? fmt(o, { month: "short", day: "numeric" }).format(d) : "";
}

/** "today", "yesterday", or "Dec 20": when a sign-in was last used. */
export function usedWhen(iso, now, o) {
  const r = relative(iso, now, o);
  return r === "today" || r === "yesterday" ? r : shortDate(iso, o);
}

/** How far the chat slides for a drag of `dx` pixels leftward. */
export function dragOffset(dx) {
  return Number.isFinite(dx) ? Math.max(0, Math.min(64, dx)) : 0;
}

/**
 * Drag the chat left (finger, pen, or a trackpad's sideways swipe) to show
 * each message's time on its right; let go and it slides back. Vertical
 * scrolling stays native (`touch-action: pan-y` in style.css).
 */
export function attachSwipe(feed, col) {
  let x0 = null;
  let y0 = 0;
  let on = false;
  let wheel = 0;
  let back = 0;
  const set = (dx) => {
    const px = dragOffset(dx);
    if (px) col.style.setProperty("transform", `translateX(${-px}px)`);
    else col.style.removeProperty("transform");
    col.classList.toggle("times", px > 0);
  };
  feed.addEventListener("pointerdown", (e) => {
    if (e.pointerType === "mouse") return;
    x0 = e.clientX; y0 = e.clientY; on = false;
  });
  feed.addEventListener("pointermove", (e) => {
    if (x0 === null) return;
    const dx = x0 - e.clientX;
    const dy = Math.abs(e.clientY - y0);
    if (!on && dy > 12 && dy > dx) { x0 = null; return; }
    if (!on && dx > 8 && dx > dy) { on = true; col.classList.add("dragging"); }
    if (on) set(dx);
  });
  const end = () => {
    if (x0 === null) return;
    x0 = null; on = false;
    col.classList.remove("dragging");
    set(0);
  };
  feed.addEventListener("pointerup", end);
  feed.addEventListener("pointercancel", end);
  feed.addEventListener("wheel", (e) => {
    if (Math.abs(e.deltaX) <= Math.abs(e.deltaY)) return;
    e.preventDefault();
    wheel = dragOffset(wheel + e.deltaX);
    col.classList.add("dragging");
    set(wheel);
    clearTimeout(back);
    back = setTimeout(() => { wheel = 0; col.classList.remove("dragging"); set(0); }, 180);
  }, { passive: false });
}
