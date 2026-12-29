import { Renderer } from './render.js';
import { Library, $, node, button, icon } from './library.js';
import { Timeline } from './timeline.js';
import {
  layerState,
  loadLayer,
  bindMotion,
  parsePreset,
  request,
  dataUrl,
  file,
  transform,
  fit,
  sampleScene,
  span,
  FPS,
} from './scene.js';

let renderer, timeline, active, library, texture, sceneAsset, sceneTitle, cues;
let layers = [],
  nextId = 1,
  pending = false,
  scheduled = false,
  last = 0,
  count = 0,
  epoch = 0,
  timer;
const title = (l) =>
  l.state.label || (l.state.set ? `猎人 · ${l.label || l.state.key.split('/').at(-2)}` : l.label || file(l.state.key));
const setTitle = (el, text) => {
  el.title = el.textContent = text;
};
const pressed = (el, on) => {
  el.classList.toggle('is-active', on);
  el.setAttribute('aria-pressed', on);
};
const select = (el, pairs, current) => {
  el.replaceChildren(...pairs.map(([value, label]) => new Option(label, value)));
  el.value = current ?? '';
};
const find = (id) => layers.find((l) => l.state.id === id);
const models = () => layers.filter((l) => l.type === 'model');
// Logical IDs match tools/eldenring-motion-port/src/hunter.rs (13 is unused).
const hunterBones = [
  '骨盆',
  '腰',
  '胸',
  '颈',
  '头',
  '左锁骨',
  '左上臂',
  '左前臂',
  '左手',
  '右锁骨',
  '右上臂',
  '右前臂',
  '右手',
  null,
  '左大腿',
  '左小腿',
  '左脚',
  '右大腿',
  '右小腿',
  '右脚',
];
const boneName = (target, id) =>
  String(id).padStart(3, '0') + ' · ' + ((target.state.key.includes('|player/mod/') && hunterBones[id]) || '骨骼');

function notify(message, warning = false) {
  clearTimeout(timer);
  const box = $('notice');
  box.hidden = !message;
  box.textContent = message;
  box.classList.toggle('warning', warning);
  if (message)
    timer = setTimeout(
      () => {
        box.hidden = true;
      },
      warning ? 8500 : 2400,
    );
}

// Asset changes are transactional. An unreadable file never clears the
// previous scene. Timeline and camera controls stay live while loading.
async function run(fn) {
  if (pending) return;
  pending = true;
  $('workbench').setAttribute('aria-busy', 'true');
  $('workbench').classList.add('loading');
  try {
    await fn();
  } catch (e) {
    notify(e.message, true);
    if (renderer && timeline) inspect();
  } finally {
    pending = false;
    $('workbench').setAttribute('aria-busy', 'false');
    $('workbench').classList.remove('loading');
  }
}

function invalidate() {
  if (!scheduled) {
    scheduled = true;
    requestAnimationFrame(frame);
  }
}

function draw(clean = false) {
  const draws = sampleScene(layers, timeline.frame, renderer.camera);
  const marker = !clean && renderer.bones && active?.state.parent != null ? active.anchor : null;
  renderer.draw(draws, marker);
}

function frame(time) {
  scheduled = false;
  if (document.hidden || texture) {
    last = 0;
    return;
  }
  if (timeline.playing) timeline.tick(last ? Math.min(0.15, (time - last) / 1000) : 0);
  last = timeline.playing ? time : 0;
  draw();
  count++;
  if (!last) {
    $('viewportFps').textContent = '—';
    epoch = 0;
  } else if (!epoch) {
    epoch = time;
    count = 0;
  } else if (time - epoch > 650) {
    $('viewportFps').textContent = ((1000 * count) / (time - epoch)).toFixed(0);
    count = 0;
    epoch = time;
  }
  if (last) invalidate();
}

function resetView() {
  fit(renderer, layers, timeline.frame);
  if (layers.some((l) => l.state.set)) renderer.camera.yaw = -0.65;
  invalidate();
}

