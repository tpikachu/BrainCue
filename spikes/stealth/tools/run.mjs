// M0 runs. Everything on monitor 2; recordings under E:\braincue-m0-recordings.
//
//   node tools/run.mjs browsers --mode screen|window --seconds 150
//   node tools/run.mjs obs      --mode display|window --seconds 150
//   node tools/run.mjs bench    --strips 200
//   node tools/run.mjs idle     --seconds 150      (layout + probe only: DeskIn / user steps)
import { join } from 'node:path';
import { readFileSync, existsSync } from 'node:fs';
import {
  CHROME, EDGE, DISPLAY2, STAGE, diskGuard, launchBrowser, launchLayout, launchProbe, launchSpike, rects, runDir,
  sleep, startServer, stopAll, writeJson,
} from './common.mjs';
import { analyzeFile, runObs, summarizeHalf } from './obs.mjs';

const args = process.argv.slice(2);
const cmd = args[0];
const opt = (k, d) => {
  const i = args.indexOf(`--${k}`);
  return i >= 0 ? args[i + 1] : d;
};
const seconds = Number(opt('seconds', 150));
const mode = opt('mode', 'screen');

async function waitFor(pred, ms) {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    if (pred()) return true;
    await sleep(500);
  }
  return false;
}

function readJsonl(file) {
  return existsSync(file) ? readFileSync(file, 'utf8').split('\n').filter(Boolean).map((l) => JSON.parse(l)) : [];
}

async function browsers() {
  const disk = diskGuard();
  const dir = runDir(`browsers-${mode}`);
  console.log('run dir', dir, 'free GB', disk);
  launchLayout(dir);
  await sleep(4000); // windows up, protection applied, churn started
  launchProbe(dir, seconds + 30);
  const srv = await startServer(dir);
  const r = rects();
  const q = (name) =>
    `http://127.0.0.1:${srv.port}/recorder.html?` +
    new URLSearchParams({ name, seconds: String(seconds), mode, rects: JSON.stringify(r), origin: JSON.stringify(DISPLAY2) });
  const source = mode === 'screen' ? 'Screen 2' : 'BC-SPIKE call window';
  const profiles = join(dir, 'browser-profiles');
  launchBrowser(CHROME, { url: q(`chrome-${mode}`), profileDir: join(profiles, 'chrome'), source, x: 2645, y: 420 });
  launchBrowser(EDGE, { url: q(`edge-${mode}`), profileDir: join(profiles, 'edge'), source, x: 2645, y: 700 });
  const names = [`chrome-${mode}`, `edge-${mode}`];
  const ok = await waitFor(() => names.every((n) => srv.events.some((e) => e.name === n && (e.ev === 'done' || e.ev === 'error'))), (seconds + 90) * 1000);
  await sleep(35_000 - Math.min(35_000, 0)); // let the probe finish its window
  stopAll();
  srv.close();
  const out = {};
  for (const n of names) {
    const ev = srv.events.filter((e) => e.name === n);
    out[n] = { track: ev.find((e) => e.ev === 'track'), done: ev.find((e) => e.ev === 'done'), error: ev.find((e) => e.ev === 'error') };
  }
  const probe = existsSync(join(dir, 'probe-summary.json')) ? JSON.parse(readFileSync(join(dir, 'probe-summary.json'), 'utf8')) : null;
  writeJson(join(dir, 'result.json'), { cmd: 'browsers', mode, seconds, completed: ok, recorders: out, probe, apps: appLogs(dir) });
  console.log(JSON.stringify({ dir, completed: ok, recorders: Object.fromEntries(Object.entries(out).map(([k, v]) => [k, v.done ? summarize(v.done) : v.error])) }, null, 2));
}

function summarize(done) {
  const s = done.summary;
  return {
    frames: done.frames, gapsOver100ms: done.frameGapsOver100ms, cyanFrames: s.cyanFrames, anyMagentaFrames: s.anyMagentaFrames,
    strayFrames: s.strayFrames, rects: Object.fromEntries(Object.entries(s.rects).map(([k, v]) => [k, `${v.framesShown}/${s.frames} (max ${v.maxPixels})`])),
  };
}

