// The viewer test page: <tessera-viewer> on the right, on the left the acceptance scripts, the
// element's attributes and what it answers.
import '../../tessera-viewer.js';
import { el, jsonKind, models, params, topbar } from './common.js';
import { SCRIPTS } from './scripts.js';
import config from './config.js';

const $ = (id) => document.getElementById(id);
const stage = $('stage'), journal = $('journal');
const EVENTS = ['tessera-progress', 'tessera-ready', 'tessera-error', 'tessera-time', 'tessera-pick'];
const ATTRIBUTES = ['stage', 'scene', 'timeline', 'environment', 'quality', 'backend', 'loader', 'edges', 'conditional', 'interactive', 'autoplay', 'look', 'clay-color', 'pick', 'perf'];
const bus = new EventTarget();
let viewer = null, loadMs = 0, time = null;

// ------------------------------------------------------------------ journal

/** "BrowserWebGpu - " -> "WebGpu". */
const backendName = (name) => name.replace(/^Browser/, '').replace(/\s*-\s*$/, '');
const short = (value) => {
  if (value === undefined) return 'ok';
  if (value instanceof Error) return value.message;
  const text = JSON.stringify(value) ?? String(value);
  return text.length > 90 ? `${text.slice(0, 90)}…` : text;
};
function write(kind, text) {
  const mark = { call: '→', ret: '←', evt: '•', err: '!', note: '·' }[kind];
  journal.append(el('li', { className: kind }, el('time', { textContent: new Date().toLocaleTimeString('en-GB') }), el('b', { textContent: mark }), el('span', { textContent: text })));
  while (journal.childElementCount > 400) journal.firstChild.remove();
  journal.scrollTop = journal.scrollHeight;
}
$('clear').onclick = () => journal.replaceChildren();

// ------------------------------------------------------------------ the element

/** A new <tessera-viewer> with the settings of the page, in place of the current one. */
function mount() {
  viewer?.destroy();
  viewer?.remove();
  viewer = document.createElement('tessera-viewer');
  viewer.setAttribute('ldraw', params.get('ldraw') ?? config.ldraw);
  viewer.setAttribute('manifest', config.manifest);
  for (const name of ATTRIBUTES) if (params.has(name)) viewer.setAttribute(name, params.get(name));
  let lastPhase = '';
  for (const name of EVENTS) viewer.addEventListener(name, ({ detail }) => {
    if (name === 'tessera-time') time = detail;
    else if (name !== 'tessera-progress' || detail.phase !== lastPhase) write(name === 'tessera-error' ? 'err' : 'evt', `${name}  ${short(detail)}`);
    if (name === 'tessera-progress') lastPhase = detail.phase;
    if (name === 'tessera-ready') { loadMs = detail.ms; $('error').hidden = true; $('status').textContent = `${backendName(detail.backend)} · ${detail.parts} parts · ${detail.ms} ms`; }
    if (name === 'tessera-error') { $('error').textContent = detail.message; $('error').hidden = false; }
    bus.dispatchEvent(new CustomEvent(name, { detail }));
  });
  if (params.get('model')) viewer.setAttribute('src', params.get('model'));
  else { $('error').textContent = 'Choose a model at the top right.'; $('error').hidden = false; }
  stage.append(viewer);
  // ?debug=1: the debug panel (a separate file of the viewer, drawn on a canvas over it)
  if (params.get('debug') === '1') import('../../tessera-viewer-debug.js').then(({ attachDebug }) => attachDebug(viewer)).catch((e) => write('err', `debug panel: ${e.message}`));
  return viewer;
}

// ------------------------------------------------------------------ scripts

const stored = JSON.parse(localStorage.getItem('tessera-recette') ?? '{}');
let script = SCRIPTS.find((s) => s.id === params.get('script')) ?? SCRIPTS[0];
let at = 0, running = false, stopped = false, scope = {};

const verdict = (id) => stored[id]?.ok;
function drawList() {
  $('list').replaceChildren(...SCRIPTS.map((s) => {
    const state = running && s === script ? 'running' : verdict(s.id) === true ? 'done-ok' : verdict(s.id) === false ? 'done-ko' : '';
    const li = el('li', { className: `${state} ${s === script ? 'on' : ''}` }, el('span', { className: 'dot', textContent: { 'done-ok': '✓', 'done-ko': '✕' }[state] ?? '' }), s.title);
    li.onclick = () => { if (!running) select(s); };
    return li;
  }));
  const ok = SCRIPTS.filter((s) => verdict(s.id) === true).length, ko = SCRIPTS.filter((s) => verdict(s.id) === false).length;
  $('count').textContent = `${ok} OK · ${ko} KO · ${SCRIPTS.length - ok - ko} to do`;
}
function drawCode(now = -1) {
  $('code').replaceChildren(...script.steps.flatMap((code, i) => code.split('\n').map((line) => el('span', { textContent: line, className: i === now ? 'now' : '' }))));
  $('code').querySelector('.now')?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
}
function select(next) {
  script = next; at = 0; scope = {};
  $('about').textContent = script.about;
  $('note').value = stored[script.id]?.note ?? '';
  $('note').hidden = verdict(script.id) !== false;
  drawList(); drawCode();
}

