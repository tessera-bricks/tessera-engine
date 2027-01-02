// <tessera-viewer>: the Tessera viewer as an HTML element. No UI of its own beyond the loader: the
// page decides what to build around it (buttons, a timeline, a menu) and drives it through methods
// and events.
//
//   <script type="module" src="tessera-viewer.js"></script>
//   <tessera-viewer src="/models/car.mpd" ldraw="/ldraw" manifest="/ldraw-files.txt"
//                   stage="plateau" timeline="/car.timeline.json" autoplay></tessera-viewer>
//
// Attributes (all optional but `src`):
//   src         the model (.ldr / .mpd / .dat) or a .tsra archive; changing it loads another one
//   ldraw       where the LDraw library is served from (default /ldraw)
//   manifest    list of the library's files (web/ldraw-manifest.sh): no 404 while loading
//   stage       a setting (sky, ground, lights): see stagePresets()
//   timeline    an animation saved by the Studio (JSON); `autoplay` starts it
//   scene       a scene file saved by the Studio: setting, shooting cameras and animation
//   loader      URL of the loader animation (default: loader.svg next to this file)
//   interactive "false" turns the mouse off (orbit, pan, wheel zoom)
//   edges, conditional  "true" / "false": outline and conditional lines, whatever the setting. Left
//               out, they follow the setting (drawn on the plain backdrop, hidden in a setting)
//   environment URL of an HDRI panorama (Radiance .hdr, equirectangular): sky, ambient light and reflections
//   look        how the model is drawn: "color" (default), "clay", "bfc" (green front, red back) or "facets"
//   clay-color  the colour of the clay look: "#rrggbb" (default "#d9d5cc")
//   (tessera-viewer-debug.js, a separate file: attachDebug(element) draws a debug panel over the viewer)
//   perf        "true": a small readout of the frame rate and the drawing time over the canvas (also setPerf(), getPerf())
//   pick        "true": a click (not a drag) on the model fires `tessera-pick` with the part under it
//   backend     "gl" for WebGL2, "webgpu" for WebGPU. Left out: WebGPU where it gives a device, else WebGL2;
//               always WebGL2 on WebKit (Safari, and every browser of an iPhone), which draws large models
//               much faster with it
//   quality     "quality" (default), "balanced" or "eco": for phones and batteries. Below "quality" the canvas
//               follows at most 2 device pixels per CSS pixel; set it back to "quality" before saving a picture
//
// Events (CustomEvent on the element):
//   tessera-progress  detail { phase: 'wasm' | 'model' | 'library' | 'environment', files?, requested? }
//   tessera-ready     detail { backend, parts, steps, ms }; again for every model loaded
//   tessera-error     detail { message }
//   tessera-pick      with the `pick` attribute: a click on the model, detail { part | null, x, y } (see pick())
//   tessera-time      while an animation plays (about 10 per second), detail { time, duration }
//
// Methods (they wait for the viewer to be ready): whenReady(), play(), pause(), seek(s), setLoop(b),
// loadTimeline(json), setStage(name), setStageParam(id, value), setEnvironment(url), stagePresets(), setStep(n), setEdges(b), setConditional(b),
// setSky(b), setQuality(name), getCamera(), setCamera({target, distance, yaw, pitch, fov}), reframe(),
// addShotCamera(), shotCameras(), deleteShotCamera(i), lookThrough(i), setSplit(b), setStereo(mode, separation),
// setPerf(on), getPerf(), pick(x, y), getParts(), getShotCamera(i), updateShotCamera(i, fields), aimShotCamera(i), capture(options), download(options),
// setLook(name), getLook(), setClayColor(color), getClayColor(), getState(), getTimeline(), getStage(), explodeFromGround(),
// loadScene(json), loadArchive(urlOrBytes), compositions(), lookComposition(id), destroy().
//
// Taken off the page the element stops drawing, and resumes when put back; `destroy()` frees the
// viewer and its GPU resources for good.

import init, { Viewer } from './pkg/tessera_web.js';
import { loadColors, loadManifest, loadModel } from './ldraw-loader.js';

