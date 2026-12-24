// The scripts of the demo page (demo/js/scripts.js) keep up with the element they test: every public method,
// watched attribute and event of <tessera-viewer> is exercised by a script.
//   node --test test/scripts.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const read = (path) => readFileSync(new URL(path, import.meta.url), 'utf8');

test('the scripts cover the viewer API', () => {
  const element = read('../src/tessera-viewer.js');
  const scripts = read('../src/demo/js/scripts.js');

  const klass = element.slice(element.indexOf('class TesseraViewer'));
  // the methods of the class are the lines indented by two spaces that open with `name(`
  const lifecycle = ['constructor', 'connectedCallback', 'disconnectedCallback', 'attributeChangedCallback'];
  const methods = klass.split('\n')
    .filter((l) => /^  [a-z]/.test(l))
    .map((l) => l.slice(2).replace(/^async /, ''))
    .map((l) => l.split('(')[0])
    .filter((name, i, all) => /^[A-Za-z0-9]+$/.test(name) && !lifecycle.includes(name));
  assert.ok(methods.length > 20, `methods not found: ${methods}`);

  const quoted = (text) => [...text.matchAll(/'([^']*)'/g)].map((m) => m[1]);
  const watched = element.split('\n').find((l) => l.includes('observedAttributes ='));
  const events = [...element.matchAll(/#emit\('([^']*)'/g)].map((m) => m[1]);

  const missing = methods.filter((m) => !scripts.includes(`.${m}(`)).map((m) => `${m}()`);
  // an attribute is set by a script, or through the method of the same name
  for (const name of quoted(watched)) {
    const method = `.set${name[0].toUpperCase()}${name.slice(1)}(`;
    if (!scripts.includes(`'${name}'`) && !scripts.includes(method) && !(name === 'scene' && scripts.includes('.loadScene('))) missing.push(`attribute ${name}`);
  }
  // progress is only journalled; the others are waited for
  missing.push(...events.filter((e) => e !== 'tessera-progress' && !scripts.includes(`'${e}'`)));
  assert.deepEqual(missing, [], 'add to web/demo/js/scripts.js');
});
