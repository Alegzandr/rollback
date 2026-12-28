import assert from 'node:assert/strict';
import { test } from 'node:test';
import { byDay, dayOf, hourOf, nearDay, placesOf, positionOf, scaleOf, ticksOf } from '../src/renderer/days.ts';
import { shortcutOf } from '../src/renderer/keys.ts';
import { Curve, ticksFor } from '../src/renderer/recut/curve.ts';
import { defaultFrame, makeFrame, moveFrame, pullFrame, VERTICAL } from '../src/renderer/recut/frame.ts';
import type { Clip } from '../src/shared/types.ts';

const at = (day: number, hour: number, minute = 0) => new Date(2026, 11, day, hour, minute).getTime();
const clip = (takenAt: number) => ({ id: takenAt, takenAt }) as Clip;
const near = (a: number, b: number) => assert.ok(Math.abs(a - b) < 1e-9, `${a} is not ${b}`);

test('an evening that ends after midnight stays on one day', () => {
  const clips = [at(28, 7), at(28, 2, 30), at(27, 23), at(27, 6), at(27, 5, 59)].map(clip);
  assert.deepEqual(byDay(clips).map((day) => [day.time, day.clips.length]), [
    [at(28, 0), 1],
    [at(27, 0), 3],
    [at(26, 0), 1],
  ]);
  assert.equal(hourOf(at(28, 2, 30)), 20.5);
});

test('today and yesterday follow the same day', () => {
  const now = at(28, 3);
  assert.equal(nearDay(dayOf(at(27, 22)), now), 'today');
  assert.equal(nearDay(dayOf(at(26, 22)), now), 'yesterday');
  assert.equal(nearDay(dayOf(at(25, 22)), now), null);
  // The night the clocks change is an hour longer or shorter.
  for (const month of [2, 9]) {
    for (let day = 24; day <= 31; day++) {
      const noon = new Date(2026, month, day, 12).getTime();
      const before = new Date(2026, month, day - 1, 12).getTime();
      assert.equal(nearDay(dayOf(before), noon), 'yesterday');
    }
  }
});

test('the hours shown hold every clip, and give more room to the busy ones', () => {
  const scale = (...times: number[]) => scaleOf(byDay(times.map(clip)));
  assert.deepEqual(scale(at(27, 21, 10)), { start: 15, edges: [0, 1 / 2, 2 / 3, 5 / 6, 1] });
  assert.equal(scale(at(28, 5, 50)).start, 20);
  const evening = scale(at(28, 1, 5), at(27, 18, 10));
  assert.deepEqual([evening.start, evening.edges.length], [12, 9]);
  near(positionOf(evening, 12), 0);
  near(positionOf(evening, 20), 1);
  assert.ok(positionOf(evening, 13) > 0.2);
  assert.deepEqual(ticksOf(evening, 1200), [12, 13, 14, 15, 16, 17, 18, 19, 20]);
  assert.deepEqual(ticksOf(evening, 12 * 30), [12, 13, 16, 19, 20]);
});

test('clips stay near their hour, never overlap, and get narrower when they are many', () => {
  assert.deepEqual(placesOf([0, 300], 1000, 200, 4), [
    { left: 0, width: 200 },
    { left: 300, width: 200 },
  ]);
  const crowded = placesOf([790, 795, 800], 1000, 200, 4);
  assert.deepEqual(crowded.map((place) => place.left), [392, 596, 800]);
  const many = placesOf(new Array(20).fill(500), 1000, 200, 4);
  assert.ok(many[0]!.left >= 0 && many.at(-1)!.left + many.at(-1)!.width <= 1000);
});

test('the timeline gives more room to the end, and reads both ways', () => {
  const curve = new Curve(300, 8);
  near(curve.position(0), 0);
  near(curve.position(300), 1);
  for (const time of [0, 12.3, 150, 270, 299.9]) near(curve.time(curve.position(time)), time);
  assert.ok(1 - curve.position(270) > 0.4);
  const ticks = ticksFor(300, curve, 0.05);
  assert.deepEqual([ticks[0]!.before, ticks.at(-1)!.before], [300, 0]);
  for (let i = 1; i < ticks.length; i++) assert.ok(ticks[i]!.position - ticks[i - 1]!.position >= 0.05);
});

test('the vertical frame stays inside the picture and keeps its shape', () => {
  const wide = 16 / 9;
  const frame = defaultFrame(wide);
  near((frame.width * wide) / frame.height, VERTICAL);
  near(frame.x + frame.width / 2, 0.5);
  near(moveFrame(frame, 5, 5, wide).x + frame.width, 1);
  const small = makeFrame(0.2, 0, 0, wide);
  near((small.width * wide) / small.height, VERTICAL);
  assert.deepEqual([small.x, small.y], [0, 0]);
  const pulled = pullFrame(frame, 'left', -0.1, wide);
  near(pulled.x + pulled.width, frame.x + frame.width);
  assert.equal(pulled.height, 1);
  assert.ok(pullFrame(frame, 'right', -9, wide).width > 0.1);
});

test('a key press gives the name the engine reads', () => {
  const press = { key: 'F8', code: 'F8', ctrlKey: false, altKey: false, shiftKey: false, metaKey: false };
  assert.equal(shortcutOf(press), 'F8');
  assert.equal(shortcutOf({ ...press, key: 'a', code: 'KeyQ', ctrlKey: true, shiftKey: true }), 'Ctrl+Shift+A');
  assert.equal(shortcutOf({ ...press, key: '&', code: 'Digit1', altKey: true }), 'Alt+1');
  assert.equal(shortcutOf({ ...press, key: '4', code: 'Numpad4' }), 'Num4');
  assert.equal(shortcutOf({ ...press, key: 'Control', code: 'ControlLeft', ctrlKey: true }), null);
});
