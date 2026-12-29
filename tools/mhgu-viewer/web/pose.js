// Column-major matrices, column vectors. The same arrays can be uploaded to
// WebGL with transpose=false. The internal destinations never alias inputs.
export function identity() {
  return new Float32Array([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]);
}

function multiply(out, a, b) {
  for (let i = 0; i < 16; i += 4) {
    const x = b[i],
      y = b[i + 1],
      z = b[i + 2],
      w = b[i + 3];
    for (let j = 0; j < 4; j++) {
      out[i + j] = a[j] * x + a[4 + j] * y + a[8 + j] * z + a[12 + j] * w;
    }
  }
  return out;
}

export function mul(a, b) {
  return multiply(new Float32Array(16), a, b);
}

// EFL uses fixed axes: apply X, then Y, then Z (qz * qy * qx), in radians.
export function euler([rx, ry, rz]) {
  const sx = Math.sin(rx / 2),
    sy = Math.sin(ry / 2),
    sz = Math.sin(rz / 2);
  const cx = Math.cos(rx / 2),
    cy = Math.cos(ry / 2),
    cz = Math.cos(rz / 2);
  return [
    sx * cy * cz - cx * sy * sz,
    cx * sy * cz + sx * cy * sz,
    cx * cy * sz - sx * sy * cz,
    cx * cy * cz + sx * sy * sz,
  ];
}

function writeTransform(out, position, [x, y, z, w], [sx, sy, sz]) {
  // Account for quaternion length here, including the near-parallel lerp case.
  const k = 2 / (x * x + y * y + z * z + w * w || 1);
  const xx = x * x * k,
    yy = y * y * k,
    zz = z * z * k;
  const xy = x * y * k,
    xz = x * z * k,
    yz = y * z * k;
  const wx = w * x * k,
    wy = w * y * k,
    wz = w * z * k;
  out[0] = (1 - yy - zz) * sx;
  out[1] = (xy + wz) * sx;
  out[2] = (xz - wy) * sx;
  out[3] = 0;
  out[4] = (xy - wz) * sy;
  out[5] = (1 - xx - zz) * sy;
  out[6] = (yz + wx) * sy;
  out[7] = 0;
  out[8] = (xz + wy) * sz;
  out[9] = (yz - wx) * sz;
  out[10] = (1 - xx - yy) * sz;
  out[11] = 0;
  out[12] = position[0];
  out[13] = position[1];
  out[14] = position[2];
  out[15] = 1;
  return out;
}

export function compose(position, quat, scale) {
  return writeTransform(new Float32Array(16), position, quat, scale);
}

// Clamp outside each track independently. The playback clock handles looping,
// so seeking to a key or scrubbing a lead-in never wraps implicitly.
function sample({ times, values }, frame, out) {
  let lo = 0,
    hi = times.length - 1;
  if (frame <= times[0]) hi = 0;
  else if (frame >= times[hi]) lo = hi;
  while (hi - lo > 1) {
    const mid = (lo + hi) >>> 1;
    if (times[mid] <= frame) lo = mid;
    else hi = mid;
  }
  const width = out.length;
  const a = lo * width,
    b = hi * width;
  const t = lo === hi ? 0 : (frame - times[lo]) / (times[hi] - times[lo]);
  let left = 1 - t,
    right = t;
  if (width === 4 && t > 0) {
    let dot = 0;
    for (let i = 0; i < 4; i++) dot += values[a + i] * values[b + i];
    const cosine = Math.abs(dot);
    if (cosine < 0.9995) {
      const angle = Math.acos(cosine);
      const sin = Math.sin(angle);
      left = Math.sin(left * angle) / sin;
      right = Math.sin(right * angle) / sin;
    }
    if (dot < 0) right = -right;
  }
  for (let i = 0; i < width; i++) out[i] = values[a + i] * left + values[b + i] * right;
  return out;
}

function bindPose(m) {
  const det =
    m[0] * (m[5] * m[10] - m[6] * m[9]) - m[4] * (m[1] * m[10] - m[2] * m[9]) + m[8] * (m[1] * m[6] - m[2] * m[5]);
  return {
    local: m,
    position: [m[12], m[13], m[14]],
    scale: [
      Math.hypot(m[0], m[1], m[2]) * (det < 0 ? -1 : 1),
      Math.hypot(m[4], m[5], m[6]),
      Math.hypot(m[8], m[9], m[10]),
    ],
  };
}

const origin = bindPose(identity());

// Reuse local matrices and scratch vectors. Only animated components replace
// the bind pose. In particular, a translation-only key keeps the exact basis.
class LocalPose {
  matrix = identity();
  rotation = new Float32Array(4);
  position = new Float32Array(3);
  scale = new Float32Array(3);

  at(bind, curves, frame) {
    if (!curves) return bind.local;
    const [rotation, translation, scale] = curves;
    const p = translation ? sample(translation, frame, this.position) : bind.position;
    const s = scale ? sample(scale, frame, this.scale) : bind.scale;
    const out = this.matrix;
    if (rotation) {
      return writeTransform(out, p, sample(rotation, frame, this.rotation), s);
    }
    out.set(bind.local);
    if (scale) {
      for (let axis = 0; axis < 3; axis++) {
        const length = bind.scale[axis];
        const start = axis * 4;
        if (length === 0) {
          out[start + axis] = s[axis];
        } else {
          const ratio = s[axis] / length;
          for (let j = 0; j < 3; j++) out[start + j] *= ratio;
        }
      }
    }
    out.set(p, 12);
    return out;
  }
}

export class Skeleton {
  #bones;
  #joints = new Map();
  #clip;
  #tracks = new Map();
  #local = new LocalPose();
  #root = new LocalPose();

  constructor(bones) {
    this.skin = new Float32Array(16 * bones.length);
    this.world = bones.map(() => identity());
    this.#bones = bones.map(({ id, parent, local, inverse_bind }, i) => {
      this.#joints.set(id, this.world[i]);
      return {
        id,
        parent,
        bind: bindPose(local),
        inverse: inverse_bind,
        skin: this.skin.subarray(16 * i, 16 * (i + 1)),
      };
    });
    this.pose(null);
  }

  joint(id) {
    return this.#joints.get(id);
  }

  #bindClip(clip) {
    this.#clip = clip;
    this.#tracks.clear();
    for (const track of clip?.tracks ?? []) {
      const { bone, channel, times, values } = track;
      const index = channel % 3;
      if (channel < 0 || channel > 5 || !times.length || values.length !== times.length * (index === 0 ? 4 : 3))
        continue;
      if (!this.#tracks.has(bone)) this.#tracks.set(bone, []);
      this.#tracks.get(bone)[index] = track;
    }
  }

  // Evaluate the master first. A matching joint already includes all parent
  // and root transforms. Each part always uses its own inverse bind matrix.
  pose(clip, frame = 0, rootMotion = false, master = undefined) {
    if (clip !== this.#clip) this.#bindClip(clip);
    if (!Number.isFinite(frame)) frame = 0;
    const root = rootMotion ? this.#root.at(origin, this.#tracks.get(255), frame) : origin.local;
    for (let i = 0; i < this.#bones.length; i++) {
      const bone = this.#bones[i];
      const world = this.world[i];
      const shared = master?.joint(bone.id);
      if (shared) {
        world.set(shared);
      } else {
        const parent = bone.parent < 0 ? root : this.world[bone.parent];
        const local = this.#local.at(bone.bind, this.#tracks.get(bone.id), frame);
        multiply(world, parent, local);
      }
      multiply(bone.skin, world, bone.inverse);
    }
    return this;
  }
}
