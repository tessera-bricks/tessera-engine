---
title: "JavaScript API: iframe and postMessage"
description: "Embed the viewer in another page and drive it with messages."
sidebar:
  label: "Iframe and postMessage"
  order: 6
---

`embed.html` (in `web/dist`) is a page that holds one viewer and answers to messages. Use it when you cannot add a script to your page, or to keep the viewer in its own origin.

```html
<iframe id="f" src="https://viewer.example/embed.html?src=/models/car.mpd&ldraw=/ldraw&stage=studio&origin=https://host.example"
        style="width:100%;height:480px;border:0" allow="fullscreen"></iframe>
```

## URL parameters

`src`, `ldraw`, `manifest`, `stage`, `scene`, `timeline`, `edges`, `conditional`, `interactive`, `backend`, `loader`, `quality`, `look`, `clay-color`, `pick` and `perf` are copied to the element as attributes. `autoplay=1` starts the animation.

`origin=https://host.example` restricts the bridge: only a parent page of that origin may send commands, and events go only to it. **Without it, any page that embeds this one can drive it.** Fine for a public viewer; set it for anything else.

## Commands

Parent to viewer:

```js
frame.contentWindow.postMessage({ tessera: 1, id: 7, cmd: 'seek', args: [2.5] }, 'https://viewer.example');
```

| Field | Meaning |
|---|---|
| `tessera` | Always `1` |
| `id` | Optional. Comes back in the reply, to match it |
| `cmd` | The command name |
| `args` | The arguments, as an array |

Reply, to the sender:

```js
{ tessera: 1, id: 7, ok: true,  result: … }        // result is null when the method returns nothing
{ tessera: 1, id: 7, ok: false, error: 'message' }
```

The commands are the methods of the element, with the same arguments and results:

`play`, `pause`, `seek`, `setLoop`, `loadTimeline`, `getTimeline`, `setStage`, `stagePresets`, `getStage`, `setStep`, `setEdges`, `setConditional`, `setSky`, `setLook`, `getLook`, `setClayColor`, `getClayColor`, `setQuality`, `setStereo`, `explodeFromGround`, `reframe`, `getCamera`, `setCamera`, `addShotCamera`, `shotCameras`, `getShotCamera`, `updateShotCamera`, `aimShotCamera`, `deleteShotCamera`, `lookThrough`, `setSplit`, `compositions`, `lookComposition`, `loadScene`, `loadArchive`, `getState`, `getParts`, `pick`, `getPerf`, `setPerf`, `capture`, `download`.

Two more commands exist only here:

| Command | Effect |
|---|---|
| `load` | `args: [url]`: sets `src`, loading another model |
| `whenReady` | Answers when the model is shown |

Not available through the bridge: `setEnvironment`, `setStageParam`, `destroy`, `onFrame` and `overlay` (the `environment` URL parameter covers the first). Anything else answers `ok: false, error: 'unknown command: …'`.

`capture` answers with a `Blob`, which travels through `postMessage`. `pick` takes coordinates **of the iframe's page**.

## Events

Viewer to parent:

```js
{ tessera: 1, event: 'ready' | 'progress' | 'error' | 'time' | 'pick', detail }
```

The `detail` is the one of the matching `tessera-…` [event](/tessera-engine/viewer-api/events/).

## A promise wrapper

```js
function bridge(frame, origin) {
  let next = 1;
  const waiting = new Map();
  addEventListener('message', (e) => {
    if (e.source !== frame.contentWindow || e.origin !== origin) return;
    const m = e.data;
    if (m?.tessera !== 1) return;
    if (m.event) return frame.dispatchEvent(new CustomEvent('tessera-' + m.event, { detail: m.detail }));
    const w = waiting.get(m.id);
    if (!w) return;
    waiting.delete(m.id);
    m.ok ? w.resolve(m.result) : w.reject(new Error(m.error));
  });
  return new Proxy({}, {
    get: (_, cmd) => (...args) => new Promise((resolve, reject) => {
      const id = next++;
      waiting.set(id, { resolve, reject });
      frame.contentWindow.postMessage({ tessera: 1, id, cmd, args }, origin);
    }),
  });
}

const viewer = bridge(document.getElementById('f'), 'https://viewer.example');
await viewer.whenReady();
await viewer.setStage('studio');
const png = await viewer.capture();
```
