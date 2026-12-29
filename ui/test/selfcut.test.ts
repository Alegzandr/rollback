import assert from 'node:assert/strict';
import { existsSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { request } from 'node:http';
import os from 'node:os';
import path from 'node:path';
import { after, test } from 'node:test';
import { offer } from '../src/main/selfcut.ts';

const SITE = 'https://selfcut.example/app/';
const ORIGIN = 'https://selfcut.example';
const folder = mkdtempSync(path.join(os.tmpdir(), 'rollback-selfcut-'));
after(() => rmSync(folder, { recursive: true }));

function clip(): string {
  const file = path.join(folder, 'copy.mp4');
  writeFileSync(file, 'a clip');
  return file;
}

function ask(link: string, changes: { headers?: object; method?: string; path?: string } = {}) {
  const [, port, ticket] = /#receive=(\d+)\.([\w-]{43})$/.exec(link)!;
  const headers = { Origin: ORIGIN, Authorization: `Bearer ${ticket}`, ...changes.headers };
  const options = { host: '127.0.0.1', port, path: changes.path ?? '/v1/clip', method: changes.method, headers };
  return new Promise<{ status: number; body: string; headers: NodeJS.Dict<string | string[]> }>((resolve, reject) => {
    const sent = request(options, async (answer) => {
      let body = '';
      for await (const part of answer) body += part;
      resolve({ status: answer.statusCode!, body, headers: answer.headers });
    });
    sent.on('error', reject);
    sent.end();
  });
}

test('SelfCut gets the clip once, then the door is shut', async () => {
  const file = clip();
  const handover = await offer(file, 'été 100%.mp4', SITE);
  assert.ok(handover.link.startsWith(`${SITE}#receive=4782`));
  const before = await ask(handover.link, { method: 'OPTIONS', headers: { Authorization: '' } });
  assert.deepEqual([before.status, before.headers['access-control-allow-origin']], [204, ORIGIN]);
  const { status, body, headers } = await ask(handover.link);
  assert.deepEqual([status, body, headers['content-length']], [200, 'a clip', '6']);
  assert.equal(decodeURIComponent(headers['x-file-name'] as string), 'été 100%.mp4');
  await handover.over;
  assert.ok(!existsSync(file));
  await assert.rejects(ask(handover.link));
});

test('nobody else gets it', async () => {
  const handover = await offer(clip(), 'clip.mp4', SITE);
  const status = async (changes: Parameters<typeof ask>[1]) => (await ask(handover.link, changes)).status;
  assert.equal(await status({ headers: { Origin: 'https://other.example' } }), 403);
  assert.equal(await status({ headers: { Host: 'other.example' } }), 403);
  assert.equal(await status({ headers: { Authorization: 'Bearer no' } }), 401);
  assert.equal(await status({ path: '/' }), 404);
  assert.equal(await status({ method: 'POST' }), 405);
  // Another one can wait at the same time, on its own port.
  const second = await offer(clip(), 'clip.mp4', SITE);
  assert.notEqual(second.link.split('.').at(-2), handover.link.split('.').at(-2));
  second.close();
  handover.close();
  await Promise.all([second.over, handover.over]);
});

test('a link that nobody opened expires', async () => {
  const handover = await offer(clip(), 'clip.mp4', SITE, 20);
  await handover.over;
  await assert.rejects(ask(handover.link));
});