function focus(layer) {
  active = layer;
  $('jointTip').hidden = true;
  library.sceneKey = sceneAsset?.key;
  library.focus(layer?.state.key);
  renderLayers();
  timeline.update(layers, active);
  inspect();
  invalidate();
}

function remove(layer) {
  const index = layers.indexOf(layer);
  layers.splice(index, 1);
  layer.dispose();
  for (const other of layers) {
    if (other.state.parent === layer.state.id) {
      other.state.parent = null;
      other.state.bone = null;
    }
  }
  if (!layers.length) {
    sceneTitle = sceneAsset = cues = undefined;
    $('sceneCues').hidden = true;
    $('viewportHint').hidden = false;
    history.replaceState(null, '', '#empty');
  }
  focus(layer === active ? layers[index] || layers.at(-1) : active);
}

function closeTexture() {
  texture = null;
  $('imagePreview').removeAttribute('src');
  $('texturePane').hidden = true;
  focus(active);
}

async function showTexture(asset) {
  const img = new Image();
  img.src = dataUrl(asset.key);
  await img.decode();
  texture = asset;
  timeline.play(false);
  $('texturePane').hidden = false;
  $('imagePreview').src = img.src;
  setTitle($('sceneName'), file(asset.key));
  $('sceneFormat').hidden = false;
  $('sceneFormat').textContent = `${img.naturalWidth} × ${img.naturalHeight}`;
  library.focus(asset.key);
}

async function changeMotion(layer, key, slot) {
  const frameModel = !layer.clip || !key;
  await bindMotion(layer, key, slot);
  focus(layer);
  timeline.seek(layer.state.start);
  if (frameModel) resetView();
  if (key) {
    library.focus(key);
    timeline.play(true);
  }
}

async function replace(old, state, { auto = false, reframe = false, play = false } = {}) {
  if (!old && layers.length >= 64) throw Error('当前场景已有 64 层');
  const layer = await loadLayer(renderer, state, auto);
  if (old) {
    layers[layers.indexOf(old)] = layer;
    old.dispose();
  } else layers.push(layer);
  focus(layer);
  if (play) timeline.seek(state.start);
  if (reframe) resetView();
  if (play && span(layer)) timeline.play(true);
  if (
    state.parent != null &&
    state.bone != null &&
    !find(state.parent)?.models.some((m) => m.rig.joint(state.bone))
  ) {
    notify(`目标缺少骨骼 ${state.bone}，暂时跟随模型原点`, true);
  }
  return layer;
}

async function openAsset(asset, add) {
  if (asset.kind === 'scene') return localScene(asset);
  if (asset.kind === 'tex') return showTexture(asset);
  if (texture) closeTexture();
  const parent = active?.type === 'model' ? active : find(active?.state.parent) || models()[0];
  if (asset.kind === 'lmt') {
    if (!parent) {
      if (asset.name.startsWith('player/mot/') && library.info.hunter) {
        const s = layerState(library.info.hunter.key, nextId++);
        s.set = true;
        s.motion = asset.key;
        return replace(null, s, { reframe: true, play: true });
      }
      throw Error('请先选择要绑定动作的模型');
    }
    return changeMotion(parent, asset.key);
  }
  const fx = asset.kind === 'pel' || asset.kind === 'efl';
  const old = add ? null : fx ? (active?.type === 'effect' ? active : null) : parent;
  const s = layerState(asset.key, old?.state.id ?? nextId++);
  if (fx) {
    s.parent = old ? old.state.parent : (parent?.state.id ?? null);
    if (old) {
      const { pos, rot, scale, opacity, tint, start, bone } = old.state;
      Object.assign(s, { pos, rot, scale, opacity, tint, start, bone });
    }
  } else if (add && parent) {
    s.parent = parent.state.id;
  }
  const reframe = !layers.length || (!fx && !add) || (fx && !models().length);
  await replace(old, s, { auto: true, reframe, play: true });
}

