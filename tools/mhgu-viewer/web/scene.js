import { compose, euler, identity, mul, Skeleton } from './pose.js';
import { duration, sample } from './effect.js';

export const FPS = 30;
export const file = (key) => key.split('|').at(-1).split('/').at(-1);
const extension = (key) => key.split('.').at(-1);
const radians = (v) => (v * Math.PI) / 180;
const unit = [1, 1, 1];
const zero = [0, 0, 0];

export function dataUrl(key, slot) {
  const params = new URLSearchParams({ key });
  if (slot != null) params.set('slot', slot);
  return `/api/data?${params}`;
}

export async function request(url, options) {
  const response = await fetch(url, options);
  if (!response.ok) throw Error(await response.text());
  return response.json();
}

const data = (key, slot) => request(dataUrl(key, slot));

export function transform() {
  return { pos: [0, 0, 0], rot: [0, 0, 0], scale: [1, 1, 1], tint: '#ffffff', opacity: 1 };
}

export function layerState(key, id) {
  return {
    id,
    key,
    visible: true,
    parent: null,
    bone: null,
    start: 0,
    motion: null,
    slot: null,
    root: false,
    set: false,
    auxiliary: false,
    hidden: [],
    ...transform(),
  };
}

function assert(ok) {
  if (!ok) throw Error('预设格式或数值无效');
}
const number = (v, min = -1e7, max = 1e7) => Number.isFinite(v) && v >= min && v <= max;
const vec = (a) => Array.isArray(a) && a.length === 3 && a.every((n) => number(n));
const integer = (n) => Number.isSafeInteger(n) && n >= 0;