function appLogs(dir) {
  const o = {};
  for (const v of ['stage', 'protected-transparent', 'protected-alpha', 'protected-opaque', 'control-transparent', 'control-alpha', 'control-opaque']) {
    const l = readJsonl(join(dir, `app-${v}.jsonl`));
    if (!l.length) continue;
    o[v] = {
      ready: l.find((e) => e.ev === 'ready'),
      heals: l.filter((e) => e.ev === 'heal').length,
      churnSteps: l.filter((e) => e.ev === 'churn').length,
      churnAffinityNot0x11: l.filter((e) => e.ev === 'churn' && e.affinity_after !== 17).length,
    };
  }
  return o;
}

async function bench() {
  diskGuard();
  const dir = runDir('heal-bench');
  const strips = Number(opt('strips', 200));
  for (const v of ['transparent', 'alpha', 'opaque']) {
    const log = join(dir, `bench-${v}.jsonl`);
    launchSpike(['--variant', v, '--x', '2000', '--y', '200', '--bench-heal', String(strips), '--label', `bench-${v}`], log);
    await waitFor(() => readJsonl(log).some((e) => e.ev === 'bench-summary'), (strips * 0.3 + 30) * 1000);
    stopAll();
    console.log(v, JSON.stringify(readJsonl(log).find((e) => e.ev === 'bench-summary')));
  }
  console.log('dir', dir);
}

async function idle() {
  diskGuard();
  const dir = runDir(`idle-${opt('label', 'probe')}`);
  launchLayout(dir, { churnMs: Number(opt('churn', 2000)) });
  await sleep(4000);
  launchProbe(dir, seconds);
  await sleep((seconds + 3) * 1000);
  stopAll();
  const probe = existsSync(join(dir, 'probe-summary.json')) ? JSON.parse(readFileSync(join(dir, 'probe-summary.json'), 'utf8')) : null;
  writeJson(join(dir, 'result.json'), { cmd: 'idle', seconds, probe, apps: appLogs(dir) });
  console.log(JSON.stringify({ dir, apps: appLogs(dir), probe: probe && { fgChanges: probe.foreground_changes, fgSpike: probe.foreground_became_spike_window, windows: probe.windows.map((w) => ({ t: w.title, vis: Math.round(w.visible_ms), exposed: Math.round(w.exposed_ms), longest: w.longest_exposed_ms, ex: w.ex_style, tb: w.taskbar_alt_tab_eligible_by_rule })) } }, null, 2));
}

/** Check any recording (yours from Zoom/Teams/Meet/DeskIn/OBS) frame by frame:
 *  in 'user' mode there is no known layout, so ANY magenta is a leak, and
 *  yellow (controls) / cyan (the stand-in) prove the share captured screen 2. */
async function analyzeCmd() {
  const file = opt('file');
  const m = opt('mode', 'user');
  const fps = Number(opt('fps', 30));
  const dir = runDir(`analyze-${m}`);
  const res = await analyzeFile(dir, file, m, { w: 2, h: 1 }, fps);
  writeJson(join(dir, 'result.json'), { file, mode: m, res });
  console.log(JSON.stringify({ dir, file, playback: res.playback, halves: res.halves && Object.fromEntries(Object.entries(res.halves).map(([k, v]) => [k, summarizeHalf(v)])), error: res.error }, null, 2));
}

/** Export frames of a recording as PNG (evidence pictures). */
async function framesCmd() {
  const file = opt('file');
  const dir = runDir('frames');
  const srv = await startServer(dir);
  const url = `http://127.0.0.1:${srv.port}/frame.html?` + new URLSearchParams({ name: 'frame', file: '/media/' + encodeURIComponent(file), times: opt('times', '1') });
  launchBrowser(CHROME, { url, profileDir: join(dir, 'browser-profiles', 'frames'), headless: true });
  await waitFor(() => srv.events.some((e) => e.name === 'frame' && (e.ev === 'done' || e.ev === 'error')), 120_000);
  stopAll();
  srv.close();
  console.log(JSON.stringify(srv.events.find((e) => e.name === 'frame')), 'dir', dir);
}

try {
  if (cmd === 'browsers') await browsers();
  else if (cmd === 'obs') await runObs({ mode, seconds, appLogs, summarize });
  else if (cmd === 'bench') await bench();
  else if (cmd === 'idle') await idle();
  else if (cmd === 'analyze') await analyzeCmd();
  else if (cmd === 'frames') await framesCmd();
  else console.log('usage: run.mjs browsers|obs|bench|idle …');
} finally {
  stopAll();
}
void STAGE;
