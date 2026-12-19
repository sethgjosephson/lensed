// What the sources pane shows and emits in a host window (host/web/panes/hostSources.js): the node's Sources choice, plate, 3d, manual, or plate3d.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import {
  HOST_SOURCES, hostSourceKind, hostRigMode, hostBlock, emittedSources, hostLightRows, hostUsdBody, hostUsdKey, usdSummary, skippedReasons, hostTitle, hostReadsPlate, hostReadsScene,
  hostManualFromPixels, hostManualToPixels, manualEntryEmitter, hostManualSourceEmitter,
} from '../host/web/panes/hostSources.js';
import { normalizeRig } from '../core/rig.js';
import { platePixelEmitter } from '../core/sources.js';
import { imageDirection } from '../core/starburst.js';

const SCENE = {
  camera: { path: '/World/cam', cameraToWorld: [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1] },
  lights: [
    { path: '/World/key', type: 'SphereLight' },
    { path: '/World/sun', type: 'DistantLight' },
    { path: '/World/dome', type: 'DomeLight' },
  ],
  metersPerUnit: 0.01,
  metersPerUnitAuthored: false,
  upAxis: 'Y',
  timeCode: null,
};

test('the Sources choice comes from link.sources, null outside a host window', () => {
  assert.deepEqual(HOST_SOURCES, ['plate', '3d', 'manual', 'plate3d']);
  assert.equal(hostSourceKind({ host: 'nuke', sources: 'plate3d' }), 'plate3d');
  assert.deepEqual(HOST_SOURCES.filter(hostReadsPlate), ['plate', 'plate3d']);
  assert.deepEqual(HOST_SOURCES.filter(hostReadsScene), ['3d', 'plate3d']);
  assert.equal(hostSourceKind(null), null);
  assert.equal(hostSourceKind({ host: 'nuke', sources: '3d' }), '3d');
  assert.equal(hostSourceKind({ host: 'nuke', sources: 'Manual' }), 'manual');
  // A link written before link.sources existed extracts from the plate, as that node did.
  assert.equal(hostSourceKind({ host: 'nuke' }), 'plate');
  assert.equal(hostSourceKind({ host: 'nuke', sources: 'lights' }), 'plate');
});

test('plate and 3d set sources.mode, manual leaves it', () => {
  assert.equal(hostRigMode('plate'), 'luminance');
  assert.equal(hostRigMode('3d'), 'usd');
  assert.equal(hostRigMode('manual'), null);
  assert.equal(hostRigMode('plate3d'), 'luminance');
  assert.equal(hostRigMode(null), null);
});

test('the host block replaces the Input section and shows what the choice uses', () => {
  assert.deepEqual(hostBlock(null), { input: true, host: false, detection: true, manual: true, lights: false, extractPlate: true });
  assert.deepEqual(hostBlock('plate'), { input: false, host: true, detection: true, manual: true, lights: false, extractPlate: true });
  assert.deepEqual(hostBlock('3d'), { input: false, host: true, detection: false, manual: false, lights: true, extractPlate: false });
  assert.deepEqual(hostBlock('manual'), { input: false, host: true, detection: false, manual: true, lights: false, extractPlate: false });
  assert.deepEqual(hostBlock('plate3d'), { input: false, host: true, detection: true, manual: true, lights: true, extractPlate: true });
});

test('only the Sources choice is emitted in a host window, a plate node with its manual source', () => {
  const input = [{ id: 'plate' }];
  const usd = [{ id: 'light' }];
  const manual = { id: 'manual' };
  const all = { input, usd, manual, plateOn: true, manualOn: true };
  assert.deepEqual(emittedSources(null, all), [input[0], manual]);
  assert.deepEqual(emittedSources(null, { ...all, plateOn: false }), [manual]);
  assert.deepEqual(emittedSources(null, { ...all, manualOn: false }), [input[0]]);
  // A plate node adds its manual source when it is on (Add manual source), and plateOn is the standalone app's switch only.
  assert.deepEqual(emittedSources('plate', { ...all, plateOn: false }), [input[0], manual]);
  assert.deepEqual(emittedSources('plate', { ...all, manualOn: false }), [input[0]]);
  assert.deepEqual(emittedSources('3d', all), [usd[0]]);
  assert.deepEqual(emittedSources('manual', all), [manual]);
  assert.deepEqual(emittedSources('manual', { ...all, manualOn: false }), []);
});

