import assert from 'node:assert/strict';
import { test } from 'node:test';
import { byDay, dayOf, hourOf, nearDay, scaleOf, ticksOf } from '../src/renderer/days.ts';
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

test('the hours shown hold every clip, and at least four hours', () => {
  assert.deepEqual(scaleOf([clip(at(27, 21, 10))]), { start: 15, length: 4 });
  assert.deepEqual(scaleOf([clip(at(27, 18, 10)), clip(at(28, 1, 5))]), { start: 12, length: 8 });
  assert.deepEqual(scaleOf([clip(at(28, 5, 50))]), { start: 20, length: 4 });
  assert.deepEqual(ticksOf({ start: 0, length: 24 }, 24 * 32), [0, 2, 4, 6, 8, 10, 12, 14, 16, 18, 20, 22, 24]);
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