function snapshot() {
  const { camera, grid, bones, wire, ambient } = renderer;
  return {
    version: 1,
    title: sceneTitle,
    cues,
    layers: layers.map((l) => l.state),
    active: active?.state.id,
    frame: timeline.frame,
    loop: timeline.loop,
    solo: timeline.solo,
    speed: $('timelineSpeed').value,
    ambient,
    grid,
    bones,
    wire,
    camera: { ...camera },
  };
}

async function scene(states, preset, asset) {
  const loaded = [];
  try {
    for (const state of states) loaded.push(await loadLayer(renderer, state, !preset));
  } catch (e) {
    for (const l of loaded) l.dispose();
    throw e;
  }
  if (texture) closeTexture();
  for (const l of layers) l.dispose();
  layers = loaded;
  sceneTitle = preset?.title || asset?.label;
  sceneAsset = asset;
  cues = preset?.cues;
  const marks = $('sceneCues');
  marks.hidden = !cues?.length;
  $('viewportHint').hidden = !marks.hidden;
  marks.replaceChildren(...(cues || []).map(([frame, label]) => {
    const jump = button('scene-cue', `${label} · 第 ${frame} 帧`, () => timeline.seek(frame), label);
    jump.dataset.frame = frame;
    jump.append(node('span', 'mono', frame));
    return jump;
  }));
  timeline.solo = preset?.solo === true;
  nextId = 1 + Math.max(0, ...layers.map((l) => l.state.id));
  if (preset) {
    for (const k of ['grid', 'bones', 'wire', 'ambient']) renderer[k] = preset[k];
    for (const k of ['target', 'distance', 'floor', 'scale', 'yaw', 'pitch'])
      renderer.camera[k] = preset.camera[k];
    timeline.repeat(preset.loop);
    $('timelineSpeed').value = ['0.1', '0.25', '0.5', '1', '1.5', '2'].includes(preset.speed) ? preset.speed : '1';
  }
  focus(find(preset?.active) || layers[0]);
  timeline.seek(preset?.frame ?? 0);
  if (!preset) {
    resetView();
    timeline.play(true);
  }
}

const shortcut = (asset) => `${asset.source}/${asset.name}`;
const sceneHash = (value) => `#${encodeURI(value).replaceAll('#', '%23')}`;

async function localScene(asset) {
  const response = await fetch(dataUrl(asset.key));
  if (!response.ok) throw Error(await response.text());
  const preset = parsePreset(await response.text());
  await scene(preset.layers, preset, asset);
  if (library.filter !== 'scene') {
    library.filter = 'scene';
    $('assetSearch').value = '';
    $('assetSource').value = '';
    await library.search();
  }
  history.replaceState(null, '', sceneHash(shortcut(asset)));
  timeline.play(true);
}

function requestedScene() {
  return [...$('sceneMenu').options].find(
    (o) => !o.disabled && o.value && sceneHash(o.value) === location.hash,
  )?.value;
}

async function example(kind) {
  const assetPreset = library.info.scenes.find((item) => shortcut(item) === kind);
  if (assetPreset) return localScene(assetPreset);
  if (kind === 'empty') return scene([]);
  const info = library.info;
  const asset = kind === 'example' ? info.hunter : info[kind];
  if (!asset) throw Error('当前来源中没有这个示例');
  const state = layerState(asset.key, 1);
  if (kind === 'hunter' || kind === 'example') {
    state.set = true;
    state.motion = info.idle?.key ?? null;
  }
  if (kind === 'example') {
    // An editable attachment study, with no gameplay or skill logic.
    const spark = { ...layerState(info.spark.key, 2), parent: 1, bone: 2, scale: [0.19, 0.19, 0.19] };
    const flash = { ...layerState(info.flare.key, 3), parent: 1, bone: 8, start: 4, scale: [0.32, 0.32, 0.32] };
    await scene([state, spark, flash]);
    focus(find(flash.id));
    timeline.seek(10);
  } else await scene([state]);
}

