// The Nuke rig panel's data file (plugins/nuke/lensed_rig_data.json) is what tools/nuke_panel_data.mjs writes from core/, so the panel's defaults, presets, and finishes are core's.
// The field tables of the OpenFX plugin (plugins/ofx/src/lensed_fields.inc) and of the After Effects plugin (plugins/ae/src/fields.rs) are written from the same data.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { panelData, fieldsInclude, fieldsRust } from '../tools/nuke_panel_data.mjs';

test('plugins/nuke/lensed_rig_data.json is up to date with core (run node tools/nuke_panel_data.mjs)', async () => {
  const file = readFileSync(new URL('../plugins/nuke/lensed_rig_data.json', import.meta.url), 'utf8').replace(/\r\n/g, '\n');
  assert.equal(file, await panelData());
});

test('plugins/ofx/src/lensed_fields.inc is up to date with the panel data (run node tools/nuke_panel_data.mjs)', async () => {
  const file = readFileSync(new URL('../plugins/ofx/src/lensed_fields.inc', import.meta.url), 'utf8').replace(/\r\n/g, '\n');
  assert.equal(file, await fieldsInclude());
});

test('plugins/ae/src/fields.rs is up to date with the panel data (run node tools/nuke_panel_data.mjs)', async () => {
  const file = readFileSync(new URL('../plugins/ae/src/fields.rs', import.meta.url), 'utf8').replace(/\r\n/g, '\n');
  assert.equal(file, await fieldsRust());
});

const read = (path) => readFileSync(new URL(`../${path}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');

// The flicker and tracking parameters of the three plugins come from one table: the panel data's, written into the OpenFX and After Effects tables.
test('the flicker and tracking parameters take their defaults from the default rig and their valid ranges from the rig schema', async () => {
  const { defaultRig } = await import('../core/rig.js');
  const data = JSON.parse(await panelData());
  const rig = defaultRig();
  const params = [...data.panel.flickerParams, ...data.panel.trackParams];
  assert.equal(params.length, 18);
  for (const p of params) {
    assert.deepEqual(p.default, p.path.split('.').reduce((o, k) => o[k], rig), p.path);
    if (p.kind === 'd' || p.kind === 'i') {
      const [lo, hi] = data.limits[p.path];
      assert.ok(p.min >= (lo ?? -Infinity) && p.max <= (hi ?? Infinity), `${p.path} [${p.min}, ${p.max}] inside the schema's [${lo}, ${hi}]`);
      assert.ok(p.display[0] >= p.min && p.display[1] <= p.max && p.display[0] < p.display[1], `${p.path} slider inside its valid range`);
    }
  }
  const by = Object.fromEntries(params.map((p) => [p.path, p]));
  assert.deepEqual([by['flicker.organic.speedHz'].max, by['flicker.twinkle.speedHz'].max, by['flicker.fps'].max], [1e10, 1e10, 1e10]);
  assert.deepEqual([by['flicker.shutterAngle'].max, by['flicker.seed'].max, by['sources.track.motionSearchDeg'].max], [360, 2147483647, 90]);
  assert.deepEqual(data.panel.lineHz, [50, 60]);
});

