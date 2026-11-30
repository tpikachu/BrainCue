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
diskGuard();
const dir = runDir(`user-${label}`);
const s = STAGE;
launchSpike(['--stage', '--x', s.x, '--y', s.y, '--w', s.w, '--h', s.h].map(String), join(dir, 'app-stage.jsonl'));
for (const [v, row] of Object.entries(ROWS)) {
  launchSpike(['--variant', v, '--x', PROTECTED_X, '--y', row.y, '--w', BAR_W, '--h', row.h, '--churn', 2000, '--label', `P-${v}`].map(String), join(dir, `app-protected-${v}.jsonl`));
  launchSpike(['--variant', v, '--no-protect', '--marker', 'yellow', '--x', CONTROL_X, '--y', row.y, '--w', BAR_W, '--h', row.h, '--label', `C-${v}`].map(String), join(dir, `app-control-${v}.jsonl`));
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
  console.log(`  foreground ever on a bar: ${probe.foreground_became_spike_window}`);
}
