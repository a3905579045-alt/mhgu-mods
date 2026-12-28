import { Skeleton, mul } from './pose.js';
import * as shaders from './shaders.js';

const tanFov = Math.tan(Math.PI / 10);
const clamp = (v, lo, hi) => Math.max(lo, Math.min(hi, v));
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const plus = (a, b, s) => a.map((v, i) => v + b[i] * s);
const at = (m, x, y, z, offset = 0) =>
  [0, 1, 2].map((i) => m[offset + i] * x + m[offset + i + 4] * y + m[offset + i + 8] * z + m[offset + i + 12]);

function program(gl, vertex, fragment) {
  const p = gl.createProgram();
  for (const [type, source] of [
    [gl.VERTEX_SHADER, vertex],
    [gl.FRAGMENT_SHADER, fragment],
  ]) {
    const shader = gl.createShader(type);
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw Error(gl.getShaderInfoLog(shader));
    gl.attachShader(p, shader);
    gl.deleteShader(shader);
  }
  gl.linkProgram(p);
  if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw Error(gl.getProgramInfoLog(p));
  const uniforms = {};
  for (let i = 0; i < gl.getProgramParameter(p, gl.ACTIVE_UNIFORMS); i++) {
    const { name } = gl.getActiveUniform(p, i);
    uniforms[name] = gl.getUniformLocation(p, name);
  }
  return {
    use() {
      gl.useProgram(p);
      return uniforms;
    },
  };
}

function axes(yaw, pitch) {
  const c = Math.cos(yaw),
    s = Math.sin(yaw),
    a = Math.sin(pitch),
    b = Math.cos(pitch);
  return [
    [c, 0, -s],
    [-s * a, b, -c * a],
    [s * b, a, c * b],
  ];
}

class Camera {
  target = [0, 80, 0];
  pitch = 0.14;
  yaw = 0.52;
  distance = 380;
  scale = 180;
  floor = 0;

  view(aspect) {
    const [x, y, z] = axes(this.yaw, this.pitch);
    const eye = plus(this.target, z, this.distance);
    const view = new Float32Array([
      x[0],
      y[0],
      z[0],
      0,
      x[1],
      y[1],
      z[1],
      0,
      x[2],
      y[2],
      z[2],
      0,
      -dot(x, eye),
      -dot(y, eye),
      -dot(z, eye),
      1,
    ]);
    const fov = [tanFov * aspect, tanFov];
    const near = this.distance / 500,
      far = this.distance + this.scale * 35;
    const projection = new Float32Array([
      1 / fov[0],
      0,
      0,
      0,
      0,
      1 / fov[1],
      0,
      0,
      0,
      0,
      (far + near) / (near - far),
      -1,
      0,
      0,
      (2 * near * far) / (near - far),
      0,
    ]);
    return { eye, fov, matrix: mul(projection, view), basis: [...x, ...y, ...z] };
  }

  controls(canvas, invalidate) {
    let drag;
    canvas.addEventListener('contextmenu', (e) => e.preventDefault());
    canvas.addEventListener('pointerdown', (e) => {
      canvas.setPointerCapture(e.pointerId);
      drag = { x: e.clientX, y: e.clientY, pan: e.button !== 0 || e.shiftKey };
    });
    canvas.addEventListener('lostpointercapture', () => {
      drag = null;
    });
    canvas.addEventListener('pointermove', (e) => {
      if (!drag) return;
      const dx = e.clientX - drag.x,
        dy = e.clientY - drag.y;
      drag.x = e.clientX;
      drag.y = e.clientY;
      if (drag.pan) {
        const [x, y] = axes(this.yaw, this.pitch);
        const s = (this.distance * 2 * tanFov) / canvas.clientHeight;
        this.target = plus(plus(this.target, x, -dx * s), y, dy * s);
      } else {
        this.yaw -= dx * 0.008;
        this.pitch = clamp(this.pitch + dy * 0.008, -1.55, 1.55);
      }
      invalidate();
    });
    canvas.addEventListener(
      'wheel',
      (e) => {
        e.preventDefault();
        const zoom = Math.exp(clamp(e.deltaY * (e.deltaMode ? 0.047 : 0.0013), -0.65, 0.65));
        this.distance = clamp(this.distance * zoom, this.scale * 0.012, this.scale * 40);
        invalidate();
      },
      { passive: false },
    );
  }