test('the OpenFX and After Effects tables hold the same flicker and tracking parameters as the Nuke node, and no plugin types its own', async () => {
  const data = JSON.parse(await panelData());
  const inc = await fieldsInclude();
  const rs = await fieldsRust();
  for (const p of [...data.panel.flickerParams, ...data.panel.trackParams]) {
    const c = inc.split('\n').find((line) => line.startsWith(`    {"${p.param}", `));
    const r = rs.split('\n').find((line) => line.includes(`PluginParam { name: "${p.param}", `));
    assert.ok(c && r, p.param);
    const cn = c.slice(c.lastIndexOf("',") + 2, -2).split(',').map(Number);
    const rn = ['def', 'lo', 'hi', 'display_lo', 'display_hi'].map((k) => Number(r.match(new RegExp(` ${k}: ([^,}]+)[,}]`))[1]));
    assert.deepEqual(cn, rn, p.param);
    if (p.min !== null) assert.deepEqual(cn.slice(1), [p.min, p.max, ...p.display], p.param);
    assert.equal(cn[0], p.kind === 'b' ? Number(p.default) : p.kind === 'l' ? data.panel.lineHz.indexOf(p.default) : p.default, p.param);
  }
  assert.doesNotMatch(read('plugins/ofx/src/lensed_ofx.h'), /kFlickerParams\[\]|kTrackParams\[\]/);
  assert.doesNotMatch(read('plugins/ae/src/lib.rs'), /FLICKER_PARAMS: &|TRACK_PARAMS: &/);
  const nuke = read('plugins/nuke/lensed_nuke.py');
  assert.match(nuke, /^FLICKER_KNOBS = _plugin_knobs\("flickerParams"\)$/m);
  assert.match(nuke, /^TRACK_KNOBS = _plugin_knobs\("trackParams"\)$/m);
  assert.doesNotMatch(nuke, /\("flicker_fps", "flickerFps"/);
});

test('depthOfField.fill is a switch of the Depth of field section on the Flare tab, with the label of the app, off by default, in every plugin table', async () => {
  const data = JSON.parse(await panelData());
  const row = data.panel.rigFields.find((f) => f[2] === 'depthOfField.fill');
  assert.deepEqual(row.slice(0, 6), ['Flare', 'Depth of field', 'depthOfField.fill', 'Fill', 'b', null]);
  assert.equal(data.defaults.depthOfField.fill, false);
  assert.match(await fieldsInclude(), /"rig_depthOfField_fill", "depthOfField\.fill", "Fill",/);
  assert.match(await fieldsRust(), /name: "rig_depthOfField_fill", path: "depthOfField\.fill", label: "Fill",/);
});

test('depthOfField.extendEdges is a switch after Plate overscan on the Flare tab, on by default, in every plugin table', async () => {
  const data = JSON.parse(await panelData());
  const rows = data.panel.rigFields;
  const at = rows.findIndex((f) => f[2] === 'depthOfField.extendEdges');
  assert.deepEqual(rows[at].slice(0, 6), ['Flare', 'Depth of field', 'depthOfField.extendEdges', 'Extend edges', 'b', null]);
  assert.equal(rows[at - 1][2], 'depthOfField.plateOverscan');
  assert.equal(data.defaults.depthOfField.extendEdges, true);
  assert.match(await fieldsInclude(), /"rig_depthOfField_plateOverscan"[^\n]*\n\s*\{\d+, "rig_depthOfField_extendEdges", "depthOfField\.extendEdges", "Extend edges",/);
  assert.match(await fieldsRust(), /name: "rig_depthOfField_extendEdges", path: "depthOfField\.extendEdges", label: "Extend edges",/);
});

test('depthOfField.useDepth and flatDepthMm follow Enabled in the Depth of field section, with the labels of the app, in every plugin table', async () => {
  const data = JSON.parse(await panelData());
  const paths = data.panel.rigFields.filter((f) => f[1] === 'Depth of field').map((f) => f[2]);
  assert.deepEqual(paths.slice(0, 3), ['depthOfField.enabled', 'depthOfField.useDepth', 'depthOfField.flatDepthMm']);
  const use = data.panel.rigFields.find((f) => f[2] === 'depthOfField.useDepth');
  const flat = data.panel.rigFields.find((f) => f[2] === 'depthOfField.flatDepthMm');
  assert.deepEqual(use.slice(0, 6), ['Flare', 'Depth of field', 'depthOfField.useDepth', 'Use depth', 'b', null]);
  assert.deepEqual(flat.slice(0, 5), ['Flare', 'Depth of field', 'depthOfField.flatDepthMm', 'Flat depth (mm)', 'f']);
  assert.equal(data.defaults.depthOfField.useDepth, true);
  assert.equal(data.defaults.depthOfField.flatDepthMm, 3000);
  const inc = await fieldsInclude();
  const rs = await fieldsRust();
  assert.match(inc, /"rig_depthOfField_enabled",[^\n]*\n[^\n]*"rig_depthOfField_useDepth", "depthOfField\.useDepth", "Use depth",[^\n]*\n[^\n]*"rig_depthOfField_flatDepthMm", "depthOfField\.flatDepthMm", "Flat depth \(mm\)",/);
  assert.match(rs, /name: "rig_depthOfField_enabled",[^\n]*\n[^\n]*name: "rig_depthOfField_useDepth", path: "depthOfField\.useDepth", label: "Use depth",[^\n]*\n[^\n]*name: "rig_depthOfField_flatDepthMm", path: "depthOfField\.flatDepthMm", label: "Flat depth \(mm\)",/);
});

// ---- The groups of the OpenFX and After Effects panels ----

// The string constants of a source text: C++ `kName = "value"` and Rust `NAME: Pk = Pk("value")`.
const constants = (text) => Object.fromEntries([...text.matchAll(/(?:const char \*const (\w+) = |const (\w+): Pk = Pk\()"([^"]*)"/g)].map((m) => [m[1] ?? m[2], m[3]]));

// The groups the OpenFX plugin defines by a label of their own, and the parameters it defines by a name of their own, in order, each with its parent.
function ofxPanel() {
  const names = constants(read('plugins/ofx/src/lensed_ofx.h'));
  const source = read('plugins/ofx/src/lensed_ofx_params.cpp');
  const body = source.slice(source.indexOf('OfxStatus describeInContext('));
  const groups = [];
  const params = [];
  for (const [, line] of body.matchAll(/^ {4}((?:p = |OfxPropertySetHandle p = )?(?:group|defineParam)\((?:[^;"]|"(?:[^"\\]|\\.)*")*\);)/gm)) {
    const args = line.slice(line.indexOf('(') + 1, -2);
    if (line.includes('group(')) {
      const m = args.match(/^(\w+), "([^"]*)", "[^"]*", (\w+), ([01])$/);
      assert.ok(m, line);
      groups.push({ name: names[m[1]], label: m[2], parent: names[m[3]] ?? null, open: m[4] === '1' });
      continue;
    }
    const type = args.match(/^set, kOfxParamType(\w+), (\w+), ("([^"]*)"|\w+)/);
    const parent = args.match(/, (k(?:Section|Tab|Param)\w+)$/);
    assert.ok(type, line);
    const entry = { name: names[type[2]], label: type[4] ?? type[3], parent: parent ? names[parent[1]] : null };
    if (type[1] === 'Group') groups.push({ ...entry, open: false });
    else params.push(entry);
  }
  return { groups, params };
}

// The same of the After Effects plugin, whose groups nest by their closures and state whether they start collapsed.
function aePanel() {
  const source = read('plugins/ae/src/params.rs');
  const names = { ...constants(read('plugins/ae/src/lib.rs')), ...constants(source) };
  const body = source.slice(source.indexOf('pub fn setup('), source.indexOf('pub const OBSOLETE_GROUPS'));
  const groups = [];
  const params = [];
  const open = [];
  // Joins each call written over several lines, keeping the indent of its first.
  const lines = body.replace(/\(\n\s+(params,\n\s+)?(P_\w+),\n\s+("[^"]*"),/g, '($1$2, $3,').split('\n');
  for (const line of lines) {
    if (!line.trim()) continue;
    const indent = line.search(/\S/);
    while (open.length && open.at(-1).indent >= indent) open.pop();
    const parent = open.at(-1)?.name ?? null;
    const g = line.match(/params\.add_group\((?:Pk\("(\w+)"\)|(TAB_\w+)), .*?, "([^"]*)", (true|false), \|params\|/);
    if (g) {
      const name = g[1] ?? names[g[2]];
      groups.push({ name, label: g[3], parent, open: g[4] === 'false' });
      open.push({ name, indent });
    }
    const p = line.match(/(?:add_\w+|params\.add\w*)\((?:params,\s*)?(P_\w+), ("([^"]*)"|\w+)/);
    if (p) params.push({ name: names[p[1]], label: p[3] ?? p[2], parent });
  }
  return { groups, params };
}

test('the OpenFX plugin has the groups of the After Effects plugin, with their order, labels, parents, and open states', () => {
  const ofx = ofxPanel();
  const ae = aePanel();
  const dof = 'section_flare_depth_of_field';
  assert.ok(ofx.groups.length >= 18, `${ofx.groups.length} groups`);
  // Warnings is the After Effects plugin's own; More lights and the Focus section's group are hidden.
  // The After Effects plugin takes the Depth of field group from the section table.
  assert.deepEqual(
    ofx.groups.filter((g) => !['moreLightsGroup', 'section_flare_focus', dof].includes(g.name)),
    ae.groups.filter((g) => g.name !== 'warningsGroup'),
  );
  assert.deepEqual(ofx.groups.find((g) => g.name === dof), { name: dof, label: 'Depth of field', parent: 'tab_dof', open: false });
  assert.deepEqual(ofx.groups.filter((g) => g.parent === 'tab_dof').map((g) => g.label), ['Focus', 'Depth', 'Depth of field']);
  assert.deepEqual(ofx.groups.filter((g) => !g.parent).slice(0, 3).map((g) => g.label), ['Lensed', 'DoF', 'Source settings']);
  // The Focus section's group of a saved script stays defined.
  assert.ok(ofx.groups.some((g) => g.name === 'section_flare_focus'));
});

test('a parameter of the OpenFX and After Effects plugins has the same label, group, and order in both', () => {
  const ofx = ofxPanel();
  const ae = aePanel();
  const common = (a, b) => a.params.filter((p) => b.params.some((q) => q.name === p.name));
  const shared = common(ofx, ae);
  assert.ok(shared.length >= 28, `${shared.length} shared parameters`);
  const labelOf = (p) => (/^k?lens_?squeeze_?label$/i.test(p.label) ? { ...p, label: 'Squeeze' } : p);
  assert.deepEqual(shared.map(labelOf), common(ae, ofx).map(labelOf));
  for (const name of ['focusFrom', 'focusDistance', 'focusDepth', 'focusPoint']) assert.equal(shared.find((p) => p.name === name)?.parent, 'section_focus', name);
  for (const name of ['depthUnit', 'depthInverse']) assert.equal(shared.find((p) => p.name === name)?.parent, 'section_depth', name);
});

test('Open in Lensed follows Reset to lens above the groups in the OpenFX and After Effects plugins, with the label and tooltip of the Nuke node', () => {
  for (const [host, panel] of [['ofx', ofxPanel()], ['ae', aePanel()]]) {
    const at = panel.params.findIndex((p) => p.name === 'openApp');
    assert.ok(at > 0, host);
    assert.deepEqual(panel.params[at], { name: 'openApp', label: 'Open in Lensed', parent: null }, host);
    assert.equal(panel.params[at - 1].name, 'resetToLens', host);
  }
  const cpp = read('plugins/ofx/src/lensed_ofx_params.cpp');
  const button = cpp.match(/defineParam\(set, kOfxParamTypePushButton, kParamOpenApp, "Open in Lensed",\s*"([^"]*)"\);/);
  assert.ok(button);
  assert.ok(button.index < cpp.indexOf('group(kTabLensed, '));
  assert.equal(button[1], read('plugins/nuke/lensed_link.py').match(/btn\.setTooltip\("([^"]*)"\)/)[1]);
  assert.match(cpp, /strcmp\(name, kParamOpenApp\) == 0\) \{\s*if \(user\) openInApp\(/);
  // Both plugins hand over through the one module of lensed-ffi.
  assert.match(read('plugins/ofx/src/lensed_ofx_link.cpp'), /lensed_link_open\(/);
  assert.match(read('plugins/ae/src/link.rs'), /use lensed_ffi::link::/);
});

test('the OpenFX plugin places the depth of field switch, the rig focus, and the contamination elements as the After Effects plugin does', () => {
  const cpp = read('plugins/ofx/src/lensed_ofx_params.cpp');
  const header = read('plugins/ofx/src/lensed_ofx.h');
  const rust = read('plugins/ae/src/params.rs');
  const at = (text) => {
    const i = cpp.indexOf(text);
    assert.ok(i >= 0 && cpp.indexOf(text, i + 1) < 0, text);
    return i;
  };
  const order = ['group(kTabDof, ', 'fieldsOf(dofSection, kTabDof, ', 'group(kSectionFocus, ', 'kParamFocusFrom, "Focus from"', 'fieldsOf(focusSection, kSectionFocus, ', 'kParamFocusDistance, "Focus (mm)"', 'group(kSectionDepth, ', 'group(kSectionDepthOfField, ', 'fieldsOf(dofSection, kSectionDepthOfField, ', 'group(kTabSources, '].map(at);
  assert.deepEqual(order, [...order].sort((a, b) => a - b));
  const parts = (text, name) => [...text.slice(text.indexOf(name)).split(/\n\s*[}\]];/)[0].matchAll(/[{(]"(\w*)", "(\w+)", "([^"]+)"[)}]/g)].map((m) => m.slice(1));
  const ofxParts = parts(header, 'kContaminationParts[] = {');
  assert.equal(ofxParts.length, 5);
  assert.deepEqual(ofxParts, parts(rust, 'const CONTAMINATION_PARTS'));
});
