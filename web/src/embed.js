// The postMessage bridge of embed.html: the page that hosts the iframe drives the viewer and hears
// about what it does.
//
// Parent -> viewer:  { tessera: 1, id, cmd, args: [...] }      (id optional: it comes back in the reply)
// Viewer -> parent:  { tessera: 1, id, ok: true, result }      the reply to a command
//                    { tessera: 1, id, ok: false, error }
//                    { tessera: 1, event: 'ready' | 'progress' | 'error' | 'time', detail }
//
// Commands: play, pause, seek(seconds), setLoop(on), loadTimeline(json), setStage(name),
// stagePresets(), setStep(n), setEdges(on), setConditional(on), setSky(on), reframe(),
// getCamera(), setCamera({ target, distance, yaw, pitch, fov }), addShotCamera(),
// shotCameras(), deleteShotCamera(i), lookThrough(i), setSplit(on), loadScene(json), loadArchive(url), setQuality(name),
// setPerf(on), getPerf(), pick(x, y), getParts(), getShotCamera(i), updateShotCamera(i, fields), aimShotCamera(i), capture(options), download(options),
// setLook(name), getLook(), setClayColor(color), getClayColor(), getState(), getTimeline(), getStage(), explodeFromGround(),
// compositions(), lookComposition(id), load(src), whenReady().
//
// `capture` answers with a Blob (it travels through postMessage), `pick` with the part under client point (x, y) of this page.
//
// ?origin=https://host.example: only that page may send commands, and events go only to it.
// Without it any page that embeds this one can drive it (fine for a public viewer; set it for
// anything else).
import './tessera-viewer.js';

const params = new URLSearchParams(location.search);
const el = document.getElementById('v');
for (const name of ['src', 'ldraw', 'manifest', 'stage', 'scene', 'timeline', 'edges', 'conditional', 'interactive', 'backend', 'loader', 'quality', 'look', 'clay-color', 'pick', 'perf']) {
  if (params.has(name)) el.setAttribute(name, params.get(name));
}
if (params.get('autoplay')) el.setAttribute('autoplay', '');

const allowed = params.get('origin');
const target = allowed ?? '*';
const parent = window.parent !== window ? window.parent : null;
const send = (message) => parent?.postMessage({ tessera: 1, ...message }, target);

const COMMANDS = new Set([
  'play', 'pause', 'seek', 'setLoop', 'loadTimeline', 'setStage', 'stagePresets', 'setStep', 'setEdges',
  'setConditional', 'setSky', 'reframe', 'getCamera', 'setCamera', 'addShotCamera', 'shotCameras',
  'deleteShotCamera', 'lookThrough', 'setSplit', 'setStereo', 'loadScene', 'loadArchive', 'compositions', 'lookComposition', 'setQuality',
  'setPerf', 'getPerf', 'pick', 'getParts', 'getShotCamera', 'updateShotCamera', 'aimShotCamera', 'capture', 'download',
  'setLook', 'getLook', 'setClayColor', 'getClayColor', 'getState', 'getTimeline', 'getStage', 'explodeFromGround',
]);

window.addEventListener('message', async (e) => {
  if (e.source !== parent || (allowed && e.origin !== allowed)) return;
  const m = e.data;
  if (!m || m.tessera !== 1 || typeof m.cmd !== 'string') return;
  const reply = (body) => e.source.postMessage({ tessera: 1, id: m.id, ...body }, allowed ?? (e.origin === 'null' ? '*' : e.origin));
  try {
    let result;
    if (m.cmd === 'load') { el.setAttribute('src', String(m.args?.[0] ?? '')); result = null; }
    else if (m.cmd === 'whenReady') { await el.whenReady(); result = null; }
    else if (COMMANDS.has(m.cmd)) result = await el[m.cmd](...(m.args ?? []));
    else throw new Error(`unknown command: ${m.cmd}`);
    reply({ ok: true, result: result ?? null });
  } catch (err) {
    reply({ ok: false, error: String(err?.message ?? err) });
  }
});

for (const name of ['progress', 'ready', 'error', 'time', 'pick']) {
  el.addEventListener(`tessera-${name}`, (e) => send({ event: name, detail: e.detail }));
}
