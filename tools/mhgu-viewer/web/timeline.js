import { file, endFrame, span, FPS } from './scene.js';

const $ = (id) => document.getElementById(id);

export class Timeline {
  frame = 0;
  end = 0;
  loop = true;
  playing = false;
  solo = false;
  start = 0;
  stop = 0;
  loopFrom = 0;

  constructor(invalidate, select) {
    this.invalidate = invalidate;
    this.select = select;
    $('btnPlay').onclick = () => this.play(true);
    $('btnPause').onclick = () => this.play(false);
    $('btnLoop').onclick = () => this.repeat(!this.loop);
    $('btnSolo').onclick = () => {
      this.solo = !this.solo;
      this.range();
      this.seek(this.start, false);
      this.play(true);
    };
    $('btnPrevFrame').onclick = () => this.step(-1);
    $('btnNextFrame').onclick = () => this.step(1);
    $('btnGotoStart').onclick = () => this.seek(this.start);
    $('timelineScrubber').oninput = (e) => this.seek(+e.target.value);
    $('timelineFrameInput').onchange = (e) => {
      this.seek(Math.round(+e.target.value));
      e.target.value = this.frame;
    };
    const tracks = $('timelineTracks');
    const scrub = (e) => {
      const bounds = tracks.getBoundingClientRect();
      this.seek(Math.round((this.end * (e.clientX - bounds.left)) / bounds.width));
    };
    tracks.onpointerdown = (e) => {
      const row = e.target.closest('[data-id]');
      if (row) this.select(+row.dataset.id);
      tracks.setPointerCapture(e.pointerId);
      scrub(e);
    };
    tracks.onpointermove = (e) => {
      if (tracks.hasPointerCapture(e.pointerId)) scrub(e);
    };
    new ResizeObserver(() => this.ruler()).observe($('timelineRuler'));
    this.play(false);
  }

  repeat(value) {
    this.loop = value;
    $('btnLoop').classList.toggle('is-active', value);
    $('btnLoop').setAttribute('aria-pressed', value);
  }

  play(value) {
    if (value && (this.frame >= this.stop || this.frame < this.start)) this.seek(this.start);
    this.playing = !!(this.end && value);
    $('btnPlay').hidden = this.playing;
    $('btnPause').hidden = !this.playing;
    this.invalidate();
  }

  step(delta) {
    this.seek(Math.floor(this.frame) + delta);
  }

  seek(frame, pause = true) {
    if (pause) this.play(false);
    this.frame = Math.min(this.end, Math.max(0, frame));
    this.readout();
    this.invalidate();
  }

  tick(dt) {
    if (!this.playing) return;
    this.frame += dt * FPS * Number($('timelineSpeed').value);
    if (this.frame >= this.stop + 1) {
      if (this.loop) this.frame = this.loopFrom + ((this.frame - this.stop - 1) % (this.stop + 1 - this.loopFrom));
      else {
        this.frame = this.stop;
        this.play(false);
      }
    }
    this.readout();
  }

  readout() {
    const f = Math.floor(this.frame);
    const cues = $('sceneCues').children;
    for (let i = 0; i < cues.length; i++) {
      const active = f >= +cues[i].dataset.frame && (!cues[i + 1] || f < +cues[i + 1].dataset.frame);
      cues[i].classList.toggle('is-active', active);
    }
    if (document.activeElement !== $('timelineFrameInput')) $('timelineFrameInput').value = f;
    $('timelineScrubber').value = f;
    $('timecode').textContent = `${(f / FPS).toFixed(2)} s`;
    const fraction = f / (this.end || 1);
    $('timelinePlayhead').style.left = `calc(${100 * fraction}% + ${8 - fraction * 16}px)`;
  }

  ruler() {
    const marks = $('timelineRulerMarks');
    const width = marks.clientWidth;
    if (!width) return;
    const wanted = Math.max(1, (66 * this.end) / width);
    const power = 10 ** Math.floor(Math.log10(wanted));
    const step = power * ([1, 2, 5, 10].find((v) => v * power >= wanted) || 10);
    const pct = (100 * step) / (this.end || 1);
    marks.replaceChildren();
    for (let f = 0; f <= this.end; f += step) {
      if (f > 0 && (1 - f / this.end) * width < 30) continue;
      const label = document.createElement('span');
      label.textContent = f;
      label.style.left = `${(100 * f) / (this.end || 1)}%`;
      marks.append(label);
    }
    document.querySelector('.timeline-ruler-ticks').style.backgroundSize = `${pct}% 10px,${pct / 5}% 5px`;
  }

  range() {
    const active = this.active;
    const available = !!(active && span(active) > 0);
    $('btnSolo').disabled = !available;
    const single = this.solo && available;
    $('btnSolo').classList.toggle('is-active', single);
    $('btnSolo').setAttribute('aria-pressed', single);
    this.start = single ? active.state.start : 0;
    this.stop = single ? this.start + span(active) - 1 : this.end;
    const loop = single ? active.clip?.loop_frame : this.sceneLoop;
    this.loopFrom = loop != null && this.start + loop <= this.stop ? this.start + loop : this.start;
  }

  update(layers, active) {
    this.end = endFrame(layers);
    if (!layers.length) this.solo = false;
    this.active = active;
    const tracksWithTime = layers.filter((l) => span(l) > 0);
    this.sceneLoop =
      tracksWithTime.length === 1 && !tracksWithTime[0].state.start ? tracksWithTime[0].clip?.loop_frame : 0;
    this.range();
    $('timelineFrameInput').max = this.end;
    $('timelineTotalFrames').textContent = this.end;
    $('timelineScrubber').max = this.end;
    for (const name of ['btnPlay', 'btnGotoStart', 'btnPrevFrame', 'btnNextFrame', 'timelineScrubber']) {
      $(name).disabled = !this.end;
    }
    if (!this.end) this.play(false);
    this.ruler();
    this.seek(this.frame, false);
    const tracks = $('timelineTracks');
    tracks.replaceChildren();
    for (const layer of layers) {
      const { state, clip } = layer;
      if (!span(layer)) continue;
      const row = document.createElement('div');
      const isMotion = !!clip;
      row.className = `track ${isMotion ? 'motion' : layer.type}`;
      row.dataset.id = state.id;
      row.classList.toggle('selected', active === layer);
      row.classList.toggle('muted', !state.visible);
      const bar = document.createElement('div');
      bar.className = 'track-bar';
      bar.style.left = `${(100 * state.start) / (this.end + 1)}%`;
      bar.style.width = `${(100 * span(layer)) / (this.end + 1)}%`;
      const label = document.createElement('span');
      label.textContent =
        (isMotion ? '动作  ' : layer.type === 'model' ? '模型  ' : '特效  ') +
        (state.label || (!isMotion && layer.label ? layer.label : file(state.motion || state.key))) +
        (state.slot != null && !state.label ? `  /  ${state.slot}` : '');
      bar.title = `${label.textContent}   ${state.start} – ${state.start + span(layer) - 1} f`;
      bar.append(label);
      for (const evt of clip?.events.slice(0, 600) ?? []) {
        if (evt.frame >= span(layer)) continue;
        const tick = document.createElement('i');
        tick.style.left = `${(100 * evt.frame) / span(layer)}%`;
        tick.title = `${evt.frame} f · 事件组 ${evt.group} · 位 ${evt.kind}`;
        bar.append(tick);
      }
      row.append(bar);
      tracks.append(row);
    }
  }
}