  // Fit the posed geometry, including root motion. Doing this on demand keeps
  // the camera still during playback and the skinning work on the GPU.
  fit(draws, aspect) {
    const min = [Infinity, Infinity, Infinity],
      max = [-Infinity, -Infinity, -Infinity];
    for (const { model, matrix, group, hidden, auxiliary } of draws) {
      for (const mesh of model.meshes) {
        if (mesh.auxiliary && !auxiliary) continue;
        if ((group != null && mesh.group !== group) || hidden?.includes(mesh.group)) continue;
        const { positions: p, weights: w, joints: j } = mesh;
        for (let i = 0; i < p.length; i += 3) {
          const x = p[i],
            y = p[i + 1],
            z = p[i + 2];
          let point;
          if (w.length) {
            point = [0, 0, 0];
            const base = (i / 3) * 4;
            for (let k = base; k < base + 4; k++) {
              if (w[k] > 0) point = plus(point, at(model.rig.skin, x, y, z, j[k] * 16), w[k]);
            }
            point = at(matrix, ...point);
          } else {
            point = at(matrix, x, y, z);
          }
          for (let a = 0; a < 3; a++) {
            min[a] = Math.min(min[a], point[a]);
            max[a] = Math.max(max[a], point[a]);
          }
        }
      }
    }
    if (!min.every(Number.isFinite)) return;
    this.target = min.map((x, i) => (x + max[i]) / 2);
    const spans = max.map((x, i) => x - min[i]);
    this.scale = Math.max(0.01, ...spans);
    this.floor = Math.abs(min[1]) < this.scale * 0.12 ? 0 : min[1];
    this.yaw = spans[2] > spans[1] ? 0.82 : 0.46;
    this.pitch = spans[2] > spans[1] ? 0.21 : 0.115;
    const [x, y, z] = axes(this.yaw, this.pitch);
    this.distance = this.scale * 0.45;
    for (let i = 0; i < 8; i++) {
      const v = spans.map((n, k) => ((i >> k) & 1 ? 0.5 : -0.5) * n);
      const size = Math.max(Math.abs(dot(v, x)) / aspect, Math.abs(dot(v, y)));
      this.distance = Math.max(this.distance, dot(v, z) + (size * 1.21) / tanFov);
    }
  }
}

function texture(gl, image, wrap = 'repeat') {
  const tex = gl.createTexture();
  gl.bindTexture(gl.TEXTURE_2D, tex);
  const mode = wrap === 'clamp' ? gl.CLAMP_TO_EDGE : gl.REPEAT;
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, mode);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, mode);
  if (image) {
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, image);
    gl.generateMipmap(gl.TEXTURE_2D);
  } else {
    gl.texImage2D(
      gl.TEXTURE_2D,
      0,
      gl.RGBA,
      1,
      1,
      0,
      gl.RGBA,
      gl.UNSIGNED_BYTE,
      new Uint8Array([255, 255, 255, 255]),
    );
  }
  return tex;
}

function shadowBuffer(gl) {
  const tex = gl.createTexture();
  gl.bindTexture(gl.TEXTURE_2D, tex);
  gl.texStorage2D(gl.TEXTURE_2D, 10, gl.R8, 512, 512);
  const buffer = gl.createFramebuffer();
  gl.bindFramebuffer(gl.FRAMEBUFFER, buffer);
  gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, tex, 0);
  gl.bindFramebuffer(gl.FRAMEBUFFER, null);
  return { buffer, tex };
}

function projector({ scale, floor, target: [x, , z] }) {
  const k = 1 / (scale * 1.25);
  return new Float32Array([
    k,
    0,
    0,
    0,
    -0.38 * k,
    -0.29 * k,
    0,
    0,
    0,
    k,
    0,
    0,
    (0.38 * floor - x) * k,
    (0.29 * floor - z) * k,
    0,
    1,
  ]);
}

