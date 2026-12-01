// Interaction pass: a Tauri stand-in + ONE interactive bar, the driver script,
// then a compact report of each snapshot, the WebView2 process split and the
// memory of both process trees.
//
// The stand-in here is an instance of THIS app, so it plays "BrainCue's own
// main window in front" (PM follow-up 1):
//   --wv2 shared    stand-in and bar use ONE WebView2 data folder (one browser
//                   process) — how the M0 artefact happened;
//   --wv2 separate  the bar has its own data folder (the proposed M1 design).
//
//   node tools/explore.mjs --variant opaque --wv2 separate [--ctx off] [--fix …]
import { execFileSync, spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { HERE, SPIKE, STAGE, diskGuard, launchSpike, runDir, sleep, stopAll, webviewPids, writeJson } from './common.mjs';

const args = process.argv.slice(2);
const opt = (k, d) => (args.includes(`--${k}`) ? args[args.indexOf(`--${k}`) + 1] : d);
const variant = opt('variant', 'opaque');
const ctx = opt('ctx', 'off');
const protect = !args.includes('--no-protect');
const script = opt('script', 'interact.json');
const fix = opt('fix', '');
const wv2 = opt('wv2', 'separate');

diskGuard();
const dir = runDir(`explore-${variant}-${protect ? 'P' : 'C'}-ctx${ctx}-fix${fix || 'none'}-wv2${wv2}`);
const shared = join(dir, 'shared-wv2');
const s = STAGE;
launchSpike(['--stage', '--x', s.x, '--y', s.y, '--w', s.w, '--h', s.h, ...(wv2 === 'shared' ? ['--data-dir', shared] : [])].map(String), join(dir, 'app-stage.jsonl'));
const bar = ['--variant', variant, '--interactive', '--ctx', ctx, '--x', '2000', '--y', '40', '--w', '560', '--h', '220', '--label', `I-${variant}`];
if (!protect) bar.push('--no-protect');
if (fix) bar.push('--fix', fix);
if (wv2 === 'shared') bar.push('--data-dir', shared);
launchSpike(bar, join(dir, 'app-bar.jsonl'));
await sleep(5000);

// Memory of both trees, with the bar idle (before any input).
const pids = webviewPids(dir);
const mem = {};
for (const [k, v] of Object.entries(pids)) {
  try {
    mem[k] = JSON.parse(execFileSync('powershell.exe', ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', join(HERE, 'procmem.ps1'), '-RootPid', String(v.hostPid)], { encoding: 'utf8' }));
  } catch (e) {
    mem[k] = { error: String(e).slice(0, 200) };
  }
}

const driver = join(SPIKE, 'probe', 'target', 'release', 'bc-stealth-driver.exe');
const out = join(dir, 'driver.jsonl');
const r = spawnSync(driver, [join(HERE, 'scripts', script), '--out', out], { encoding: 'utf8', timeout: 120000 });
if (r.status !== 0) console.log('driver exit', r.status, r.stderr);
await sleep(500);
stopAll();

const lines = readFileSync(out, 'utf8').split('\n').filter(Boolean).map((l) => JSON.parse(l));
const focus = [];
for (const l of lines) {
  if (l.ev === 'snap') {
    const fg = l.foreground;
    console.log(`\n# ${l.label} — foreground: ${fg.is_stage ? 'STAND-IN' : fg.is_spike ? 'BAR(!)' : fg.title || fg.class}`);
    for (const w of l.windows.filter((w) => w.visible && w.class !== 'Tao Thread Event Target')) {
      console.log(
        `  ${w.process} pid ${w.pid} class=${w.class} rect=${w.rect} aff=${w.affinity} owner=${w.owner} ex=${w.ex.join('|')}` +
          (w.gdi_grab ? ` | GDI grab: magenta ${w.gdi_grab.magenta}, bright ${w.gdi_grab.bright}` : ''),
      );
    }
  } else if (l.ev === 'step' && l.op !== 'wait' && l.op !== 'find') {
    focus.push(`${l.op}${l.step.dx !== undefined ? '@' + l.step.dx : ''}${l.step.button ? '(' + l.step.button + ')' : ''}: ${l.fg_moved_to_bar ? 'BAR' : l.fg_after.is_stage ? 'stand-in' : l.fg_after.title}`);
  }
}
const sharedProcess = pids['app-stage']?.browserPid === pids['app-bar']?.browserPid;
const total = (m) => m?.total ?? {};
const report = {
  wv2, sharedBrowserProcess: sharedProcess, webview2: pids,
  memory: Object.fromEntries(Object.entries(mem).map(([k, m]) => [k, { ...total(m), processes: [].concat(m.processes ?? []).map((p) => `${p.name}:${p.type}:${p.privateMB}MB`) }])),
  focus,
  barTookForeground: lines.filter((l) => l.ev === 'step' && l.fg_moved_to_bar && l.op !== 'wait').length,
};
writeJson(join(dir, 'explore-report.json'), report);
console.log('\n' + JSON.stringify(report, null, 1));
console.log('\ndir', dir);
