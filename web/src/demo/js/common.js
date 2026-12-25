// The top bar of the demo pages, and the list of the files in web/demo/models/ (read from the folder listing of the local server).
import config from './config.js';
export const params = new URLSearchParams(location.search);
export const el = (tag, props = {}, ...children) => {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...children.filter((c) => c !== null && c !== undefined));
  return node;
};

/** The entries of a folder, read from the folder listing of the local server. */
export async function listing(folder) {
  const r = await fetch(folder).catch(() => null);
  if (!r?.ok) return [];
  return [...new DOMParser().parseFromString(await r.text(), 'text/html').querySelectorAll('a')].map((a) => decodeURIComponent(a.getAttribute('href')));
}

/** The files of web/demo/models/ (from index.json in a published build). */
export async function models() {
  const names = config.lists ? await fetch('models/index.json').then((r) => r.json()).catch(() => []) : await listing('models/');
  return names
    .filter((name) => /\.(mpd|ldr|dat|tsra|json|hdr)$/i.test(name))
    .map((name) => ({ name, url: `models/${encodeURIComponent(name)}`, ext: name.split('.').pop().toLowerCase() }));
}
/** What a JSON file is, by its content: 'scene' (saved by the Studio), 'timeline' (an animation alone), or null. */
export async function jsonKind(url) {
  const data = await fetch(url).then((r) => r.json()).catch(() => null);
  if (data?.stage && data.version) return 'scene';
  return Array.isArray(data?.tracks) ? 'timeline' : null;
}
export const isModel = (file) => ['mpd', 'ldr', 'dat', 'tsra'].includes(file.ext);

export async function topbar(page) {
  const header = document.querySelector('header');
  const model = params.get('model');
  const query = model ? `?model=${encodeURIComponent(model)}` : '';
  const link = (name, href) => el('a', { textContent: name, href, className: name === page ? 'on' : '' });
  header.append(
    el('a', { className: 'brand', href: 'index.html' }, el('img', { src: 'assets/tessera-logo.svg', className: 'logo', alt: '' }), el('span', {}, 'Tessera ', el('small', { textContent: 'viewer demo' }))),
    el('nav', {}, link('Home', 'index.html'), link('Viewer', `viewer.html${query}`), link('Stages', 'stages.html'), link('Stage editor', 'stage-editor.html'), link('Two viewers', 'two-viewers.html'), link('Embed', 'embed-iframe.html')),
  );
  if (page !== 'Viewer') return;
  const files = (await models()).filter(isModel);
  const select = el('select', { title: 'Model' }, el('option', { value: '', textContent: 'choose a model…' }),
    ...files.map((f) => el('option', { value: `models/${f.name}`, textContent: `models/${f.name}`, selected: model === `models/${f.name}` })));
  select.onchange = () => {
    const next = new URLSearchParams(location.search);
    next.set('model', select.value);
    location.search = next;
  };
  header.append(select);
}
