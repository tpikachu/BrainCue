// Shared M0 test tooling: layout on monitor 2, launching the spike windows and
// the probe, a loopback-only HTTP server for the recorder/analysis pages, and
// the disk guard. Recordings never go to C: (it is nearly full).
import { spawn, execFileSync } from 'node:child_process';
import { createServer } from 'node:http';
import { mkdirSync, readFileSync, readdirSync, appendFileSync, writeFileSync, existsSync, createWriteStream } from 'node:fs';
import { dirname, join, resolve, extname } from 'node:path';
import { fileURLToPath } from 'node:url';

export const HERE = dirname(fileURLToPath(import.meta.url));
export const SPIKE = resolve(HERE, '..');
export const APP = join(SPIKE, 'src-tauri', 'target', 'release', 'bc-stealth-spike.exe');
export const PROBE = join(SPIKE, 'probe', 'target', 'release', 'bc-stealth-probe.exe');
export const OUT_ROOT = process.env.M0_OUT || 'E:\\braincue-m0-recordings';
export const OBS_DIR = join(OUT_ROOT, 'obs-portable');

/** Monitor 2 is x 1920..3840, y 0..1080 (100 % scale, measured). */
export const DISPLAY2 = { x: 1920, y: 0, w: 1920, h: 1080 };
export const STAGE = { x: 1940, y: 20, w: 1880, h: 1040 };
/** The stand-in's cyan block: 160x120, 40 px from its client's bottom-right.
 *  Located per run from the frames themselves (window borders vary). */
export const PROTECTED_X = 2000;
export const CONTROL_X = 3000;
export const BAR_W = 560;
export const ROWS = {
  transparent: { y: 40, h: 72 },
  alpha: { y: 400, h: 56 },
  opaque: { y: 760, h: 56 },
};
/** Churn moves +60/+20 and grows +200: the protected rectangle covers both. */
export function rects() {
  const r = {};
  for (const [v, row] of Object.entries(ROWS)) {
    r[`protected:${v}`] = { x: PROTECTED_X, y: row.y, w: BAR_W + 60, h: row.h + 200 + 20 };
    r[`control:${v}`] = { x: CONTROL_X, y: row.y, w: BAR_W, h: row.h };
  }
  return r;
}

export function stamp() {
  const d = new Date();
  const p = (n) => String(n).padStart(2, '0');
  return `${d.getFullYear()}${p(d.getMonth() + 1)}${p(d.getDate())}-${p(d.getHours())}${p(d.getMinutes())}${p(d.getSeconds())}`;
}

export function runDir(name) {
  const dir = join(OUT_ROOT, 'runs', `${stamp()}-${name}`);
  mkdirSync(dir, { recursive: true });
  return dir;
}

/** Free GB on a drive (via PowerShell, no extra modules). */
export function freeGB(drive) {
  const out = execFileSync('powershell.exe', ['-NoProfile', '-Command', `[math]::Round((Get-PSDrive ${drive}).Free/1GB,2)`], { encoding: 'utf8' });
  return Number(out.trim());
}

/** PM rule: stop if C: is under 5 GB; recordings need room on E:. */
export function diskGuard() {
  const c = freeGB('C');
  const e = freeGB(OUT_ROOT[0]);
  if (c < 5) throw new Error(`C: has ${c} GB free (< 5 GB) — stopping, per the PM's rule.`);
  if (e < 10) throw new Error(`${OUT_ROOT[0]}: has only ${e} GB free.`);
  return { C: c, [OUT_ROOT[0]]: e };
}

const children = [];
export function track(child, name) {
  children.push({ child, name });
  return child;
}
export function stopAll() {
  for (const { child } of children.splice(0)) {
    try {
      if (child.exitCode === null) execFileSync('taskkill', ['/PID', String(child.pid), '/T', '/F'], { stdio: 'ignore' });
    } catch {
      /* already gone */
    }
  }
}
process.on('exit', stopAll);
process.on('SIGINT', () => {
  stopAll();
  process.exit(130);
});

/** Every instance gets its OWN WebView2 data folder (= its own browser
 *  process) unless the caller passes one: the M0 artefact came from a call
 *  stand-in sharing a browser process with the bar. Each instance logs its
 *  browser PID ("webview2" event) so a run can prove they differ. */
export function launchSpike(args, logFile) {
  const a = [...args];
  if (!a.includes('--data-dir')) a.push('--data-dir', logFile.replace(/\.jsonl$/, '') + '-wv2');
  return track(spawn(APP, [...a, '--log', logFile], { stdio: 'ignore', detached: false }), a.join(' '));
}

/** Harness guard: the WebView2 browser PIDs of every instance in a run dir. */
export function webviewPids(dir) {
  const out = {};
  for (const f of readdirSync(dir).filter((f) => f.endsWith('.jsonl'))) {
    for (const l of readFileSync(join(dir, f), 'utf8').split('\n').filter(Boolean)) {
      try {
        const e = JSON.parse(l);
        if (e.ev === 'webview2') out[f.replace(/\.jsonl$/, '')] = { browserPid: e.browser_pid, hostPid: e.host_pid, dataDir: e.data_dir };
      } catch {
        /* partial line */
      }
    }
  }
  return out;
}

