import assert from 'node:assert/strict';
import { test } from 'node:test';

// As the preload script gives it to the page.
Object.assign(globalThis, { window: { rollback: { language: 'fr', locale: 'fr-FR' } } });
const { clock, duration, exact, gigabytes, size } = await import('../src/renderer/format.ts');

test('sizes, lengths and hours', () => {
  assert.equal(clock(new Date(2026, 11, 28, 9, 5).getTime()), '09:05');
  assert.equal(size(696 * 1024 ** 2), '696 Mo');
  assert.equal(size(1.14 * 1024 ** 3), '1,1 Go');
  assert.equal(gigabytes(2048 * 1024 ** 3), '2 To');
  assert.equal(duration(299.6), '5 min');
  assert.equal(duration(44.6), '45 s');
  assert.equal(exact(140), '2 min 20 s');
});
