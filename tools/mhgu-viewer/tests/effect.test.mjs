import test from 'node:test';
import assert from 'node:assert/strict';
import { duration, sample } from '../web/effect.js';

function layer(options = {}) {
  return {
    model: 'effect\\example',
    group: 3,
    start: 2,
    duration: 10,
    keys: [
      {
        frame: 0,
        position: [1, 2, 3],
        rotation: [0, 0, 0],
        scale: [0, 1, 2],
        color: [255, 0, 80, 255],
        uv: [0, 0],
      },
      {
        frame: 8,
        position: [9, 6, -5],
        rotation: [0, 1, 4 * Math.PI],
        scale: [2, 3, 4],
        color: [0, 255, 80, 0],
        uv: [0.5, -1],
      },
    ],
    ...options,
  };
}

test('local frames, interpolation and normalized colors leave the source untouched', () => {
  const source = layer();
  const effect = { fps: 30, layers: [source] };
  const before = structuredClone(effect);
  assert.equal(duration(effect), 12 / 30);
  assert.deepEqual(sample(effect, 1 / 30), []);
  assert.deepEqual(sample(effect, 2 / 30)[0].position, [1, 2, 3]);
  const [draw] = sample(effect, 6 / 30);
  assert.equal(draw.layer, source);
  assert.deepEqual(draw, {
    layer: source,
    group: 3,
    position: [5, 4, -1],
    rotation: [0, 0.5, 2 * Math.PI],
    scale: [1, 2, 3],
    color: [0.5, 0.5, 80 / 255, 0.5],
    uv: [0.25, -0.5],
  });
  draw.position[0] = 123;
  assert.deepEqual(sample(effect, 11 / 30)[0].position, [9, 6, -5]);
  assert.deepEqual(sample(effect, 12 / 30), []);
  assert.deepEqual(effect, before);
});

test('stepped atlas coordinates hold independently from scrolling UVs', () => {
  const effect = { fps: 60, layers: [layer({ uv_step: [true, false] })] };
  assert.deepEqual(sample(effect, 9.5 / 60)[0].uv, [0, -0.9375]);
  assert.deepEqual(sample(effect, 10 / 60)[0].uv, [0.5, -1]);
});

test('overlapping finite bursts expire independently and respect pool capacity', () => {
  const l = layer({ repeats: 3, interval: 4, count: 2 });
  const effect = { fps: 60, layers: [l] };
  const positions = (frame) => sample(effect, frame / 60).map((d) => d.position[0]);
  assert.equal(duration(effect), 20 / 60);
  assert.deepEqual(positions(10), [9, 9, 5, 5, 1, 1]);
  assert.deepEqual(positions(12), [7, 7, 3, 3]);
  assert.deepEqual(positions(18), [9, 9]);
  assert.deepEqual(positions(20), []);
  l.capacity = 3;
  assert.deepEqual(positions(10), [5, 1, 1]);
  l.interval = 20;
  assert.deepEqual(positions(19), []);
  assert.deepEqual(positions(22), [1, 1]);
});

test('continuous bursts remain deterministic after large seeks and backward scrubbing', () => {
  const l = layer({ repeats: 0, interval: 7, count: 6, group_range: 4, spread: [1, 2, 0] });
  const effect = { fps: 60, layers: [l] };
  assert.equal(duration(effect), 5 + 2 / 60);
  const late = sample(effect, (7 * 1000000 + 4) / 60);
  assert.equal(late.length, 12);
  for (const d of late) {
    assert.equal(d.layer, l);
    assert.ok(Number.isInteger(d.group) && d.group >= 3 && d.group <= 7);
  }
  const early = sample(effect, 3 / 60);
  assert.equal(early.length, 6);
  assert.ok(early.every((d) => Math.abs(d.position[0] - 2) <= 1 && d.position[2] === 2));
  assert.ok(new Set(early.map((d) => d.group)).size > 1);
  const next = sample(effect, 4 / 60);
  for (const [i, d] of early.entries()) {
    assert.equal(d.group, next[i].group);
    assert.ok(Math.abs(next[i].position[0] - d.position[0] - 1) < 1e-8);
  }
  assert.deepEqual(sample(effect, (7 * 1000000 + 4) / 60), late);
  assert.deepEqual(sample(effect, 3 / 60), early);
});

test('large bursts stay bounded across layers, invalid and empty layers are ignored', () => {
  const burst = layer({ count: 400, repeats: 65535, interval: 1 });
  const effect = { fps: 60, layers: [layer({ keys: [] }), burst, burst] };
  assert.equal(sample(effect, 2 / 60).length, 512);
  assert.equal(sample(effect, 3 / 60).length, 512);
  assert.deepEqual(sample(effect, Infinity), []);
  assert.deepEqual(sample(effect, -1), []);
  const empty = { layers: [layer({ keys: [] }), layer({ duration: NaN }), layer({ count: 0 })] };
  assert.equal(duration(empty), 0);
  assert.deepEqual(sample(empty, 0.1), []);
});