async function index(refresh = false) {
  const info = refresh ? await request('/api/reload', { method: 'POST' }) : await request('/api/info');
  await library.sources(info);
  const menu = $('sceneMenu');
  menu.querySelector('optgroup')?.remove();
  for (const o of menu.options) {
    if (o.value === 'example') o.disabled = !(info.hunter && info.spark && info.flare);
    else if (o.value && o.value !== 'empty') o.disabled = !info[o.value];
  }
  if (info.scenes.length) {
    const group = node('optgroup');
    group.label = '本地预设';
    for (const item of info.scenes) group.append(new Option(item.label, shortcut(item)));
    menu.append(group);
  }
  if (refresh && texture) {
    await showTexture(texture);
    notify('已重新读取贴图');
  } else if (refresh && layers.length) {
    const playing = timeline.playing;
    const preset = snapshot();
    await scene(preset.layers, preset, sceneAsset);
    timeline.play(playing);
    notify('已重新读取资源和当前场景');
  } else if (!refresh) {
    const requested = requestedScene();
    if (requested) return example(requested);
    if (info.hunter || info.monster) return example(info.hunter ? 'hunter' : 'monster');
    await scene([]);
    if (info.first) {
      const tab = { mod: 'model', tex: 'texture', efl: 'effect', pel: 'effect', lmt: 'motion' }[info.first.kind];
      library.filter = tab;
      await library.search();
      if (info.first.kind === 'lmt') notify('动作需要配套模型，可用多个 --root 一起加载', true);
      else await openAsset(info.first, false);
    }
  }
}

function renderLayers() {
  const container = $('layers');
  const empty = !layers.length;
  $('welcome').hidden = !empty;
  const hasSources = Object.keys(library.info?.sources ?? {}).length > 0;
  $('welcome').textContent = hasSources
    ? '从资源库选择模型或特效'
    : '未找到资源，请用 --root 指定 RomFS、ARC 或资源目录';
  $('layerCount').textContent = layers.length;
  setTitle($('sceneName'), empty ? '空场景' : sceneTitle || title(layers[0]));
  $('sceneFormat').hidden = empty;
  $('sceneFormat').textContent =
    layers.length > 1
      ? `${layers.length} 层`
      : active?.state.set
        ? '套装'
        : active?.state.key.split('.').at(-1).toUpperCase() || '';
  container.replaceChildren();
  for (const layer of layers) {
    const { state, type } = layer;
    const row = node('div', 'layer-item');
    row.classList.toggle('is-selected', active === layer);
    row.classList.toggle('muted', !state.visible);
    row.setAttribute('role', 'option');
    row.setAttribute('aria-selected', active === layer);
    const choose = button('layer-select-btn', state.key.replaceAll('|', ' / '), () => {
      if (texture) closeTexture();
      focus(layer);
    });
    const mark = node('span', `layer-type-dot layer-type-dot--${type}`);
    mark.append(icon(`type-${type}`));
    const name = node('span', 'layer-name', title(layer));
    choose.append(mark, name, node('span', 'layer-tag', state.key.split('.').at(-1).toUpperCase()));
    const actions = node('div', 'layer-actions');
    const toggle = button('layer-action-btn', (state.visible ? '隐藏 ' : '显示 ') + title(layer), () => {
      state.visible = !state.visible;
      renderLayers();
      timeline.update(layers, active);
    });
    toggle.append(icon(state.visible ? 'eye' : 'eye-off'));
    const del = button('layer-action-btn layer-action-btn--remove', `移除 ${title(layer)}`, () => remove(layer));
    del.append(icon('close'));
    actions.append(toggle, del);
    row.append(choose, actions);
    container.append(row);
  }
}

