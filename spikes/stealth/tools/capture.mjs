// The interaction / stress capture matrix on the chosen design (decision 15:
// plain Tauri windowed WebView2, WS_EX_NOACTIVATE, its own WebView2 folder).
// OBS (display: Desktop Duplication + Windows Graphics Capture), Chrome and Edge
// (getDisplayMedia, screen 2) record AT THE SAME TIME while:
//   --activity interact  real input (driver, screen 2) loops over the bar:
//                        clicks, custom dropdown, a drag with it open, native
//                        select, tooltip, right-click menu, slow and fast drags;
//                        one protected interactive bar of --variant;
//   --activity stress    all three variants move >= 70 times a second, with
//                        resizes and hide/show (programmatic).
// Every frame is checked; zones beside the bar also count BRIGHT pixels, so a
// pop-up without the marker (tooltip, context menu) would show up (OBS only:
// browser captures draw the cursor, which is bright).
//   node tools/capture.mjs --activity interact --variant opaque --seconds 150
import { execFileSync, spawn, spawnSync } from 'node:child_process';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import {
  BAR_W, CHROME, CONTROL_X, DISPLAY2, EDGE, OBS_DIR, PROTECTED_X, ROWS, SPIKE, STAGE, diskGuard, launchBrowser,
  launchProbe, launchSpike, runDir, sleep, startServer, stopAll, track, webviewPids, writeJson,
} from './common.mjs';
import { Obs, analyzeFile, freshObsCollection, setupScene, summarizeHalf } from './obs.mjs';

const args = process.argv.slice(2);
const opt = (k, d) => (args.includes(`--${k}`) ? args[args.indexOf(`--${k}`) + 1] : d);
const activity = opt('activity', 'interact');
const variant = opt('variant', 'opaque');
const seconds = Number(opt('seconds', 150));

const disk = diskGuard();
const dir = runDir(`capture-${activity}${activity === 'interact' ? '-' + variant : ''}`);
console.log('run dir', dir, 'free GB', disk);

// ---- Layout ------------------------------------------------------------------
const rects = {};
const s = STAGE;
launchSpike(['--stage', '--x', s.x, '--y', s.y, '--w', s.w, '--h', s.h].map(String), join(dir, 'app-stage.jsonl'));
for (const [v, row] of Object.entries(ROWS)) {
  launchSpike(['--variant', v, '--no-protect', '--x', CONTROL_X, '--y', row.y, '--w', BAR_W, '--h', row.h, '--label', `C-${v}`].map(String), join(dir, `app-control-${v}.jsonl`));
  rects[`control:${v}`] = { x: CONTROL_X, y: row.y, w: BAR_W, h: row.h };
}
const INTERACT = { x: 2000, y: 40, w: 560, h: 220 };
if (activity === 'interact') {
  launchSpike(['--variant', variant, '--interactive', '--ctx', 'on', '--x', INTERACT.x, '--y', INTERACT.y, '--w', INTERACT.w, '--h', INTERACT.h, '--label', `I-${variant}`].map(String), join(dir, 'app-bar.jsonl'));
  // Drags go out by up to (+300, +150) and back.
  rects[`protected:${variant}`] = { x: INTERACT.x, y: INTERACT.y, w: INTERACT.w + 310, h: INTERACT.h + 160 };
} else {
  for (const [v, row] of Object.entries(ROWS)) {
    // Stress moves within (+120, +80) and grows by 200.
    rects[`protected:${v}`] = { x: PROTECTED_X, y: row.y, w: BAR_W + 130, h: row.h + 290 };
  }
}
/** The stress bars start only once OBS is recording: with three windows already
 *  moving 90 times a second, OBS stopped answering during its setup (twice). */
const startStress = () => {
  for (const [v, row] of Object.entries(ROWS)) {
    launchSpike(['--variant', v, '--x', PROTECTED_X, '--y', row.y, '--w', BAR_W, '--h', row.h, '--stress', '90', '--label', `S-${v}`].map(String), join(dir, `app-protected-${v}.jsonl`));
  }
};
// Plain area beside the bars (no stand-in text, no controls, above the taskbar).
const zones = { 'bright:beside-bars': { x: 1990, y: 0, w: 990, h: 1030 } };
await sleep(5000);

