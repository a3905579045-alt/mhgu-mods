import test from 'node:test';
import assert from 'node:assert/strict';
import { compose, euler, identity, mul, Skeleton } from '../web/pose.js';

const zero = [0, 0, 0];
const unit = [1, 1, 1];
const neutral = [0, 0, 0, 1];
const translate = (x, y = 0, z = 0) => compose([x, y, z], neutral, unit);
const bone = (id, parent, local, inverse_bind) => ({ id, parent, local, inverse_bind });
const track = (bone, channel, times, values) => ({ bone, channel, times, values });
const point = (m, [x, y, z]) => [0, 1, 2].map((i) => x * m[i] + y * m[4 + i] + z * m[8 + i] + m[12 + i]);

function close(actual, expected, tolerance = 1e-5) {
  assert.equal(actual.length, expected.length);
  expected.forEach((x, i) => {
    assert.ok(Math.abs(actual[i] - x) < tolerance, `component ${i}: ${actual[i]} vs ${x}`);
  });
}

test('column-major TRS and multiplication, including the homogeneous row', () => {
  const a = compose([3, 4, 5], [0, 0, 1, 1], [2, 3, 4]);
  const b = translate(1, 2, 3);
  assert.ok(identity() instanceof Float32Array);
  assert.ok(a instanceof Float32Array);
  assert.ok(mul(a, b) instanceof Float32Array);
  close(point(a, [1, 2, 3]), [-3, 6, 17]);
  close(point(mul(a, b), zero), [-3, 6, 17]);
  close(point(mul(b, a), zero), [4, 6, 8]);
  const perspective = identity();
  perspective[11] = -1;
  perspective[15] = 0;
  close(mul(perspective, b), [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, -1, 1, 2, 3, -3]);
});

test('EFL Euler angles rotate about fixed X, then Y, then Z', () => {
  const [rx, ry, rz] = [0.38, -0.73, 1.1];
  const matrix = compose(zero, euler([rx, ry, rz]), unit);
  const rotate = (x, y, r) => [x * Math.cos(r) - y * Math.sin(r), x * Math.sin(r) + y * Math.cos(r)];
  for (const v of [
    [1, 0, 0],
    [0, 1, 0],
    [0, 0, 1],
  ]) {
    let [x, y, z] = v;
    [y, z] = rotate(y, z, rx);
    [z, x] = rotate(z, x, ry);
    [x, y] = rotate(x, y, rz);
    close(point(matrix, v), [x, y, z]);
  }
});

test('sparse slerp, logical joint lookup and skinning in physical order', () => {
  const rig = new Skeleton([bone(42, -1, translate(1), translate(-1)), bone(7, 0, translate(2), translate(-3))]);
  const { world, skin } = rig;
  assert.equal(skin.length, 32);
  assert.ok(skin instanceof Float32Array);
  assert.equal(rig.joint(7), world[1]);
  assert.equal(rig.joint(1), undefined);
  close(skin, [...identity(), ...identity()]);
  const clip = {
    frames: 13,
    loop_frame: 8,
    tracks: [
      track(42, 1, [0, 1, 9], [1, 0, 0, 2, 0, 0, 6, 0, 0]),
      // Negated endpoint requires the shorter arc. At 1/4, nlerp differs.
      track(42, 0, [0, 12], [...neutral, 0, 0, -Math.sqrt(3) / 2, -0.5]),
      track(99, 1, [0], [99, 99, 99]),
    ],
  };
  rig.pose(clip, 3, false);
  close(point(world[1], zero), [3 + Math.sqrt(3), 1, 0]);
  close(point(skin.subarray(16), [3, 0, 0]), point(world[1], zero));
  close(point(skin, [1, 0, 0]), [3, 0, 0]);
  rig.pose(clip, 1.5, false);
  close(point(world[0], zero), [2.25, 0, 0]);
  rig.pose(clip, 100, false);
  close(point(world[1], zero), [5, Math.sqrt(3), 0]);
  rig.pose(clip, -10, false);
  close(point(world[1], zero), [3, 0, 0]);
  rig.pose(clip, 6);
  rig.pose(null);
  assert.equal(rig.skin, skin);
  assert.equal(rig.world[1], world[1]);
  close(skin, [...identity(), ...identity()]);
});