test('a list of manual sources is emitted whole', () => {
  const input = [{ id: 'plate' }];
  const manual = [{ id: 'manual0' }, { id: 'manual2' }];
  assert.deepEqual(emittedSources(null, { input, manual, manualOn: true }), [input[0], ...manual]);
  assert.deepEqual(emittedSources('manual', { manual, manualOn: true }), manual);
  assert.deepEqual(emittedSources(null, { input, manual, manualOn: false }), [input[0]]);
});

test('a Plate + 3D node emits the plate sources no scene light stands for, the scene lights, and its manual source', () => {
  const at = (deg, id, angularRadius = 0) => ({ id, dir: [Math.sin((deg * Math.PI) / 180), 0, -Math.cos((deg * Math.PI) / 180)], radiance: [1, 1, 1], angularRadius });
  const input = [at(0, 'lamp'), at(6, 'practical')];
  const carried = [at(20, 'carried')];
  const usd = [at(0.4, 'lamp3d')];
  const manual = { id: 'manual', dir: [0, 0, -1], radiance: [1, 1, 1], angularRadius: 0 };
  const ids = (list) => list.map((e) => e.id);
  assert.deepEqual(ids(emittedSources('plate3d', { input, carried, usd, manual, manualOn: true, radiusDeg: 1 })), ['practical', 'carried', 'lamp3d', 'manual']);
  assert.deepEqual(ids(emittedSources('plate3d', { input, carried, usd, manual, manualOn: false, radiusDeg: 0.1 })), ['lamp', 'practical', 'carried', 'lamp3d']);
  assert.deepEqual(emittedSources('plate3d', { input, usd, enabled: false }), []);
});

test('light rows read the rig selection, missing lights on at gain 1', () => {
  const rows = hostLightRows(SCENE, { '/World/sun': { enabled: false }, '/World/key': { gain: 2.5 } });
  assert.deepEqual(rows, [
    { path: '/World/key', type: 'SphereLight', enabled: true, gain: 2.5, geometry: false, subsets: [] },
    { path: '/World/sun', type: 'DistantLight', enabled: false, gain: 1, geometry: false, subsets: [] },
    { path: '/World/dome', type: 'DomeLight', enabled: true, gain: 1, geometry: false, subsets: [] },
  ]);
  assert.deepEqual(hostLightRows(null, {}), []);
});

test('a mesh light row is placed by its shape and lists its subsets', () => {
  const scene = { lights: [{ path: '/car/back_lights_geo', type: 'Mesh', isGeometryLight: true, subsets: ['MGRP_backLight'] }, { path: '/car/marker', type: 'GeometrySource' }] };
  const rows = hostLightRows(scene, {});
  assert.deepEqual(rows.map((r) => [r.geometry, r.subsets]), [[true, ['MGRP_backLight']], [true, []]]);
});

test('the emitters request carries the scene lights and the rig selection', () => {
  const rig = { camera: { sceneUnitToMm: 10 }, sources: { assumedDistanceMm: 1e9, maxEmitters: 512, usd: { lights: { '/World/key': { enabled: false } }, includeDome: true } } };
  assert.deepEqual(hostUsdBody(SCENE, rig), { scene: SCENE, rig, lights: { '/World/key': { enabled: false } }, includeDome: true });
  assert.deepEqual(hostUsdBody(SCENE, { sources: {} }), { scene: SCENE, rig: { sources: {} }, lights: {}, includeDome: false });
});

