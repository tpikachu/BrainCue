// The click-independent capture matrix, back to back (each run is a separate
// process so a failure in one never stops the others). Logs to matrix.log.
import { spawnSync } from 'node:child_process';
import { appendFileSync, mkdirSync } from 'node:fs';
import { join } from 'node:path';
import { HERE, OUT_ROOT, freeGB } from './common.mjs';

const seconds = process.argv[2] || '150';
const runs = [
  ['obs', '--mode', 'display'],
  ['obs', '--mode', 'window'],
  ['browsers', '--mode', 'screen'],
  ['browsers', '--mode', 'window'],
];
mkdirSync(OUT_ROOT, { recursive: true });
const logFile = join(OUT_ROOT, 'matrix.log');
for (const r of runs) {
  const c = freeGB('C');
  if (c < 5) {
    appendFileSync(logFile, `STOP: C: has ${c} GB free\n`);
    break;
  }
  appendFileSync(logFile, `\n=== ${new Date().toISOString()} ${r.join(' ')} (C: ${c} GB free)\n`);
  const p = spawnSync(process.execPath, [join(HERE, 'run.mjs'), ...r, '--seconds', seconds], { encoding: 'utf8', timeout: 40 * 60_000 });
  appendFileSync(logFile, (p.stdout || '') + (p.stderr || '') + `\nexit ${p.status}\n`);
}
appendFileSync(logFile, `\n=== done ${new Date().toISOString()}\n`);