function groupList(layer) {
  const { state } = layer;
  const meshes = layer.models.flatMap((m) => m.meshes);
  const hasAuxiliary = layer.type === 'model' && meshes.some((m) => m.auxiliary);
  const parts = { body: '身体', helm: '头盔', arm: '手臂', wst: '腰部', leg: '腿部', hair: '发型', face: '面部' };
  const groups = state.set
    ? layer.models.map((m, i) => {
        const name = file(m.key);
        return [i, parts[name.split('_')[1]?.replace(/\d+.mod$/, '')] || name];
      })
    : layer.type === 'model'
      ? [...new Set(meshes.filter((m) => !m.auxiliary).map((mesh) => mesh.group))]
          .sort((a, b) => a - b)
          .map((g) => [g, `组 ${g}`])
      : layer.effect.layers.map((g, i) => [i, `#${i}  ${(g.texture || g.model).split('\\').at(-1)} · ${g.blend}`]);
  if (groups.length < 2 && !hasAuxiliary) return;
  const details = node('details', 'groups');
  details.append(
    node('summary', '', `${layer.effect ? '发生器' : state.set ? '猎人部件' : '绘制分组'} · ${groups.length}`),
  );
  const body = node('div', 'group-checks');
  if (hasAuxiliary) {
    const label = node('label');
    const toggle = node('input');
    toggle.type = 'checkbox';
    toggle.checked = state.auxiliary;
    toggle.onchange = () => {
      state.auxiliary = toggle.checked;
      invalidate();
    };
    label.append(toggle, node('span', '', '辅助网格'));
    body.append(label);
  }
  for (const [id, text] of groups) {
    const label = node('label');
    const input = node('input');
    input.type = 'checkbox';
    input.checked = !state.hidden.includes(id);
    input.onchange = () => {
      if (input.checked) state.hidden = state.hidden.filter((v) => v !== id);
      else state.hidden.push(id);
      invalidate();
    };
    label.append(input, node('span', '', text));
    body.append(label);
  }
  details.append(body);
  $('layerTools').append(details);
}

function layerTools(layer) {
  const { state, parts, refs } = layer;
  const tools = $('layerTools');
  tools.replaceChildren();
  if (parts?.length > 1) {
    const btn = button(
      'btn',
      state.set ? '查看单个部件' : '组合此系列的全部防具',
      () =>
        run(async () => {
          const updated = { ...state, set: !state.set, hidden: [] };
          if (updated.set && !updated.motion) updated.motion = library.info.idle?.key ?? null;
          if (!updated.set) {
            updated.motion = null;
            updated.slot = null;
          }
          await replace(layer, updated, { reframe: true, play: true });
        }),
      state.set ? '查看单件' : '预览整套',
    );
    const row = node('div', 'tool-row');
    row.append(btn, node('span', '', `${parts.length} 件防具`));
    tools.append(row);
  }
  if (refs) {
    const picker = node('select', 'field-select mono');
    picker.id = 'propSelector';
    picker.setAttribute('aria-label', '粒子表条目');
    select(
      picker,
      refs.map((r, i) => [i, `${r.group} / ${r.selector} · ${r.path.split('\\').at(-1)}`]),
      state.slot,
    );
    picker.title = layer.reference.path;
    picker.onchange = () =>
      run(() =>
        replace(
          layer,
          { ...state, slot: +picker.value, label: undefined, bone: null, hidden: [] },
          { auto: true, reframe: !models().length, play: true },
        ),
      );
    const row = node('label', 'pel-select', '粒子表条目');
    row.append(picker);
    tools.append(row);
  }
  if (layer.effect) {
    const effect = layer.effect;
    const info = `${effect.fps} FPS  ·  ${(span(layer) / FPS).toFixed(2)} s`;
    tools.append(node('div', 'effect-meta mono', info));
  }
  groupList(layer);
}

