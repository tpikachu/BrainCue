// Focus test (PM criteria 1-4): a Chrome or Edge page stands in for the call
// and logs every blur/focus/visibilitychange; real input (driver, screen 2)
// clicks every control on the bar, opens the custom dropdown, drags (slow,
// fast, and with the dropdown open), and uses the Ask typing mode.
//   node tools/focus.mjs --design compose|hook --browser chrome|edge [--variant opaque]
import { execFileSync, spawn, spawnSync } from 'node:child_process';
import { readFileSync, writeFileSync, existsSync } from 'node:fs';
import { join } from 'node:path';
import { CHROME, EDGE, SPIKE, STAGE, diskGuard, launchBrowser, launchSpike, runDir, sleep, startServer, stopAll, track, writeJson } from './common.mjs';

const args = process.argv.slice(2);
const opt = (k, d) => (args.includes(`--${k}`) ? args[args.indexOf(`--${k}`) + 1] : d);
const design = opt('design', 'compose');
const browser = opt('browser', 'chrome');
const variant = opt('variant', 'opaque');
const protect = !args.includes('--no-protect');

const fastpass = args.includes('--fastpass');
const poll = opt('poll', '2');
const margin = opt('margin', '24');

diskGuard();
// The user's foreground window, BEFORE anything is launched (a launched
// browser can take the foreground); the driver hands it back at the end.
const PS_FG = `Add-Type -Name W -Namespace U -MemberDefinition '[DllImport("user32.dll")] public static extern System.IntPtr GetForegroundWindow();'; [U.W]::GetForegroundWindow().ToInt64()`;
const userFg = execFileSync('powershell.exe', ['-NoProfile', '-Command', PS_FG], { encoding: 'utf8' }).trim();
const dir = runDir(`focus-${design}-${browser}-${variant}${protect ? '' : '-control'}${fastpass ? '-fastpass' : ''}`);
const srv = await startServer(dir);
const s = STAGE;
launchBrowser(browser === 'edge' ? EDGE : CHROME, {
  url: `http://127.0.0.1:${srv.port}/call.html?name=call`,
  profileDir: join(dir, 'browser-profiles', browser),
  x: s.x, y: s.y, w: s.w, h: s.h,
});
const BAR = { x: 2000, y: 40, w: 560, h: 220 };
let barTitle;
if (design === 'compose') {
  const exe = join(SPIKE, 'compose', 'target', 'release', 'bc-compose-bar.exe');
  const a = ['--x', BAR.x, '--y', BAR.y, '--w', BAR.w, '--h', BAR.h, '--variant', variant, '--ui', join(SPIKE, 'ui'), '--log', join(dir, 'bar.jsonl')].map(String);
  if (!protect) a.push('--no-protect');
  track(spawn(exe, a, { stdio: 'ignore' }), 'compose');
  barTitle = 'BC-SPIKE compose bar';
} else {
  const fix = design === 'hookpoll' ? 'hookpoll' : design === 'plain' ? 'none' : 'hook';
  const a = ['--variant', variant, '--interactive', '--ctx', 'off', '--fix', fix, '--poll', poll, '--margin', margin, '--x', BAR.x, '--y', BAR.y, '--w', BAR.w, '--h', BAR.h, '--label', `I-${variant}`].map(String);
  if (!protect) a.push('--no-protect');
  launchSpike(a, join(dir, 'bar.jsonl'));
  barTitle = `BC-SPIKE I-${variant}`;
}
await sleep(5000);