test('the request key follows the fields the light mapping reads', () => {
  const rig = { camera: { sceneUnitToMm: 10 }, render: { colorspace: 'rec709' }, sources: { threshold: 1, assumedDistanceMm: 1e9, maxEmitters: 512, usd: { lights: {}, includeDome: false } } };
  const key = hostUsdKey(rig);
  const changed = (edit) => {
    const r = structuredClone(rig);
    edit(r);
    return hostUsdKey(r) !== key;
  };
  assert.equal(changed((r) => { r.sources.usd.lights['/World/key'] = { enabled: false }; }), true);
  assert.equal(changed((r) => { r.sources.usd.includeDome = true; }), true);
  assert.equal(changed((r) => { r.sources.assumedDistanceMm = 1e6; }), true);
  assert.equal(changed((r) => { r.sources.maxEmitters = 8; }), true);
  assert.equal(changed((r) => { r.camera.sceneUnitToMm = 1; }), true);
  assert.equal(changed((r) => { r.render.colorspace = 'acescg'; }), true);
  assert.equal(changed((r) => { r.sources.threshold = 4; }), false);
});

test('the summary and skipped reasons read a /api/usd/emitters response', () => {
  const res = {
    lights: 3,
    emitters: [{ lightPath: '/World/key' }],
    skipped: [{ path: '/World/sun', type: 'DistantLight', reason: 'disabled' }, { path: '/World/dome', type: 'DomeLight', reason: 'dome' }],
  };
  assert.equal(usdSummary(res), 'Extracted 1 emitters from 3 lights, 2 skipped (disabled, dome)');
  assert.equal(usdSummary({ lights: 1, emitters: [{}], skipped: [] }), 'Extracted 1 emitters from 1 lights');
  assert.deepEqual(skippedReasons(res), { '/World/sun': 'disabled', '/World/dome': 'dome' });
});

test('the host block title names the host and the node', () => {
  assert.equal(hostTitle('Nuke', 'Lensed1'), 'From Nuke Lensed1');
  assert.equal(hostTitle('Nuke', ''), 'From Nuke');
});

test('emittedSources: a plate host adds the sources its tracker carries off the plate, and no other choice does', () => {
  const input = [{ dir: [0, 0, -1], radiance: [1, 1, 1] }];
  const carried = [{ dir: [-0.54, 0.14, -0.83], radiance: [275, 275, 275], carried: true, carriedFrames: 22 }];
  assert.deepEqual(emittedSources('plate', { input, carried }), [...input, ...carried]);
  assert.deepEqual(emittedSources('3d', { input, carried, usd: [] }), []);
  assert.deepEqual(emittedSources('plate', { input, carried, enabled: false }), []);
  assert.deepEqual(emittedSources(null, { input, carried }), input);
});

test("a host's manual pixel is the emitter the plugin makes of it, and goes back to the same pixel", () => {
  // The plugin's manual source (add_manual_source in lensed-session) takes the direction whose direct path image lands on the pixel (imageDirection) and the angular radius of platePixelEmitter.
  const DEG = Math.PI / 180;
  const cols = 1920;
  const rows = 1080;
  // The double Gauss, a fisheye whose image circle ends inside the frame, and an anamorphic.
  for (const file of ['lenses/dgauss.50mm.json', 'lenses/fisheye-nikkor-1970.6mm.json', 'lenses/lookalike/cooke-anamorphic-i-special-flare/cooke-anamorphic-i-special-flare.50mm.json']) {
    // The pixels were chosen on the paraxial image plane: (640, 720) lies at the edge of the fisheye's image circle, where the chief ray of a sensor 0.06 mm nearer the lens misses.
    const doc = JSON.parse(readFileSync(new URL(`../${file}`, import.meta.url), 'utf8'));
    doc.sensor.focusPlane = 'paraxial';
    const rig = normalizeRig(doc);
    rig.sensor.height = (rig.sensor.width * rows) / cols;
    for (const [col, row, sizePx] of [[640, 720, 5], [960, 540, 3], [12.5, 1070.25, 0.5], [1900, 20, 40]]) {
      const want = platePixelEmitter(rig, cols, rows, col, row, sizePx, [1, 1, 1]);
      const manual = hostManualFromPixels(rig, { col, row, cols, rows, sizePx });
      // The direction of the pane's manual source at those angles (manualEmitter in host/web/panes/sourcesManual.js).
      const tx = Math.tan(manual.xDeg * DEG);
      const ty = Math.tan(manual.yDeg * DEG);
      const l = Math.hypot(tx, ty, 1);
      const dir = [tx / l, ty / l, -1 / l];
      const plugin = imageDirection(rig, (0.5 - col / cols) * rig.sensor.width, (row / rows - 0.5) * rig.sensor.height);
      for (let c = 0; c < 3; c++) assert.ok(Math.abs(dir[c] - plugin[c]) < 1e-12, `${file} pixel ${col}, ${row}: dir ${c} ${dir[c]}, plugin ${plugin[c]}`);
      assert.ok(Math.abs(manual.sizeDeg * DEG - want.angularRadius) < 1e-12 * want.angularRadius, `${file} pixel ${col}, ${row}: angular radius`);
      const back = hostManualToPixels(rig, manual, cols, rows);
      assert.ok(Math.abs(back.col - col) < 1e-3 && Math.abs(back.row - row) < 1e-3, `${file} pixel ${col}, ${row}: back at ${back.col}, ${back.row}`);
      assert.ok(Math.abs(back.sizePx - sizePx) < 1e-6 * sizePx, `${file} pixel ${col}, ${row}: size ${back.sizePx}, sent ${sizePx}`);
    }
  }
  const rig = normalizeRig(JSON.parse(readFileSync(new URL('../lenses/dgauss.50mm.json', import.meta.url), 'utf8')));
  // A host that sends no size leaves the manual source's size as it is.
  assert.equal('sizeDeg' in hostManualFromPixels(rig, { col: 640, row: 720, cols, rows, sizePx: 0 }), false);
});

