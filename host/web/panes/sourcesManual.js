// Manual source section of the sources pane (panes/sourcesPane.js): the hand placed source, its controls, and app.sources, which other panes drive.

import { h, select } from '../ui/dom.js';
import { scrub } from '../ui/scrub.js';
import { group, props } from '../ui/layout.js';
import { SPECTRUM_PRESETS } from '../../../core/spectra.js';
import { hostBlock, hostManualFromPixels, hostManualToPixels, manualEntryEmitter, hostManualSourceEmitter } from './hostSources.js';
import { modeChoice } from './sourceChoice.js';
import { imageDirection } from '../../../core/starburst.js';

export const DEG = Math.PI / 180;

// Inverse of dirToPixel: the unit direction toward a plate pixel.
export function pixelToDir(col, row, efl, sensor, width, height) {
  const x = (0.5 - col / width) * sensor.width;
  const y = (row / height - 0.5) * sensor.height;
  const d = [-x / efl.x, -y / efl.y, -1];
  const l = Math.hypot(d[0], d[1], d[2]);
  return [d[0] / l, d[1] / l, d[2] / l];
}

// Adds the Manual source section to pane, the object the modules of the sources pane share.
export function installManual(pane, app) {
  Object.assign(pane, { manualEmitter, manualEmitters, placeManual });

  // Manual source row: one hand placed source that is emitted on top of the input's sources, with or without a plate.
  // Its state lives in app.scene.emitters.manual[0] (core/scene.js), not localStorage; app.js imports a value stored in localStorage once.
  // Further entries of a scene's emitters.manual are not edited here; they are kept in the scene and emitted when on (manualEmitters).
  const test = { ...app.scene.emitters.manual[0] };
  const testIntensity = scrub({
    value: test.intensity, log: true, digits: 4, min: 1e-4, doc: 'src.test.brightness',
    onChange: (v) => { test.intensity = v; saveTest(); },
  });
  const testSize = scrub({
    value: test.sizeDeg, step: 0.002, digits: 3, min: 0.001, max: 10, doc: 'src.test.radius',
    onChange: (v) => { test.sizeDeg = v; saveTest(); },
  });
  // The manual source's spectrum (core/spectra.js); smooth is left out of the scene, as a missing field means it.
  const testSpectrum = select(SPECTRUM_PRESETS.map((m) => [m, m]), test.spectrum || 'smooth', (v) => {
    if (v === 'smooth') delete test.spectrum;
    else test.spectrum = v;
    saveTest();
  }, { doc: 'src.test.spectrum' });
  const testAngle = h('span', { class: 'num', style: { whiteSpace: 'nowrap' } });
  const testOn = h('input', { type: 'checkbox', checked: test.on, doc: 'src.test.emit', onchange: (e) => { test.on = e.target.checked; saveTest(); } });
  // Laid out as a label and field grid like the detection settings, so it wraps by rows instead of stretching fields across the pane.
  const testRow = props([
    ['emit', h('div', { class: 'multi' }, testOn, testAngle)],
    ['brightness', testIntensity.el],
    ['radius (deg)', testSize.el],
    ['spectrum', testSpectrum],
  ]);
  const testGroup = group('src.test', 'Manual source');
  testGroup.body.append(testRow);

  function saveTest() {
    app.updateScene((s) => { s.emitters.manual[0] = { ...test }; });
    pane.emitTest();
  }

  // The host's manual source in the host's pixels while a host window holds it (placeManualPixels): {col, row, cols, rows, sizePx}, and the field angles and radius the manual source had when they were last set, which tell an edit made in the app.
  let hostPx = null;

  // The host's pixels of the manual source, brought up to date with an edit made in the app: a moved source takes the pixel of its direction's direct path image and a resized one the radius there (hostSources.js hostManualToPixels), and the rest is kept.
  function syncHostPx() {
    if (!hostPx || !pane.hostKind) return null;
    const moved = test.xDeg !== hostPx.xDeg || test.yDeg !== hostPx.yDeg;
    const resized = test.sizeDeg !== hostPx.sizeDeg;
    if (moved || resized) {
      const p = hostManualToPixels(app.rig, test, hostPx.cols, hostPx.rows);
      if (!p) return null;
      if (moved) Object.assign(hostPx, { col: p.col, row: p.row });
      if (resized) hostPx.sizePx = p.sizePx;
      Object.assign(hostPx, { xDeg: test.xDeg, yDeg: test.yDeg, sizeDeg: test.sizeDeg });
    }
    return hostPx;
  }

  // The manual source as an emitter: in a host window that sent its manual source, the emitter the host's plugin makes of its pixels (hostSources.js hostManualSourceEmitter), so the app draws what the host renders; elsewhere from its field angles.
  // The host's emitter depends on the rig, so it is kept until the rig, the pixels, or the entry change.
  // A rig the host's emitter cannot be made on (no paraxial focus) gives the emitter of the field angles.
  let hostCache = null;
  function manualEmitter() {
    const px = syncHostPx();
    if (!px) return emitterOf(test, 0);
    const key = JSON.stringify([px.col, px.row, px.cols, px.rows, px.sizePx, test.intensity, test.spectrum ?? null]);
    if (!hostCache || hostCache.rig !== app.rig || hostCache.key !== key) {
      let emitter = null;
      try {
        emitter = hostManualSourceEmitter(app.rig, px, test, 0);
      } catch {
        emitter = null;
      }
      hostCache = { rig: app.rig, key, emitter };
    }
    return hostCache.emitter ? { ...hostCache.emitter } : emitterOf(test, 0);
  }

  // A manual source entry as an emitter, from its field angles (hostSources.js manualEntryEmitter).
  function emitterOf(entry, index) {
    return manualEntryEmitter(entry, index, app.rig.sources.assumedDistanceMm);
  }

  // The emitters of every manual source that is on, in the order of the scene's emitters.manual: the one this section edits, then the scene's further entries.
  function manualEmitters() {
    const list = test.on ? [manualEmitter()] : [];
    app.scene.emitters.manual.forEach((entry, k) => {
      if (k > 0 && entry.on) list.push(emitterOf(entry, k));
    });
    return list;
  }

  // Places the manual source at a pixel of a frame of cols by rows pixels (the viewport's sensor frame or this pane's plate frame) and switches it on.
  // The direction is the one whose direct path image lands on that pixel through the lens (core/starburst.js imageDirection), so the source sits under the cursor through the distortion and the squeeze of an anamorphic; the pinhole of pixelToDir is its first guess.
  function placeManual(col, row, cols, rows) {
    const f = pane.efl();
    if (!Number.isFinite(f.y)) return;
    const sensor = app.rig.sensor;
    const d = app.rig.lens ? imageDirection(app.rig, (0.5 - col / cols) * sensor.width, (row / rows - 0.5) * sensor.height) : pixelToDir(col, row, f, sensor, cols, rows);
    test.xDeg = Math.atan2(d[0], -d[2]) / DEG;
    test.yDeg = Math.atan2(d[1], -d[2]) / DEG;
    test.on = true;
    testOn.checked = true;
    saveTest();
  }

  // The manual source in a host's plate pixels (a host link): col from the left, row from the top, and its radius in pixels, as the host's plugin maps a pixel to its manual source (hostSources.js hostManualToPixels).
  // While the host's pixels are held, they go back as they are, so the host renders the source the app drew.
  function manualPixels(cols, rows) {
    const px = syncHostPx();
    if (px && px.cols === cols && px.rows === rows) return { on: !!test.on, col: px.col, row: px.row, sizePx: px.sizePx, intensity: test.intensity };
    const f = pane.efl();
    if (!Number.isFinite(f.x)) return null;
    const p = hostManualToPixels(app.rig, test, cols, rows);
    if (!p) return null;
    return { on: !!test.on, col: p.col, row: p.row, sizePx: p.sizePx, intensity: test.intensity };
  }

  // Places the manual source from a host's plate pixels (the inverse of manualPixels): the emitter the host's plugin makes of that pixel (hostSources.js hostManualFromPixels), so the app draws the source the host renders.
  function placeManualPixels({ on, col, row, cols, rows, sizePx, intensity }) {
    const f = pane.efl();
    if (!Number.isFinite(f.x)) return;
    Object.assign(test, hostManualFromPixels(app.rig, { col, row, cols, rows, sizePx }));
    hostPx = { col, row, cols, rows, sizePx, xDeg: test.xDeg, yDeg: test.yDeg, sizeDeg: test.sizeDeg };
    if (intensity > 0) test.intensity = intensity;
    test.on = !!on;
    testOn.checked = test.on;
    testIntensity.set(test.intensity);
    testSize.set(test.sizeDeg);
    saveTest();
  }

  // The sources controls other panes drive (the quick panel and the viewport's drag to place): the manual source and whether the input's sources are emitted.
  app.sources = {
    get manual() {
      return { ...test };
    },
    get plateOn() {
      return pane.plateOn;
    },
    // Whether something the Sources choice reads is loaded: a plate or sequence for Plate and Position, an open stage for 3D, either for Plate + 3D.
    get hasInput() {
      const input = pane.choiceInput();
      return input.plate || input.stage;
    },
    // What the Sources choice reads that is not loaded, for the tooltip of the input's sources switch while it has nothing to emit.
    get missingInput() {
      return { plate: 'No plate or sequence is loaded', '3d': 'No USD stage is open', plate3d: 'No plate, sequence, or USD stage is loaded' }[modeChoice(app.rig?.sources.mode)];
    },
    // The host window's Sources choice ("plate", "3d", "manual", or "plate3d"), null in the standalone app.
    get hostSources() {
      return pane.hostKind;
    },
    // Whether the manual source is on and emitted: in a host window only when the node's Sources choice is manual.
    get manualActive() {
      return !!test.on && hostBlock(pane.hostKind).manual;
    },
    setHost: pane.setHost,
    setManual(patch) {
      Object.assign(test, patch);
      testOn.checked = test.on;
      testIntensity.set(test.intensity);
      testSize.set(test.sizeDeg);
      saveTest();
    },
    setPlateOn(on) {
      pane.plateOn = !!on;
      app.updateScene((s) => { s.emitters.plate = pane.plateOn; });
      pane.emitTest();
    },
    // The Sources switch (scene emitters.enabled): off emits no source; the plate, manual, and host choices are kept for when it is on again.
    get sourcesOn() {
      return app.scene.emitters.enabled !== false;
    },
    setSourcesOn(on) {
      app.updateScene((s) => { s.emitters.enabled = !!on; });
      pane.emitTest();
    },
    placeManual,
    manualPixels,
    placeManualPixels,
    // The loaded input as a scene names it (sceneInputs), with the colorspace it was read in.
    inputs: () => pane.sceneInputs(),
  };

  Object.assign(pane, { test, testIntensity, testSize, testSpectrum, testAngle, testOn, testGroup });
}
