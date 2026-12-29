import assert from 'node:assert/strict';
import { test } from 'node:test';
import { cutNear, lastOf } from '../src/renderer/recut/cuts.ts';

const cuts = [0, 1, 2, 3, 4, 5];

test('a moment begins at the closest key frame', () => {
  assert.equal(cutNear(cuts, 2.4, 6), 2);
  assert.equal(cutNear(cuts, 2.6, 6), 3);
  assert.equal(cutNear(cuts, -5, 6), 0);
  // Never so close to the end that nothing is left.
  assert.equal(cutNear(cuts, 5.8, 3.5), 3);
});

test('the last seconds begin at a key frame too', () => {
  assert.equal(lastOf(cuts, 5.9, 2), 4);
  assert.equal(lastOf(cuts, 5.9, 60), 0);
});
