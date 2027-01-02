import assert from 'node:assert/strict';
import { test } from 'node:test';
import { cautiousRate, heightsFor, ratesFor, within } from '../src/renderer/reach.ts';

const GB = 1024 ** 3;
/** Windows keeps a little for itself. */
const pc = (ram: number, screenWidth = 3840, screenHeight = 2160, maxFps = 240) => ({
  screenWidth,
  screenHeight,
  maxFps,
  maxBytes: ((ram - 0.2) * GB) / 4,
});

test('the guess is the one of the engine', () => {
  // The same figure as in engine/src/estimate.rs: 50 Mbit/s.
  assert.equal(cautiousRate(1920, 1080, 60) * 300, 1_866_240_000);
});

test('only what fits in memory for two minutes is on offer', () => {
  assert.deepEqual(ratesFor(pc(8), null), [30]);
  assert.deepEqual(ratesFor(pc(8), 1440), [60, 30]);
  assert.deepEqual(ratesFor(pc(8), 1080), [120, 60, 30]);
  assert.deepEqual(ratesFor(pc(16), null), [60, 30]);
  assert.deepEqual(ratesFor(pc(32), null), [120, 60, 30]);
  assert.deepEqual(heightsFor(pc(8)), [null, 1440, 1080, 720]);
  assert.deepEqual(heightsFor(pc(4)), [1440, 1080, 720]);
  // The disk has room for all of it.
  assert.deepEqual(ratesFor(pc(400), null), [120, 60, 30]);
});

test('the screen and the encoder have their say', () => {
  assert.deepEqual(ratesFor(pc(32, 1920, 1080, 75), null), [60, 30]);
  assert.deepEqual(heightsFor(pc(32, 1920, 1080)), [null, 720]);
  // Nothing is known yet.
  assert.deepEqual(heightsFor({ screenWidth: 0, screenHeight: 0, maxFps: 0, maxBytes: 0 }), [null]);
});

test('the rest follows a choice that leaves it no room', () => {
  assert.deepEqual(within(pc(8), { resolution: null, fps: 60 }), { resolution: null, fps: 30 });
  assert.deepEqual(within(pc(32), { resolution: null, fps: 120 }), { resolution: null, fps: 120 });
  assert.deepEqual(within(pc(8), { resolution: 1080, fps: 90 }), { resolution: 1080, fps: 90 });
  // Back from the disk.
  assert.deepEqual(within(pc(4), { resolution: null, fps: 120 }), { resolution: 1440, fps: 30 });
});