// Only keys in the server's read-only catalog are addressable. Never use a
// URL, path, script or HTML from a scene file.
export function parsePreset(text) {
  const o = JSON.parse(text);
  assert(o?.version === 1 && Array.isArray(o.layers) && o.layers.length <= 64);
  assert(o.title === undefined || (typeof o.title === 'string' && o.title.length <= 120));
  if (o.cues !== undefined) {
    assert(Array.isArray(o.cues) && o.cues.length <= 32);
    let previous = -1;
    for (const cue of o.cues) {
      assert(Array.isArray(cue) && cue.length === 2 && integer(cue[0]) && cue[0] <= 1e6);
      assert(cue[0] > previous && typeof cue[1] === 'string' && cue[1].length <= 32);
      previous = cue[0];
    }
  }
  const models = new Set(),
    ids = new Set();
  for (const l of o.layers) {
    assert(l && integer(l.id) && !ids.has(l.id) && typeof l.key === 'string' && l.key.length < 2048);
    assert(l.label === undefined || (typeof l.label === 'string' && l.label.length <= 120));
    const type = extension(l.key);
    assert(['mod', 'pel', 'efl'].includes(type));
    assert(l.parent === null || models.has(l.parent));
    assert(l.bone === null || (integer(l.bone) && l.bone <= 65535));
    assert(l.motion === null || (type === 'mod' && typeof l.motion === 'string' && extension(l.motion) === 'lmt'));
    assert(l.slot === null || integer(l.slot));
    assert(l.frames === undefined || (type === 'mod' && integer(l.frames) && l.frames > 0 && l.frames <= 1e6));
    assert([l.visible, l.root, l.set, l.auxiliary].every((v) => typeof v === 'boolean'));
    assert(vec(l.pos) && vec(l.rot) && vec(l.scale) && integer(l.start) && l.start <= 1e6);
    assert(number(l.opacity, 0, 1) && typeof l.tint === 'string' && /^#[0-9a-f]{6}$/i.test(l.tint));
    assert(Array.isArray(l.hidden) && l.hidden.every(integer));
    if (type === 'mod') models.add(l.id);
    ids.add(l.id);
  }
  assert(number(o.frame, 0, 1e9) && number(o.ambient, 0, 3));
  const c = o.camera;
  assert(c && vec(c.target) && number(c.yaw) && number(c.pitch) && number(c.floor));
  assert(number(c.distance, 0.000001, 1e9) && number(c.scale, 0.000001, 1e9));
  assert([o.grid, o.bones, o.wire, o.loop].every((v) => typeof v === 'boolean'));
  assert(typeof o.solo === 'boolean');
  return o;
}

async function upload(renderer, response, warnings) {
  const { model, materials } = response;
  warnings.push(...model.warnings);
  const images = new Map();
  const keys = new Set(
    Object.values(materials)
      .map((m) => m.texture?.key)
      .filter(Boolean),
  );
  await Promise.all(
    [...keys].map(async (key) => {
      try {
        const response = await fetch(dataUrl(key));
        if (!response.ok) throw Error(await response.text());
        // Some solid GU textures carry unrelated masks in alpha. Browser
        // premultiplication would erase the RGB where that mask is zero.
        const img = await createImageBitmap(await response.blob(), {
          premultiplyAlpha: 'none',
          colorSpaceConversion: 'none',
        });
        images.set(key, img);
      } catch {
        warnings.push(`无法解码贴图 ${file(key)}`);
      }
    }),
  );
  try {
    return renderer.upload(response, images);
  } finally {
    for (const image of images.values()) image.close();
  }
}

export async function bindMotion(layer, key, slot) {
  const state = layer.state;
  let slots = [],
    clip = null;
  if (key) {
    slots = key === state.motion && layer.slots?.length ? layer.slots : await data(key);
    if (!slots.length) throw Error('此动作文件没有非空动作槽');
    slot ??= slots[0].slot;
    clip = await data(key, slot);
    const rig = layer.models[0].rig;
    if (!clip.tracks.some((t) => t.bone !== 255 && rig.joint(t.bone))) {
      clip.warnings.push('动作与当前模型没有匹配的逻辑骨骼');
    }
  }
  if (key !== state.motion || slot !== state.slot) delete state.frames;
  layer.clip = clip;
  layer.slots = slots;
  state.motion = key;
  state.slot = slot ?? null;
}

async function loadModel(renderer, layer, auto) {
  const { state, models, warnings } = layer;
  const base = await data(state.key);
  layer.label = base.label?.split(' / ')[0];
  layer.parts = base.parts;
  layer.motions = base.motions;
  let parts = [{ key: state.key }];
  if (state.set && base.parts.length) {
    parts = base.parts
      .slice()
      .sort((a, b) => Number(file(b.key).includes('_body')) - Number(file(a.key).includes('_body')));
  }
  for (const { key, groups } of parts) {
    const response = key === state.key ? base : await data(key);
    if (groups) {
      response.model.meshes = response.model.meshes.filter((mesh) => groups.includes(mesh.group));
      const names = new Set(response.model.meshes.map((m) => m.material));
      for (const name of Object.keys(response.materials)) {
        if (!names.has(name)) delete response.materials[name];
      }
    } else if (state.set && response.head?.length) {
      parts.push(...response.head);
    }
    const model = await upload(renderer, response, warnings);
    model.key = key;
    models.push(model);
  }
  const candidate = auto && state.key.includes('|enemy/') ? base.motions[0]?.key : null;
  if (auto && models.every((m) => m.meshes.every((mesh) => mesh.auxiliary))) state.auxiliary = true;
  if (candidate || state.motion) {
    try {
      await bindMotion(layer, state.motion || candidate, state.slot);
    } catch (e) {
      if (state.motion) throw e;
      warnings.push(e.message);
    }
  }
}

function sprite(texture) {
  const mesh = {
    positions: [-0.5, -0.5, 0, 0.5, -0.5, 0, -0.5, 0.5, 0, 0.5, 0.5, 0],
    normals: [],
    colors: [],
    joints: [],
    weights: [],
    uvs: [0, 1, 1, 1, 0, 0, 1, 0],
    indices: [0, 1, 2, 2, 1, 3],
    material: 'sprite',
    group: 0,
  };
  return {
    model: { bones: [], meshes: [mesh], warnings: [] },
    materials: { sprite: { texture, blend: 'alpha', wrap: 'clamp' } },
  };
}

async function loadEffect(renderer, layer, auto) {
  const { state, warnings } = layer;
  if (extension(state.key) === 'pel') {
    layer.refs = await data(state.key);
    if (!layer.refs.length) throw Error('粒子表没有可用条目');
    state.slot ??= 0;
    layer.reference = layer.refs[state.slot];
    if (!layer.reference) throw Error('粒子表中没有所选条目');
    layer.label = layer.reference.path.split(/[\\/]/).at(-1);
    if (auto && state.parent != null) {
      const { attachment, orientation, position_mode, joint } = layer.reference;
      if (attachment >= 2) state.parent = null;
      const root = state.parent == null || (orientation !== 0 && position_mode === 1);
      state.bone = root ? null : joint;
    }
    if (layer.reference.attachment === 4) warnings.push('此粒子需要外部目标，请手动选择挂点');
  }
  const { effect, models, textures } = await data(state.key, state.slot);
  layer.effect = effect;
  warnings.push(...effect.warnings);
  if (!effect.layers.length) warnings.push('没有可预览的粒子');
  layer.particles = new Map();
  for (const [name, asset] of [...Object.entries(models), ...Object.entries(textures || {})]) {
    try {
      const response = asset.kind === 'tex' ? sprite(asset) : await data(asset.key);
      const model = await upload(renderer, response, warnings);
      layer.models.push(model);
      layer.particles.set(`${name}.${asset.kind}`, model);
    } catch (e) {
      warnings.push(`${file(asset.key)} · ${e.message}`);
    }
  }
}

export async function loadLayer(renderer, state, auto = false) {
  const layer = {
    state,
    models: [],
    warnings: [],
    slots: [],
    clip: null,
    type: extension(state.key) === 'mod' ? 'model' : 'effect',
    dispose() {
      for (const m of this.models) m.dispose();
    },
  };
  try {
    if (layer.type === 'model') await loadModel(renderer, layer, auto);
    else await loadEffect(renderer, layer, auto);
    return layer;
  } catch (err) {
    layer.dispose();
    throw err;
  }
}

export function span(layer) {
  if (layer.type === 'model') return layer.state.frames ?? layer.clip?.frames ?? 0;
  return Math.ceil(duration(layer.effect) * FPS);
}

export function endFrame(layers) {
  return Math.max(0, ...layers.map((l) => l.state.start + Math.max(0, span(l) - 1)));
}

function tint(state) {
  const c = Number.parseInt(state.tint.slice(1), 16);
  return [(c >> 16) / 255, ((c >> 8) & 255) / 255, (c & 255) / 255, state.opacity];
}

function referenceMatrix(ref) {
  const { position, rotation, scale, rotation_order: order } = ref;
  if (!order) return compose(position, euler(rotation), scale);
  const axes = ['xyz', 'xzy', 'yxz', 'yzx', 'zxy', 'zyx'][order] || 'xyz';
  let rot = identity();
  for (const axis of axes) {
    const v = rotation.map((a, i) => ('xyz'[i] === axis ? a : 0));
    rot = mul(compose(zero, euler(v), unit), rot);
  }
  return mul(compose(position, euler(zero), unit), mul(rot, compose(zero, euler(zero), scale)));
}

function withoutRotation(matrix) {
  const scale = [0, 4, 8].map((i) => Math.hypot(matrix[i], matrix[i + 1], matrix[i + 2]));
  return compose(matrix.slice(12, 15), [0, 0, 0, 1], scale);
}

function particleMatrix(base, birth, camera) {
  const { layer, position, rotation, scale } = birth;
  if (!layer.billboard && layer.joint_mode !== 2) {
    return mul(base, compose(position, euler(rotation), scale));
  }
  const origin = withoutRotation(mul(base, compose(position, [0, 0, 0, 1], unit)));
  if (layer.billboard) {
    let pitch = layer.facing === 3 ? 0 : -camera.pitch,
      yaw = camera.yaw;
    if (layer.facing === 13) {
      const [x, y, z] = camera.target;
      const d = camera.distance * Math.cos(camera.pitch);
      const dx = x + d * Math.sin(yaw) - origin[12],
        dz = z + d * Math.cos(yaw) - origin[14];
      const dy = y + camera.distance * Math.sin(camera.pitch) - origin[13];
      yaw = Math.atan2(dx, dz);
      pitch = -Math.atan2(dy, Math.hypot(dx, dz));
    }
    const basis = compose(zero, euler([pitch, yaw, 0]), unit);
    return mul(mul(origin, basis), compose(zero, euler(rotation), scale));
  }
  return mul(origin, compose(zero, euler(rotation), scale));
}

function joint(parent, bone) {
  if (!parent) return identity();
  if (bone != null) {
    for (const model of parent.models) {
      const local = model.rig.joint(bone);
      if (local) return mul(parent.matrix, local);
    }
  }
  return parent.matrix;
}

const placement = (state) => compose(state.pos, euler(state.rot.map(radians)), state.scale);

// GU 0x2885A4 shares the hunter's first twenty logical slots only.
// Secondary joints (hair, skirts, etc.) belong to the individual part.
const bodyJoints = (rig) => ({ joint: (id) => (id < 20 ? rig.joint(id) : undefined) });

// A shot can trim a long idle motion without shortening any other track.
const poseFrame = (state, frame) => Math.max(0, Math.min(frame - state.start, (state.frames ?? Infinity) - 1));

// PEL attachment 1 samples the target when the effect starts. Re-evaluate
// its parent chain at that time, so a backwards seek has the same result
// as playing through the trigger. Don't mutate the visible skeleton.
function atSpawn(parent, time, parents) {
  if (!parent) return;
  const { state, models, clip } = parent;
  const ancestor = atSpawn(parents.get(state.parent), time, parents);
  const matrix = mul(joint(ancestor, state.bone), placement(state));
  let master;
  const pose = models.map((m) => {
    m.spawnRig ??= new Skeleton(m.bones);
    const rig = m.spawnRig;
    rig.pose(clip, poseFrame(state, time), state.root, master);
    master ??= bodyJoints(rig);
    return { rig };
  });
  return { matrix, models: pose };
}

function attachment(parent, bone, reference) {
  const anchor = joint(parent, bone);
  if (!parent || !reference) return anchor;
  if (reference.orientation === 2) return withoutRotation(anchor);
  if (reference.orientation === 1) {
    const matrix = parent.matrix.slice();
    matrix.set(anchor.subarray(12, 15), 12);
    return matrix;
  }
  return anchor;
}

export function sampleScene(layers, frame, camera) {
  const draws = [];
  const parents = new Map();
  for (const layer of layers) {
    const { state, models, clip, reference } = layer;
    let parent = parents.get(state.parent);
    const age = frame - state.start;
    if (reference?.attachment === 1) parent = atSpawn(parent, state.start, parents);
    layer.anchor = attachment(parent, state.bone, reference);
    const matrix = mul(layer.anchor, placement(state));
    const color = tint(state);
    if (layer.type === 'model') {
      layer.matrix = matrix;
      parents.set(state.id, layer);
      const body = state.set ? bodyJoints(models[0].rig) : undefined;
      for (const [i, model] of models.entries()) {
        model.rig.pose(clip, poseFrame(state, frame), state.root, i ? body : undefined);
        if (state.visible && age >= 0 && age < (state.frames ?? Infinity) && !(state.set && state.hidden.includes(i))) {
          draws.push({
            model,
            matrix,
            color,
            part: i > 0,
            hidden: state.set ? null : state.hidden,
            auxiliary: state.auxiliary,
          });
        }
      }
    } else if (state.visible && age >= 0) {
      const base = reference ? mul(matrix, referenceMatrix(reference)) : matrix;
      for (const birth of sample(layer.effect, age / FPS)) {
        const path = birth.layer.texture ? `${birth.layer.texture}.tex` : `${birth.layer.model}.mod`;
        const model = layer.particles.get(path);
        if (!model || state.hidden.includes(layer.effect.layers.indexOf(birth.layer))) continue;
        const group = model.meshes.some((m) => m.group === birth.group) ? birth.group : null;
        const rgba = birth.color.map((v, i) => v * color[i]);
        draws.push({
          model,
          matrix: particleMatrix(base, birth, camera),
          color: rgba,
          group,
          blend: birth.layer.blend,
          uv: birth.uv,
          uvScale: birth.uvScale,
          fx: true,
          auxiliary: true,
        });
      }
    }
  }
  return draws;
}

export function fit(renderer, layers, frame) {
  let draws = sampleScene(layers, frame, renderer.camera);
  const models = draws.filter((d) => !d.fx);
  if (models.length) {
    draws = models;
  } else {
    // Empty first keys and zero-size births are common. Sample a few poses
    // when framing an isolated effect, not just the currently visible key.
    for (const l of layers) {
      if (!l.effect || !l.state.visible) continue;
      const start = (Math.min(...l.effect.layers.map((g) => g.start)) * FPS) / l.effect.fps;
      if (!Number.isFinite(start)) continue;
      for (const f of [0.12, 0.42, 0.74]) {
        const t = l.state.start + start + f * (span(l) - start);
        draws.push(...sampleScene([l], t, renderer.camera).slice(0, 50));
      }
    }
  }
  renderer.camera.fit(draws, renderer.aspect);
}
