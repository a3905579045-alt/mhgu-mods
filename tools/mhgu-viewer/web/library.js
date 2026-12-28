import { request, file } from './scene.js';

export const $ = (id) => document.getElementById(id);
export function node(tag, cls, text) {
  const el = document.createElement(tag);
  if (cls) el.className = cls;
  if (text != null) el.textContent = text;
  return el;
}
export function icon(id, small = true) {
  const ns = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(ns, 'svg');
  svg.setAttribute('class', small ? 'ico ico-sm' : 'ico');
  svg.setAttribute('aria-hidden', 'true');
  const use = document.createElementNS(ns, 'use');
  use.setAttribute('href', `#ico-${id}`);
  svg.append(use);
  return svg;
}
export function button(cls, title, action, text) {
  const b = node('button', cls, text);
  b.title = title;
  b.setAttribute('aria-label', title);
  b.onclick = action;
  return b;
}

const kinds = { mod: 'model', tex: 'texture', efl: 'effect', pel: 'effect', scene: 'scene', lmt: 'motion' };
const filters = { model: 'mod', texture: 'tex', effect: 'effect', motion: 'lmt', scene: 'scene', all: '' };
const list = $('assetList'),
  source = $('assetSource'),
  search = $('assetSearch');
const tabs = [...$('assetFilterTabs').children];

export class Library {
  filter = 'model';
  active = '';
  sceneKey = '';
  serial = 0;

  constructor(open, notify) {
    this.open = open;
    this.notify = notify;
    let timeout;
    search.oninput = () => {
      clearTimeout(timeout);
      timeout = setTimeout(() => this.search(), 120);
    };
    source.onchange = () => this.search();
    for (const tab of tabs) {
      tab.onclick = () => {
        this.filter = tab.dataset.filter;
        this.search();
      };
    }
    list.onscroll = () => {
      if (
        list.scrollHeight - list.clientHeight - list.scrollTop < 200 &&
        !this.loading &&
        this.offset < this.total
      )
        this.search(this.offset);
    };
    $('assetStatus').onclick = () =>
      notify(
        this.info.warnings.length
          ? this.info.warnings.slice(0, 4).join('\n')
          : `${Object.keys(this.info.sources).length} 个本地来源 · 只读`,
      );
  }

  sources(info) {
    this.info = info;
    $('filterScene').hidden = !info.scenes.length;
    if (this.filter === 'scene' && !info.scenes.length) this.filter = 'model';
    const previous = source.value;
    source.replaceChildren(new Option('全部来源', ''));
    for (const [name, count] of Object.entries(info.sources)) {
      source.add(new Option(`${name}  ·  ${count.toLocaleString()}`, name));
    }
    source.value = Object.hasOwn(info.sources, previous) ? previous : '';
    return this.search();
  }

  get selected() {
    return this.filter === 'scene' ? this.sceneKey : this.active;
  }

  focus(key) {
    this.active = key;
    for (const row of list.children) {
      const selected = row.dataset.key === this.selected;
      row.setAttribute('aria-selected', selected);
      row.classList.toggle('is-active', selected);
    }
  }

  async search(offset = 0) {
    const serial = ++this.serial;
    this.loading = true;
    const kind = filters[this.filter];
    for (const t of tabs) {
      const on = t.dataset.filter === this.filter;
      t.setAttribute('aria-selected', on);
      t.classList.toggle('is-active', on);
    }
    $('assetStatus').textContent = '读取中…';
    try {
      const q = new URLSearchParams({ q: search.value.trim(), source: source.value, kind, offset });
      const page = await request(`/api/assets?${q}`);
      if (serial !== this.serial) return;
      if (!offset) {
        list.replaceChildren();
        list.scrollTop = 0;
      }
      this.offset = offset + page.items.length;
      this.total = page.total;
      $('assetCount').textContent = page.total.toLocaleString();
      $('assetStatus').textContent = this.info.warnings.length
        ? `${this.info.warnings.length} 条提示`
        : '本地索引';
      const rows = document.createDocumentFragment();
      for (const a of page.items) rows.append(this.row(a));
      list.append(rows);
    } catch (e) {
      this.notify(e.message, true);
      $('assetStatus').textContent = '读取失败';
    } finally {
      if (serial === this.serial) this.loading = false;
    }
  }

  row(asset) {
    const { name, pack, key, source, kind } = asset;
    const type = kinds[kind];
    const row = node('div', 'asset-row');
    row.dataset.key = key;
    row.setAttribute('role', 'option');
    row.setAttribute('aria-selected', key === this.selected);
    row.classList.toggle('is-active', key === this.selected);
    const info = node('span', 'asset-info');
    const full = `${(asset.label ? `${asset.label}\n` : '') + source}  /  ${pack || '散装资源'}\n${key.split('|').at(-1)}`;
    const action = {
      model: '预览模型', motion: '绑定到当前模型', effect: '预览特效', texture: '查看贴图', scene: '播放场景预设',
    }[type];
    const select = button('asset-button', `${full}\n${action}`, () => this.open(asset, false));
    const mark = node('span', `asset-type-icon asset-type-icon--${type}`);
    mark.append(icon(type === 'scene' ? 'play' : `type-${type}`, false));
    const path = pack || name.split('/').slice(0, -1).join('/');
    const named = asset.label && type === 'model' && !name.startsWith('effect/');
    const caption = type === 'scene' ? asset.label : named ? asset.label.split(' / ')[0] : file(key);
    const folder = (source === 'MHGU' ? '' : `${source} · `) + (path || source);
    info.append(
      node('span', 'asset-name', caption),
      node('span', 'asset-path', type === 'scene' ? name : named ? file(key) : folder),
    );
    select.append(mark, info);
    row.append(select);
    if (type === 'effect' || type === 'model') {
      const add = button('asset-add', `作为新层添加 ${file(key)}`, () => this.open(asset, true), '＋');
      row.append(add);
    }
    return row;
  }
}