function meshBuffer(gl, data, material, cleanup) {
  const vao = gl.createVertexArray();
  gl.bindVertexArray(vao);
  cleanup.push(() => gl.deleteVertexArray(vao));
  function buffer(values, target = gl.ARRAY_BUFFER) {
    const b = gl.createBuffer();
    gl.bindBuffer(target, b);
    gl.bufferData(target, values, gl.STATIC_DRAW);
    cleanup.push(() => gl.deleteBuffer(b));
    return b;
  }
  const pos = Float32Array.from(data.positions);
  const joints = Uint16Array.from(data.joints);
  const weights = Float32Array.from(data.weights);
  const attrs = [
    [pos, 3, gl.FLOAT],
    [Float32Array.from(data.normals), 3, gl.FLOAT],
    [Float32Array.from(data.uvs), 2, gl.FLOAT],
    [Uint8Array.from(data.colors), 4, gl.UNSIGNED_BYTE],
    [joints, 4, gl.UNSIGNED_SHORT],
    [weights, 4, gl.FLOAT],
  ];
  attrs.forEach(([array, width, type], location) => {
    if (!array.length) return;
    buffer(array);
    gl.enableVertexAttribArray(location);
    gl.vertexAttribPointer(location, width, type, type === gl.UNSIGNED_BYTE, 0, 0);
  });
  const indices = new Uint32Array(data.indices);
  const triangles = buffer(indices, gl.ELEMENT_ARRAY_BUFFER);
  let lines;
  function draw(wire) {
    gl.bindVertexArray(vao);
    if (wire && !lines) {
      const edges = new Uint32Array(indices.length * 2);
      for (let i = 0; i < indices.length; i += 3) {
        const a = indices[i],
          b = indices[i + 1],
          c = indices[i + 2];
        edges.set([a, b, b, c, c, a], 2 * i);
      }
      lines = buffer(edges, gl.ELEMENT_ARRAY_BUFFER);
    }
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, wire ? lines : triangles);
    gl.drawElements(wire ? gl.LINES : gl.TRIANGLES, indices.length * (wire ? 2 : 1), gl.UNSIGNED_INT, 0);
  }
  gl.bindVertexArray(null);
  return {
    draw,
    positions: pos,
    joints,
    weights,
    painted: !!data.colors.length,
    auxiliary: data.auxiliary,
    group: data.group,
    texture: material.texture,
    blend: material.blend || 'opaque',
    color: material.color || [1, 1, 1, 1],
    cutoff: material.alpha_cutoff ?? 0.45,
  };
}

const transparent = (mode) => mode !== 'opaque' && mode !== 'mask';

function blendMode(gl, mode) {
  gl.blendEquation(mode === 'subtract' ? gl.FUNC_REVERSE_SUBTRACT : gl.FUNC_ADD);
  if (mode === 'multiply') gl.blendFunc(gl.DST_COLOR, gl.ONE_MINUS_SRC_ALPHA);
  else if (mode === 'add' || mode === 'subtract') gl.blendFunc(gl.SRC_ALPHA, gl.ONE);
  else gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
}

export class Renderer {
  camera = new Camera();
  grid = true;
  bones = false;
  wire = false;
  ambient = 1;

  constructor(canvas, invalidate) {
    const gl = canvas.getContext('webgl2', { alpha: false, antialias: true });
    if (!gl) throw Error('浏览器未启用 WebGL 2，请开启硬件加速后重新打开。');
    this.gl = gl;
    this.canvas = canvas;
    this.mesh = program(gl, shaders.meshVertex, shaders.meshFragment);
    this.studio = program(gl, shaders.studioVertex, shaders.studioFragment);
    this.lines = program(gl, shaders.lineVertex, shaders.lineFragment);
    this.white = texture(gl);
    this.shadow = shadowBuffer(gl);
    this.lineBuffer = gl.createBuffer();
    this.camera.controls(canvas, invalidate);
    new ResizeObserver(invalidate).observe(canvas);
    canvas.addEventListener('webglcontextlost', (e) => e.preventDefault());
    canvas.addEventListener('webglcontextrestored', () => location.reload());
  }

