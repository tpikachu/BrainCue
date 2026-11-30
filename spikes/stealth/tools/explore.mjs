// Exploratory interaction pass: stand-in + ONE interactive bar, then the
// driver script, then a compact report of each snapshot.
//   node tools/explore.mjs --variant opaque [--ctx off] [--no-protect]
import { spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { HERE, SPIKE, STAGE, diskGuard, launchSpike, runDir, sleep, stopAll } from './common.mjs';

const args = process.argv.slice(2);
const opt = (k, d) => (args.includes(`--${k}`) ? args[args.indexOf(`--${k}`) + 1] : d);
const variant = opt('variant', 'opaque');
const ctx = opt('ctx', 'on');
const protect = !args.includes('--no-protect');
const script = opt('script', 'interact.json');
const fix = opt('fix', '');

diskGuard();
const dir = runDir(`explore-${variant}-${protect ? 'P' : 'C'}-ctx${ctx}-fix${fix || 'none'}`);
const s = STAGE;
launchSpike(['--stage', '--x', s.x, '--y', s.y, '--w', s.w, '--h', s.h].map(String), join(dir, 'app-stage.jsonl'));
const bar = ['--variant', variant, '--interactive', '--ctx', ctx, '--x', '2000', '--y', '40', '--w', '560', '--h', '220', '--label', `I-${variant}`];
if (!protect) bar.push('--no-protect');
if (fix) bar.push('--fix', fix);
launchSpike(bar, join(dir, 'app-bar.jsonl'));
await sleep(3500);
const driver = join(SPIKE, 'probe', 'target', 'release', 'bc-stealth-driver.exe');
const out = join(dir, 'driver.jsonl');
const r = spawnSync(driver, [join(HERE, 'scripts', script), '--out', out], { encoding: 'utf8', timeout: 120000 });
if (r.status !== 0) console.log('driver exit', r.status, r.stderr);
await sleep(500);
stopAll();

const lines = readFileSync(out, 'utf8').split('\n').filter(Boolean).map((l) => JSON.parse(l));
for (const l of lines) {
  if (l.ev === 'snap') {
    const fg = l.foreground;
    console.log(`\n# ${l.label} — foreground: ${fg.is_stage ? 'STAGE' : fg.is_spike ? 'BAR(!)' : fg.title || fg.class}`);
    for (const w of l.windows.filter((w) => w.visible)) {
      console.log(
        `  ${w.process} pid ${w.pid} hwnd ${w.hwnd} class=${w.class} title="${w.title}" rect=${w.rect} aff=${w.affinity} owner=${w.owner} ex=${w.ex.join('|')}` +
          (w.gdi_grab ? ` | GDI grab: magenta ${w.gdi_grab.magenta}, bright ${w.gdi_grab.bright}, mean ${w.gdi_grab.mean_rgb}` : ''),
      );
    }
  } else if (l.ev === 'step' && (l.fg_moved_to_bar || l.stage_lost_focus)) {
    console.log(`  ! focus: ${l.op} ${JSON.stringify(l.step).slice(0, 80)} → ${l.fg_after.title || l.fg_after.class} (moved to bar: ${l.fg_moved_to_bar}, stage lost focus: ${l.stage_lost_focus})`);
  } else if (l.ev === 'start' || l.ev === 'end') {
    console.log(l.ev, JSON.stringify(l).slice(0, 300));
  }
}
console.log('\ndir', dir);
