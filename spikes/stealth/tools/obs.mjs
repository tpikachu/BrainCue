// OBS runs for M0: a PORTABLE copy of the installed OBS (E:\braincue-m0-recordings\
// obs-portable, its own config; the user's OBS settings are never touched),
// driven over its localhost control socket (obs-websocket v5, port 4466).
//
//   display: canvas 3840x1080 = screen 2 by Desktop Duplication (left) and by
//            Windows Graphics Capture (right), recorded together.
//   window:  canvas 3760x1040 = the call stand-in by BitBlt (left) and by
//            Windows Graphics Capture (right).
// The recording is then checked frame by frame (analyze.html, headless Chrome).
import { execFileSync, spawn } from 'node:child_process';
import { existsSync, readFileSync, readdirSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import {
  CHROME, DISPLAY2, OBS_DIR, STAGE, diskGuard, launchBrowser, launchLayout, launchProbe, rects, runDir, sleep,
  startServer, stopAll, track, writeJson,
} from './common.mjs';

/** Start every OBS run from a fresh scene collection (portable copy only):
 *  scenes from earlier runs piled up, and with them OBS stopped answering. */
export function freshObsCollection() {
  const dir = join(OBS_DIR, 'config', 'obs-studio', 'basic', 'scenes');
  if (!existsSync(dir)) return 0;
  let n = 0;
  for (const f of readdirSync(dir)) {
    if (/\.json(\.bak)?$/.test(f)) {
      rmSync(join(dir, f), { force: true });
      n++;
    }
  }
  return n;
}

export class Obs {
  constructor(url) {
    this.url = url;
    this.pending = new Map();
    this.n = 0;
  }
  async connect() {
    for (let i = 0; i < 60; i++) {
      try {
        await this.open();
        return;
      } catch {
        await sleep(1000);
      }
    }
    throw new Error('OBS control socket never came up');
  }
  open() {
    return new Promise((resolve, reject) => {
      const ws = new WebSocket(this.url);
      ws.onerror = () => reject(new Error('ws error'));
      ws.onmessage = (m) => {
        const msg = JSON.parse(m.data);
        if (msg.op === 0) ws.send(JSON.stringify({ op: 1, d: { rpcVersion: 1 } }));
        else if (msg.op === 2) {
          this.ws = ws;
          resolve();
        } else if (msg.op === 7) {
          const p = this.pending.get(msg.d.requestId);
          if (p) {
            this.pending.delete(msg.d.requestId);
            if (msg.d.requestStatus.result) p.resolve(msg.d.responseData ?? {});
            else p.reject(new Error(`${msg.d.requestType}: ${msg.d.requestStatus.code} ${msg.d.requestStatus.comment ?? ''}`));
          }
        }
      };
    });
  }
  req(requestType, requestData = {}, timeoutMs = 15000) {
    const requestId = String(++this.n);
    return new Promise((resolve, reject) => {
      // Never wait forever: OBS can drop a request while it is still loading.
      const t = setTimeout(() => {
        this.pending.delete(requestId);
        reject(new Error(`${requestType}: timeout after ${timeoutMs} ms`));
      }, timeoutMs);
      this.pending.set(requestId, { resolve: (v) => (clearTimeout(t), resolve(v)), reject: (e) => (clearTimeout(t), reject(e)) });
      this.ws.send(JSON.stringify({ op: 6, d: { requestType, requestId, requestData } }));
    });
  }
  close() {
    try {
      this.ws?.close();
    } catch {
      /* closing anyway */
    }
  }
}

/** No audio, ever: OBS's default setup captures desktop audio (and maybe a
 *  mic). Remove every audio input before anything records. */
async function removeAudio(obs) {
  const { inputs } = await obs.req('GetInputList');
  const removed = [];
  for (const i of inputs) {
    // Audio, and any capture source left over from an earlier run.
    if (/wasapi|audio/i.test(i.inputKind) || /^(screen2|stage)-/.test(i.inputName)) {
      await obs.req('RemoveInput', { inputName: i.inputName });
      removed.push(`${i.inputName} (${i.inputKind})`);
    }
  }
  return removed;
}

export async function setupScene(obs, mode, dir) {
  const audioRemoved = await removeAudio(obs);

  const scene = `M0-${mode}-${Date.now()}`;
  await obs.req('CreateScene', { sceneName: scene });
  await obs.req('SetCurrentProgramScene', { sceneName: scene });
  const W = mode === 'display' ? DISPLAY2.w : STAGE.w;
  const H = mode === 'display' ? DISPLAY2.h : STAGE.h;
  await obs.req('SetVideoSettings', { baseWidth: W * 2, baseHeight: H, outputWidth: W * 2, outputHeight: H, fpsNumerator: 30, fpsDenominator: 1 });
  const sources = [];
  if (mode === 'display') {
    for (const [i, method, label] of [[0, 1, 'DXGI'], [1, 2, 'WGC']]) {
      const name = `screen2-${label}-${i}-${Date.now()}`;
      const { sceneItemId } = await obs.req('CreateInput', { sceneName: scene, inputName: name, inputKind: 'monitor_capture', inputSettings: { method, capture_cursor: false } });
      const { propertyItems } = await obs.req('GetInputPropertiesListPropertyItems', { inputName: name, propertyName: 'monitor_id' });
      const item = propertyItems.find((p) => /1920,\s*0/.test(p.itemName)) ?? propertyItems[1];
      await obs.req('SetInputSettings', { inputName: name, inputSettings: { method, monitor_id: item.itemValue, capture_cursor: false } });
      await obs.req('SetSceneItemTransform', { sceneName: scene, sceneItemId, sceneItemTransform: { positionX: i * W, positionY: 0 } });
      sources.push({ name, method: label, monitor: item.itemName });
    }
  } else {
    for (const [i, method, label] of [[0, 1, 'BitBlt'], [1, 2, 'WGC']]) {
      const name = `stage-${label}-${i}-${Date.now()}`;
      const { sceneItemId } = await obs.req('CreateInput', { sceneName: scene, inputName: name, inputKind: 'window_capture', inputSettings: { method, cursor: false } });
      const { propertyItems } = await obs.req('GetInputPropertiesListPropertyItems', { inputName: name, propertyName: 'window' });
      const item = propertyItems.find((p) => p.itemName.includes('BC-SPIKE call window'));
      if (!item) throw new Error('stand-in window not offered by OBS: ' + propertyItems.map((p) => p.itemName).join(' | '));
      await obs.req('SetInputSettings', { inputName: name, inputSettings: { method, window: item.itemValue, cursor: false, client_area: false } });
      await obs.req('SetSceneItemTransform', { sceneName: scene, sceneItemId, sceneItemTransform: { positionX: i * W, positionY: 0 } });
      sources.push({ name, method: label, window: item.itemName });
    }
  }
  // Simple output, fragmented MP4 (survives an abrupt stop), x264 (Quick Sync did not start recording on this machine; M0_OBS_ENCODER overrides).
  await obs.req('SetProfileParameter', { parameterCategory: 'Output', parameterName: 'Mode', parameterValue: 'Simple' });
  await obs.req('SetProfileParameter', { parameterCategory: 'SimpleOutput', parameterName: 'RecFormat2', parameterValue: 'fragmented_mp4' });
  await obs.req('SetProfileParameter', { parameterCategory: 'SimpleOutput', parameterName: 'RecQuality', parameterValue: 'HQ' });
  await obs.req('SetProfileParameter', { parameterCategory: 'SimpleOutput', parameterName: 'RecEncoder', parameterValue: process.env.M0_OBS_ENCODER || 'x264' });
  await obs.req('SetRecordDirectory', { recordDirectory: dir });
  const left = (await obs.req('GetInputList')).inputs.filter((i) => /wasapi|audio/i.test(i.inputKind));
  if (left.length) throw new Error('audio inputs still present: ' + JSON.stringify(left));
  return { scene, sources, audioRemoved, canvas: { w: W * 2, h: H } };
}

export async function runObs({ mode, seconds, appLogs }) {
  const disk = diskGuard();
  const dir = runDir(`obs-${mode}`);
  console.log('run dir', dir, 'free GB', disk);
  launchLayout(dir);
  await sleep(4000);
  freshObsCollection();
  const exe = join(OBS_DIR, 'bin', '64bit', 'obs64.exe');
  const obsProc = track(
    spawn(exe, ['--portable', '--multi', '--minimize-to-tray', '--disable-updater', '--disable-missing-files-check', '--disable-shutdown-check'], {
      cwd: join(OBS_DIR, 'bin', '64bit'),
      stdio: 'ignore',
    }),
    'obs',
  );
  const obs = new Obs('ws://127.0.0.1:4466');
  await obs.connect();
  // The socket answers before OBS has finished loading (207 "not ready").
  for (let i = 0; i < 60; i++) {
    try {
      await obs.req('GetInputList');
      break;
    } catch (e) {
      if (!/207|timeout/.test(String(e)) || i === 59) throw e;
      await sleep(1000);
    }
  }
  const setup = await setupScene(obs, mode, dir);
  await sleep(1500);
  launchProbe(dir, seconds + 20);
  await obs.req('StartRecord');
  const started = Date.now();
  // The encoder can take a few seconds to start (measured ~3.6 s with x264).
  let recording = false;
  for (let i = 0; i < 30 && !recording; i++) {
    await sleep(500);
    recording = (await obs.req('GetRecordStatus')).outputActive;
  }
  if (!recording) throw new Error('OBS did not start recording (see the portable OBS log)');
  await sleep(seconds * 1000);
  const { outputPath } = await obs.req('StopRecord');
  const recordedMs = Date.now() - started;
  const stats = await obs.req('GetStats').catch(() => ({}));
  obs.close();
  // Close OBS normally (a forced kill makes the next start ask about safe mode).
  try {
    execFileSync('taskkill', ['/PID', String(obsProc.pid)], { stdio: 'ignore' });
  } catch {
    /* already closing */
  }
  for (let i = 0; i < 20 && obsProc.exitCode === null; i++) await sleep(500);
  await sleep(18_000); // the probe's window ends after the recording
  stopAll();
  console.log('recorded', outputPath, Math.round(recordedMs / 1000), 's');

  const analysis = await analyzeFile(dir, outputPath, mode, setup.canvas);
  const probe = existsSync(join(dir, 'probe-summary.json')) ? JSON.parse(readFileSync(join(dir, 'probe-summary.json'), 'utf8')) : null;
  writeJson(join(dir, 'result.json'), { cmd: 'obs', mode, seconds, recordedMs, outputPath, setup, obsStats: stats, analysis, probe, apps: appLogs(dir) });
  console.log(
    JSON.stringify(
      {
        dir,
        outputPath,
        sources: setup.sources,
        obsStats: { renderSkipped: stats.renderSkippedFrames, outputSkipped: stats.outputSkippedFrames, cpu: stats.cpuUsage },
        playback: analysis?.playback,
        halves: analysis?.halves ? Object.fromEntries(Object.entries(analysis.halves).map(([k, s]) => [k, summarizeHalf(s)])) : analysis,
      },
      null,
      2,
    ),
  );
}

export function summarizeHalf(s) {
  return {
    frames: s.frames, cyanFrames: s.cyanFrames, yellowFrames: s.yellowFrames, anyMagentaFrames: s.anyMagentaFrames, firstMagentaFrame: s.firstMagentaFrame, strayFrames: s.strayFrames,
    rects: Object.fromEntries(Object.entries(s.rects).map(([k, v]) => [k, `${v.framesShown}/${s.frames} (max ${v.maxPixels})`])),
  };
}

/** Frame-by-frame check of a recorded file in headless Chrome (its own
 *  throwaway profile). Every decoded frame is checked; the page reports how
 *  many frames the file has versus how many it saw. */
export async function analyzeFile(dir, file, mode, canvas, fps = 30, layout = null) {
  const srv = await startServer(dir);
  const name = `analyze-${mode}`;
  const half = { w: mode === 'user' ? canvas.w : canvas.w / 2, h: canvas.h };
  const url =
    `http://127.0.0.1:${srv.port}/analyze.html?` +
    new URLSearchParams({ name, fps: String(fps), file: '/media/' + encodeURIComponent(file), mode, half: JSON.stringify(half), rects: JSON.stringify(layout?.rects ?? rects()), zones: JSON.stringify(layout?.zones ?? {}), origin: JSON.stringify(mode === 'window' ? STAGE : DISPLAY2) });
  launchBrowser(CHROME, { url, profileDir: join(dir, 'browser-profiles', 'analyze'), headless: true });
  const end = Date.now() + 30 * 60_000;
  let done;
  while (Date.now() < end && !(done = srv.events.find((e) => e.name === name && (e.ev === 'done' || e.ev === 'error')))) await sleep(1000);
  stopAll();
  srv.close();
  return done ?? { error: 'analysis timed out' };
}