function inspect() {
  for (const [id, key] of [
    ['Grid', 'grid'],
    ['Skeleton', 'bones'],
    ['Wireframe', 'wire'],
  ]) {
    pressed($(`btnToggle${id}`), renderer[key]);
  }
  $('propAmbientIntensity').value = renderer.ambient;
  $('propAmbientValue').textContent = renderer.ambient.toFixed(2);
  $('propMotionGroup').hidden = active?.type !== 'model' || !active.models[0].bones.length;
  for (const id of ['propEffectGroup', 'propTransformGroup', 'layerTools']) $(id).hidden = !active;
  $('diagnostics').hidden = true;
  setTitle($('inspectorTarget'), active ? title(active) : '');
  if (!active) return;
  const { state, clip, slots } = active;
  layerTools(active);
  const warnings = [...new Set([...active.warnings, ...(clip?.warnings || [])])];
  if (warnings.length) {
    const d = $('diagnostics');
    d.hidden = false;
    d.firstElementChild.textContent = `${warnings.length} 条预览提示`;
    d.lastElementChild.textContent = warnings.join('\n');
  }
  if (active.type === 'model') {
    const keys = new Set((active.motions || []).map((m) => m.key));
    if (state.set && library.info.idle) keys.add(library.info.idle.key);
    if (state.motion) keys.add(state.motion);
    select(
      $('propMotionFile'),
      [
        ['', keys.size ? '绑定姿势' : '从资源库选择动作'],
        ...[...keys].map((k) => [k, k.includes('|player/mot/') ? k.split('player/mot/').at(-1) : file(k)]),
      ],
      state.motion,
    );
    $('propMotionFile').title = state.motion ?? '从左侧动作分类选择';
    $('btnClearMotion').disabled = !clip;
    $('propMotionSlot').disabled = !clip;
    $('propRootMotion').disabled = !clip;
    $('propRootMotion').checked = state.root;
    const values = slots.map((s) => [
      s.slot,
      String(s.slot).padStart(3, '0') +
        '  ·  ' +
        s.frames +
        ' f' +
        (s.loop_frame == null ? '' : `  ↻ ${s.loop_frame}`),
    ]);
    select($('propMotionSlot'), values, state.slot);
  }
  const targets = layers.slice(0, layers.indexOf(active)).filter((l) => l.type === 'model');
  $('propParent').parentElement.hidden = !targets.length;
  select($('propParent'), [['', '世界坐标'], ...targets.map((l) => [l.state.id, title(l)])], state.parent);
  const target = find(state.parent);
  $('boneField').hidden = !target;
  if (target) {
    const bones = new Set(target.models.flatMap((m) => m.bones.map((b) => b.id)));
    const entries = [...bones].sort((a, b) => a - b).map((id) => [id, boneName(target, id)]);
    if (state.bone != null && !bones.has(state.bone)) entries.push([state.bone, `缺少骨骼 ${state.bone}`]);
    select($('propAttachBone'), [['', '模型原点'], ...entries], state.bone);
  }
  $('propFrames').closest('.prop-row-inline').hidden = active.type !== 'model';
  $('propFrames').value = state.frames ?? '';
  $('propStartFrame').value = state.start;
  $('alignStart').disabled = !timeline.end;
  $('propTint').value = state.tint;
  $('propOpacity').value = state.opacity;
  $('propOpacityValue').textContent = state.opacity.toFixed(2);
  for (const prop of ['Pos', 'Rot', 'Scale']) {
    [...'XYZ'].forEach((axis, i) => {
      $(`prop${prop}${axis}`).value = state[prop.toLowerCase()][i];
    });
  }
}

function download(blob, name) {
  const link = node('a');
  link.href = URL.createObjectURL(blob);
  link.download = name;
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 30000);
}

function screenshot() {
  const canvas = $('viewport');
  if (texture) {
    const tex = texture;
    return run(async () => {
      const response = await fetch(dataUrl(tex.key));
      if (!response.ok) throw Error(await response.text());
      download(await response.blob(), `${file(tex.key)}.png`);
    });
  }
  draw(true);
  const name = `${active ? title(active) : 'scene'}-${Math.floor(timeline.frame)}.png`;
  canvas.toBlob((blob) => {
    if (blob) download(blob, name);
    else notify('无法导出截图', true);
  });
}