const check = () => { if (stopped) throw new Error('stopped'); };

/** The element as the scripts see it: every call and its answer go to the journal. */
function traced() {
  const target = viewer;
  return new Proxy(target, {
    get(_, key) {
      if (key === 'element') return target;
      const value = target[key];
      if (typeof value !== 'function') return value;
      return (...args) => {
        check();
        write('call', `${String(key)}(${args.map(short).join(', ')})`);
        const start = performance.now();
        const answer = (r) => write('ret', `${short(r)}  ${Math.round(performance.now() - start)} ms`);
        const result = value.apply(target, args);
        if (result === target) return result;
        if (result instanceof Promise) return result.then((r) => { answer(r === target ? undefined : r); return r; }, (e) => { write('err', e.message); throw e; });
        if (result !== undefined) answer(result);
        return result;
      };
    },
  });
}

const sleep = (ms) => new Promise((resolve, reject) => setTimeout(() => (stopped ? reject(new Error('stopped')) : resolve()), ms));
const next = (name) => new Promise((resolve, reject) => {
  const timer = setTimeout(() => reject(new Error(`${name} not received after 30 s`)), 30000);
  bus.addEventListener(name, (e) => { clearTimeout(timer); resolve(e.detail); }, { once: true });
});
const remount = () => { write('note', 'new element'); mount(); return traced(); };
const AsyncFunction = (async () => {}).constructor;

/** Runs the step `at` of the script; false when it failed. */
async function runStep() {
  drawCode(at);
  try {
    // `v` is looked up at each use: after remount() it is the new element
    const v = new Proxy({}, { get: (_, key) => traced()[key] });
    await new AsyncFunction('v', 's', 'sleep', 'next', 'files', 'remount', 'log', script.steps[at])(v, scope, sleep, next, models, remount, (t) => write('note', t));
    at += 1;
    return true;
  } catch (e) {
    write('err', e.message);
    return false;
  }
}
async function run(all) {
  if (running) return;
  // every script works on the model shown (without one, `src` would be set to the text "null")
  if (!params.get('model')) { write('err', 'choose a model at the top right'); return false; }
  if (at >= script.steps.length) { at = 0; scope = {}; }
  running = true; stopped = false;
  $('run').disabled = $('step').disabled = true; $('stop').disabled = false;
  drawList();
  let good = true;
  do good = await runStep(); while (all && good && at < script.steps.length);
  if (!good) at = 0;
  else if (at >= script.steps.length) { write('note', `done: ${script.title}`); drawCode(); }
  else drawCode(at);
  running = false;
  $('run').disabled = $('step').disabled = false; $('stop').disabled = true;
  drawList();
  return good;
}
$('run').onclick = () => run(true);
$('step').onclick = () => run(false);
$('stop').onclick = () => { stopped = true; };

function judge(ok) {
  stored[script.id] = { ok, note: ok ? '' : $('note').value };
  localStorage.setItem('tessera-recette', JSON.stringify(stored));
  $('note').hidden = ok;
  if (!ok) $('note').focus();
  drawList();
}
$('ok').onclick = () => judge(true);
$('ko').onclick = () => judge(false);
$('note').oninput = () => judge(false);

$('report').onclick = async () => {
  const lines = SCRIPTS.map((s) => {
    const note = stored[s.id]?.note ? `\n  > KO : ${stored[s.id].note.replaceAll('\n', ' ')}` : verdict(s.id) === false ? '\n  > KO' : '';
    return `- [${verdict(s.id) === true ? 'x' : ' '}] ${s.title}${note}`;
  });
  const text = `### Web viewer, ${new Date().toLocaleDateString('en-CA')}\n${navigator.userAgent}\n${viewer.viewer?.backend?.() ?? ''} · ${params.get('model') ?? 'no model'}\n\n${lines.join('\n')}\n`;
  try { await navigator.clipboard.writeText(text); write('note', 'report copied'); } catch { write('note', text); }
};

// ------------------------------------------------------------------ settings tab

