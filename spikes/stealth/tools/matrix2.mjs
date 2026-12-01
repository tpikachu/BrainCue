// Interaction + stress capture matrix on the chosen design, back to back.
import { spawnSync } from 'node:child_process';
import { appendFileSync } from 'node:fs';
import { join } from 'node:path';
import { HERE, OUT_ROOT, freeGB } from './common.mjs';

const seconds = process.argv[2] || '150';
const runs = [
  ['--activity', 'stress'],
  ['--activity', 'interact', '--variant', 'opaque'],
  ['--activity', 'interact', '--variant', 'transparent'],
  ['--activity', 'interact', '--variant', 'alpha'],
];
const logFile = join(OUT_ROOT, 'matrix2.log');
for (const r of runs) {
  const c = freeGB('C');
  if (c < 5) {
    appendFileSync(logFile, `STOP: C: has ${c} GB free\n`);
    break;
  }
  appendFileSync(logFile, `\n=== ${new Date().toISOString()} capture ${r.join(' ')} (C: ${c} GB free)\n`);
  const p = spawnSync(process.execPath, [join(HERE, 'capture.mjs'), ...r, '--seconds', seconds], { encoding: 'utf8', timeout: 45 * 60_000 });
  appendFileSync(logFile, (p.stdout || '') + (p.stderr || '') + `\nexit ${p.status}\n`);
}
appendFileSync(logFile, `\n=== done ${new Date().toISOString()}\n`);