const callPt = { target: 'stage', dx: 600, dy: 700 }; // a plain spot on the call page
const interactionSteps = [
  { op: 'find', title: 'BC-SPIKE call window', as: 'stage' },
  { op: 'find', title: barTitle, as: 'bar' },
  { op: 'click', ...callPt },
  { op: 'wait', ms: 600 },
  { op: 'snap', label: 'call focused' },
  { op: 'click', target: 'bar', dx: 291, dy: 28, settle_ms: 400 },
  { op: 'snap', label: 'custom dropdown open' },
  { op: 'drag', target: 'bar', dx: 40, dy: 20, by_x: 300, by_y: 150, ms: 2000, steps: 120 },
  { op: 'snap', label: 'after drag with dropdown open' },
  { op: 'click', target: 'bar', dx: 291, dy: 28, settle_ms: 300 },
  { op: 'click', target: 'bar', dx: 176, dy: 28, settle_ms: 700 },
  { op: 'snap', label: 'native select clicked' },
  { op: 'click', target: 'bar', dx: 176, dy: 28, settle_ms: 300 },
  { op: 'hover', target: 'bar', dx: 381, dy: 28, settle_ms: 1800 },
  { op: 'snap', label: 'tooltip hover' },
  { op: 'click', target: 'bar', dx: 300, dy: 130, button: 'right', settle_ms: 700 },
  { op: 'snap', label: 'right click' },
  { op: 'drag', target: 'bar', dx: 40, dy: 20, by_x: 400, by_y: 200, ms: 3000, steps: 180 },
  { op: 'snap', label: 'after slow drag' },
  { op: 'drag', target: 'bar', dx: 40, dy: 20, by_x: 500, by_y: 250, ms: 300, steps: 30 },
  { op: 'snap', label: 'after fast drag' },
  { op: 'mark', label: 'typing-start' },
  { op: 'click', target: 'bar', dx: 486, dy: 28, settle_ms: 300 },
  { op: 'snap', label: 'typing mode on' },
  { op: 'type', text: 'hello' },
  { op: 'key', vk: 13, settle_ms: 300 },
  { op: 'snap', label: 'after Enter' },
  { op: 'click', target: 'bar', dx: 486, dy: 28, settle_ms: 300 },
  { op: 'type', text: 'x' },
  { op: 'key', vk: 27, settle_ms: 300 },
  { op: 'snap', label: 'after Esc' },
];
// Fast pass: jump in from the call page and click a bar button after `lead` ms.
const leads = [0, 2, 5, 10, 20, 50];
const fastSteps = [
  { op: 'find', title: 'BC-SPIKE call window', as: 'stage' },
  { op: 'find', title: barTitle, as: 'bar' },
  { op: 'click', ...callPt },
  { op: 'wait', ms: 600 },
  ...leads.flatMap((lead) => Array.from({ length: 15 }, () => [
    { op: 'click', target: 'bar', dx: 291, dy: 28, from_target: 'stage', from_dx: 600, from_dy: 700, lead_ms: lead, settle_ms: 150, lead },
    { op: 'click', ...callPt, settle_ms: 150 },
  ]).flat()),
];
const steps = fastpass ? fastSteps : interactionSteps;
const scriptFile = join(dir, 'script.json');
writeFileSync(scriptFile, JSON.stringify({ steps }, null, 2));
const driver = join(SPIKE, 'probe', 'target', 'release', 'bc-stealth-driver.exe');
const r = spawnSync(driver, [scriptFile, '--out', join(dir, 'driver.jsonl'), '--restore', userFg], { encoding: 'utf8', timeout: 300000 });
await sleep(1500);
stopAll();
srv.close();

// ---- Report ---------------------------------------------------------------
const jl = (f) => (existsSync(f) ? readFileSync(f, 'utf8').split('\n').filter(Boolean).map((l) => JSON.parse(l)) : []);
const drv = jl(join(dir, 'driver.jsonl'));
const call = jl(join(dir, 'call.jsonl'));
const bar = jl(join(dir, 'bar.jsonl'));
const typingStart = drv.find((e) => e.ev === 'step' && e.op === 'mark')?.epoch_ms ?? Infinity;
const before = call.filter((e) => e.epoch_ms < typingStart);
const callFocusedAt = drv.find((e) => e.ev === 'snap' && e.label === 'call focused')?.epoch_ms ?? 0;
const nonTyping = before.filter((e) => e.epoch_ms > callFocusedAt);
const snaps = drv.filter((e) => e.ev === 'snap').map((e) => ({
  label: e.label,
  foreground: e.foreground.is_spike ? 'BAR' : e.foreground.title,
  popups: e.windows.filter((w) => w.visible && w.hwnd !== drv.find((d) => d.ev === 'find' && d.as === 'bar')?.hwnd && w.class !== 'Tao Thread Event Target')
    .map((w) => ({ process: w.process, class: w.class, rect: w.rect, affinity: w.affinity, gdi: w.gdi_grab })),
  bar: e.windows.filter((w) => w.title?.startsWith(barTitle)).map((w) => ({ rect: w.rect, affinity: w.affinity, gdi: w.gdi_grab }))[0],
}));
const fast = fastpass ? Object.fromEntries(leads.map((lead) => {
  const st = drv.filter((e) => e.ev === 'step' && e.step?.lead === lead);
  return [`lead ${lead} ms`, { clicks: st.length, barTookForeground: st.filter((e) => e.fg_moved_to_bar).length }];
})) : undefined;
const report = {
  fastPass: fast,
  design, browser, variant, protect, driverExit: r.status, driverErr: r.stderr?.slice(0, 500),
  callEventsBeforeTyping: nonTyping.map((e) => e.ev + (e.state ? ':' + e.state : '')),
  blursBeforeTyping: nonTyping.filter((e) => e.ev === 'blur').length,
  callEventsInTyping: call.filter((e) => e.epoch_ms >= typingStart).map((e) => e.ev + (e.key ? ':' + e.key : '')),
  keysThatReachedCall: call.filter((e) => e.ev === 'key').map((e) => e.key),
  barLog: bar.filter((e) => /typing|drag|page|rtt|heal|mouse-hook|focus/.test(e.ev) || e.msg?.type === 'rtt').map((e) => e.ev === 'page' ? e.msg : e),
  focusSteps: drv.filter((e) => e.ev === 'step' && e.op !== 'wait').map((e) => `${e.op}${e.step.dx !== undefined ? '@' + e.step.dx : ''}${e.step.button ? '(' + e.step.button + ')' : ''}: ${e.fg_moved_to_bar ? 'BAR FOREGROUND' : e.fg_after.title}`),
  snaps,
  restored: drv.find((e) => e.ev === 'end')?.restored_foreground?.title,
};
writeJson(join(dir, 'focus-report.json'), report);
console.log(JSON.stringify(report, null, 1).slice(0, 9000));
console.log('dir', dir);