function tag() {
  const attributes = [...viewer.attributes].filter((a) => !['ldraw', 'manifest', 'loader'].includes(a.name));
  return `<tessera-viewer\n${attributes.map((a) => `  ${a.name}${a.value ? `="${a.value}"` : ''}`).join('\n')}>\n</tessera-viewer>`;
}
async function drawSettings() {
  const files = await models();
  const presets = viewer.viewer?.stage_presets?.() ?? [];
  // a .json is offered where its content belongs; a sample animation comes with the page
  const kinds = await Promise.all(files.filter((f) => f.ext === 'json').map(async (f) => ({ url: f.url, kind: await jsonKind(f.url) })));
  const json = (kind) => kinds.filter((f) => f.kind === kind).map((f) => f.url);
  const out = el('div', { className: 'tag', textContent: tag() });
  /** Sets an attribute; those the element does not watch need a new element. */
  const set = (name, value) => {
    if (value === null) { params.delete(name); viewer.removeAttribute(name); } else { params.set(name, value); viewer.setAttribute(name, value); }
    // taking a scene, an environment or an animation away does not undo it: that takes a new element, as
    // does any attribute the element does not watch
    if (name === 'stage' && value === null) viewer.setStage('none');
    else if (value === null || !viewer.constructor.observedAttributes.includes(name)) mount();
    write('call', value === null ? `removeAttribute('${name}')` : `setAttribute('${name}', '${value}')`);
    out.textContent = tag();
  };
  const field = (name, control) => el('div', { className: 'field' }, el('label', { textContent: name }), control);
  const choice = (name, none, values) => {
    const select = el('select', {}, el('option', { value: '', textContent: none }), ...values.map((v) => el('option', { value: v, textContent: v, selected: params.get(name) === v })));
    select.onchange = () => set(name, select.value || null);
    return field(name, select);
  };
  const toggle = (name, onByDefault) => {
    const box = el('input', { type: 'checkbox', checked: params.has(name) ? params.get(name) !== 'false' : onByDefault });
    // autoplay counts by being there, the others by their value
    box.onchange = () => set(name, name === 'autoplay' ? (box.checked ? '' : null) : String(box.checked));
    return field(name, box);
  };
  const urls = (...ext) => files.filter((f) => ext.includes(f.ext)).map((f) => f.url);
  const reload = el('button', { textContent: 'Reload the viewer' });
  reload.onclick = () => mount();
  const copy = el('button', { textContent: 'Copy the tag' });
  copy.onclick = () => navigator.clipboard.writeText(tag());
  $('tab-settings').replaceChildren(el('h2', { textContent: 'Attributes of <tessera-viewer>' }),
    choice('stage', 'none', presets), choice('quality', 'quality', ['balanced', 'eco']), choice('backend', 'automatic', ['gl', 'webgpu']),
    choice('environment', 'none', urls('hdr')), choice('scene', 'none', json('scene')), choice('timeline', 'none', ['assets/demo.timeline.json', ...json('timeline')]),
    toggle('edges', true), toggle('conditional', true), toggle('interactive', true), toggle('autoplay', false),
    el('h2', { textContent: 'Resulting tag', style: 'margin-top: 18px' }), out, el('p', { className: 'row' }, copy, reload));
}

// ------------------------------------------------------------------ state tab

function drawState() {
  if ($('tab-state').hidden) return;
  const v = viewer.viewer;
  if (!v) return $('tab-state').replaceChildren(el('p', { className: 'muted', textContent: 'Viewer not ready, or destroyed.' }));
  const list = (title, rows) => [el('h2', { textContent: title }), el('dl', {}, ...rows.flatMap(([k, val]) => [el('dt', { textContent: k }), el('dd', { textContent: String(val) })]))];
  const [x, y, z, distance, yaw, pitch, fov] = v.camera();
  const n = (value) => value.toFixed(1);
  const shots = JSON.parse(v.shot_cameras()).map((shot, i) => {
    const look = el('button', { textContent: `${i}  ${shot.name}: look through`, style: 'width: 100%; margin-bottom: 6px; text-align: left' });
    look.onclick = () => viewer.lookThrough(i);
    return look;
  });
  $('tab-state').replaceChildren(
    ...list('Model', [['parts()', v.parts()], ['step_count()', v.step_count()], ['backend()', backendName(v.backend())], ['load time', `${loadMs} ms`]]),
    ...list('Camera getCamera()', [['yaw', n(yaw)], ['pitch', n(pitch)], ['distance', n(distance)], ['fov', n(fov)], ['target', `${n(x)}, ${n(y)}, ${n(z)}`]]),
    ...list('Animation', [['time', time ? `${time.time.toFixed(2)} / ${time.duration.toFixed(2)} s` : '-'], ['playing', v.playing() ? 'yes' : 'no']]),
    el('h2', { textContent: 'Shooting cameras' }), ...(shots.length ? shots : [el('p', { className: 'muted', textContent: 'None.' })]));
}
setInterval(drawState, 500);

// ------------------------------------------------------------------ the page

for (const button of document.querySelectorAll('[data-tab]')) button.onclick = () => {
  for (const other of document.querySelectorAll('[data-tab]')) other.classList.toggle('on', other === button);
  for (const name of ['scripts', 'settings', 'state']) $(`tab-${name}`).hidden = name !== button.dataset.tab;
  if (button.dataset.tab === 'settings') drawSettings();
  drawState();
};
$('collapse').onclick = () => document.querySelector('main').classList.toggle('closed');

topbar('Viewer');
mount();
select(script);
// for web/test/drive.mjs: run a script by its id
window.runScript = (id) => { select(SCRIPTS.find((s) => s.id === id)); return run(true); };
window.scriptIds = SCRIPTS.map((s) => s.id);