test('root TRS affects every top-level bone once and can be disabled', () => {
  const rig = new Skeleton([
    bone(0, -1, translate(1), translate(-1)),
    bone(2, 0, translate(0, 1), translate(-1, -1)),
    bone(9, -1, translate(0, 2), translate(0, -2)),
  ]);
  const clip = {
    tracks: [
      track(255, 3, [0], euler([0, 0, Math.PI / 2])),
      track(255, 4, [0, 10], [0, 0, 0, 20, 0, 0]),
      track(255, 5, [0], [2, 3, 4]),
    ],
  };
  rig.pose(clip, 5, true);
  close(point(rig.joint(0), zero), [10, 2, 0]);
  close(point(rig.joint(2), zero), [7, 2, 0]);
  close(point(rig.joint(9), zero), [4, 0, 0]);
  rig.pose(clip, 5, false);
  close(point(rig.joint(2), zero), [1, 1, 0]);
  close(point(rig.joint(9), zero), [0, 2, 0]);
});

test('partial channels preserve the bind basis and reset between clips', () => {
  const z = euler([0, 0, Math.PI / 2]);
  const local = compose([7, 8, 9], z, [2, 3, 4]);
  const rig = new Skeleton([bone(5, -1, Array.from(local), identity())]);
  rig.pose({ tracks: [track(5, 1, [0], [10, 11, 12])] }, 8);
  close(rig.world[0], compose([10, 11, 12], z, [2, 3, 4]));
  rig.pose({ tracks: [track(5, 2, [0, 4], [1, 2, 3, 3, 6, 9])] }, 2);
  close(rig.world[0], compose([7, 8, 9], z, [2, 4, 6]));
  rig.pose({ tracks: [track(5, 0, [0, 1], [...neutral, 0, 0, 0, -1])] }, 0.5);
  close(rig.world[0], compose([7, 8, 9], neutral, [2, 3, 4]));
  rig.pose(null);
  close(rig.world[0], local);
});

test('a partial rig copies matched world matrices and samples its own children', () => {
  const master = new Skeleton([bone(1, -1, translate(2), translate(-2)), bone(8, 0, translate(3), translate(-5))]);
  const part = new Skeleton([
    bone(6, -1, translate(4), translate(-4)),
    bone(8, 0, translate(7), translate(-11)),
    bone(21, 1, translate(2), translate(-13)),
  ]);
  const clip = {
    tracks: [
      track(255, 4, [0], [100, 0, 0]),
      track(8, 0, [0], euler([0, 0, Math.PI / 2])),
      track(21, 1, [0, 2], [1, 0, 0, 5, 0, 0]),
    ],
  };
  master.pose(clip, 1, true);
  part.pose(clip, 1, true, master);
  close(point(part.joint(6), zero), [104, 0, 0]);
  close(part.joint(8), master.joint(8));
  assert.notEqual(part.joint(8), master.joint(8));
  close(point(part.joint(21), zero), [105, 3, 0]);
  close(point(part.skin.subarray(16), [11, 0, 0]), [105, 0, 0]);
  master.pose(null);
  close(point(part.joint(8), zero), [105, 0, 0]);
  part.pose(null, 0, false, master);
  close(point(part.joint(21), zero), [7, 0, 0]);
  part.pose(null);
  close(point(part.joint(21), zero), [13, 0, 0]);
});

test('static models accept clip changes and have no physical joints', () => {
  const rig = new Skeleton([]);
  rig.pose({ tracks: [track(255, 4, [0], unit)] }, 0, true);
  rig.pose(null);
  assert.deepEqual(rig.world, []);
  assert.equal(rig.skin.length, 0);
  assert.equal(rig.joint(0), undefined);
});
