// With the iris mechanism on, an f-number edit of the document gives the rig the opening of the new f-number, as the app derives it (normalizeRig of rigAtFrame), and every JS reader of the opening follows it.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { normalizeRig } from '../core/rig.js';
import { rigAtFrame, setAnimated } from '../core/animation.js';
import { fieldContext } from '../core/cutoff.js';
import { irisScaleOf } from '../core/starburst.js';
import { irisScale as predictScale } from '../core/ghostpredict.js';
import { readdirSync } from 'node:fs';
import { join } from 'node:path';
import { readJSON, ROOT } from './fixtures/helpers.js';

// A document as the app keeps it: the normalized lens file without vertexZ and lens.irisScale.
function documentOf(file) {
  const doc = JSON.parse(JSON.stringify(normalizeRig(readJSON(file))));
  for (const s of doc.lens.surfaces) delete s.vertexZ;
  delete doc.lens.irisScale;
  return doc;
}

test('an f-number edit with the mechanism on changes the opening every reader sees', () => {
  for (const file of ['lenses/dgauss.50mm.json', 'lenses/zoom-nikkor-1981.80mm.json']) {
    const doc = documentOf(file);
    doc.iris.mechanism.enabled = true;
    const seen = [];
    for (const n of [5.6, 11, 22]) {
      setAnimated(doc, 'iris.fNumber', 1, n);
      const rig = normalizeRig(rigAtFrame(doc, 1));
      const scale = rig.lens.irisScale;
      assert.ok(scale > 0 && scale < 1, `${file} f/${n}: scale ${scale}`);
      // The rig the app sends to an engine is normalized again there.
      assert.equal(normalizeRig(JSON.parse(JSON.stringify(rig))).lens.irisScale, scale, `${file} f/${n}: normalized again`);
      assert.equal(irisScaleOf(rig), scale, `${file} f/${n}: irisScaleOf`);
      assert.equal(predictScale(rig), scale, `${file} f/${n}: ghost prediction`);
      assert.equal(fieldContext(rig).irisRadius, scale, `${file} f/${n}: fieldContext`);
      seen.push(scale);
    }
    assert.ok(seen[0] > seen[1] && seen[1] > seen[2], `${file}: the opening closes with the f-number: ${seen}`);
  }
});

// The lens files of the library: those at the top of lenses/ and under lenses/lookalike and lenses/patents.
function libraryLenses(dir = 'lenses') {
  const out = [];
  for (const e of readdirSync(join(ROOT, dir), { withFileTypes: true })) {
    const path = `${dir}/${e.name}`;
    if (e.isDirectory()) {
      if (dir !== 'lenses' || e.name === 'lookalike' || e.name === 'patents') out.push(...libraryLenses(path));
    } else if (e.name.endsWith('.json')) out.push(path);
  }
  return out;
}

test('every library lens normalizes with the iris mechanism on, and keeps the default rotation and roundness it states', () => {
  const files = libraryLenses();
  assert.ok(files.length > 200, `${files.length} lens files`);
  for (const file of files) {
    const doc = readJSON(file);
    assert.equal(doc.iris.mechanism?.enabled, true, file);
    assert.ok(doc.iris.blades >= 3 && (doc.iris.rotation ?? 0) === 0 && (doc.iris.roundness ?? 0.1) === 0.1, `${file}: a tuned iris`);
    const rig = normalizeRig(doc);
    assert.equal(rig.iris.mechanism.enabled, true, file);
    assert.ok(rig.lens.irisScale > 0 && rig.lens.irisScale <= 1, file);
  }
});

test('a rig without iris.mechanism, as an earlier version saved it, renders with the mechanism off', () => {
  const doc = readJSON('lenses/dgauss.50mm.json');
  delete doc.iris.mechanism;
  doc.iris.rotation = 0.2;
  doc.iris.roundness = 0.4;
  const rig = normalizeRig(doc);
  assert.equal(rig.iris.mechanism.enabled, false);
  assert.equal(rig.iris.rotation, 0.2);
  assert.equal(rig.iris.roundness, 0.4);
  assert.equal(rig.lens.irisScale, undefined);
});