  upload({ model, materials }, images) {
    const gl = this.gl,
      cleanup = [];
    const textures = new Map();
    const rig = new Skeleton(model.bones);
    const palette = gl.createTexture();
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, palette);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    gl.texStorage2D(gl.TEXTURE_2D, 1, gl.RGBA32F, 4, Math.max(1, model.bones.length));
    cleanup.push(() => gl.deleteTexture(palette));
    const meshes = model.meshes.map((mesh) => {
      const mat = materials[mesh.material];
      const path = mat?.texture?.key;
      const key = `${path}|${mat?.wrap}`;
      if (path && images.get(path) && !textures.has(key)) {
        const tex = texture(gl, images.get(path), mat.wrap);
        textures.set(key, tex);
        cleanup.push(() => gl.deleteTexture(tex));
      }
      return meshBuffer(gl, mesh, { ...mat, texture: textures.get(key) || this.white }, cleanup);
    });
    return {
      palette,
      rig,
      bones: model.bones,
      meshes,
      dispose() {
        for (const free of cleanup.splice(0)) free();
      },
    };
  }

  get aspect() {
    return Math.max(1, this.canvas.clientWidth) / Math.max(this.canvas.clientHeight, 1);
  }

  // Project the posed bones of the selected attachment target, using the
  // exact same transforms as the overlay and the skinning palette.
  pick(parent, event) {
    if (!this.bones || !parent?.state.visible) return;
    const box = this.canvas.getBoundingClientRect();
    const matrix = mul(this.camera.view(this.aspect).matrix, parent.matrix);
    let best,
      distance = 12;
    for (const model of parent.models) {
      for (const [i, m] of model.rig.world.entries()) {
        const x = m[12],
          y = m[13],
          z = m[14];
        const w = x * matrix[3] + y * matrix[7] + z * matrix[11] + matrix[15];
        if (w <= 0) continue;
        const [px, py] = at(matrix, x, y, z);
        const left = ((1 + px / w) * box.width) / 2,
          top = ((1 - py / w) * box.height) / 2;
        const d = Math.hypot(event.clientX - box.left - left, event.clientY - box.top - top);
        if (d < distance) {
          distance = d;
          best = { id: model.bones[i].id, left, top };
        }
      }
    }
    return best;
  }

  draw(draws, marker) {
    const { gl, canvas, camera } = this;
    const ratio = Math.min(2, window.devicePixelRatio || 1);
    const w = Math.max(1, Math.round(canvas.clientWidth * ratio)),
      h = Math.max(1, Math.round(canvas.clientHeight * ratio));
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w;
      canvas.height = h;
    }
    const view = camera.view(w / h);
    const solid = [],
      translucent = [],
      uploaded = new Set();
    gl.activeTexture(gl.TEXTURE1);
    for (const item of draws) {
      const { model, group, hidden } = item;
      if (!uploaded.has(model) && model.bones.length) {
        gl.bindTexture(gl.TEXTURE_2D, model.palette);
        gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, 4, model.bones.length, gl.RGBA, gl.FLOAT, model.rig.skin);
        uploaded.add(model);
      }
      for (const mesh of model.meshes) {
        if (mesh.auxiliary && !item.auxiliary) continue;
        if ((group != null && group !== mesh.group) || hidden?.includes(mesh.group)) continue;
        const mode = item.blend || mesh.blend;
        const queue = transparent(mode) || item.color[3] < 1 ? translucent : solid;
        queue.push({ item, mesh, mode });
      }
    }
    gl.activeTexture(gl.TEXTURE0);
    const u = this.mesh.use();
    gl.uniform1i(u.albedo, 0);
    gl.uniform1i(u.palette, 1);
    gl.uniform3fv(u.eye, view.eye);
    gl.uniform1f(u.ambient, this.ambient);
    gl.uniform1i(u.wire, this.wire);
    gl.disable(gl.BLEND);
    gl.disable(gl.DEPTH_TEST);
    gl.depthMask(true);
    const projection = projector(camera);
    const pass = (queue, shadow) => {
      gl.uniform1i(u.shadow, shadow);
      gl.uniformMatrix4fv(u.camera, false, shadow ? projection : view.matrix);
      for (const { mesh, item, mode } of queue) {
        gl.uniformMatrix4fv(u.world, false, item.matrix);
        gl.uniform1i(u.skinned, !!mesh.weights.length);
        gl.uniform1i(u.painted, mesh.painted && !!item.fx);
        gl.uniform1i(u.unlit, !!item.fx || mode === 'add' || mode === 'subtract');
        gl.uniform1i(u.mask, mode === 'mask');
        gl.uniform1i(u.solid, !transparent(mode));
        gl.uniform1f(u.cutoff, mesh.cutoff);
        gl.uniform4fv(
          u.tint,
          item.color.map((v, i) => v * mesh.color[i]),
        );
        gl.uniform2fv(u.scroll, item.uv || [0, 0]);
        gl.uniform2fv(u.uvScale, item.uvScale || [1, 1]);
        gl.activeTexture(gl.TEXTURE1);
        gl.bindTexture(gl.TEXTURE_2D, item.model.palette);
        gl.activeTexture(gl.TEXTURE0);
        gl.bindTexture(gl.TEXTURE_2D, mesh.texture);
        if (!shadow) blendMode(gl, mode);
        mesh.draw(this.wire && !shadow);
      }
    };
    if (this.grid) {
      gl.bindFramebuffer(gl.FRAMEBUFFER, this.shadow.buffer);
      gl.viewport(0, 0, 512, 512);
      gl.clearColor(0, 0, 0, 0);
      gl.clear(gl.COLOR_BUFFER_BIT);
      pass(solid, true);
      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      gl.bindTexture(gl.TEXTURE_2D, this.shadow.tex);
      gl.generateMipmap(gl.TEXTURE_2D);
    }
    gl.viewport(0, 0, w, h);
    gl.clear(gl.DEPTH_BUFFER_BIT);
    const s = this.studio.use();
    gl.bindVertexArray(null);
    gl.bindTexture(gl.TEXTURE_2D, this.shadow.tex);
    gl.uniform1i(s.shade, 0);
    gl.uniform1i(s.grid, this.grid);
    gl.uniform1f(s.floorY, camera.floor);
    gl.uniform1f(s.scale, camera.scale);
    gl.uniform1f(s.spacing, Math.pow(10, Math.round(Math.log10(camera.scale / 9))));
    gl.uniform3fv(s.target, camera.target);
    gl.uniform3fv(s.eye, view.eye);
    gl.uniform2fv(s.fov, view.fov);
    gl.uniformMatrix3fv(s.basis, false, view.basis);
    gl.uniformMatrix4fv(s.projector, false, projection);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.enable(gl.DEPTH_TEST);
    gl.depthFunc(gl.LEQUAL);
    this.mesh.use();
    pass(solid, false);
    gl.depthMask(false);
    gl.enable(gl.BLEND);
    pass(translucent, false);
    gl.disable(gl.DEPTH_TEST);
    gl.bindVertexArray(null);
    if (this.bones || marker) {
      blendMode(gl, 'alpha');
      this.overlay(draws, view.matrix, marker);
    }
    gl.disable(gl.BLEND);
    gl.depthMask(true);
  }

  overlay(draws, matrix, marker) {
    const gl = this.gl,
      u = this.lines.use();
    gl.uniformMatrix4fv(u.camera, false, matrix);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.lineBuffer);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 0, 0);
    const draw = (data, color, mode) => {
      if (!data.length) return;
      gl.uniform4fv(u.tint, color);
      gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(data), gl.DYNAMIC_DRAW);
      gl.drawArrays(mode, 0, data.length / 3);
    };
    if (this.bones) {
      const lines = [],
        points = [];
      for (const { fx, model, matrix: base, part } of draws) {
        if (fx || part) continue;
        const joints = model.rig.world.map((m) => at(base, m[12], m[13], m[14]));
        model.bones.forEach((b, i) => {
          points.push(...joints[i]);
          if (b.parent >= 0) lines.push(...joints[i], ...joints[b.parent]);
        });
      }
      draw(lines, [0.4, 1, 0.87, 0.95], gl.LINES);
      draw(points, [1, 0.78, 0.31, 0.94], gl.POINTS);
    }
    if (marker) {
      const center = at(marker, 0, 0, 0);
      const colors = [
        [1, 0.27, 0.28, 1],
        [0.35, 1, 0.45, 1],
        [0.3, 0.63, 1, 1],
      ];
      for (let axis = 0; axis < 3; axis++) {
        const p = [0, 0, 0];
        p[axis] = this.camera.distance * 0.032;
        draw([...center, ...at(marker, ...p)], colors[axis], gl.LINES);
      }
      draw(center, [1, 1, 1, 1], gl.POINTS);
    }
    gl.disableVertexAttribArray(0);
  }
}
