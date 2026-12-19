// The focus solve of lens.focus (docs/schema/motion.md) through normalizeRig: a set sensor.z behind the plates of sensor.stack, a travel behind the infinity position, a gap whose vertices meet before its edges, and a closest focus that forms a real image.
// The lens files of engine/lensed-core/tests/fixtures/focus_solver/ carry focus groups the library does not: the Cooke Anamorphic/i zoom with its focus sub group G11, and US 2024/0053589 A1, Example 1 with its focus motion and a set sensor.z on the paraxial image of infinity.
// engine/lensed-core/tests/focus_solver.rs runs the same cases in Rust.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { normalizeRig, validateRig } from '../core/rig.js';
import { focusZ } from '../core/sensor.js';
import { readJSON } from './fixtures/helpers.js';

const cooke = () => readJSON('engine/lensed-core/tests/fixtures/focus_solver/cooke-anamorphic-zoom-focus.json');
const atlas = () => readJSON('engine/lensed-core/tests/fixtures/focus_solver/US20240053589A1_Example01-focus.json');

// The Master Prime 50mm with its floating focus groups as gaps 9 (rate -1) and 12 (rate 0.0684), and sensor.z set to the plane the file's own auto focus finds at infinity.
const masterPrime = () => {
  const doc = readJSON('lenses/masterprime-2004.50mm.json');
  const z = normalizeRig(doc).sensor.z;
  doc.lens.focus = { gaps: [{ surface: 9, rate: -1 }, { surface: 12, rate: 0.0684 }] };
  doc.sensor.z = z;
  return doc;
};

// The two plate stack of the look check's on variant (tools/screenshots.mjs).
const stack = () => [
  { thicknessMm: 1.45, glass: 'N-BK7', coating: { type: 'preset', name: 'broadband-modern' }, gapMm: 0.5, semiDiameterMm: null },
  { thicknessMm: 0.8, glass: 'N-BK7', coating: { type: 'preset', name: 'broadband-modern' }, gapMm: 0.5, semiDiameterMm: null },
];

const at = (doc, distance, plane) => {
  const v = structuredClone(doc);
  v.sensor.focusDistanceMm = distance;
  v.sensor.focusPlane = plane;
  return v;
};

test('a set sensor.z takes the image through the plates of sensor.stack', () => {
  const doc = cooke();
  doc.sensor.stack = stack();
  for (const plane of ['best', 'paraxial']) {
    for (const d of [999999, 2000, 600, 500]) {
      const n = normalizeRig(at(doc, d, plane));
      // A normalized rig has a set sensor.z and its plates as surfaces; normalized again it keeps every value.
      assert.deepEqual(normalizeRig(structuredClone(n)), n, `${plane} ${d} mm`);
      if (plane === 'paraxial') {
        const image = focusZ(n.lens, n.sensor.focusDistanceMm, 550);
        assert.ok(Math.abs(image - n.sensor.z) < 1e-6, `${d} mm: image ${image} against sensor ${n.sensor.z}`);
      }
    }
  }
  // The file's set sensor.z, the paraxial image of infinity without plates, takes a travel that brings the image through the plates back to it.
  const plated = atlas();
  plated.sensor.stack = stack();
  const bare = normalizeRig(at(atlas(), 1e9, 'paraxial'));
  const n = normalizeRig(at(plated, 1e9, 'paraxial'));
  assert.equal(n.sensor.z, bare.sensor.z);
  assert.ok(Math.abs(bare.lens.focus.travel) < 1e-9 && n.lens.focus.travel > 1, `travel ${bare.lens.focus.travel} without plates, ${n.lens.focus.travel} with`);
  assert.ok(Math.abs(focusZ(n.lens, 1e9, 550) - n.sensor.z) < 1e-6);
  assert.deepEqual(normalizeRig(structuredClone(n)), n);
});

