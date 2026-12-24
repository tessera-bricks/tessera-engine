// Debug panel for <tessera-viewer>, drawn on a 2D canvas over the viewer. A separate file: load it only where it is wanted.
//
//   import { attachDebug } from './tessera-viewer-debug.js';
//   const panel = attachDebug(document.querySelector('tessera-viewer'));   // { toggle(), destroy() }
//
// It shows the frame times of the last 120 frames as bars (green under 17 ms, amber under 34 ms, red beyond), the rate and the
// average and worst time of the last second, and what the viewer holds: backend, canvas size, quality, model, step, look, camera,
// animation, shooting camera, and the memory of the page when the browser tells. The time is that of preparing and submitting the
// frame; the GPU's own is not known in a browser.

const HISTORY = 120;
const WIDTH = 288;

export function attachDebug(element, { corner = 'top-left' } = {}) {
  const dpr = Math.max(1, Math.min(window.devicePixelRatio || 1, 2));
  const canvas = document.createElement('canvas');
  const lines = 11;
  const height = 74 + lines * 14 + 8;
  canvas.width = WIDTH * dpr;
  canvas.height = height * dpr;
  Object.assign(canvas.style, { position: 'absolute', width: `${WIDTH}px`, height: `${height}px`, [corner.includes('bottom') ? 'bottom' : 'top']: '8px', [corner.includes('right') ? 'right' : 'left']: '8px', borderRadius: '6px' });
  element.overlay.append(canvas);
  const g = canvas.getContext('2d');
  g.scale(dpr, dpr);

  const times = [];   // ms of the last frames
  const stamps = [];  // when they ended
  let slow = 0, frames = 0, dirty = true, hidden = false;
  const stop = element.onFrame(({ begin, end }) => {
    times.push(end - begin);
    stamps.push(end);
    if (times.length > HISTORY) { times.shift(); stamps.shift(); }
    if (end - begin > 33) slow++;
    frames++;
    dirty = true;
  });

  function draw() {
    if (hidden) return;
    const now = performance.now();
    const recent = [];
    for (let i = times.length - 1; i >= 0 && now - stamps[i] <= 1000; i--) recent.push(times[i]);
    const fps = recent.length > 1 ? ((recent.length - 1) * 1000) / (stamps[stamps.length - 1] - stamps[stamps.length - recent.length]) : 0;
    const avg = recent.length ? recent.reduce((a, b) => a + b, 0) / recent.length : 0;
    const worst = recent.length ? Math.max(...recent) : 0;

    g.clearRect(0, 0, WIDTH, height);
    g.fillStyle = 'rgba(12,14,18,.82)';
    g.fillRect(0, 0, WIDTH, height);
    // the bars: one per frame, 0 to 50 ms
    const top = 6, graph = 44, barWidth = (WIDTH - 12) / HISTORY;
    g.fillStyle = 'rgba(255,255,255,.06)';
    g.fillRect(6, top, WIDTH - 12, graph);
    times.forEach((t, i) => {
      g.fillStyle = t < 17 ? '#5bd18b' : t < 34 ? '#ffb300' : '#ff6b6b';
      const h = Math.min(t, 50) / 50 * graph;
      g.fillRect(6 + (HISTORY - times.length + i) * barWidth, top + graph - h, Math.max(barWidth - 0.5, 1), h);
    });
    g.strokeStyle = 'rgba(255,255,255,.25)';
    g.setLineDash([2, 3]);
    for (const ms of [16.7, 33.3]) {
      const y = top + graph - ms / 50 * graph;
      g.beginPath(); g.moveTo(6, y); g.lineTo(WIDTH - 6, y); g.stroke();
    }
    g.setLineDash([]);

    g.font = '11px ui-monospace, Menlo, monospace';
    g.textBaseline = 'top';
    const write = (i, text, color = '#cfd4dc') => { g.fillStyle = color; g.fillText(text, 8, top + graph + 6 + i * 14); };
    const heat = (ms) => (ms < 17 ? '#5bd18b' : ms < 34 ? '#ffb300' : '#ff6b6b');
    write(0, `${fps ? fps.toFixed(0) : 'idle'} fps   avg ${avg.toFixed(1)} ms   worst ${worst.toFixed(1)} ms`, fps ? heat(avg) : '#8b93a1');
    write(1, `${frames} frames drawn, ${slow} slower than 33 ms`, slow ? '#ffb300' : '#8b93a1');

    const v = element.viewer;
    if (!v) { write(2, 'loading…', '#8b93a1'); return; }
    const quality = element.getAttribute('quality') || 'quality';
    const c = v.camera(); // [x, y, z, distance, yaw, pitch, fov]
    const cam = c ? `yaw ${c[4].toFixed(0)}  pitch ${c[5].toFixed(0)}  dist ${c[3].toFixed(0)}  fov ${c[6].toFixed(0)}` : '';
    const looking = v.looking();
    write(2, v.backend().replace(' - ', '  ').slice(0, 44));
    write(3, `canvas ${element.clientWidth}x${element.clientHeight} css, ${canvas.ownerDocument.defaultView.devicePixelRatio} dpr, ${quality}`);
    write(4, `${v.parts()} parts   step ${v.step()}/${v.step_count()}   look ${v.look()}`);
    write(5, cam);
    write(6, `animation ${v.time().toFixed(2)} / ${v.duration().toFixed(2)} s ${v.playing() ? '(playing)' : '(paused)'}`);
    write(7, looking >= 0 ? `looking through shooting camera ${looking}` : 'looking through the view camera');
    const memory = performance.memory;
    write(8, memory ? `JS heap ${(memory.usedJSHeapSize / 1048576).toFixed(0)} MB of ${(memory.jsHeapSizeLimit / 1048576).toFixed(0)} MB` : 'JS heap: not given by this browser', '#8b93a1');
    write(9, `edges ${element.getAttribute('edges') ?? 'auto'}   conditional ${element.getAttribute('conditional') ?? 'auto'}   stage ${element.getAttribute('stage') ?? 'none'}`, '#8b93a1');
    write(10, `src ${(element.getAttribute('src') ?? '').split('/').pop()}`.slice(0, 46), '#8b93a1');
  }

  // the text at four a second; the bars when a frame has been drawn (about as often)
  const timer = setInterval(() => { if (dirty || performance.now() - (stamps.at(-1) ?? 0) < 1200) draw(); dirty = false; }, 250);
  draw();

  return {
    toggle() { hidden = !hidden; canvas.style.display = hidden ? 'none' : ''; if (!hidden) draw(); return !hidden; },
    destroy() { clearInterval(timer); stop(); canvas.remove(); },
  };
}
