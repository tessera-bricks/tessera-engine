// The acceptance scripts of the viewer page. Keep them up to date: every public method, attribute and
// event of <tessera-viewer> appears here (`node --test web/test/scripts.test.mjs` checks it).
//
// A step is a piece of code, shown as written and run as written. It sees:
//   v          the <tessera-viewer> element (its calls are written in the journal)
//   s          an object kept from one step to the next
//   sleep(ms)  a pause
//   next(name) a promise of the next event of that name
//   files()    the files of web/demo/models/
//   remount()  a new element in place of the current one (after destroy)
//   log(text)  a line in the journal
export const SCRIPTS = [
  { id: 'load', title: "Loading a model", about: 'Loads the model again through the src attribute.', steps: [
    `await v.whenReady();`,
    `log(v.viewer.parts() + ' parts, ' + v.viewer.step_count() + ' steps, ' + v.viewer.backend());`,
    `const ready = next('tessera-ready');\nconst src = v.getAttribute('src');\nv.removeAttribute('src');\nv.setAttribute('src', src);\nawait ready;`,
  ] },
  { id: 'animation', title: 'Animation: play, pause, seek', about: 'A camera turns around the model in 4 s.', steps: [
    `await v.addShotCamera();\ns.index = (await v.shotCameras()).length - 1;\ns.id = (await v.shotCameras())[s.index].id;`,
    `await v.loadTimeline({ duration: 4, fps: 30, cuts: [], links: [], tracks: [\n  { path: 'cameras/' + s.id + '/orbit/yaw', keys: [{ t: 0, value: 0 }, { t: 4, value: 360 }] }] });\nawait v.lookThrough(s.index);`,
    `await v.setLoop(true);\nawait v.play();\nawait next('tessera-time');\nawait sleep(2000);`,
    `await v.pause();\nawait sleep(800);`,
    `await v.seek(1);\nawait sleep(800);\nawait v.seek(3);\nawait sleep(800);`,
    `await v.setLoop(false);\nawait v.lookThrough(-1);\nawait v.deleteShotCamera(s.index);`,
  ] },
  { id: 'stage', title: 'Ready-made settings', about: 'Goes through every setting, then back to none.', steps: [
    `s.presets = await v.stagePresets();`,
    `for (const name of s.presets) {\n  await v.setStage(name);\n  await sleep(1500);\n}`,
    `await v.setStage('jungle');\nconst relief = (await v.getStage()).params.find((p) => p.id === 'relief_height');\nfor (const value of [relief.min, relief.max, relief.default]) {\n  log('relief_height ' + value + ' -> ' + await v.setStageParam('relief_height', value));\n  await sleep(1200);\n}\nlog('unknown parameter -> ' + await v.setStageParam('nope', 1));`,
    // bodies added to a painted sky follow to another setting, and leave when the same one is loaded again
    `await v.setStage('jungle');\nlog((await v.getStage()).params.some((p) => p.id === 'planet_count') ? 'bodies already there' : 'no bodies in this setting (added in the studio: Sky tab)');\nawait v.setStage('aerial');\nlog('planet_count -> ' + await v.setStageParam('planet_count', 2));\nawait sleep(1500);`,
    // one sky for every hour: a sunset into a starry night, then the air thins down to space
    `await v.setStage('aerial');\nconst keys = (path, a, b, c) => ({ path, keys: [{ t: 0, value: a }, { t: 4, value: b }, { t: 8, value: c }] });\nawait v.loadTimeline({ duration: 8, fps: 30, cuts: [], links: [], tracks: [\n  keys('sky/aerial/follow', 1, 1, 1),\n  keys('sky/sun_elevation', 45, -25, 30),\n  keys('sky/aerial/atmosphere', 1, 1, 0) ] });\nawait v.play();\nawait sleep(8500);\nawait v.pause();`,
    `await v.setStage('plateau');\nawait v.setSky(false);\nawait sleep(1500);\nawait v.setSky(true);\nawait sleep(1500);`,
    `const hdr = (await files()).find((f) => f.ext === 'hdr');\nif (hdr) await v.setEnvironment(hdr.url);\nelse log('no .hdr in web/demo/models/: environment not tried');`,
    `await v.setStage('none');`,
  ] },
  { id: 'finishes', title: 'Finishes of the colours', about: 'Plastic, chrome, metal, pearl, matte metallic, rubber: in an open setting then indoors, the metals are never black.', steps: [
    `s.src = v.getAttribute('src');\nconst ready = next('tessera-ready');\nv.setAttribute('src', 'models/finishes.ldr');\nawait ready;`,
    `for (const name of ['desert', 'showroom', 'none']) {\n  await v.setStage(name);\n  await sleep(2500);\n}`,
    `const ready = next('tessera-ready');\nv.setAttribute('src', s.src);\nawait ready;`,
  ] },
  { id: 'camera', title: 'Camera: read, set, reframe', about: 'The view turns, then is framed again.', steps: [
    `s.camera = await v.getCamera();`,
    `for (const yaw of [0, 90, 180, 270]) {\n  await v.setCamera({ yaw, pitch: 20 });\n  await sleep(800);\n}`,
    `await v.setCamera({ distance: s.camera.distance / 2, fov: 45 });\nawait sleep(1200);`,
    `await v.reframe();\nawait v.setCamera(s.camera);`,
  ] },
  { id: 'shots', title: 'Shooting cameras', about: 'Two cameras, a look through each, split screen, removal.', steps: [
    `s.start = (await v.shotCameras()).length;\nawait v.setCamera({ yaw: 0, pitch: 5 });\nawait v.addShotCamera();\nawait v.setCamera({ yaw: 90, pitch: 60 });\nawait v.addShotCamera();`,
    `await v.setCamera({ yaw: 35, pitch: 25 });\nawait v.lookThrough(s.start);\nawait sleep(1500);\nawait v.lookThrough(s.start + 1);\nawait sleep(1500);`,
    `await v.lookThrough(-1);\nawait v.setSplit(true);\nawait sleep(2000);\nawait v.setSplit(false);`,
    `await v.deleteShotCamera(s.start + 1);\nawait v.deleteShotCamera(s.start);\nawait v.shotCameras();`,
  ] },
  { id: 'steps', title: 'Build steps', about: 'The model is built, then shown whole again.', steps: [
    `await v.whenReady();\ns.count = v.viewer.step_count();`,
    `for (let i = 1; i <= 8; i++) {\n  await v.setStep(Math.round(s.count * i / 8));\n  await sleep(600);\n}`,
    `await v.setStep(-1);`,
  ] },
  { id: 'look', title: 'Look of the model', about: 'Colour, clay (with other clay colours), BFC, facets; then the attributes; then back to colour.', steps: [
    `for (const look of ['clay', 'bfc', 'facets', 'color']) {\n  await v.setLook(look);\n  log(look + ' -> ' + await v.getLook());\n  await sleep(1200);\n}`,
    `await v.setLook('clay');\nfor (const color of ['#d9d5cc', '#7aa6d6', '#c97b5a', 0x88aa66]) {\n  await v.setClayColor(color);\n  log('clay ' + await v.getClayColor());\n  await sleep(1000);\n}`,
    `v.setAttribute('look', 'facets');\nawait sleep(1000);\nv.setAttribute('look', 'clay');\nv.setAttribute('clay-color', '#aabbcc');\nawait sleep(1000);\nlog(JSON.stringify(await v.getState()));`,
    `await v.setLook('color');\nawait v.setClayColor('#d9d5cc');\nv.removeAttribute('look');\nv.removeAttribute('clay-color');`,
  ] },
  { id: 'state', title: 'Reading what the viewer shows', about: 'State, animation and setting as data; explosion from the floor.', steps: [
    `s.state = await v.getState();\nlog(JSON.stringify(s.state));`,
    `log('animation: ' + JSON.stringify(await v.getTimeline()).slice(0, 200));\nlog('setting: ' + JSON.stringify(await v.getStage()).slice(0, 200));`,
    `await v.setPerf(true);\nawait v.setCamera({ yaw: 0 });\nfor (let yaw = 0; yaw <= 360; yaw += 10) {\n  await v.setCamera({ yaw });\n  await sleep(30);\n}\nlog(JSON.stringify(await v.getPerf()));\nawait sleep(1500);\nv.removeAttribute('perf');\nv.setAttribute('perf', 'true');\nawait v.setPerf(false);`,
    `await v.explodeFromGround();\nlog('explosion anchored on the floor');`,
  ] },
  { id: 'pick', title: 'Picking a part', about: 'Click the model: the part under the pointer is written in the journal. Then the list of parts.', steps: [
    `v.setAttribute('pick', 'true');\nlog('click a part of the model within 20 s (a click on the background answers null)');\nconst clicked = await Promise.race([next('tessera-pick').catch(() => null), sleep(20000).then(() => null)]);\nlog(clicked ? JSON.stringify(clicked.part) : 'no click');`,
    `const box = v.getBoundingClientRect();\ns.hit = await v.pick(box.left + box.width / 2, box.top + box.height / 2);\nlog('centre: ' + JSON.stringify(s.hit));\nlog('corner: ' + JSON.stringify(await v.pick(box.left + 2, box.top + 2)));`,
    `const parts = await v.getParts();\nlog(parts.length + ' parts; first: ' + JSON.stringify(parts[0]));\nif (s.hit) log('is in the list: ' + parts.some((p) => p.id === s.hit.id));`,
    `v.removeAttribute('pick');`,
  ] },
  { id: 'shot-edit', title: 'Editing a shooting camera', about: 'Name, lens, depth of field, lock, then aim from the view.', steps: [
    `await v.addShotCamera();\ns.index = (await v.shotCameras()).length - 1;\nlog(JSON.stringify(await v.getShotCamera(s.index)));`,
    `await v.updateShotCamera(s.index, { name: 'Edited', fov: 20, dof: { focus: 1, aperture: 18 }, locked: true });\nlog(JSON.stringify(await v.getShotCamera(s.index)));\nawait v.lookThrough(s.index);\nawait sleep(1500);`,
    `await v.updateShotCamera(s.index, { dof: null, locked: false });\nawait v.lookThrough(-1);\nawait v.setCamera({ yaw: 120, pitch: 30 });\nawait v.aimShotCamera(s.index);\nawait v.lookThrough(s.index);\nawait sleep(1500);`,
    `await v.lookThrough(-1);\nawait v.deleteShotCamera(s.index);`,
  ] },
  { id: 'capture', title: 'Capturing a picture', about: 'The canvas as a PNG, a JPEG, and through a shooting camera. The pictures are shown below the journal text as sizes.', steps: [
    `const png = await v.capture();\nlog('png ' + png.type + ' ' + png.size + ' bytes');\ns.url = URL.createObjectURL(png);\nlog(s.url);`,
    `const jpeg = await v.capture({ type: 'image/jpeg', quality: 0.8 });\nlog('jpeg ' + jpeg.type + ' ' + jpeg.size + ' bytes');`,
    `await v.download({ filename: 'tessera-view.png' });\nlog('downloaded tessera-view.png');`,
    `await v.addShotCamera();\ns.index = (await v.shotCameras()).length - 1;\nawait v.updateShotCamera(s.index, { fov: 15 });\nconst shot = await v.capture({ camera: s.index });\nlog('through the camera: ' + shot.size + ' bytes; view back: ' + (await v.getCamera()).distance);\nawait v.deleteShotCamera(s.index);`,
  ] },
  { id: 'debug', title: 'Debug panel', about: 'The optional debug panel (tessera-viewer-debug.js): frame bars, rates, what the viewer holds.', steps: [
    `const { attachDebug } = await import(new URL('../tessera-viewer-debug.js', document.baseURI).href);\ns.panel = attachDebug(v);\nlog('panel on, top left of the viewer');`,
    `s.frames = 0;\ns.stop = v.onFrame(() => s.frames++);\nfor (let yaw = 0; yaw <= 360; yaw += 6) {\n  await v.setCamera({ yaw });\n  await sleep(30);\n}\ns.stop();\nlog(s.frames + ' frames seen by onFrame');`,
    `log('overlay layer: ' + v.overlay.tagName);\nawait sleep(1500);\ns.panel.toggle();\nawait sleep(800);\ns.panel.toggle();`,
    `s.panel.destroy();`,
  ] },
  { id: 'lines', title: 'Edges and quality', about: 'Edges, conditional lines, then the three qualities.', steps: [
    `await v.setEdges(false);\nawait sleep(1200);\nawait v.setEdges(true);\nawait v.setConditional(false);\nawait sleep(1200);\nawait v.setConditional(true);`,
    `for (const name of ['balanced', 'eco', 'quality']) {\n  await v.setQuality(name);\n  await sleep(1500);\n}`,
  ] },
  { id: 'stereo', title: 'Stereo', about: 'Side by side, crossed, anaglyph, then a single view.', steps: [
    `for (const mode of ['side-by-side', 'crossed', 'anaglyph']) {\n  await v.setStereo(mode);\n  await sleep(1800);\n}`,
    `await v.setStereo('off');`,
  ] },
  { id: 'files', title: 'Scene and .tsra archive', about: 'Loads a scene file, then an archive of web/demo/models/.', steps: [
    `const file = (await files()).find((f) => f.name === 'scene.json');\nif (file) await v.loadScene(await (await fetch(file.url)).text());\nelse log('no scene.json in web/demo/models/');`,
    `const tsra = (await files()).find((f) => f.ext === 'tsra');\nif (tsra) await v.loadArchive(tsra.url);\nelse log('no .tsra in web/demo/models/');`,
    `s.compositions = await v.compositions();\nif (s.compositions.length) {\n  await v.lookComposition(s.compositions[0].id);\n  await sleep(2000);\n  await v.lookComposition('');\n}`,
    `await v.setStage('none');\nremount();\nawait v.whenReady();`,
  ] },
  { id: 'errors', title: 'Expected errors', about: 'Each error is reported without blocking the viewer.', steps: [
    `s.src = v.getAttribute('src');\nconst error = next('tessera-error');\nv.setAttribute('src', 'models/absent.mpd');\nawait error;`,
    `const ready = next('tessera-ready');\nv.setAttribute('src', s.src);\nawait ready;`,
    `await v.setStage('inconnu');   // false expected`,
    `await v.setEnvironment('models/absent.hdr').catch((e) => log('refused: ' + e.message));`,
  ] },
  { id: 'life', title: 'Life cycle: destroy', about: 'Removed, put back, destroyed, then a new element.', steps: [
    `const parent = v.parentNode;\nv.remove();\nawait sleep(800);\nparent.append(v.element);\nawait v.reframe();`,
    `v.destroy();\nawait v.reframe().catch((e) => log('refused: ' + e.message));`,
    `const made = remount();\nawait made.whenReady();`,
  ] },
];