test('the travel runs behind the infinity position down to where a gap shuts', () => {
  // The plane of best focus at f/2.8 lies in front of the file's sensor.z, the paraxial image of infinity.
  const far = normalizeRig(at(atlas(), 1e9, 'best'));
  assert.ok(far.lens.focus.travel < -0.05 && far.lens.focus.travel > -1, `travel ${far.lens.focus.travel}`);
  assert.ok(far.lens.surfaces[1].thickness > 0 && far.lens.surfaces[1].thickness < 8.3);
  assert.equal(far.lens.focus.clamp, undefined);
  assert.deepEqual(normalizeRig(structuredClone(far)), far);
  assert.ok(normalizeRig(at(atlas(), 1000, 'best')).lens.focus.travel > 10);
  // With sensor.z "auto" the sensor keeps its distance behind the last surface, which moves forward with the primary lens component, so a closer focus takes a travel further behind the infinity position, down to where gap 1 shuts.
  const doc = atlas();
  doc.sensor.z = 'auto';
  const mid = normalizeRig(at(doc, 20000, 'paraxial'));
  assert.ok(mid.lens.focus.travel < -1 && mid.lens.focus.clamp === undefined, `travel at 20000 mm ${mid.lens.focus.travel}`);
  const clamped = normalizeRig(at(doc, 2000, 'paraxial'));
  const { requestedMm, closestMm } = clamped.lens.focus.clamp;
  assert.equal(requestedMm, 2000);
  assert.ok(closestMm > 2000 && closestMm < 20000, `closest focus ${closestMm} mm`);
  assert.equal(clamped.sensor.focusDistanceMm, closestMm);
  assert.ok(clamped.lens.surfaces[1].thickness >= 0 && clamped.lens.surfaces[1].thickness < 1);
  assert.equal(validateRig(clamped).warnings.length, 1);
  assert.deepEqual(normalizeRig(structuredClone(clamped)), clamped);
});

test('a gap whose vertices meet before its edges shuts at its vertices', () => {
  // Gap 9 of the Master Prime lies between a surface of radius -196.68 mm and one of 46.639 mm, whose edges stand 11.8 mm farther apart than their vertices.
  const doc = masterPrime();
  const rest = doc.lens.surfaces[9].thickness;
  for (const plane of ['best', 'paraxial']) {
    const clamped = normalizeRig(at(doc, 200, plane));
    assert.ok(Math.abs(clamped.lens.focus.travel - rest) < 1e-9, `${plane}: travel ${clamped.lens.focus.travel}`);
    assert.ok(Math.abs(clamped.lens.surfaces[9].thickness) < 1e-9);
    const { closestMm } = clamped.lens.focus.clamp;
    assert.ok(closestMm > 200 && closestMm < 300, `${plane}: closest focus ${closestMm} mm`);
    assert.deepEqual(normalizeRig(structuredClone(clamped)), clamped);
    const reached = normalizeRig(at(doc, 300, plane));
    assert.ok(reached.lens.focus.travel > 5 && reached.lens.focus.travel < rest && reached.lens.focus.clamp === undefined);
  }
  // The paraxial image of infinity lies behind the plane the file's best focus sets, so infinity takes a travel behind the infinity position, where gap 12 narrows.
  const far = normalizeRig(at(doc, 1e9, 'paraxial'));
  assert.ok(far.lens.focus.travel < 0 && far.lens.surfaces[12].thickness < 1 && far.lens.surfaces[12].thickness > 0.9, `travel ${far.lens.focus.travel}`);
});

test('a closest focus forms a real image', () => {
  // The Zoom-Nikkor's first group has no gap that closes; at the tele end no travel focuses 150 mm.
  const doc = readJSON('lenses/zoom-nikkor-1981.80mm.json');
  doc.lens.zoom.position = 1;
  // At the back end the paraxial image passes through infinity before 150 mm, so that end has no closest focus.
  for (const plane of ['best', 'paraxial']) {
    assert.throws(() => normalizeRig(at(doc, 150, plane)), /lens\.focus: no travel of its gaps brings sensor\.focusDistanceMm to the sensor/, plane);
  }
});