/** The stand-in, three protected churning variants, three static controls. */
export function launchLayout(dir, { churnMs = 2000, protectedVariants = Object.keys(ROWS), controls = true, extra = [] } = {}) {
  const s = STAGE;
  launchSpike(['--stage', '--x', s.x, '--y', s.y, '--w', s.w, '--h', s.h, '--label', 'stage'].map(String), join(dir, 'app-stage.jsonl'));
  for (const v of protectedVariants) {
    const row = ROWS[v];
    const a = ['--variant', v, '--x', PROTECTED_X, '--y', row.y, '--w', BAR_W, '--h', row.h, '--label', `P-${v}`, ...extra];
    if (churnMs) a.push('--churn', churnMs);
    launchSpike(a.map(String), join(dir, `app-protected-${v}.jsonl`));
    if (controls) {
      const c = ['--variant', v, '--no-protect', '--x', CONTROL_X, '--y', row.y, '--w', BAR_W, '--h', row.h, '--label', `C-${v}`];
      launchSpike(c.map(String), join(dir, `app-control-${v}.jsonl`));
    }
  }
}

export function launchProbe(dir, seconds) {
  return track(
    spawn(PROBE, ['--seconds', String(seconds), '--out', join(dir, 'probe.jsonl'), '--summary', join(dir, 'probe-summary.json')], { stdio: 'ignore' }),
    'probe',
  );
}

export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** Loopback-only server: static files from tools/, plus POST endpoints that
 *  append JSON lines or stream an upload into the run directory. */
export function startServer(dir) {
  const types = { '.png': 'image/png', '.jpg': 'image/jpeg', '.jpeg': 'image/jpeg', '.bmp': 'image/bmp', '.html': 'text/html', '.js': 'text/javascript', '.mjs': 'text/javascript', '.json': 'application/json', '.mp4': 'video/mp4', '.webm': 'video/webm', '.mkv': 'video/x-matroska' };
  const events = [];
  const srv = createServer((req, res) => {
    const url = new URL(req.url, 'http://127.0.0.1');
    if (req.method === 'POST' && url.pathname.startsWith('/log/')) {
      let body = '';
      req.on('data', (d) => (body += d));
      req.on('end', () => {
        const name = url.pathname.slice(5).replace(/[^\w.-]/g, '_');
        appendFileSync(join(dir, `${name}.jsonl`), body.endsWith('\n') ? body : body + '\n');
        for (const l of body.split('\n').filter(Boolean)) {
          try {
            events.push({ name, ...JSON.parse(l) });
          } catch {
            /* partial */
          }
        }
        res.end('ok');
      });
      return;
    }
    if (req.method === 'POST' && url.pathname.startsWith('/upload/')) {
      const name = url.pathname.slice(8).replace(/[^\w.-]/g, '_');
      const ws = createWriteStream(join(dir, name));
      req.pipe(ws);
      ws.on('finish', () => res.end('ok'));
      return;
    }
    // Files: tools/ for pages, or /media/<abs path under OUT_ROOT> for videos.
    let file;
    if (url.pathname.startsWith('/media/')) {
      file = resolve(decodeURIComponent(url.pathname.slice(7)));
      if (!file.toLowerCase().startsWith(OUT_ROOT.toLowerCase())) {
        res.writeHead(403).end();
        return;
      }
    } else {
      file = join(HERE, url.pathname.replace(/^\/+/, '') || 'index.html');
    }
    if (!existsSync(file)) {
      res.writeHead(404).end();
      return;
    }
    const data = readFileSync(file);
    const range = req.headers.range && /bytes=(\d+)-(\d*)/.exec(req.headers.range);
    const type = types[extname(file)] || 'application/octet-stream';
    if (range) {
      const start = Number(range[1]);
      const end = range[2] ? Number(range[2]) : data.length - 1;
      res.writeHead(206, { 'Content-Type': type, 'Content-Range': `bytes ${start}-${end}/${data.length}`, 'Accept-Ranges': 'bytes', 'Content-Length': end - start + 1 });
      res.end(data.subarray(start, end + 1));
    } else {
      res.writeHead(200, { 'Content-Type': type, 'Accept-Ranges': 'bytes' });
      res.end(data);
    }
  });
  return new Promise((r) => srv.listen(0, '127.0.0.1', () => r({ port: srv.address().port, events, close: () => srv.close() })));
}

export const CHROME = 'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe';
export const EDGE = 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe';

/** A browser with its OWN throwaway profile (never the user's), placed on
 *  monitor 2, sharing a screen or window picked by its title. */
export function launchBrowser(exe, { url, profileDir, source, x, y, w = 330, h = 260, headless = false }) {
  mkdirSync(profileDir, { recursive: true });
  const args = [
    `--user-data-dir=${profileDir}`,
    '--no-first-run',
    '--no-default-browser-check',
    '--disable-sync',
    '--disable-extensions',
    '--disable-background-networking',
    '--disable-component-update',
    '--disable-default-apps',
    '--disable-features=Translate,MediaRouter,OptimizationHints',
    '--disable-background-timer-throttling',
    '--disable-renderer-backgrounding',
    '--disable-backgrounding-occluded-windows',
    '--autoplay-policy=no-user-gesture-required',
  ];
  if (source) args.push(`--auto-select-desktop-capture-source=${source}`);
  if (headless) args.push('--headless=new', '--mute-audio');
  else args.push(`--window-position=${x},${y}`, `--window-size=${w},${h}`, `--app=${url}`);
  if (headless) args.push(url);
  return track(spawn(exe, args, { stdio: 'ignore' }), exe);
}

export function writeJson(file, v) {
  writeFileSync(file, JSON.stringify(v, null, 2));
}
