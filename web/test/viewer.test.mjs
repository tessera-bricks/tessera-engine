// The loading logic of <tessera-viewer>, with a fake page and a fake wasm module.
//   node --test web/test/viewer.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { registerHooks } from 'node:module';

const fake = new URL('./fake-pkg.mjs', import.meta.url).href;
registerHooks({ resolve: (spec, context, next) => (spec === './pkg/tessera_web.js' ? { url: fake, shortCircuit: true } : next(spec, context)) });

const node = () => ({ classList: { add() {}, remove() {} }, className: '', textContent: '', querySelector: () => node(), addEventListener() {}, getBoundingClientRect: () => ({ width: 10, height: 10 }) });
globalThis.window = { devicePixelRatio: 1 };
globalThis.document = { createElement: () => ({ content: { cloneNode: () => null } }) };
globalThis.ResizeObserver = globalThis.IntersectionObserver = class { observe() {} disconnect() {} };
const frames = new Map();
let nextFrame = 1;
globalThis.requestAnimationFrame = (f) => { frames.set(nextFrame, f); return nextFrame++; };
globalThis.cancelAnimationFrame = (id) => frames.delete(id);
let Element;
globalThis.customElements = { get: () => undefined, define: (_, c) => { Element = c; } };
globalThis.HTMLElement = class extends EventTarget {
  #attributes = new Map();
  isConnected = true;
  attachShadow() { const parts = { canvas: node(), '.loader': node(), '.text': node(), '.perf': node(), '.overlay': node() }; return { append() {}, querySelector: (s) => parts[s] }; }
  getAttribute(n) { return this.#attributes.get(n) ?? null; }
  hasAttribute(n) { return this.#attributes.has(n); }
  setAttribute(n, v) { const old = this.getAttribute(n); this.#attributes.set(n, String(v)); this.attributeChangedCallback?.(n, old, String(v)); }
};
console.error = () => {};

// URL -> body; a body given as a promise holds the response back
const files = new Map();
globalThis.fetch = async (url, { signal } = {}) => {
  signal?.throwIfAborted();
  const known = files.has(url) || url.endsWith('LDConfig.ldr');
  const body = (await files.get(url)) ?? '';
  signal?.throwIfAborted();
  return { ok: known, status: known ? 200 : 404, text: async () => body, arrayBuffer: async () => new TextEncoder().encode(body).buffer };
};
const gate = () => { let open; const promise = new Promise((r) => { open = r; }); return { promise, open }; };
const turn = () => new Promise((r) => setTimeout(r, 10));

await import('../src/tessera-viewer.js');
const { viewers } = await import(fake);

function mount(attributes) {
  const el = new Element();
  for (const [n, v] of Object.entries(attributes)) el.setAttribute(n, v);
  el.connectedCallback();
  return el;
}
const once = (el, name) => new Promise((r) => el.addEventListener(name, (e) => r(e.detail), { once: true }));

test('a newer model wins over one still loading', async () => {
  const slow = gate();
  files.set('/a.ldr', 'A needs:a.dat');
  files.set('/ldraw/parts/a.dat', slow.promise);
  files.set('/b.ldr', 'B');
  const el = mount({ src: '/a.ldr' });
  await turn();
  el.setAttribute('src', '/b.ldr');
  await el.whenReady();
  slow.open('0 a');
  await turn();
  const v = viewers.at(-1);
  assert.equal(v.model, 'B');
  assert.ok(!v.log.includes('model A'), v.log.join());
});

test('after a failed first load, another src works', async () => {
  const el = mount({ src: '/nothing.ldr', stage: 'plateau' });
  await once(el, 'tessera-error');
  await assert.rejects(el.whenReady());
  assert.ok(frames.size > 0, 'the viewer draws even so');
  files.set('/b.ldr', 'B');
  el.setAttribute('src', '/b.ldr');
  await el.whenReady();
  const v = viewers.at(-1);
  assert.equal(v.model, 'B');
  assert.ok(v.log.includes('stage plateau'), 'the attributes dress the first model shown');
});

test('an archive gives its model, then the rest', async () => {
  files.set('/a.tsra?v=1', 'A');
  files.set('/s.json', 'S');
  const el = mount({ src: '/a.tsra?v=1', scene: '/s.json' });
  await el.whenReady();
  assert.deepEqual(viewers.at(-1).log, ['open', 'model A', 'apply', 'scene S']);
  await el.loadArchive(new TextEncoder().encode('empty'));
  assert.deepEqual(viewers.at(-1).log.slice(-2), ['open', 'apply']);
});

test('an archive without a model needs one already there', async () => {
  files.set('/e.tsra', 'empty');
  const el = mount({ src: '/e.tsra' });
  assert.match((await once(el, 'tessera-error')).message, /no model/);
});

test('off the page nothing is drawn; destroyed, the viewer is freed and left alone', async () => {
  const slow = gate();
  files.set('/b.ldr', 'B');
  const el = mount({ src: '/b.ldr' });
  await el.whenReady();
  frames.clear();
  el.connectedCallback();
  assert.equal(frames.size, 1);
  el.disconnectedCallback();
  assert.equal(frames.size, 0);
  files.set('/c.ldr', slow.promise);
  el.setAttribute('src', '/c.ldr');
  el.destroy();
  slow.open('C');
  await turn();
  const v = viewers.at(-1);
  assert.ok(v.freed);
  assert.equal(v.model, 'B');
  await assert.rejects(el.play(), /destroyed/);
});

test('the quality attribute and setQuality reach the viewer', async () => {
  files.set('/q.mpd', 'q');
  const el = new Element();
  el.setAttribute('src', '/q.mpd');
  el.setAttribute('quality', 'eco');
  el.connectedCallback();
  await el.whenReady();
  assert.ok(el.viewer.log.includes('quality eco'), 'set from the start');
  await el.setQuality('balanced');
  assert.equal(el.viewer.log.at(-1), 'quality balanced');
});
