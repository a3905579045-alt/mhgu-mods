// EFL time is in frames. Keys already include the emitter joint. The caller
// supplies PEL transforms, parent bones, camera facing and MOD group lookup.
const MAX_DRAWS = 512;
const PREVIEW_SECONDS = 5;

function clock(effect) {
  const fps = effect?.fps;
  return Number.isFinite(fps) && fps > 0 ? fps : 60;
}

function timing(layer) {
  if (!layer?.keys?.length || !Number.isFinite(layer.duration) || layer.duration <= 0) return;
  if (layer.texture && !layer.atlas?.frames?.length) return;
  const start = layer.start ?? 0;
  const repeats = layer.repeats ?? 1;
  const interval = Math.max(1, layer.interval ?? 1);
  const count = layer.count ?? 1;
  if (
    !Number.isFinite(start) ||
    !Number.isFinite(interval) ||
    !Number.isSafeInteger(repeats) ||
    repeats < 0 ||
    !Number.isSafeInteger(count) ||
    count <= 0
  )
    return;
  return { start, repeats, interval, count, life: layer.duration };
}

// A69D00 chooses a starting tile and flips once at birth. A6A004 advances
// the index, then A7B580 selects one rectangle without blending its UVs.
function sprite(atlas, age, seed, key) {
  const { frames, flags, first, span, speed, track } = atlas;
  const count = frames.length / 4;
  if (!Number.isInteger(count) || !count) return false;
  const reverse = flags & 4 || (flags & 16 && random(seed + 4) < 0.5);
  let index = first + Math.floor(random(seed + 5) * (span + 1));
  if (flags & 1) {
    let delta = age * (speed % count);
    if (track?.length) {
      const tick = Math.min(Math.floor(age), track.length - 1);
      const next = Math.min(tick + 1, track.length - 1);
      delta = track[tick] + (track[next] - track[tick]) * (age - tick);
    }
    index = flags & 0x8000 ? delta : index + (reverse ? -delta : delta);
  }
  if (!Number.isFinite(index)) return false;
  if (!(flags & 2) && flags & 8 && (index < 0 || index >= count)) return false;
  let tile = (flags & 0x2001) === 1 ? Math.round(index) : Math.floor(index);
  tile = flags & 2 ? ((tile % count) + count) % count : Math.max(0, Math.min(count - 1, tile));
  const at = tile * 4;
  const flipX = flags & 0x100 || (flags & 0x400 && random(seed + 6) < 0.5);
  const flipY = flags & 0x200 || (flags & 0x800 && random(seed + 7) < 0.5);
  const w = frames[at + 2],
    h = frames[at + 3];
  // The renderer uses uv + quadUV * uvScale on the original TEX.
  key.uv = [frames[at] + (flipX ? w : 0), frames[at + 1] + (flipY ? h : 0)];
  key.uvScale = [flipX ? -w : w, flipY ? -h : h];
  return true;
}

// Continuous generators can be sampled past this preview window. Finite
// generators include the entire lifetime of the last scheduled burst.
export function duration(effect) {
  const fps = clock(effect);
  let end = 0;
  for (const layer of effect?.layers ?? []) {
    const t = timing(layer);
    if (!t) continue;
    const span = t.repeats === 0 ? Math.max(PREVIEW_SECONDS * fps, t.life) : (t.repeats - 1) * t.interval + t.life;
    if (Number.isFinite(t.start + span)) end = Math.max(end, t.start + span);
  }
  return end / fps;
}

// A stable per-birth sample for box spread and group selection. This is a
// preview distribution, independent of GU's shared game RNG and seek order.
function random(seed) {
  seed = Math.imul(seed ^ (seed >>> 16), 0x7feb352d);
  seed = Math.imul(seed ^ (seed >>> 15), 0x846ca68b);
  return ((seed ^ (seed >>> 16)) >>> 0) / 4294967296;
}

function segment(keys, age) {
  let lo = 0,
    hi = keys.length;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if (keys[mid].frame <= age) lo = mid + 1;
    else hi = mid;
  }
  const a = keys[Math.max(0, lo - 1)];
  const b = keys[Math.min(keys.length - 1, lo)];
  const t = b.frame > a.frame ? (age - a.frame) / (b.frame - a.frame) : 0;
  return { a, b, t };
}

function interpolate(layer, age) {
  const base = segment(layer.keys, age);
  // Very long auras may repeat color, scale and UVs at different rates
  // while a rotation spans the whole lifetime. Wrap only the named channel.
  const at = (period) => (period && age >= period ? segment(layer.keys, age % period) : base);
  const value = ({ a, b, t }, field, i) => {
    const left = a[field][i];
    return left + (b[field][i] - left) * t;
  };
  const curve = (field, period) => {
    const keys = at(period);
    return keys.a[field].map((_, i) => value(keys, field, i));
  };
  // Euler keys preserve authored winding, including turns larger than pi.
  return {
    position: curve('position'),
    rotation: curve('rotation'),
    scale: curve('scale', layer.periods?.scale),
    color: curve('color', layer.periods?.color).map((v) => Math.max(0, Math.min(1, v / 255))),
    uv: [0, 1].map((i) => {
      const keys = at(layer.periods?.uv?.[i]);
      return layer.uv_step?.[i] ? keys.a.uv[i] : value(keys, 'uv', i);
    }),
  };
}

// Directly find the live bursts in [birth, birth + life), even on backward
// seeks. At capacity keep the newest births, then emit them in draw order.
export function sample(effect, seconds) {
  const result = [];
  const time = seconds * clock(effect);
  if (!Number.isFinite(time) || time < 0 || time > Number.MAX_SAFE_INTEGER) return result;
  const frame = Math.abs(time - Math.round(time)) < 1e-8 ? Math.round(time) : time;
  const layers = effect?.layers ?? [];
  for (let i = 0; i < layers.length && result.length < MAX_DRAWS; i++) {
    const layer = layers[i];
    const t = timing(layer);
    if (!t || frame < t.start) continue;
    const elapsed = frame - t.start;
    const last = Math.min(Math.floor(elapsed / t.interval), t.repeats ? t.repeats - 1 : Infinity);
    const first = Math.max(0, Math.floor((elapsed - t.life) / t.interval) + 1);
    if (first > last) continue;
    const capacity = layer.capacity > 0 ? layer.capacity : MAX_DRAWS;
    const limit = Math.min(capacity, MAX_DRAWS - result.length, (last - first + 1) * t.count);
    for (let n = limit - 1; n >= 0; n--) {
      const burst = last - Math.floor(n / t.count);
      const index = t.count - 1 - (n % t.count);
      const seed = Math.imul(i + 1, 0x9e3779b1) ^ Math.imul(burst, 0x85ebca77) ^ index;
      // GU advances one tick before the first draw. Keep the final key
      // through the last fractional frame of the half-open lifetime.
      const age = Math.min(t.life, elapsed - burst * t.interval + (layer.first_age ?? 0));
      const key = interpolate(layer, age);
      if (layer.texture && !sprite(layer.atlas, age, seed, key)) continue;
      if (layer.spread) {
        for (let axis = 0; axis < 3; axis++) {
          key.position[axis] += (2 * random(seed + axis + 1) - 1) * layer.spread[axis];
        }
      }
      const group = (layer.group ?? 0) + Math.floor(random(seed) * ((layer.group_range ?? 0) + 1));
      result.push({ layer, group, ...key });
    }
  }
  return result;
}