// ---- Recorders ---------------------------------------------------------------
const srv = await startServer(dir);
const q = (name) =>
  `http://127.0.0.1:${srv.port}/recorder.html?` +
  new URLSearchParams({ name, seconds: String(seconds + 30), mode: 'screen', rects: JSON.stringify(rects), zones: JSON.stringify(zones), origin: JSON.stringify(DISPLAY2) });
launchBrowser(CHROME, { url: q('chrome-screen'), profileDir: join(dir, 'browser-profiles', 'chrome'), source: 'Screen 2', x: 3010, y: 842, w: 400, h: 200 });
launchBrowser(EDGE, { url: q('edge-screen'), profileDir: join(dir, 'browser-profiles', 'edge'), source: 'Screen 2', x: 3420, y: 842, w: 400, h: 200 });
// Both shares must be live BEFORE anything else starts (in one batch they only
// started ~148 s late, after the interaction, while input was being driven).
{
  const until = Date.now() + 90_000;
  while (Date.now() < until && !['chrome-screen', 'edge-screen'].every((n) => srv.events.some((e) => e.name === n && (e.ev === 'track' || e.ev === 'error')))) await sleep(500);
  console.log('recorders live:', ['chrome-screen', 'edge-screen'].map((n) => n + '=' + (srv.events.find((e) => e.name === n && e.ev === 'track') ? 'yes' : 'NO')).join(' '));
}
// A previous portable OBS still closing would answer the socket and then hang.
for (let i = 0; i < 30; i++) {
  const out = execFileSync('powershell.exe', ['-NoProfile', '-Command', `@(Get-Process obs64 -ErrorAction SilentlyContinue | Where-Object { $_.Path -like '${OBS_DIR.replace(/'/g, "''")}*' }).Count`], { encoding: 'utf8' }).trim();
  if (out === '0') break;
  await sleep(1000);
}
freshObsCollection();
const obsProc = track(
  spawn(join(OBS_DIR, 'bin', '64bit', 'obs64.exe'), ['--portable', '--multi', '--minimize-to-tray', '--disable-updater', '--disable-missing-files-check', '--disable-shutdown-check'], { cwd: join(OBS_DIR, 'bin', '64bit'), stdio: 'ignore' }),
  'obs',
);
const obs = new Obs('ws://127.0.0.1:4466');
await obs.connect();
for (let i = 0; i < 60; i++) {
  try {
    await obs.req('GetInputList', {}, 5000);
    break;
  } catch (e) {
    if (!/207|timeout/.test(String(e)) || i === 59) throw e;
    await sleep(1000);
  }
}
const setup = await setupScene(obs, 'display', dir);
await sleep(1500);
launchProbe(dir, seconds + 20);
await obs.req('StartRecord');
// The encoder can take a few seconds to start (measured ~3.6 s with x264).
let recording = false;
for (let i = 0; i < 30 && !recording; i++) {
  await sleep(500);
  recording = (await obs.req('GetRecordStatus')).outputActive;
}
if (!recording) throw new Error('OBS did not start recording (see the portable OBS log)');
const started = Date.now();
if (activity === 'stress') startStress();

// ---- Activity ----------------------------------------------------------------
let driverRuns = 0;
if (activity === 'interact') {
  const callPt = { target: 'stage', dx: 1500, dy: 700 };
  const loop = [
    { op: 'click', ...callPt },
    { op: 'click', target: 'bar', dx: 291, dy: 28, settle_ms: 300 },
    { op: 'drag', target: 'bar', dx: 40, dy: 20, by_x: 300, by_y: 150, ms: 1500, steps: 90 },
    { op: 'click', target: 'bar', dx: 291, dy: 28, settle_ms: 200 },
    { op: 'click', target: 'bar', dx: 176, dy: 28, settle_ms: 900 },
    { op: 'click', ...callPt, settle_ms: 200 },
    { op: 'hover', target: 'bar', dx: 381, dy: 28, settle_ms: 1800 },
    { op: 'click', target: 'bar', dx: 300, dy: 130, button: 'right', settle_ms: 900 },
    { op: 'click', ...callPt, settle_ms: 200 },
    { op: 'drag', target: 'bar', dx: 40, dy: 20, by_x: 300, by_y: 150, ms: 3000, steps: 180 },
    { op: 'drag', target: 'bar', dx: 40, dy: 20, by_x: 300, by_y: 150, ms: 250, steps: 25 },
    { op: 'drag', target: 'bar', dx: 40, dy: 20, by_x: 300, by_y: 150, ms: 120, steps: 12 },
  ];
  const script = { steps: [{ op: 'find', title: 'BC-SPIKE call window', as: 'stage' }, { op: 'find', title: `BC-SPIKE I-${variant}`, as: 'bar' }, { op: 'repeat', times: 1, steps: loop }] };
  const scriptFile = join(dir, 'script.json');
  writeFileSync(scriptFile, JSON.stringify(script, null, 2));
  const driver = join(SPIKE, 'probe', 'target', 'release', 'bc-stealth-driver.exe');
  while (Date.now() - started < (seconds - 15) * 1000) {
    spawnSync(driver, [scriptFile, '--out', join(dir, `driver-${driverRuns}.jsonl`)], { timeout: 120000 });
    driverRuns++;
  }
}
const left = seconds * 1000 - (Date.now() - started);
if (left > 0) await sleep(left);

