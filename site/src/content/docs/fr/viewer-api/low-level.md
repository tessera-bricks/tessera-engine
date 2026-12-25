---
title: "API JavaScript : API bas niveau"
description: "Le Viewer WebAssembly et le chargeur de bibliothèque, sans l'élément."
sidebar:
  label: "API bas niveau"
  order: 8
---

L'élément est une fine couche autour du `Viewer` Rust, compilé en WebAssembly (`web/dist/pkg`). Utilisez-le directement quand il vous faut votre propre boucle de rendu ou votre propre structure de page. La propriété `viewer` de l'élément donne le même objet (`null` tant qu'il n'est pas prêt).

## Démarrer

```js
import init, { Viewer } from './pkg/tessera_web.js';
import { loadColors, loadModel } from './ldraw-loader.js';

await init();
const viewer = await Viewer.create(canvas);       // WebGPU, ou WebGL2 là où il n'y a pas de WebGPU
await loadColors(viewer, '/ldraw');               // LDConfig.ldr
await loadModel(viewer, text, { ldraw: '/ldraw' });
viewer.resize(canvas.width, canvas.height);
const draw = () => { viewer.render(); requestAnimationFrame(draw); };
draw();
```

Appelez `resize` chaque fois que la taille du canevas en pixels d'appareil change, et gardez votre boucle sous `frame_rate()` (0 : pas de limite). Dessinez tant que `playing()` ou `needs_frame()`.

## Le chargeur de bibliothèque

`ldraw-loader.js` récupère les fichiers de bibliothèque que le viewer demande.

| Fonction | Sens |
|---|---|
| `loadManifest(url, signal?)` | Lit un manifeste (lignes `dossier/nom`) dans une `Map(nom → dossier)` |
| `loadColors(viewer, ldraw, signal?)` | Récupère `LDConfig.ldr` et appelle `viewer.load_ldconfig` |
| `loadModel(viewer, modelText, { ldraw, manifest?, onProgress?, signal? })` | Appelle `viewer.load_model(text)` et récupère les fichiers qu'il signale manquants, par lots de 64, jusqu'à ce qu'il n'en manque plus. Les fichiers absents de la bibliothèque sont déclarés par `mark_absent`. `onProgress({ files, requested, passes })`. Renvoie `{ files, passes, ms }`. Annuler `signal` l'arrête et la promesse est rejetée |

Le viewer demande, le chargeur répond par `add_file(path, text)`. Sans manifeste, chaque fichier est cherché dans `parts/`, puis `p/`, puis `models/`.

## Méthodes du Viewer

`Viewer` expose des méthodes en snake_case. Celles de l'élément en sont des enveloppes ; le reste ci-dessous n'existe qu'ici.

| Groupe | Méthodes |
|---|---|
| Vie | `Viewer.create(canvas)`, `free()`, `resize(width, height)`, `render()`, `backend()` |
| Chargement | `load_ldconfig(text)`, `load_model(text)` (renvoie les noms de fichiers manquants), `add_file(path, text)`, `mark_absent(name)`, `load_stage(name, json)`, `set_environment(hdrBytes)` |
| Archive | `open_archive(bytes)` (renvoie le texte du modèle, s'il y en a un), `apply_archive()` |
| Modèle | `parts()`, `parts_json()`, `step()`, `step_count()`, `set_step(n)`, `set_edges(on)`, `set_conditional(on)`, `look()`, `set_look(name)`, `clay_color()`, `set_clay_color(rgb)`, `explode_from_ground()` |
| Décor | `set_stage(name)`, `stage_presets()`, `stage_json()`, `set_stage_param(id, value)`, `set_sky(on)`, `load_scene(json)` |
| Animation | `play()`, `pause()`, `playing()`, `seek(s)`, `time()`, `duration()`, `set_loop(on)`, `load_timeline(json)`, `timeline_json()` |
| Caméra de vue | `camera()` (renvoie `[x, y, z, distance, yaw, pitch, fov]`), `set_camera(x, y, z, distance, yaw, pitch, fov)`, `orbit(dyaw, dpitch)`, `pan(dx, dy)`, `zoom(factor)`, `reset_view()` |
| Caméras de prise de vue | `shot_cameras()`, `add_shot_camera()`, `update_shot_camera(i, patchJson)`, `aim_shot_camera(i)`, `delete_shot_camera(i)`, `look_through(i)`, `looking()` (-1 : caméra de vue), `set_split(on)`, `compositions()`, `look_composition(id)` |
| Désignation | `pick(x, y)` (pixels du canevas depuis le coin haut gauche, JSON) |
| Affichage | `set_quality(name)`, `frame_rate()`, `needs_frame()`, `set_stereo(mode, separation)` |

`orbit` prend des radians ; `camera()` renvoie des degrés. `set_look`, `set_stage` et `set_quality` renvoient `false` pour un nom inconnu.

La liste complète et typée est `web/dist/pkg/tessera_web.d.ts`.
