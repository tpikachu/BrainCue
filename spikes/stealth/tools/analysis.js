// Frame-by-frame check, shared by the live recorder and the file analyser.
//
// Every frame is scanned in full. Two pure colours matter, and nothing else
// on monitor 2 uses them:
//   - magenta (#ff00ff): the live bar's marker blocks. ANY magenta inside a
//     protected window's rectangle means the bar leaked into the capture.
//     The unprotected CONTROL windows carry the same marker: they must show up,
//     which proves the capture can see such a window at all.
//   - cyan (#00ffff): a block on the call stand-in only. It proves the frame
//     really is a capture of screen 2 / of that window (a black frame is not
//     evidence of anything).
// Thresholds tolerate video compression (4:2:0 chroma, colour conversion).

export const isMagenta = (r, g, b) => r > 150 && b > 150 && g < 110 && Math.abs(r - b) < 100;
export const isCyan = (r, g, b) => g > 150 && b > 150 && r < 110 && Math.abs(g - b) < 100;
/** Yellow: the CONTROL windows' marker in user-run sessions (layout unknown). */
export const isYellow = (r, g, b) => r > 150 && g > 150 && b < 110 && Math.abs(r - g) < 100;

/**
 * @param data   RGBA pixels (ImageData.data)
 * @param w, h   frame size in pixels
 * @param map    null for a whole-window capture, or { rects: {name: {x,y,w,h}} in
 *               display-2 coordinates, origin: {x,y,w,h} of what the frame shows }
 */
export function analyzeFrame(data, w, h, map) {
  const counts = {};
  let magenta = 0;
  let cyan = 0;
  let yellow = 0;
  const boxes = [];
  if (map) {
    const sx = w / map.origin.w;
    const sy = h / map.origin.h;
    for (const [name, r] of Object.entries(map.rects)) {
      counts[name] = 0;
      boxes.push({
        name,
        x0: Math.floor((r.x - map.origin.x) * sx),
        x1: Math.ceil((r.x + r.w - map.origin.x) * sx),
        y0: Math.floor((r.y - map.origin.y) * sy),
        y1: Math.ceil((r.y + r.h - map.origin.y) * sy),
      });
    }
  }
  // Zones: count BRIGHT pixels (luminance > 200) — a pop-up without the marker
  // (tooltip text, a light context menu) in an area that is otherwise plain.
  const zones = [];
  if (map && map.zones) {
    const sx = w / map.origin.w;
    const sy = h / map.origin.h;
    for (const [name, r] of Object.entries(map.zones)) {
      counts[name] = 0;
      zones.push({ name, x0: Math.floor((r.x - map.origin.x) * sx), x1: Math.ceil((r.x + r.w - map.origin.x) * sx), y0: Math.floor((r.y - map.origin.y) * sy), y1: Math.ceil((r.y + r.h - map.origin.y) * sy) });
    }
  }
  let stray = 0;
  for (let y = 0; y < h; y++) {
    let row = y * w * 4;
    for (let x = 0; x < w; x++, row += 4) {
      const r = data[row];
      const g = data[row + 1];
      const b = data[row + 2];
      if (zones.length && (r * 299 + g * 587 + b * 114) / 1000 > 200) {
        for (const z of zones) if (x >= z.x0 && x < z.x1 && y >= z.y0 && y < z.y1) counts[z.name]++;
      }
      if (isMagenta(r, g, b)) {
        magenta++;
        let hit = false;
        for (const bx of boxes) {
          if (x >= bx.x0 && x < bx.x1 && y >= bx.y0 && y < bx.y1) {
            counts[bx.name]++;
            hit = true;
          }
        }
        if (!hit) stray++;
      } else if (isCyan(r, g, b)) {
        cyan++;
      } else if (isYellow(r, g, b)) {
        yellow++;
      }
    }
  }
  return { magenta, cyan, yellow, stray, counts };
}

/** Running per-run summary: a rectangle "shows" in a frame at >= MIN pixels. */
export function newSummary(rectNames, minPixels) {
  const s = { frames: 0, cyanFrames: 0, yellowFrames: 0, anyMagentaFrames: 0, firstMagentaFrame: null, maxMagenta: 0, strayFrames: 0, minPixels, rects: {} };
  for (const n of rectNames) s.rects[n] = { framesShown: 0, maxPixels: 0, firstShownFrame: null };
  return s;
}

export function addFrame(s, f, index) {
  s.frames++;
  if (f.cyan >= s.minPixels) s.cyanFrames++;
  if (f.yellow >= s.minPixels) s.yellowFrames++;
  s.maxMagenta = Math.max(s.maxMagenta, f.magenta);
  if (f.magenta >= s.minPixels) {
    s.anyMagentaFrames++;
    if (s.firstMagentaFrame === null) s.firstMagentaFrame = index;
  }
  if (f.stray >= s.minPixels) s.strayFrames++;
  for (const [n, c] of Object.entries(f.counts)) {
    const r = s.rects[n];
    if (!r) continue;
    r.maxPixels = Math.max(r.maxPixels, c);
    if (c >= s.minPixels) {
      r.framesShown++;
      if (r.firstShownFrame === null) r.firstShownFrame = index;
    }
  }
}
