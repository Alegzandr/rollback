// Drives the packaged interface like a player would, checks that it behaves, and measures the
// budgets of docs/interface-budgets.md:
//
//   node scripts/budgets.mjs PROGRAM STANDALONE [REPORT]
//
// PROGRAM is Rollback-UI, STANDALONE the example of the services, REPORT a Markdown file. Needs
// ffmpeg in the PATH, or in ROLLBACK_FFMPEG. ROLLBACK_LONG and ROLLBACK_SHORT replace the generated clips
// by recordings of Rollback, of 120 and 8 seconds. Exits with 1 when the behaviour is wrong or, with
// --strict, when a budget is exceeded: a PC without a graphics card cannot hold them all.

import assert from 'node:assert/strict';
import { execFileSync, spawn } from 'node:child_process';
import { copyFileSync, existsSync, linkSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, utimesSync, writeFileSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { gzipSync } from 'node:zlib';
import { chromium } from 'playwright-core';

const strict = process.argv.includes('--strict');
const [program, standalone, report] = process.argv.slice(2).filter((arg) => !arg.startsWith('--')).map((file) => path.resolve(file));
const windows = process.platform === 'win32';
const ffmpeg = process.env.ROLLBACK_FFMPEG ?? 'ffmpeg';
const PORT = 9333;
const DAYS = 30;

const folder = mkdtempSync(path.join(os.tmpdir(), 'rollback-'));
const clips = path.join(folder, 'clips');
const pipe = windows ? '\\\\.\\pipe\\rollback-budgets' : path.join(folder, 'pipe');
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const median = (values) => values.toSorted((a, b) => a - b)[Math.floor(values.length / 2)];

async function until(what, check, ms = 20_000) {
  for (const end = Date.now() + ms; Date.now() < end; await sleep(20)) {
    const value = await check();
    if (value) return value;
  }
  throw new Error(`${what}: nothing after ${ms / 1000} s`);
}

// --- Clips, as the engine writes them: two audio tracks, a key frame every 2 seconds.

function record(file, seconds, codec) {
  execFileSync(ffmpeg, [
    ...['-v', 'error', '-y', '-f', 'lavfi', '-i', `testsrc2=s=1920x1080:r=60:d=${seconds}`],
    ...['-f', 'lavfi', '-i', `sine=440:r=48000:d=${seconds}`, '-f', 'lavfi', '-i', `sine=880:r=48000:d=${seconds}`],
    ...['-map', '0:v', '-map', '1:a', '-map', '2:a', '-pix_fmt', 'yuv420p', '-g', '120', ...codec, '-c:a', 'aac', file],
  ]);
}

const stamp = (time) => {
  const two = (value) => String(value).padStart(2, '0');
  const date = new Date(time);
  const day = `${date.getFullYear()}-${two(date.getMonth() + 1)}-${two(date.getDate())}`;
  return `${day}_${two(date.getHours())}-${two(date.getMinutes())}-${two(date.getSeconds())}`;
};

function fillFolder() {
  mkdirSync(clips);
  const long = path.join(folder, 'long.mp4');
  const short = path.join(folder, 'short.mp4');
  const { ROLLBACK_LONG, ROLLBACK_SHORT } = process.env;
  if (ROLLBACK_LONG) copyFileSync(ROLLBACK_LONG, long);
  else record(long, 120, ['-c:v', 'libx264', '-preset', 'ultrafast', '-b:v', '20M']);
  if (ROLLBACK_SHORT) copyFileSync(ROLLBACK_SHORT, short);
  else record(short, 8, ['-c:v', 'libx264', '-preset', 'ultrafast']);
  // A file that changed a moment ago may still be written: it would not be read yet.
  const old = new Date(Date.now() - 60_000);
  for (const file of [long, short]) utimesSync(file, old, old);
  const evening = new Date().setHours(20, 0, 0, 0) - 24 * 3_600_000;
  for (let day = 0; day < DAYS; day++) {
    const time = evening - day * 24 * 3_600_000;
    linkSync(short, path.join(clips, `${stamp(time)}_osu!.mp4`));
    linkSync(day === 0 ? long : short, path.join(clips, `${stamp(time + 7_200_000)}_cs2.mp4`));
  }
}

// --- Processes

/** Every process of the interface: how many, their memory in MB and their time on the CPU. */
function usage() {
  if (windows) {
    // Not Get-Counter, whose names follow the language of Windows.
    const script = `$p = @(Get-Process Rollback-UI -ErrorAction SilentlyContinue); $c = @(Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter "Name LIKE 'Rollback-UI%'"); "$($p.Count) $([long]($c | Measure-Object WorkingSetPrivate -Sum).Sum) $([double]($p | Measure-Object CPU -Sum).Sum)"`;
    const text = execFileSync('powershell', ['-NoProfile', '-Command', script], { encoding: 'utf8' });
    const [count, bytes, cpu] = text.trim().split(' ').map((value) => Number(value.replace(',', '.')));
    return { count, memory: bytes / 1024 ** 2, cpu };
  }
  const found = { count: 0, memory: 0, cpu: 0 };
  for (const id of readdirSync('/proc').filter((name) => /^\d+$/.test(name))) {
    try {
      if (!readFileSync(`/proc/${id}/cmdline`, 'utf8').startsWith(program)) continue;
      found.count += 1;
      // Like the private memory of Windows: without the program itself, read from the disk.
      const memory = readFileSync(`/proc/${id}/smaps_rollup`, 'utf8');
      for (const [, kilobytes] of memory.matchAll(/^Pss_(?:Anon|Shmem):\s+(\d+)/gm)) found.memory += Number(kilobytes) / 1024;
      const times = readFileSync(`/proc/${id}/stat`, 'utf8').split(') ')[1].split(' ');
      found.cpu += (Number(times[11]) + Number(times[12])) / 100;
    } catch {
      // It ended in the meantime.
    }
  }
  return found;
}

const env = { ...process.env, ROLLBACK_PIPE: pipe, ROLLBACK_FFMPEG: ffmpeg, ROLLBACK_INTERFACE_DATA: path.join(folder, 'interface') };
let last = null;

/** Opens the interface, and gives its page once `selector` is on the screen. */
async function open(selector) {
  const started = Date.now();
  const child = spawn(program, [`--remote-debugging-port=${PORT}`, '--lang=en', ...(windows ? [] : ['--no-sandbox'])], { env, stdio: 'ignore' });
  last = child;
  const ended = new Promise((resolve) => child.on('exit', resolve));
  const browser = await until('The interface', () => chromium.connectOverCDP(`http://127.0.0.1:${PORT}`).catch(() => null));
  const page = await until('Its page', () => browser.contexts()[0].pages()[0]);
  page.on('pageerror', (error) => problems.push(error.message));
  await page.waitForSelector(selector, { timeout: 20_000 });
  // The window comes once the letters and the pictures are there, after the first paint.
  await page.waitForFunction(() => performance.getEntriesByName('shown').length > 0);
  // Seen by the page itself, on the clock of the system: connecting takes longer than drawing.
  const drawn = await page.evaluate(() => performance.timeOrigin + performance.getEntriesByName('shown')[0].startTime);
  const close = async () => {
    const asked = Date.now();
    await page.evaluate(() => window.close()).catch(() => {});
    await Promise.race([ended, sleep(5000).then(() => Promise.reject(new Error('The interface did not end')))]);
    return Date.now() - asked;
  };
  return { page, close, ended, launch: drawn - started };
}

// --- What is measured

const rows = [];
const problems = [];
const budget = (measure, value, unit, limit) => rows.push({ measure, value, unit, limit, ok: value <= limit });
const services = () => spawn(standalone, [path.join(folder, 'data'), clips, pipe], { env, stdio: ['pipe', 'ignore', 'inherit'] });

async function idle(measure, limit) {
  // Chromium still tidies up for a few seconds after a launch.
  await sleep(6000);
  const before = usage();
  const from = Date.now();
  await sleep(8000);
  const after = usage();
  budget(measure, ((after.cpu - before.cpu) / ((Date.now() - from) / 1000) / os.cpus().length) * 100, '%', limit);
}

async function main() {
  fillFolder();
  const engine = services();
  try {
    await scenario(engine);
  } finally {
    const ended = engine.exitCode === null ? new Promise((resolve) => engine.on('exit', resolve)) : null;
    if (engine.exitCode === null) engine.stdin.end('quit\n');
    else engine.stdin.destroy();
    if (last?.exitCode === null) last.kill();
    // Its files cannot be deleted before.
    await Promise.race([ended, sleep(10_000)]);
  }
}

async function scenario(engine) {
  // The first launch fills the caches, as on any PC after the first day.
  const first = await open('.clip');
  const previewed = () => first.page.evaluate(async () => {
    const { result } = await window.rollback.call('snapshot');
    return result.clips.every((clip) => clip.thumbnail);
  });
  await until('Every preview', previewed, 180_000);
  await first.close();

  const launches = [];
  let app;
  for (let i = 0; i < 3; i++) {
    await app?.close();
    app = await open('.clip');
    launches.push(app.launch);
  }
  budget('Launch to visible gallery', median(launches), 'ms', 1000);
  let { page } = app;
  await idle('CPU, window open and idle', 0.5);
  budget('Total RAM, gallery open', usage().memory, 'MB', 250);

  // A second launch only shows the first one.
  const second = spawn(program, windows ? [] : ['--no-sandbox'], { env, stdio: 'ignore' });
  await Promise.race([new Promise((resolve) => second.on('exit', resolve)), sleep(5000).then(() => assert.fail('Two interfaces run'))]);

  // The first clip, ready to trim: its picture, its handles, its images and its sounds.
  const opening = Date.now();
  await page.locator('.slice.latest .clip-button').click();
  await page.waitForFunction(() => document.querySelector('.recut video')?.readyState >= 2);
  budget('Opening the last clip, ready to trim', Date.now() - opening, 'ms', 1500);
  await sleep(1000);

  const seeks = await page.evaluate(async () => {
    const video = document.querySelector('.recut video');
    const times = [];
    for (let i = 0; i < 20; i++) {
      const from = performance.now();
      video.currentTime = (i * 37.37) % 119;
      await new Promise((resolve) => video.requestVideoFrameCallback(resolve));
      times.push(performance.now() - from);
    }
    return times;
  });
  budget('Frame shown after seeking in the video', median(seeks), 'ms', 100);

  const strip = await page.locator('.editor canvas').first().boundingBox();
  const y = strip.y + strip.height / 2;
  // The handle of the start, 30 seconds before the end.
  const x = strip.x + strip.width * (1 - Math.log(1 + 30 / 8) / Math.log(1 + 120 / 8));
  await page.evaluate(() => {
    window.gaps = [];
    let before = 0;
    const next = (now) => {
      if (before) window.gaps.push(now - before);
      before = now;
      window.watch = requestAnimationFrame(next);
    };
    window.watch = requestAnimationFrame(next);
  });
  await page.mouse.move(x + 4, y);
  await page.mouse.down();
  for (let i = 1; i <= 80; i++) await page.mouse.move(x + 4 + i * 2, y);
  await page.mouse.up();
  const gaps = await page.evaluate(() => (cancelAnimationFrame(window.watch), window.gaps));
  const refresh = median(gaps);
  budget('Dragging a handle: images that came late', (gaps.filter((gap) => gap > refresh * 1.5).length / gaps.length) * 100, '%', 5);
  const selected = await page.locator('.recut .key-figure').first().innerText();
  assert.notEqual(selected, '30.0 s', 'The handle did not move');

  // Both sounds, together.
  await page.keyboard.press(' ');
  await sleep(1500);
  const heard = [];
  for (let i = 0; i < 10; i++) {
    heard.push(await page.evaluate(() => {
      const [video, sound] = [document.querySelector('.recut video'), document.querySelector('audio')];
      return Math.abs(video.currentTime - sound.currentTime) * 1000;
    }));
    await sleep(200);
  }
  budget('Gap between the two sounds', median(heard), 'ms', 40);
  budget('Total RAM, re-cut in progress', usage().memory, 'MB', 450);
  await page.keyboard.press(' ');

  const ending = await app.close();
  budget('Closing the window, until its last process ends', ending, 'ms', 1000);
  await sleep(500);
  budget('Processes, window closed', usage().count, '', 0);

  // The same screen comes back, with the same selection.
  app = await open('.recut video');
  page = app.page;
  assert.equal(await page.locator('.recut .key-figure').first().innerText(), selected);

  // The moment replaces the recording, which is still open in the page a moment before.
  const recording = path.join(clips, readdirSync(clips).filter((name) => name.endsWith('_cs2.mp4')).toSorted().at(-1));
  const whole = statSync(recording).size;
  const asked = Date.now();
  // The interface speaks the language of Windows.
  const french = (await page.evaluate(() => window.rollback.language)) === 'fr';
  await page.getByRole('button', { name: french ? 'Garder ce moment' : 'Keep this moment' }).click();
  await page.getByText(french ? 'Moment gardé' : 'Moment kept').waitFor({ timeout: 20_000 });
  budget('Keeping a moment', Date.now() - asked, 'ms', 2000);
  assert.ok(statSync(recording).size < whole / 2, 'The recording was not replaced');

  // Ready to post, next to the clips, with a single sound.
  await page.getByRole('button', { name: french ? 'Exporter pour les réseaux' : 'Export for socials' }).first().click();
  await page.getByRole('button', { name: /^Discord/ }).click();
  await page.getByText(french ? 'Prêt pour Discord' : 'Ready for Discord').waitFor({ timeout: 120_000 });
  const exported = readdirSync(path.join(clips, 'Exports'));
  assert.equal(exported.length, 1);
  assert.ok(exported[0].endsWith('_discord.mp4') && statSync(path.join(clips, 'Exports', exported[0])).size < 20_000_000);

  // A game starts during an export: the window ends, the export does not, and the window says so later.
  await page.locator('.slice.latest .clip-button').click();
  await page.getByRole('button', { name: french ? 'Exporter pour les réseaux' : 'Export for socials' }).first().click();
  await page.getByRole('button', { name: /^TikTok/ }).click();
  await page.locator('.notice.progress').waitFor();
  engine.stdin.write('leave\n');
  await Promise.race([app.ended, sleep(5000).then(() => assert.fail('The window stayed during the game'))]);
  const finished = () => readdirSync(path.join(clips, 'Exports')).some((name) => name.endsWith('_vertical.mp4'));
  assert.ok(!finished(), 'The export ended too early to tell anything');
  await until('The export without the window', finished, 120_000);
  await sleep(500);
  app = await open('.notice');
  page = app.page;
  await page.getByText(french ? 'Prêt pour TikTok' : 'Ready for TikTok').waitFor({ timeout: 5000 });
  await page.keyboard.press('Escape');

  // The clip that was just saved is there without asking.
  const fresh = path.join(clips, `${stamp(Date.now())}_osu!.mp4`);
  linkSync(path.join(folder, 'short.mp4'), fresh);
  engine.stdin.write(`save ${fresh}\n`);
  await page.locator('.top-bar nav', { hasText: String(2 * DAYS + 1) }).waitFor({ timeout: 5000 });

  // Deleted from the keyboard, brought back, then deleted for real once the window is closed.
  const counted = (count) => page.locator('.top-bar .count').filter({ hasText: new RegExp(`^${count}$`) }).first().waitFor({ timeout: 5000 });
  await page.locator('.slice.latest').hover();
  await page.keyboard.press('Delete');
  await counted(2 * DAYS);
  await page.keyboard.press('Control+z');
  await counted(2 * DAYS + 1);
  await page.locator('.slice.latest').hover();
  await page.keyboard.press('Delete');
  await counted(2 * DAYS);
  assert.ok(existsSync(fresh), 'The clip left while it could still come back');

  // Deleted from the Explorer: a file, seen without touching the window.
  const gone = readdirSync(clips).filter((name) => name.endsWith('_osu!.mp4')).sort()[0];
  rmSync(path.join(clips, gone));
  await page.evaluate(() => window.dispatchEvent(new Event('focus')));
  await counted(2 * DAYS - 1);

  if (windows) await minimize(app);
  else await app.close();
  await until('The deleted clip in the recycle bin', () => !existsSync(fresh) && existsSync(path.join(folder, 'data', 'bin', path.basename(fresh))));

  // The whole folder, with the window left alone: nothing stays behind.
  app = await open('.clip');
  rmSync(clips, { recursive: true });
  await app.page.locator('.clip').first().waitFor({ state: 'detached', timeout: 20_000 });
  assert.equal(await app.page.locator('.missing').count(), 0, 'A clip stays without its file');
  await app.close();

  // Rollback quits: the window goes with it, and does not start it again.
  app = await open('.top-bar');
  engine.stdin.write('quit\n');
  await Promise.race([app.ended, sleep(5000).then(() => assert.fail('The window stayed without Rollback'))]);
  await until('The end after quitting', () => usage().count === 0, 5000);
}

/** Minimizing ends everything too. */
async function minimize() {
  const script = `Add-Type -Name W -Namespace N -MemberDefinition '[DllImport("user32.dll")] public static extern bool ShowWindowAsync(System.IntPtr h, int c);'; Get-Process Rollback-UI | Where-Object MainWindowHandle -ne 0 | ForEach-Object { [N.W]::ShowWindowAsync($_.MainWindowHandle, 6) }`;
  execFileSync('powershell', ['-NoProfile', '-Command', script]);
  await until('The end after minimizing', () => usage().count === 0, 10_000);
}

function weight() {
  const page = path.join(path.dirname(fileURLToPath(import.meta.url)), '..', 'dist', 'page');
  const scripts = [...readFileSync(path.join(page, 'index.html'), 'utf8').matchAll(/(?:src|href)="\.\/(assets\/[^"]+\.js)"/g)];
  const bytes = scripts.reduce((sum, [, file]) => sum + gzipSync(readFileSync(path.join(page, file))).length, 0);
  budget('JavaScript loaded at startup, compressed', bytes / 1024, 'KB', 200);
}

let failure = null;
try {
  weight();
  await main();
  assert.deepEqual(problems, [], 'Errors in the page');
} catch (error) {
  failure = error;
}
const number = (value) => (value >= 10 || Number.isInteger(value) ? Math.round(value) : value.toFixed(1));
const table = [
  '| Measure | Result | Budget | |',
  '|---|---|---|---|',
  ...rows.map(({ measure, value, unit, limit, ok }) => `| ${measure} | ${number(value)} ${unit} | ${limit} ${unit} | ${ok ? 'Held' : '**Exceeded**'} |`),
].join('\n');
console.log(table);
if (report) {
  writeFileSync(report, `# Interface budgets\n\nWritten by \`ui/scripts/budgets.mjs\` on ${os.version()}, ${os.cpus()[0].model.trim()}, ${os.cpus().length} threads.\n\n${table}\n`);
}
await sleep(500);
rmSync(folder, { recursive: true, force: true, maxRetries: 5 });
if (failure) console.error(failure);
process.exit(failure || (strict && rows.some((row) => !row.ok)) ? 1 : 0);
