// The map on a route card (specs/098, ADR 0095): MapLibre, served by the
// gateway, draws OpenFreeMap's map under the card's own route. The shell
// gives `maplibregl` and `STYLES`. The script reads a card's numbers and
// nothing else: the box's `data-line` (longitude,latitude pairs) and
// `data-walk`. Until the map is ready, and wherever it can't be (no
// WebGL, the tiles out of reach), the card's plain line stays.
const maps = new Map();

function numbers(box) {
  return (box.getAttribute('data-line') || '')
    .split(' ')
    .map((p) => p.split(',').map(Number))
    .filter((p) => p.length === 2 && p.every(Number.isFinite));
}

function end(at, start) {
  return { type: 'Feature', properties: { start }, geometry: { type: 'Point', coordinates: at } };
}

function draw(box) {
  const line = numbers(box);
  if (!line.length) return;
  const dark = matchMedia('(prefers-color-scheme: dark)').matches;
  const colour = dark ? '#51a2ff' : '#155dfc';
  const ground = getComputedStyle(document.body).backgroundColor || (dark ? '#212121' : '#ffffff');
  const west = Math.min(...line.map((p) => p[0]));
  const east = Math.max(...line.map((p) => p[0]));
  const south = Math.min(...line.map((p) => p[1]));
  const north = Math.max(...line.map((p) => p[1]));
  const gl = document.createElement('div');
  gl.className = 'gl';
  box.appendChild(gl);
  let map;
  const fail = () => {
    if (map) map.remove();
    gl.remove();
    box.classList.remove('on');
    maps.delete(box);
  };
  try {
    map = new maplibregl.Map({
      container: gl,
      style: dark ? STYLES.dark : STYLES.light,
      bounds: [[west, south], [east, north]],
      fitBoundsOptions: { padding: 28, maxZoom: 16 },
      scrollZoom: false,
      dragRotate: false,
      pitchWithRotate: false,
      touchPitch: false,
      maxPitch: 0,
      // No attribution control: it draws the style's own attribution as
      // HTML, words from outside. The credit is fixed, below.
      attributionControl: false,
    });
  } catch (e) {
    fail();
    return;
  }
  maps.set(box, map);
  map.touchZoomRotate.disableRotation();
  map.keyboard.disableRotation();
  map.addControl(new maplibregl.NavigationControl({ showCompass: false }), 'top-left');
  let ready = false;
  const late = setTimeout(() => { if (!ready) fail(); }, 15000);
  map.on('error', () => { if (!ready && !map.isStyleLoaded()) { clearTimeout(late); fail(); } });
  map.on('load', () => {
    ready = true;
    clearTimeout(late);
    map.addSource('route', { type: 'geojson', data: { type: 'Feature', properties: {}, geometry: { type: 'LineString', coordinates: line } } });
    const paint = { 'line-color': colour, 'line-width': 4 };
    if (box.hasAttribute('data-walk')) paint['line-dasharray'] = [0, 2];
    map.addLayer({ id: 'route', type: 'line', source: 'route', layout: { 'line-cap': 'round', 'line-join': 'round' }, paint });
    map.addSource('ends', { type: 'geojson', data: { type: 'FeatureCollection', features: [end(line[0], true), end(line[line.length - 1], false)] } });
    map.addLayer({
      id: 'ends',
      type: 'circle',
      source: 'ends',
      paint: {
        'circle-radius': 6,
        'circle-color': ['case', ['get', 'start'], ground, colour],
        'circle-stroke-color': ['case', ['get', 'start'], colour, ground],
        'circle-stroke-width': ['case', ['get', 'start'], 3, 2],
      },
    });
    const credit = document.createElement('p');
    credit.className = 'credit';
    credit.textContent = '© OpenFreeMap © OpenMapTiles © OpenStreetMap';
    box.append(credit);
    box.classList.add('on');
  });
}

// Each time the card is drawn: a map for each new route, and none kept
// for a route no longer on the page.
function look() {
  for (const [box, map] of maps) {
    if (!box.isConnected) {
      map.remove();
      maps.delete(box);
    }
  }
  for (const box of document.querySelectorAll('.rt .map[data-line]')) {
    if (!maps.has(box)) draw(box);
  }
}

new MutationObserver(look).observe(document.body, { childList: true, subtree: true });
look();
