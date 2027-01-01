import assert from 'node:assert/strict';
import { test } from 'node:test';
import { fit } from '../src/main/fit.ts';

const SMALLEST = { width: 1100, height: 640 };
const main = { x: 0, y: 0, width: 1920, height: 1032 };
const second = { x: 1920, y: 0, width: 2560, height: 1392 };
const window = { x: 2000, y: 100, width: 1400, height: 900 };

test('the window comes back where it was', () => {
  assert.deepEqual(fit(window, [main, second], SMALLEST), window);
});

test('a window whose screen is gone starts afresh', () => {
  assert.equal(fit(window, [main], SMALLEST), null);
});

test('a window half out of the screen comes back inside', () => {
  const place = fit({ x: 1000, y: -50, width: 1400, height: 1200 }, [main], SMALLEST);
  assert.deepEqual(place, { x: 520, y: 0, width: 1400, height: 1032 });
});

test('a damaged file is ignored', () => {
  assert.equal(fit({} as never, [main], SMALLEST), null);
});