// ---- Stop, analyse -------------------------------------------------------------
const { outputPath } = await obs.req('StopRecord');
const stats = await obs.req('GetStats').catch(() => ({}));
obs.close();
try {
  execFileSync('taskkill', ['/PID', String(obsProc.pid)], { stdio: 'ignore' });
} catch {
  /* closing */
}
const names = ['chrome-screen', 'edge-screen'];
const end = Date.now() + 240_000;
while (Date.now() < end && !names.every((n) => srv.events.some((e) => e.name === n && (e.ev === 'done' || e.ev === 'error')))) await sleep(1000);
const pids = webviewPids(dir);
await sleep(15_000);
stopAll();
srv.close();
const recorders = Object.fromEntries(names.map((n) => [n, srv.events.find((e) => e.name === n && e.ev === 'done') ?? srv.events.find((e) => e.name === n && e.ev === 'error') ?? { missing: true }]));
const obsAnalysis = await analyzeFile(dir, outputPath, 'display', setup.canvas, 30, { rects, zones });
const probe = existsSync(join(dir, 'probe-summary.json')) ? JSON.parse(readFileSync(join(dir, 'probe-summary.json'), 'utf8')) : null;
const stress = activity === 'stress'
  ? Object.fromEntries(Object.keys(ROWS).map((v) => {
      const l = readFileSync(join(dir, `app-protected-${v}.jsonl`), 'utf8').split('\n').filter(Boolean).map((x) => JSON.parse(x)).filter((e) => e.ev === 'stress');
      const full = l.slice(1, -1); // drop the partial first and last second
      const per = full.map((e) => e.moves_last_s).sort((a, b) => a - b);
      const app = full.map((e) => e.applied_last_s ?? 0).sort((a, b) => a - b);
      return [v, {
        seconds: full.length, issuedMin: per[0], issuedMedian: per[per.length >> 1], appliedMin: app[0], appliedMedian: app[app.length >> 1],
        secondsAppliedBelow60: app.filter((x) => x < 60).length, totalMoves: l.at(-1)?.total, resizes: l.at(-1)?.resizes, hideShows: l.at(-1)?.hide_shows,
      }];
    }))
  : undefined;
const result = {
  activity, variant, seconds, rects, zones, driverRuns, webview2: pids, stress,
  obs: { outputPath, renderSkipped: stats.renderSkippedFrames, outputSkipped: stats.outputSkippedFrames, playback: obsAnalysis.playback, halves: obsAnalysis.halves && Object.fromEntries(Object.entries(obsAnalysis.halves).map(([k, v]) => [k, summarizeHalf(v)])) },
  browsers: Object.fromEntries(Object.entries(recorders).map(([k, d]) => [k, d.summary ? { frames: d.frames, gapsOver100ms: d.frameGapsOver100ms, ...summarizeHalf(d.summary) } : d])),
  probe: probe && { foregroundBecameBar: probe.foreground_became_spike_window, windows: probe.windows.map((w) => ({ title: w.title, visibleMs: Math.round(w.visible_ms), exposedMs: Math.round(w.exposed_ms) })) },
};
writeJson(join(dir, 'result.json'), result);
console.log(JSON.stringify(result, null, 1));