test('the host block says where its choices are set and names the plate choice', async () => {
  const { hostSetOn, plateSqueezeLabel } = await import('../host/web/panes/hostSources.js');
  assert.equal(hostSetOn('Nuke'), 'Plate is set on the node.');
  assert.equal(hostSetOn('After Effects'), 'Sources and Plate are set on the effect.');
  assert.equal(plateSqueezeLabel('squeezed'), 'squeezed anamorphic');
  assert.equal(plateSqueezeLabel('desqueezed'), 'spherical or desqueezed');
});

test("a Nuke window offers the node's Sources choices with the node's labels, and another host's does not", async () => {
  const { HOST_SOURCE_OPTIONS, hostSourcesEditable, hostRigMode } = await import('../host/web/panes/hostSources.js');
  assert.deepEqual(HOST_SOURCE_OPTIONS, [['plate', 'Plate'], ['3d', '3D'], ['manual', 'Manual'], ['plate3d', 'Plate + 3D']]);
  assert.equal(hostSourcesEditable('Nuke'), true);
  assert.equal(hostSourcesEditable('After Effects'), false);
  assert.equal(hostSourcesEditable('the host'), false);
  // Each choice sets the rig's mode as the link does when the window opens; Manual leaves it.
  assert.deepEqual(HOST_SOURCE_OPTIONS.map(([k]) => hostRigMode(k)), ['luminance', 'usd', null, 'luminance']);
});

test("the view's desqueeze follows a plate's pixel aspect, else the lens squeeze over the sensor pixel", async () => {
  const { displaySqueeze } = await import('../host/web/panes/viewport.js');
  const square = { width: 36, height: 20.25, cols: 1920, rows: 1080 };
  // A spherical lens on a plate of pixel aspect 2 shows desqueezed by 2, as the host's viewer shows it.
  assert.equal(displaySqueeze(1, square, 2), 2);
  // A pixel aspect of 1, or none, leaves the stretch to the lens squeeze and the sensor pixel.
  assert.equal(displaySqueeze(1, square, 1), 1);
  assert.equal(displaySqueeze(2, square, null), 2);
  assert.equal(displaySqueeze(2, { ...square, height: 40.5 }, 1), 1);
});

// The After Effects link of a default effect with its manual source on, and the emitter the plugin's session makes of that source (lensed-session's add_manual_source, recorded by engine/lensed-session/tests/manual_source.rs).
const AE_LINK = JSON.parse(readFileSync(new URL('./fixtures/links/ae_manual.lensedlink.json', import.meta.url), 'utf8'));
const AE_EMITTER = JSON.parse(readFileSync(new URL('./fixtures/links/ae_manual.emitter.json', import.meta.url), 'utf8'));

