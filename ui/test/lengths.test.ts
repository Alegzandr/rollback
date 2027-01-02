import assert from 'node:assert/strict';
import { test } from 'node:test';
import { lengthsFor, weight } from '../src/renderer/lengths.ts';

const MB = 1e6;
const maxBytes = 8000 * MB;

test('clips last from 2 to 20 minutes, as long as they fit in memory', () => {
  assert.deepEqual(lengthsFor({ busyRate: 6 * MB, maxBytes }), [120, 180, 300, 480, 600, 900, 1200]);
  assert.deepEqual(lengthsFor({ busyRate: 12 * MB, maxBytes }), [120, 180, 300, 480, 600]);
  assert.deepEqual(lengthsFor({ busyRate: 80 * MB, maxBytes }), [120]);
  // Nothing is known yet.
  assert.equal(lengthsFor({ busyRate: 0, maxBytes: 0 }).at(-1), 1200);
});

test('the weight follows the length, up to the limit', () => {
  assert.equal(weight(300, 6 * MB, { maxBytes }), 1800 * MB);
  assert.equal(weight(1200, 6 * MB, { maxBytes }), 7200 * MB);
  assert.equal(weight(1200, 12 * MB, { maxBytes }), maxBytes);
});