/** "#rrggbb", "rrggbb" or a number: 0xRRGGBB. */
function parseColor(color) {
  const n = typeof color === 'number' ? color : parseInt(String(color).replace(/^#/, ''), 16);
  if (!Number.isFinite(n)) throw new Error(`not a colour: ${color}`);
  return n & 0xffffff;
}

let wasm = null; // the module is instantiated once for the whole page
const ensureWasm = () => (wasm ??= init());

const DEFAULT_LOADER = new URL('./loader.svg', import.meta.url).href;

const TEMPLATE = document.createElement('template');
TEMPLATE.innerHTML = `
<style>
  :host { display: block; position: relative; min-height: 120px; background: #14161a; overflow: hidden; }
  canvas { position: absolute; inset: 0; width: 100%; height: 100%; display: block; touch-action: none; cursor: grab; outline: none; }
  canvas:active { cursor: grabbing; }
  :host([interactive="false"]) canvas { cursor: default; pointer-events: none; }
  .overlay { position: absolute; inset: 0; pointer-events: none; overflow: hidden; }
  .perf { position: absolute; top: 6px; left: 6px; padding: 2px 7px; border-radius: 4px; background: rgba(0,0,0,.6); color: #cfd4dc; font: 11px ui-monospace, monospace; pointer-events: none; }
  .perf[hidden] { display: none; }
  .loader { position: absolute; inset: 0; display: grid; place-content: center; justify-items: center; gap: 8px;
            color: #8b93a1; font: 12px system-ui, sans-serif; background: #14161a; transition: opacity .3s; }
  .loader.done { opacity: 0; pointer-events: none; }
  .loader img { width: min(35%, 160px); height: auto; }
  .loader .err { color: #ff8a80; max-width: 80%; text-align: center; }
</style>
<canvas tabindex="0"></canvas>
<div class="overlay"></div>
<div class="perf" hidden></div>
<div class="loader"><img alt=""><div class="text"></div></div>`;

const WEBKIT = navigator.vendor === 'Apple Computer, Inc.';
let hidingGpu = 0;

/**
 * Runs `create` with `navigator.gpu` out of sight, so that the renderer takes WebGL2. It comes back once
 * the last viewer being created this way is done: the rest of the page may want WebGPU.
 */
async function withoutWebGpu(create) {
  if (hidingGpu++ === 0) Object.defineProperty(navigator, 'gpu', { value: undefined, configurable: true });
  try {
    return await create();
  } finally {
    if (--hidingGpu === 0) delete navigator.gpu;
  }
}

/**
 * Whether WebGPU gives a device: a browser can have `navigator.gpu` and no adapter behind it (GPU on a block
 * list, Linux, a virtual machine). Asked before the viewer is created: once a canvas has a WebGPU context, it
 * cannot give a WebGL2 one any more.
 */
async function webGpuWorks() {
  try {
    const device = await (await navigator.gpu?.requestAdapter())?.requestDevice();
    device?.destroy();
    return !!device;
  } catch {
    return false;
  }
}

export class TesseraViewer extends HTMLElement {
  static observedAttributes = ['src', 'stage', 'scene', 'edges', 'conditional', 'environment', 'quality', 'look', 'clay-color', 'pick', 'perf'];

  #canvas; #loaderBox; #loaderText; #perfBox; #overlay; #frameListeners = [];
  #frames = []; #drawMs = 0; #perfTimer = null;
  #viewer = null; #ready; #resolveReady; #rejectReady;
  #dirty = true; #visible = true; #lastTime = 0; #started = false; #lastDraw = 0;
  #manifest = null; #manifestUrl = null;
  #abort = null; #observers = []; #frame = null;
  #failed = false; #dressed = false; #destroyed = false;

  constructor() {
    super();
    const root = this.attachShadow({ mode: 'open' });
    root.append(TEMPLATE.content.cloneNode(true));
    this.#canvas = root.querySelector('canvas');
    this.#loaderBox = root.querySelector('.loader');
    this.#loaderText = root.querySelector('.text');
    this.#perfBox = root.querySelector('.perf');
    this.#overlay = root.querySelector('.overlay');
    this.#newReady();
  }

  #newReady() {
    this.#failed = false;
    this.#ready = new Promise((res, rej) => { this.#resolveReady = res; this.#rejectReady = rej; });
    this.#ready.catch(() => {}); // reported through the event; an unused rejection must not be noisy
  }

  connectedCallback() {
    if (this.#destroyed) return;
    if (this.#started) { if (this.#viewer) this.#loop(); return; }
    this.#started = true;
    this.#loaderBox.querySelector('img').src = this.getAttribute('loader') || DEFAULT_LOADER;
    this.#start();
  }

  disconnectedCallback() {
    cancelAnimationFrame(this.#frame);
    this.#frame = null;
  }

  attributeChangedCallback(name, oldValue, value) {
    if (!this.#viewer || oldValue === value) return;
    if (name === 'src') this.#load();
    if (name === 'scene' && value) this.#do(() => this.#loadSceneUrl(value)).catch((e) => this.#fail(e));
    if (name === 'stage') { this.#viewer.set_stage(value || 'none'); this.#dirty = true; }
    if (name === 'environment' && value) this.setEnvironment(value).catch((e) => this.#fail(e));
    if (name === 'edges' || name === 'conditional') { this.#applyLines(); this.#dirty = true; }
    if (name === 'quality') this.#applyQuality();
    if (name === 'perf') this.#showPerf();
    if (name === 'look' || name === 'clay-color') { this.#applyLook(); this.#dirty = true; }
  }

  // ------------------------------------------------------------------ loading

  #say(text) { this.#loaderText.textContent = text; }
  #emit(name, detail = {}) { this.dispatchEvent(new CustomEvent(name, { detail })); }
  #progress(detail, text) { this.#say(text); this.#emit('tessera-progress', detail); }

  #fail(e) {
    const message = String(e?.message ?? e);
    this.#loaderBox.classList.remove('done');
    this.#loaderText.className = 'text err';
    this.#say(message);
    this.#emit('tessera-error', { message });
    this.#failed = true;
    this.#rejectReady(e);
    console.error(e);
  }

  /** Creates the viewer, which draws and listens from then on, then loads the first model. */
  async #start() {
    try {
      this.#progress({ phase: 'wasm' }, 'viewer…');
      await ensureWasm();
      if (this.#destroyed) return;
      this.#fit();
      const backend = this.getAttribute('backend');
      const gl = backend === 'gl' || (backend !== 'webgpu' && (WEBKIT || !(await webGpuWorks())));
      if (this.#destroyed) return;
      const create = () => Viewer.create(this.#canvas);
      const v = await (gl ? withoutWebGpu(create) : create());
      if (this.#destroyed) { v.free(); return; }
      this.#viewer = v;
      if (this.hasAttribute('quality')) this.#applyQuality();
      this.#wireInput();
      this.#watch();
      this.#showPerf();
    } catch (e) {
      this.#fail(e);
      return;
    }
    await this.#load();
  }

  /**
   * Loads what `src` names. A newer call takes over: the one in progress stops touching the viewer.
   * The other attributes dress the first model shown; later models keep what is on screen.
   */
  async #load() {
    this.#abort?.abort();
    const { signal } = (this.#abort = new AbortController());
    if (this.#failed) this.#newReady();
    this.#loaderBox.classList.remove('done');
    this.#loaderText.className = 'text';
    const v = this.#viewer;
    try {
      const t0 = performance.now();
      const src = this.getAttribute('src');
      if (src) await this.#loadSource(src, signal);
      if (!this.#dressed) {
        const stage = this.getAttribute('stage');
        if (stage) v.set_stage(stage);
        const environment = this.getAttribute('environment');
        if (environment) await this.#loadEnvironment(environment, signal);
        const scene = this.getAttribute('scene');
        if (scene) await this.#loadSceneUrl(scene, signal);
        const timeline = this.getAttribute('timeline');
        if (timeline) {
          const text = await (await this.#fetch(timeline, signal)).text();
          signal.throwIfAborted();
          v.load_timeline(text);
        }
        this.#dressed = true;
      }
      this.#applyLines();
      this.#applyLook();
      if (this.hasAttribute('autoplay')) v.play();
      this.#loaderBox.classList.add('done');
      this.#dirty = true;
      this.#resolveReady(this);
      this.#emit('tessera-ready', { backend: v.backend(), parts: v.parts(), steps: v.step_count(), ms: Math.round(performance.now() - t0) });
    } catch (e) {
      if (!signal.aborted) this.#fail(e);
    }
  }

  async #fetch(url, signal) {
    const r = await fetch(url, { signal });
    if (!r.ok) throw new Error(`${url}: ${r.status}`);
    return r;
  }

  async #loadEnvironment(url, signal) {
    this.#progress({ phase: 'environment' }, 'environment…');
    const bytes = new Uint8Array(await (await this.#fetch(url, signal)).arrayBuffer());
    signal?.throwIfAborted();
    this.#viewer.set_environment(bytes);
    this.#dirty = true;
  }

  async #loadSceneUrl(url, signal) {
    const text = await (await this.#fetch(url, signal)).text();
    signal?.throwIfAborted();
    this.#viewer.load_scene(text);
    this.#dirty = true;
  }

  #applyLines() {
    const flag = (name) => (this.hasAttribute(name) ? this.getAttribute(name) !== 'false' : null);
    const e = flag('edges'), c = flag('conditional');
    if (e !== null) this.#viewer.set_edges(e);
    if (c !== null) this.#viewer.set_conditional(c);
  }

  /** The `look` and `clay-color` attributes. */
  #applyLook() {
    const v = this.#viewer, look = this.getAttribute('look'), clay = this.getAttribute('clay-color');
    if (clay) v.set_clay_color(parseColor(clay));
    if (look && !v.set_look(look)) console.warn(`tessera-viewer: unknown look "${look}"`);
  }

  /** The `quality` attribute: the renderer's settings, and the canvas's pixel density that goes with them. */
  #applyQuality() {
    const v = this.#viewer, name = this.getAttribute('quality') || 'quality';
    if (!v.set_quality(name)) { console.warn(`tessera-viewer: unknown quality "${name}"`); return; }
    const [w, h] = this.#fit();
    v.resize(w, h);
    this.#dirty = true;
  }

  async #loadSource(src, signal) {
    if (/\.tsra$/i.test(src.split(/[?#]/)[0])) {
      this.#progress({ phase: 'model' }, 'archive…');
      const bytes = new Uint8Array(await (await this.#fetch(src, signal)).arrayBuffer());
      await this.#openArchive(bytes, signal);
    } else {
      this.#progress({ phase: 'model' }, 'model…');
      const text = await (await this.#fetch(src, signal)).text();
      await this.#loadText(text, signal);
    }
  }

  async #openArchive(bytes, signal) {
    signal?.throwIfAborted();
    const model = this.#viewer.open_archive(bytes);
    if (model !== undefined) await this.#loadText(model, signal);
    else if (!this.#viewer.step_count()) throw new Error('this archive holds no model: load one first');
    signal?.throwIfAborted();
    this.#viewer.apply_archive();
    this.#dirty = true;
  }

  async #loadText(text, signal) {
    const v = this.#viewer;
    const ldraw = (this.getAttribute('ldraw') ?? '/ldraw').replace(/\/$/, '');
    const manifestUrl = this.getAttribute('manifest');
    if (manifestUrl && manifestUrl !== this.#manifestUrl) {
      this.#progress({ phase: 'library' }, 'library index…');
      try { this.#manifest = await loadManifest(manifestUrl, signal); } catch (e) { signal?.throwIfAborted(); console.warn(e); this.#manifest = null; }
      this.#manifestUrl = manifestUrl;
    }
    this.#progress({ phase: 'model' }, 'colors…');
    await loadColors(v, ldraw, signal);
    await loadModel(v, text, {
      ldraw,
      signal,
      manifest: this.#manifest,
      onProgress: (p) => this.#progress({ phase: 'library', ...p }, `library: ${p.files} files…`),
    });
    this.#dirty = true;
  }

  // ------------------------------------------------------------------ drawing and input

  #fit() {
    const r = this.#canvas.getBoundingClientRect(), full = (this.getAttribute('quality') || 'quality') === 'quality';
    const dpr = Math.min(window.devicePixelRatio || 1, full ? Infinity : 2);
    this.#canvas.width = Math.max(1, Math.round(r.width * dpr));
    this.#canvas.height = Math.max(1, Math.round(r.height * dpr));
    return [this.#canvas.width, this.#canvas.height];
  }

  #watch() {
    const resize = new ResizeObserver(() => { const [w, h] = this.#fit(); this.#viewer?.resize(w, h); this.#viewer?.render(); this.#dirty = true; });
    resize.observe(this.#canvas);
    // Nothing is drawn (or animated) while the element is off screen.
    const seen = new IntersectionObserver((e) => { this.#visible = e.some((x) => x.isIntersecting); this.#dirty = true; });
    seen.observe(this);
    this.#observers = [resize, seen];
    if (this.isConnected) this.#loop();
  }

  /** Records a frame: when it began and ended (the time to prepare and submit it, not the GPU's). */
  #note(begin, end) {
    this.#drawMs = end - begin;
    const frames = this.#frames;
    frames.push(end);
    while (frames.length > 1 && end - frames[0] > 1000) frames.shift();
  }

  #perfNow() {
    const frames = this.#frames, last = performance.now();
    // the frames of the last second, or none when nothing has been drawn for a while
    const recent = frames.filter((t) => last - t <= 1000);
    const fps = recent.length > 1 ? ((recent.length - 1) * 1000) / (recent[recent.length - 1] - recent[0]) : 0;
    return { fps: Math.round(fps * 10) / 10, drawMs: Math.round(this.#drawMs * 10) / 10 };
  }

  #showPerf() {
    const on = this.hasAttribute('perf') && this.getAttribute('perf') !== 'false';
    this.#perfBox.hidden = !on;
    clearInterval(this.#perfTimer);
    if (on) {
      const tick = () => {
        const p = this.#perfNow();
        this.#perfBox.textContent = `${p.fps ? p.fps.toFixed(0) : 'idle'} fps · ${p.drawMs.toFixed(1)} ms${this.#viewer ? ' · ' + (this.#viewer.backend().split(' - ')[0]) : ''}`;
      };
      tick();
      this.#perfTimer = setInterval(tick, 500);
    }
  }

  #loop() {
    cancelAnimationFrame(this.#frame);
    const draw = () => {
      const v = this.#viewer;
      if (!v) return;
      const rate = v.frame_rate(), now = performance.now();
      // the display's rhythm may run a little ahead of the limit: a couple of milliseconds are let through
      const due = !rate || now - this.#lastDraw >= 1000 / rate - 2;
      if (due && this.#visible && (this.#dirty || v.playing() || v.needs_frame())) {
        this.#dirty = false;
        this.#lastDraw = now;
        const t0 = performance.now();
        v.render();
        const t1 = performance.now();
        this.#note(t0, t1);
        for (const f of this.#frameListeners) f({ begin: t0, end: t1 });
        if (v.playing()) {
          const now = performance.now();
          if (now - this.#lastTime > 100) { this.#lastTime = now; this.#emit('tessera-time', { time: v.time(), duration: v.duration() }); }
        }
      }
      this.#frame = requestAnimationFrame(draw);
    };
    this.#dirty = true;
    draw();
  }

  #wireInput() {
    const canvas = this.#canvas, pts = new Map();
    const interactive = () => this.getAttribute('interactive') !== 'false';
    canvas.addEventListener('contextmenu', (e) => e.preventDefault());
    canvas.addEventListener('pointerdown', (e) => { if (!interactive()) return; canvas.setPointerCapture(e.pointerId); pts.set(e.pointerId, e); });
    let down = null;
    canvas.addEventListener('pointerdown', (e) => { down = e.isPrimary && e.button === 0 ? { x: e.clientX, y: e.clientY, at: performance.now() } : null; });
    canvas.addEventListener('pointerup', (e) => {
      pts.delete(e.pointerId);
      // a click: the pointer hardly moved and was not held long
      if (down && this.hasAttribute('pick') && this.getAttribute('pick') !== 'false' && Math.hypot(e.clientX - down.x, e.clientY - down.y) < 5 && performance.now() - down.at < 500) {
        const part = this.#pickAt(e.clientX, e.clientY);
        this.#emit('tessera-pick', { part, x: e.clientX, y: e.clientY });
      }
      down = null;
    });
    canvas.addEventListener('pointercancel', (e) => pts.delete(e.pointerId));
    canvas.addEventListener('pointermove', (e) => {
      const v = this.#viewer, prev = pts.get(e.pointerId); if (!v || !prev) return;
      const dx = e.clientX - prev.clientX, dy = e.clientY - prev.clientY, h = canvas.clientHeight || 1;
      if (pts.size === 2) {
        const other = [...pts.values()].find((p) => p.pointerId !== e.pointerId);
        const d0 = Math.hypot(prev.clientX - other.clientX, prev.clientY - other.clientY);
        const d1 = Math.hypot(e.clientX - other.clientX, e.clientY - other.clientY);
        if (d0 > 0) v.zoom(d0 / Math.max(d1, 1));
      } else if (e.shiftKey || e.buttons & 2 || e.buttons & 4) v.pan(dx / h, dy / h);
      else v.orbit(-dx * 0.008, dy * 0.008);
      pts.set(e.pointerId, e); this.#dirty = true;
    });
    canvas.addEventListener('wheel', (e) => {
      const v = this.#viewer;
      if (!v || !interactive()) return;
      e.preventDefault(); v.zoom(Math.pow(0.9, -e.deltaY / 100)); this.#dirty = true;
    }, { passive: false });
  }

  /** A layer over the canvas that lets the mouse through, for what a page or a plug-in draws on the viewer (see tessera-viewer-debug.js). */
  get overlay() { return this.#overlay; }
  /** Calls `fn({ begin, end })` after every frame drawn (times from performance.now()). Returns a function that stops it. */
  onFrame(fn) {
    this.#frameListeners.push(fn);
    return () => { this.#frameListeners = this.#frameListeners.filter((f) => f !== fn); };
  }
  /** Shows or hides the readout of the frame rate and drawing time. */
  setPerf(on) { if (on) this.setAttribute('perf', ''); else this.removeAttribute('perf'); return Promise.resolve(); }
  /** { fps, drawMs }: frames drawn in the last second (0 when idle: the viewer draws only when something moves), and the time the last one took to prepare. */
  getPerf() { return Promise.resolve(this.#perfNow()); }
  /** The part under a point of the page (client coordinates), or null. */
  #pickAt(clientX, clientY) {
    const v = this.#viewer;
    if (!v) return null;
    const r = this.#canvas.getBoundingClientRect();
    if (!r.width || !r.height) return null;
    return JSON.parse(v.pick((clientX - r.left) * this.#canvas.width / r.width, (clientY - r.top) * this.#canvas.height / r.height));
  }

  // ------------------------------------------------------------------ the API

  /** Resolves with the element once the model is shown (rejects if loading failed). */
  whenReady() { return this.#ready; }

  /** Runs `f(viewer)` once ready, then redraws. */
  async #do(f) {
    await this.#ready;
    if (!this.#viewer) throw new Error('the viewer was destroyed');
    const r = await f(this.#viewer);
    this.#dirty = true;
    return r;
  }

  /** The WebAssembly viewer itself (null until ready), for anything not wrapped here. */
  get viewer() { return this.#viewer; }

  play() { return this.#do((v) => v.play()); }
  pause() { return this.#do((v) => v.pause()); }
  seek(seconds) { return this.#do((v) => v.seek(seconds)); }
  setLoop(on) { return this.#do((v) => v.set_loop(!!on)); }
  loadTimeline(json) { return this.#do((v) => v.load_timeline(typeof json === 'string' ? json : JSON.stringify(json))); }
  /** An HDRI panorama (URL of a Radiance .hdr) as sky, ambient light and reflections. A later setStage() replaces it. */
  setEnvironment(url) { return this.#do(() => this.#loadEnvironment(url)); }
  /** A scene file: setting, shooting cameras and animation. */
  loadScene(json) { return this.#do((v) => v.load_scene(typeof json === 'string' ? json : JSON.stringify(json))); }
  /** A .tsra archive (URL or bytes): its model if it has one, then its setting, cameras and animation. */
  loadArchive(source) {
    return this.#do(async () => {
      this.#abort?.abort();
      const { signal } = (this.#abort = new AbortController());
      const bytes = typeof source === 'string' ? new Uint8Array(await (await this.#fetch(source, signal)).arrayBuffer()) : new Uint8Array(source);
      try {
        await this.#openArchive(bytes, signal);
      } finally {
        if (!signal.aborted) this.#loaderBox.classList.add('done');
      }
    });
  }
  /** The multi-camera pictures of the scene: [{ id, name }]. */
  compositions() { return this.#do((v) => JSON.parse(v.compositions())); }
  /** Shows a composition; '' goes back to the view camera. */
  lookComposition(id) { return this.#do((v) => v.look_composition(id ?? '')); }

  /** Stops loading and drawing and frees the viewer. The element cannot be used afterwards. */
  destroy() {
    if (this.#destroyed) return;
    this.#destroyed = true;
    this.#abort?.abort();
    cancelAnimationFrame(this.#frame);
    clearInterval(this.#perfTimer);
    this.#observers.forEach((o) => o.disconnect());
    this.#observers = [];
    this.#viewer?.free();
    this.#viewer = null;
    this.#failed = true;
    this.#rejectReady(new Error('the viewer was destroyed'));
  }
  setStage(name) { return this.#do((v) => v.set_stage(name || 'none')); }
  stagePresets() { return this.#do((v) => v.stage_presets()); }
  /** Sets a parameter the current setting declares (getStage().params, by id); a colour is a number 0xRRGGBB. Resolves to false when the setting has no such parameter. */
  setStageParam(id, value) { return this.#do((v) => v.set_stage_param(id, Number(value))); }
  setStep(step) { return this.#do((v) => v.set_step(step)); }
  setEdges(on) { return this.#do((v) => v.set_edges(!!on)); }
  setConditional(on) { return this.#do((v) => v.set_conditional(!!on)); }
  setSky(on) { return this.#do((v) => v.set_sky(!!on)); }
  /** "color", "clay", "bfc" or "facets". */
  setLook(name) { return this.#do((v) => { if (!v.set_look(name)) throw new Error(`unknown look: ${name}`); }); }
  getLook() { return this.#do((v) => v.look()); }
  /** The colour of the clay look: "#rrggbb", "rrggbb" or a number. */
  setClayColor(color) { return this.#do((v) => v.set_clay_color(parseColor(color))); }
  getClayColor() { return this.#do((v) => `#${v.clay_color().toString(16).padStart(6, '0')}`); }
  /** What the viewer is showing: { backend, parts, step, steps, time, duration, playing, look, clayColor }. */
  getState() {
    return this.#do((v) => ({ backend: v.backend(), parts: v.parts(), step: v.step(), steps: v.step_count(), time: v.time(), duration: v.duration(), playing: v.playing(), look: v.look(), clayColor: `#${v.clay_color().toString(16).padStart(6, '0')}` }));
  }
  /** The animation, as the JSON loadTimeline() takes. */
  getTimeline() { return this.#do((v) => JSON.parse(v.timeline_json())); }
  /** The setting (sky, ground, lights), as JSON. */
  getStage() { return this.#do((v) => JSON.parse(v.stage_json())); }
  /** Makes the explosion of the assembly animation start from the floor instead of the middle of the model. */
  explodeFromGround() { return this.#do((v) => v.explode_from_ground()); }
  /** The part under a point of the page (client coordinates, as a mouse event gives them): { id, part, color, step, distance, point } or null. `point` is in the model's LDraw space (Y down). */
  pick(clientX, clientY) { return this.#do(() => this.#pickAt(clientX, clientY)); }
  /** The parts of the model: [{ id, part, color, step }]. */
  getParts() { return this.#do((v) => JSON.parse(v.parts_json())); }
  /** A shooting camera: { id, name, position, target, fov, space, dof: { focus, aperture } | null, locked }. */
  getShotCamera(i) {
    return this.#do((v) => {
      const camera = JSON.parse(v.shot_cameras())[i];
      if (!camera) throw new Error(`no shooting camera ${i}`);
      return camera;
    });
  }
  /** Changes fields of a shooting camera (name, position, target, fov, space, dof, locked); the others stay. */
  updateShotCamera(i, fields) { return this.#do((v) => v.update_shot_camera(i, JSON.stringify(fields))); }
  /** Puts a shooting camera where the view camera stands. */
  aimShotCamera(i) { return this.#do((v) => v.aim_shot_camera(i)); }
  /**
   * A picture of what the canvas shows: a Blob. Options: `camera` (look through that shooting camera for the picture,
   * then give the view back), `type` ("image/png" by default, or "image/jpeg" / "image/webp"), `quality` (0 to 1, for
   * those two). The picture is as drawn: with `quality="balanced"` or `"eco"` it is smaller; set "quality" first.
   */
  capture({ camera, type = 'image/png', quality } = {}) {
    return this.#do(async (v) => {
      const before = v.looking();
      if (camera !== undefined) v.look_through(camera);
      try {
        // drawn and read in one go: the browser keeps the picture of a canvas only until it presents it
        v.render();
        const blob = await new Promise((resolve) => this.#canvas.toBlob(resolve, type, quality));
        if (!blob) throw new Error('the browser could not read the canvas');
        return blob;
      } finally {
        if (camera !== undefined) v.look_through(before);
      }
    });
  }
  /**
   * Saves the picture of capture() as a file: the browser downloads it. Options as capture(), plus `filename`
   * (default "tessera.png", "tessera.jpg" or "tessera.webp" after the type). Returns the Blob.
   */
  async download({ filename, ...options } = {}) {
    const blob = await this.capture(options);
    const extension = { 'image/jpeg': 'jpg', 'image/webp': 'webp' }[blob.type] ?? 'png';
    const link = document.createElement('a');
    link.href = URL.createObjectURL(blob);
    link.download = filename ?? `tessera.${extension}`;
    document.body.append(link);
    link.click();
    link.remove();
    setTimeout(() => URL.revokeObjectURL(link.href), 10000);
    return blob;
  }
  setQuality(name) { return this.#do(() => this.setAttribute('quality', name)); }
  reframe() { return this.#do((v) => v.reset_view()); }
  addShotCamera() { return this.#do((v) => v.add_shot_camera()); }
  deleteShotCamera(i) { return this.#do((v) => v.delete_shot_camera(i)); }
  lookThrough(i) { return this.#do((v) => v.look_through(i)); }
  setSplit(on) { return this.#do((v) => v.set_split(!!on)); }
  /** "side-by-side", "crossed", "anaglyph" or "off"; `separation`: eye distance over viewing distance. */
  setStereo(mode, separation = 0.035) { return this.#do((v) => { v.set_stereo(mode, separation); this.#dirty = true; }); }
  shotCameras() { return this.#do((v) => JSON.parse(v.shot_cameras())); }

  /** { target: [x, y, z], distance, yaw, pitch, fov } (angles in degrees). */
  getCamera() {
    return this.#do((v) => {
      const [x, y, z, distance, yaw, pitch, fov] = v.camera();
      return { target: [x, y, z], distance, yaw, pitch, fov };
    });
  }

  setCamera({ target, distance, yaw, pitch, fov }) {
    return this.#do((v) => {
      const [x, y, z, d, a, p, f] = v.camera();
      const t = target ?? [x, y, z];
      v.set_camera(t[0], t[1], t[2], distance ?? d, yaw ?? a, pitch ?? p, fov ?? f);
    });
  }
}

if (!customElements.get('tessera-viewer')) customElements.define('tessera-viewer', TesseraViewer);
