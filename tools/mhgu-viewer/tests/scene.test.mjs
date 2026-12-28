import test from 'node:test';
import assert from 'node:assert/strict';
import { endFrame, layerState, parsePreset, sampleScene, span } from '../web/scene.js';
import { Skeleton, identity } from '../web/pose.js';

const camera = { target: [0, 0, 0], yaw: 0, pitch: 0, distance: 20, floor: 0, scale: 8 };

function example() {
  const bones = [{ id: 8, parent: -1, local: identity(), inverse_bind: identity() }];
  const hunter = {
    type: 'model',
    state: { ...layerState('fixture|set.arc|body.mod', 1), pos: [100, 0, 0] },
    models: [{ bones, rig: new Skeleton(bones) }],
    clip: {
      frames: 31,
      tracks: [
        { channel: 1, bone: 8, times: [0, 30], values: [0, 0, 0, 30, 0, 0] },
        { channel: 0, bone: 8, times: [0], values: [0, 0, 1, 0] },
      ],
    },
  };
  const glow = {
    type: 'effect',
    state: { ...layerState('fixture|glow.arc|spark.pel', 2), slot: 1, parent: 1, bone: 8, start: 5 },
    reference: { position: [0, 0, 0], scale: [1, 1, 1], rotation: [0, 0, 0], attachment: 0, orientation: 0 },
    particles: new Map([['spark.mod', { meshes: [{ group: 3 }] }]]),
    effect: {
      fps: 60,
      layers: [
        {
          model: 'spark',
          group: 3,
          start: 0,
          duration: 40,
          keys: [
            {
              frame: 0,
              position: [2, 0, 0],
              rotation: [0, 0, 0],
              scale: [1, 1, 1],
              uv: [0, 0],
              color: [255, 64, 128, 255],
            },
          ],
        },
      ],
    },
  };
  return [hunter, glow];
}

test('live and spawn-only attachments agree on the first frame and seek independently', () => {
  const [hunter, glow] = example();
  const draw = (t) => sampleScene([hunter, glow], t, camera)[1];
  assert.equal(span(glow), 20);
  assert.equal(endFrame([hunter, glow]), 30);
  assert.equal(draw(4), undefined);
  assert.equal(draw(5).matrix[12], 103);
  assert.equal(draw(12).matrix[12], 110);
  assert.equal(draw(25), undefined);
  glow.reference.attachment = 1;
  assert.equal(draw(20).matrix[12], 103);
  assert.equal(hunter.models[0].rig.joint(8)[12], 20);
  assert.equal(draw(6).matrix[12], 103);
  assert.equal(draw(20).group, 3);
  glow.state.hidden = [0];
  assert.equal(draw(12), undefined);
});

test('parent and world orientations retain the selected bone position', () => {
  const [hunter, glow] = example();
  hunter.state.rot[2] = 90;
  const point = () => sampleScene([hunter, glow], 8, camera)[1].matrix.slice(12, 15);
  glow.reference.orientation = 1;
  assert.deepEqual([...point()].map(Math.round), [100, 10, 0]);
  glow.reference.orientation = 2;
  assert.deepEqual([...point()].map(Math.round), [102, 8, 0]);
  hunter.state.visible = false;
  glow.state.tint = '#ff0000';
  glow.state.opacity = 0.75;
  const [only] = sampleScene([hunter, glow], 8, camera);
  assert.deepEqual(only.color, [1, 0, 0, 0.75]);
});

test('a v1 scene preserves stable keys, validates transforms and rejects attachment cycles', () => {
  const preset = {
    version: 1,
    frame: 5,
    layers: example().map((l) => l.state),
    grid: true,
    bones: false,
    wire: false,
    loop: true,
    solo: false,
    ambient: 1,
    camera,
  };
  const parse = () => parsePreset(JSON.stringify(preset));
  assert.deepEqual(parse(), preset);
  preset.layers[1].pos[1] = null;
  assert.throws(parse);
  preset.layers[1].pos[1] = 0;
  preset.layers[0].parent = 2;
  assert.throws(parse);
  preset.layers[0].parent = null;
  preset.layers[1].id = 1;
  assert.throws(parse);
  preset.layers[1].id = 2;
  preset.version = 2;
  assert.throws(parse);
});