function jointPicking() {
  const canvas = $('viewport'),
    tip = $('jointTip');
  let start;
  const parent = () => find(active?.state.parent);
  const hide = () => {
    tip.hidden = true;
  };
  canvas.onpointerleave = hide;
  canvas.onpointermove = (e) => {
    const target = parent() || active;
    const joint = target?.type === 'model' && !e.buttons && renderer.pick(target, e);
    if (!joint) return hide();
    tip.hidden = false;
    tip.style.left = `${joint.left}px`;
    tip.style.top = `${joint.top}px`;
    tip.textContent = boneName(target, joint.id) + (parent() ? ' · 点击绑定' : '');
  };
  canvas.onpointerdown = (e) => {
    const joint = e.button === 0 && renderer.pick(parent(), e);
    start = joint && { ...joint, x: e.clientX, y: e.clientY };
    hide();
  };
  canvas.onpointerup = (e) => {
    if (start && parent() && Math.hypot(e.clientX - start.x, e.clientY - start.y) < 4) {
      active.state.bone = start.id;
      inspect();
      invalidate();
    }
    start = null;
  };
}

function actions() {
  jointPicking();
  $('sceneMenu').onchange = (e) => {
    const value = e.target.value;
    e.target.value = '';
    if (value) run(async () => {
      await example(value);
      if (!sceneAsset) history.replaceState(null, '', `#${value}`);
    });
  };
  window.addEventListener('hashchange', () => {
    const requested = requestedScene();
    if (requested) run(() => example(requested));
  });
  $('btnRefreshAssets').onclick = () => run(() => index(true));
  $('btnOpenPreset').onclick = () => $('presetInput').click();
  $('presetInput').onchange = (e) =>
    run(async () => {
      const [input] = e.target.files;
      e.target.value = '';
      if (!input) return;
      if (input.size > 1024 * 1024) throw Error('场景预设超过 1 MiB');
      const preset = parsePreset(await input.text());
      await scene(preset.layers, preset);
      history.replaceState(null, '', location.pathname);
      notify(`已打开 ${input.name}`);
    });
  $('btnSavePreset').onclick = () =>
    download(
      new Blob([JSON.stringify(snapshot(), null, 2)], { type: 'application/json' }),
      `${sceneTitle || (layers[0] ? title(layers[0]) : 'scene')}.scene.json`,
    );
  $('btnScreenshot').onclick = screenshot;
  $('closeTexture').onclick = closeTexture;
  $('btnResetCamera').onclick = resetView;
  for (const [id, key] of [
    ['Grid', 'grid'],
    ['Skeleton', 'bones'],
    ['Wireframe', 'wire'],
  ]) {
    const toggle = $(`btnToggle${id}`);
    toggle.onclick = () => {
      renderer[key] = !renderer[key];
      pressed(toggle, renderer[key]);
      invalidate();
      $('jointTip').hidden = true;
      if (key === 'bones' && renderer.bones && active?.state.parent != null) notify('点击目标骨骼可切换挂点');
    };
  }
  $('btnToggleFullscreen').onclick = async () => {
    const stage = $('viewportStage');
    try {
      if (document.fullscreenElement) await document.exitFullscreen();
      else if (stage.requestFullscreen) await stage.requestFullscreen();
      else stage.classList.toggle('expanded');
    } catch {
      stage.classList.toggle('expanded');
    }
    invalidate();
  };
  document.onfullscreenchange = () => {
    pressed($('btnToggleFullscreen'), !!document.fullscreenElement);
    invalidate();
  };
  $('propAmbientIntensity').oninput = (e) => {
    renderer.ambient = +e.target.value;
    $('propAmbientValue').textContent = renderer.ambient.toFixed(2);
    invalidate();
  };
  $('propMotionFile').onchange = (e) => run(() => changeMotion(active, e.target.value || null));
  $('propMotionSlot').onchange = (e) => run(() => changeMotion(active, active.state.motion, +e.target.value));
  $('btnClearMotion').onclick = () => run(() => changeMotion(active, null));
  $('propRootMotion').onchange = (e) => {
    active.state.root = e.target.checked;
    invalidate();
  };
  $('propParent').onchange = (e) => {
    active.state.parent = e.target.value ? +e.target.value : null;
    active.state.bone = null;
    inspect();
    invalidate();
  };
  $('propAttachBone').onchange = (e) => {
    active.state.bone = e.target.value === '' ? null : +e.target.value;
    invalidate();
  };
  $('alignStart').onclick = () => {
    timeline.play(false);
    $('propStartFrame').value = Math.floor(timeline.frame);
    $('propStartFrame').dispatchEvent(new Event('change'));
  };
  $('propStartFrame').onchange = (e) => {
    const start = Math.min(1e6, Math.max(0, Math.round(+e.target.value || 0)));
    e.target.value = active.state.start = start;
    timeline.update(layers, active);
    if (timeline.frame < start) timeline.seek(start);
  };
  $('propFrames').onchange = (e) => {
    const frames = Math.round(e.target.valueAsNumber);
    if (frames > 0) active.state.frames = Math.min(1e6, frames);
    else delete active.state.frames;
    e.target.value = active.state.frames ?? '';
    timeline.update(layers, active);
  };
  $('propTint').oninput = (e) => {
    active.state.tint = e.target.value;
    invalidate();
  };
  $('propOpacity').oninput = (e) => {
    active.state.opacity = +e.target.value;
    $('propOpacityValue').textContent = active.state.opacity.toFixed(2);
    invalidate();
  };
  $('resetTransform').onclick = () => {
    Object.assign(active.state, transform());
    inspect();
    invalidate();
  };
  for (const name of ['Pos', 'Rot', 'Scale']) {
    [...'XYZ'].forEach((axis, i) => {
      const input = $(`prop${name}${axis}`);
      input.oninput = () => {
        const value = input.valueAsNumber;
        if (!Number.isFinite(value) || Math.abs(value) > 1e7) return;
        if (name === 'Scale' && $('uniformScale').checked) {
          const ref = active.state.scale[i];
          active.state.scale = active.state.scale.map((v, j) => {
            if (i === j) return value;
            const scaled = ref ? (v * value) / ref : value;
            const target = Math.max(-1e7, Math.min(1e7, +scaled.toFixed(5)));
            $(`propScale${'XYZ'[j]}`).value = target;
            return target;
          });
        }
        active.state[name.toLowerCase()][i] = value;
        invalidate();
      };
      input.onchange = () => {
        input.value = active.state[name.toLowerCase()][i];
      };
    });
  }

  document.addEventListener('visibilitychange', () => {
    last = 0;
    invalidate();
  });
  document.addEventListener('keydown', (e) => {
    if (e.altKey || e.ctrlKey || e.metaKey) return;
    if (e.key === 'Escape') {
      if (texture) closeTexture();
      $('viewportStage').classList.remove('expanded');
      return;
    }
    if (e.target.matches('input,select,textarea,[contenteditable]')) return;
    if (e.target.matches('label[role=button]') && ['Enter', ' '].includes(e.key)) {
      e.preventDefault();
      e.target.click();
      return;
    }
    const shortcuts = {
      Space: 'btnPlay',
      ArrowLeft: 'btnPrevFrame',
      ArrowRight: 'btnNextFrame',
      Home: 'btnGotoStart',
      KeyR: 'btnResetCamera',
      KeyG: 'btnToggleGrid',
      KeyB: 'btnToggleSkeleton',
      KeyW: 'btnToggleWireframe',
      KeyF: 'btnToggleFullscreen',
      KeyL: 'btnLoop',
    };
    const action = shortcuts[e.code];
    if (!action) return;
    e.preventDefault();
    if (e.code === 'Space') {
      if (!e.repeat) timeline.play(!timeline.playing);
    } else $(action).click();
  });
}

try {
  renderer = new Renderer($('viewport'), invalidate);
  timeline = new Timeline(invalidate, (id) => focus(find(id)));
  library = new Library((asset, add) => run(() => openAsset(asset, add)), notify);
  actions();
  run(() => index());
} catch (e) {
  $('welcome').textContent = e.message;
  $('welcome').hidden = false;
}