test('GU draws ages 1 through lifetime, including a single-frame particle', () => {
  const one = layer({ duration: 1, first_age: 1, repeats: 2, interval: 2 });
  const effect = { fps: 60, layers: [one] };
  assert.deepEqual(sample(effect, 2 / 60)[0].position, [2, 2.5, 2]);
  assert.deepEqual(sample(effect, 2.5 / 60)[0].position, [2, 2.5, 2]);
  assert.deepEqual(sample(effect, 3 / 60), []);
  assert.deepEqual(sample(effect, 4 / 60)[0].position, [2, 2.5, 2]);
  assert.deepEqual(sample(effect, 5 / 60), []);
});

test('long auras wrap each curve independently without resetting global rotation', () => {
  const l = layer({ start: 0, duration: 65535, periods: { scale: 4, color: 6, uv: [4, 0] } });
  const source = l.keys[0];
  l.keys = [0, 1, 2, 3, 4, 5, 6, 65535].map((frame) => ({
    ...source,
    frame,
    rotation: [0, frame / 1000, 0],
    scale: [frame % 4, 1, 1],
    color: [255, 255, 255, (frame % 6) * 40],
    uv: [frame % 4, frame],
  }));
  const effect = { fps: 60, layers: [l] };
  assert.equal(duration(effect), 65535 / 60);
  const [draw] = sample(effect, 50002.5 / 60);
  assert.deepEqual(draw.scale, [2.5, 1, 1]);
  assert.equal(draw.color[3], 180 / 255);
  assert.ok(Math.abs(draw.rotation[1] - 50.0025) < 1e-8);
  assert.deepEqual(draw.uv, [2.5, 50002.5]);
});

function sprite(options = {}) {
  return layer({
    model: '',
    texture: 'effect\\atlas',
    start: 0,
    group: 0,
    atlas: {
      frames: [0, 0, 0.25, 0.5, 0.25, 0, 0.25, 0.5, 0, 0.5, 0.25, 0.5],
      flags: 3,
      first: 0,
      span: 0,
      speed: 0.5,
      ...options,
    },
  });
}

test('EAN samples the actual rectangle, holds single tiles, loops and reverses', () => {
  const l = sprite();
  const effect = { fps: 30, layers: [l] };
  const draw = (frame) => sample(effect, frame / 30)[0];
  assert.deepEqual(draw(0).uvScale, [0.25, 0.5]);
  assert.deepEqual(draw(0.9).uv, [0, 0]);
  assert.deepEqual(draw(1).uv, [0.25, 0]);
  assert.deepEqual(draw(4).uv, [0, 0.5]);
  assert.deepEqual(draw(5).uv, [0, 0]);
  l.atlas.flags = 7;
  assert.deepEqual(draw(2).uv, [0, 0.5]);
  l.atlas.flags = 0x2001;
  assert.deepEqual(draw(1.9).uv, [0, 0]);
  assert.deepEqual(draw(8).uv, [0, 0.5]);
  l.atlas.flags = 9;
  assert.equal(draw(6), undefined);
  l.atlas.flags = 0x300;
  l.atlas.first = 1;
  assert.deepEqual(draw(6).uv, [0.5, 0.5]);
  assert.deepEqual(draw(6).uvScale, [-0.25, -0.5]);
});

test('EAN per-birth choices are stable, including changes of playback direction', () => {
  const l = sprite({ flags: 0xc13, span: 2, speed: 1 });
  Object.assign(l, { first_age: 1, repeats: 0, interval: 6, count: 12 });
  const effect = { fps: 60, layers: [l] };
  const early = sample(effect, 0);
  const late = sample(effect, 603 / 60);
  assert.equal(early.length, 12);
  assert.equal(late.length, 24);
  assert.ok(early.every((d) => d.layer === l));
  assert.ok(new Set(early.map((d) => d.uvScale.join())).size > 1);
  assert.deepEqual(
    sample(effect, 1 / 60).map((d) => d.uvScale),
    early.map((d) => d.uvScale),
  );
  assert.deepEqual(sample(effect, 603 / 60), late);
  assert.deepEqual(sample(effect, 0), early);
});

test('EAN index and rate tracks support seeking, missing external data draws nothing', () => {
  const l = sprite({ flags: 0x8001, track: [2, 1, 0, 2], first: 1 });
  const effect = { fps: 60, layers: [l] };
  assert.deepEqual(sample(effect, 3 / 60)[0].uv, [0, 0.5]);
  assert.deepEqual(sample(effect, 2 / 60)[0].uv, [0, 0]);
  l.atlas.flags = 1;
  l.atlas.track = [0, 0.25, 0.75, 1.25];
  assert.deepEqual(sample(effect, 2 / 60)[0].uv, [0, 0.5]);
  assert.deepEqual(sample(effect, 1 / 60)[0].uv, [0.25, 0]);
  l.atlas.frames = [];
  assert.equal(duration(effect), 0);
  assert.deepEqual(sample(effect, 0), []);
});