test("a host window's manual source is the emitter the host's session makes of the link's pixel", () => {
  const mp = AE_LINK.link.manualPx;
  const rig = normalizeRig(AE_LINK.rig);
  const px = { col: mp.x, row: mp.height - mp.y, cols: mp.width, rows: mp.height, sizePx: mp.sizePx };
  const { manual, ...emitter } = hostManualSourceEmitter(rig, px, { intensity: mp.brightness }, 0);
  assert.equal(manual, true);
  assert.deepEqual(emitter, AE_EMITTER);
  // A source on the frame: it draws its flares and not a disk of its own while the plate is loaded, as in the host.
  assert.equal(emitter.pixelCount, 28);
  assert.equal(emitter.manualIndex, 0);
  // The app's frame does not change it: the host's frame is set on the rig as the host's sensor size sets it.
  const other = normalizeRig({ ...AE_LINK.rig, sensor: { ...AE_LINK.rig.sensor, cols: 640, rows: 480 } });
  const { manual: _, ...same } = hostManualSourceEmitter(other, px, { intensity: mp.brightness }, 0);
  assert.deepEqual(same, AE_EMITTER);
  // A radius under half a pixel is drawn at half a pixel, as the plugins pass it.
  const small = hostManualSourceEmitter(rig, { ...px, sizePx: 0.1 }, { intensity: mp.brightness }, 0);
  const half = hostManualSourceEmitter(rig, { ...px, sizePx: 0.5 }, { intensity: mp.brightness }, 0);
  assert.deepEqual(small, half);
  // A spectrum chosen in the app is kept.
  assert.equal(hostManualSourceEmitter(rig, px, { intensity: mp.brightness, spectrum: 'sodium' }, 0).spectrum, 'sodium');
});

test('outside a host window the manual source is the emitter of its field angles', () => {
  const entry = AE_LINK.emitters.manual[0];
  const deg = Math.PI / 180;
  const tx = Math.tan(entry.xDeg * deg);
  const ty = Math.tan(entry.yDeg * deg);
  const l = Math.hypot(tx, ty, 1);
  assert.deepEqual(manualEntryEmitter(entry, 0, 1e9), {
    dir: [tx / l, ty / l, -1 / l],
    distanceMm: 1e9,
    radiance: [200000, 200000, 200000],
    angularRadius: 0.1 * deg,
    manual: true,
    manualIndex: 0,
  });
  assert.equal(manualEntryEmitter({ ...entry, spectrum: 'sodium' }, 2, 1e9).spectrum, 'sodium');
  assert.equal('spectrum' in manualEntryEmitter({ ...entry, spectrum: 'smooth' }, 2, 1e9), false);
});

test("on a portrait frame the host window's manual source is the same on the host's rig and on the rig the app framed", () => {
  const mp = AE_LINK.link.manualPx;
  const px = { col: 400, row: 1300, cols: 1080, rows: 1920, sizePx: mp.sizePx };
  const host = hostManualSourceEmitter(normalizeRig(AE_LINK.rig), px, { intensity: mp.brightness }, 0);
  // The app sets a portrait plate's frame on the rig as setPlate does: the 36 by 24 mm sensor turned, written with sensor.turn true.
  const framed = normalizeRig({ ...AE_LINK.rig, sensor: { ...AE_LINK.rig.sensor, cols: 1080, rows: 1920, width: 36 * 1080 / 1920, height: 36, turn: true } });
  assert.deepEqual(hostManualSourceEmitter(framed, px, { intensity: mp.brightness }, 0), host);
  // The turned sensor moves the source's direction from the one of an unturned sensor of the same frame.
  const unturned = normalizeRig({ ...AE_LINK.rig, sensor: { ...AE_LINK.rig.sensor, turn: false } });
  assert.notDeepEqual(hostManualSourceEmitter(unturned, px, { intensity: mp.brightness }, 0).dir, host.dir);
});
