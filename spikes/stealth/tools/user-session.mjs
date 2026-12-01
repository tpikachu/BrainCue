// A session for the steps only the user can run (signed-in Zoom / Teams / Meet,
// the Snipping Tool, Print Screen, DeskIn, Alt-Tab, display sleep). Puts on
// SCREEN 2: the call stand-in ("BC-SPIKE call window", with a cyan block), the
// three protected bar variants (magenta, hiding/moving/growing every 2 s), and
// three unprotected CONTROL bars (yellow). The probe records the real capture
// flag and the foreground window for the whole session.
//
//   node tools/user-session.mjs --minutes 10 --label zoom
//
// In any recording of screen 2: magenta anywhere = the bar leaked; yellow and
// cyan = the share really captured screen 2 (and bar-like windows in general).
import { join } from 'node:path';
import { existsSync, readFileSync } from 'node:fs';
import { CONTROL_X, PROTECTED_X, BAR_W, ROWS, STAGE, diskGuard, launchProbe, launchSpike, runDir, sleep, stopAll, writeJson } from './common.mjs';

const args = process.argv.slice(2);
const opt = (k, d) => (args.includes(`--${k}`) ? args[args.indexOf(`--${k}`) + 1] : d);
const minutes = Number(opt('minutes', 10));
const label = opt('label', 'user');
// --interactive: one more protected bar with real controls (dropdown, drag area,
// Ask typing mode), for the focus steps against a real call app.
const interactive = args.includes('--interactive');
diskGuard();
const dir = runDir(`user-${label}`);
const s = STAGE;
launchSpike(['--stage', '--x', s.x, '--y', s.y, '--w', s.w, '--h', s.h].map(String), join(dir, 'app-stage.jsonl'));
for (const [v, row] of Object.entries(ROWS)) {
  launchSpike(['--variant', v, '--x', PROTECTED_X, '--y', row.y, '--w', BAR_W, '--h', row.h, '--churn', 2000, '--label', `P-${v}`].map(String), join(dir, `app-protected-${v}.jsonl`));
  launchSpike(['--variant', v, '--no-protect', '--marker', 'yellow', '--x', CONTROL_X, '--y', row.y, '--w', BAR_W, '--h', row.h, '--label', `C-${v}`].map(String), join(dir, `app-control-${v}.jsonl`));
}
if (interactive) {
  launchSpike(['--variant', 'transparent', '--interactive', '--ctx', 'off', '--x', '2640', '--y', '820', '--w', '560', '--h', '220', '--label', 'I-transparent'].map(String), join(dir, 'app-interactive.jsonl'));
}
await sleep(4000);
launchProbe(dir, minutes * 60);
console.log(`
BrainCue M0 — user session "${label}" is running on SCREEN 2 for ${minutes} minutes.
  Share / record: screen 2 (whole screen), or the window "BC-SPIKE call window".
  You should see: the grey call stand-in with a cyan block, three magenta bars on the
  left (moving), three yellow bars on the right.
  In the shared view / recording: yellow + cyan must appear; magenta must NEVER appear.
  Logs: ${dir}
  Press Ctrl+C to end early.
`);
await sleep(minutes * 60_000 + 3000);
stopAll();
const probe = existsSync(join(dir, 'probe-summary.json')) ? JSON.parse(readFileSync(join(dir, 'probe-summary.json'), 'utf8')) : null;
writeJson(join(dir, 'result.json'), { label, minutes, probe });
if (probe) {
  console.log('Probe: protected windows exposed (ms visible without the flag):');
  for (const w of probe.windows.filter((w) => w.title.includes('protected'))) console.log(`  ${w.title}: ${Math.round(w.exposed_ms)} ms exposed of ${Math.round(w.visible_ms)} ms visible`);
  const fg = readFileSync(join(dir, 'probe.jsonl'), 'utf8').split('\n').filter(Boolean).map((l) => JSON.parse(l)).filter((e) => e.ev === 'foreground');
  const bars = fg.filter((e) => e.is_spike && e.title !== 'BC-SPIKE call window');
  console.log(`  foreground changes: ${fg.length}; onto a BAR: ${bars.length}`);
  for (const e of fg) console.log(`    ${(e.t_ms / 1000).toFixed(1).padStart(7)} s  ${e.title || e.class}`);
  if (interactive) {
    const app = readFileSync(join(dir, 'app-interactive.jsonl'), 'utf8').split('\n').filter(Boolean).map((l) => JSON.parse(l));
    for (const e of app.filter((e) => /typing/.test(e.ev))) console.log(`  typing mode: ${e.ev} ${e.ms ? e.ms.toFixed(1) + ' ms' : ''} ${e.foreground_is_prev === undefined ? '' : 'focus back to the previous window: ' + e.foreground_is_prev}`);
  }
  const heals = ['transparent', 'alpha', 'opaque'].map((v) => [v, readFileSync(join(dir, `app-protected-${v}.jsonl`), 'utf8').split('\n').filter((l) => l.includes('"ev":"heal"')).length]);
  console.log('  capture-flag heals (a remote-desktop viewer stripping it shows up here):', JSON.stringify(Object.fromEntries(heals)));
}
