---
title: "API JavaScript : iframe et postMessage"
description: "Intégrer le viewer dans une autre page et le piloter par messages."
sidebar:
  label: "Iframe et postMessage"
  order: 6
---

`embed.html` (dans `web/dist`) est une page qui contient un viewer et répond à des messages. Utilisez-la quand vous ne pouvez pas ajouter de script à votre page, ou pour garder le viewer dans sa propre origine.

```html
<iframe id="f" src="https://viewer.example/embed.html?src=/models/car.mpd&ldraw=/ldraw&stage=studio&origin=https://host.example"
        style="width:100%;height:480px;border:0" allow="fullscreen"></iframe>
```

## Paramètres d'URL

`src`, `ldraw`, `manifest`, `stage`, `scene`, `timeline`, `edges`, `conditional`, `interactive`, `backend`, `loader`, `quality`, `look`, `clay-color`, `pick` et `perf` sont copiés vers l'élément comme attributs. `autoplay=1` lance l'animation.

`origin=https://host.example` restreint le pont : seule une page parente de cette origine peut envoyer des commandes, et les événements ne vont qu'à elle. **Sans lui, n'importe quelle page qui intègre celle-ci peut la piloter.** Acceptable pour un viewer public ; renseignez-le pour tout le reste.

## Commandes

Du parent vers le viewer :

```js
frame.contentWindow.postMessage({ tessera: 1, id: 7, cmd: 'seek', args: [2.5] }, 'https://viewer.example');
```

| Champ | Sens |
|---|---|
| `tessera` | Toujours `1` |
| `id` | Facultatif. Revient dans la réponse, pour l'associer |
| `cmd` | Le nom de la commande |
| `args` | Les arguments, en tableau |

Réponse, à l'expéditeur :

```js
{ tessera: 1, id: 7, ok: true,  result: … }        // result vaut null quand la méthode ne renvoie rien
{ tessera: 1, id: 7, ok: false, error: 'message' }
```

Les commandes sont les méthodes de l'élément, avec les mêmes arguments et résultats :

`play`, `pause`, `seek`, `setLoop`, `loadTimeline`, `getTimeline`, `setStage`, `stagePresets`, `getStage`, `setStep`, `setEdges`, `setConditional`, `setSky`, `setLook`, `getLook`, `setClayColor`, `getClayColor`, `setQuality`, `setStereo`, `explodeFromGround`, `reframe`, `getCamera`, `setCamera`, `addShotCamera`, `shotCameras`, `getShotCamera`, `updateShotCamera`, `aimShotCamera`, `deleteShotCamera`, `lookThrough`, `setSplit`, `compositions`, `lookComposition`, `loadScene`, `loadArchive`, `getState`, `getParts`, `pick`, `getPerf`, `setPerf`, `capture`, `download`.

Deux autres commandes n'existent qu'ici :

| Commande | Effet |
|---|---|
| `load` | `args: [url]` : pose `src`, ce qui charge un autre modèle |
| `whenReady` | Répond quand le modèle est affiché |

Indisponibles par le pont : `setEnvironment`, `setStageParam`, `destroy`, `onFrame` et `overlay` (le paramètre d'URL `environment` couvre le premier). Toute autre commande répond `ok: false, error: 'unknown command: …'`.

`capture` répond par un `Blob`, qui voyage par `postMessage`. `pick` prend des coordonnées **de la page de l'iframe**.

## Événements

Du viewer vers le parent :

```js
{ tessera: 1, event: 'ready' | 'progress' | 'error' | 'time' | 'pick', detail }
```

Le `detail` est celui de l'[événement](/tessera-engine/fr/viewer-api/events/) `tessera-…` correspondant.

## Un enrobage en promesses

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
