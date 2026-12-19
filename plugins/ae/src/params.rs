// The effect's parameters: their setup, arranged as the OpenFX plugin's groups, and the rig field view kept on the rig state when the user changes one.

use crate::*;
use ae::{ParamFlag, ParamUIFlags};

// A limit a field does not have, as an After Effects slider takes it.
const NO_LIMIT: f64 = 1e10;

// The name of a 3D double field's component parameter.
pub fn component_key(f: &RigField, k: usize) -> Pk {
    key(&format!("{}_{}", f.name, k))
}

// The label of a component parameter: the channel's name before the unit, as "Radius red (um)".
fn component_label(f: &RigField, k: usize) -> String {
    let channel = ["red", "green", "blue"][k];
    match f.label.find(" (") {
        Some(i) => format!("{} {}{}", &f.label[..i], channel, &f.label[i..]),
        None => format!("{} {}", f.label, channel),
    }
}

// The menu labels of the lens library: a label's category separator becomes a colon, since After Effects splits menu items at "|".
pub fn lens_options() -> Vec<String> {
    let mut out: Vec<String> = globals().library.iter().map(|e| e.label.replace("  |  ", ": ").replace('|', "/")).collect();
    out.push("Custom rig file...".to_string());
    out
}

fn precision_of(lo: f64, hi: f64) -> i16 {
    let span = (hi - lo).abs();
    if span <= 2.0 {
        3
    } else if span <= 20.0 {
        2
    } else if span <= 2000.0 {
        1
    } else {
        0
    }
}

fn limit(x: f64) -> f32 {
    x.clamp(-NO_LIMIT, NO_LIMIT) as f32
}

fn float_def(def: f64, lo: f64, hi: f64, display_lo: f64, display_hi: f64, precision: i16) -> ae::FloatSliderDef<'static> {
    ae::FloatSliderDef::setup(|f| {
        f.set_valid_min(limit(lo));
        f.set_valid_max(limit(hi));
        f.set_slider_min(limit(display_lo.max(lo)));
        f.set_slider_max(limit(display_hi.min(hi)));
        f.set_default(def);
        f.set_value(def);
        f.set_precision(precision);
    })
}

// Each argument is a field of the slider.
#[allow(clippy::too_many_arguments)]
fn add_float(params: &mut ae::Parameters<Pk>, k: Pk, label: &str, def: f64, lo: f64, hi: f64, display_lo: f64, display_hi: f64) -> Result<(), Error> {
    params.add(k, label, float_def(def, lo, hi, display_lo, display_hi, precision_of(display_lo, display_hi)))
}

fn add_check(params: &mut ae::Parameters<Pk>, k: Pk, label: &str, def: bool, flags: ParamFlag) -> Result<(), Error> {
    params.add_with_flags(
        k,
        label,
        ae::CheckBoxDef::setup(|f| {
            f.set_default(def);
            f.set_value(def);
        }),
        flags,
        ParamUIFlags::empty(),
    )
}

fn add_popup(params: &mut ae::Parameters<Pk>, k: Pk, label: &str, options: &[&str], def: usize, flags: ParamFlag) -> Result<(), Error> {
    params.add_with_flags(
        k,
        label,
        ae::PopupDef::setup(|f| {
            f.set_options(options);
            f.set_default(def as i32 + 1);
            f.set_value(def as i32 + 1);
        }),
        flags,
        ParamUIFlags::empty(),
    )
}

fn add_button(params: &mut ae::Parameters<Pk>, k: Pk, label: &str, text: &str) -> Result<(), Error> {
    params.add(
        k,
        label,
        ae::ButtonDef::setup(|f| {
            f.set_label(text);
        }),
    )
}

// Words of a layer or view row name, as the app's quick panel names its rows: camel case split into lower case words, and dust as sensor dust.
pub fn words_of(name: &str) -> String {
    if name == "dust" {
        return "sensor dust".to_string();
    }
    let mut s = String::new();
    for c in name.chars() {
        if c.is_ascii_uppercase() {
            s.push(' ');
            s.push(c.to_ascii_lowercase());
        } else {
            s.push(c);
        }
    }
    s
}

pub fn label_of(name: &str) -> String {
    let s = words_of(name);
    let mut c = s.chars();
    match c.next() {
        Some(first) => first.to_ascii_uppercase().to_string() + c.as_str(),
        None => s,
    }
}

pub fn enable_key(name: &str) -> Pk {
    key(&format!("{name}Enable"))
}

pub fn gain_key(name: &str) -> Pk {
    key(&format!("{name}Gain"))
}

fn end_key(k: Pk) -> Pk {
    key(&format!("{}_end", k.0))
}

pub(crate) fn pixel8(rgb: [f64; 3]) -> ae::Pixel8 {
    let c = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    ae::Pixel8 { alpha: 255, red: c(rgb[0]), green: c(rgb[1]), blue: c(rgb[2]) }
}

// Defines the parameter of a rig field, its default the JSON value `def` in the rig's unit; the plugin supervises every field, and only the f-number and the zoom animate (ANIMATED_FIELDS).
fn add_field(params: &mut ae::Parameters<Pk>, f: &RigField, def: &str) -> Result<(), Error> {
    let animates = ANIMATED_FIELDS.contains(&f.path);
    let flags = || if animates { ParamFlag::SUPERVISE } else { ParamFlag::CANNOT_TIME_VARY | ParamFlag::SUPERVISE };
    let lo = if f.min[0] == FIELD_NO_MIN { -NO_LIMIT } else { f.min[0] };
    let hi = if f.max[0] == FIELD_NO_MAX { NO_LIMIT } else { f.max[0] };
    let k = key(f.name);
    match f.kind {
        b'f' | b'i' => {
            let v = json_number(def).map(|v| v * f.factor).unwrap_or(0.0);
            let v = if f.kind == b'i' { v.round() } else { v };
            let precision = if f.kind == b'i' { 0 } else { precision_of(f.display_min, f.display_max) };
            params.add_with_flags(k, f.label, float_def(v, lo, hi, f.display_min, f.display_max, precision), flags(), ParamUIFlags::empty())
        }
        b'b' => add_check(params, k, f.label, def == "true", flags()),
        b'c' => {
            let c = &RIG_FIELD_CHOICES[f.choices as usize];
            let index = c.values.iter().position(|v| json_equal(v, def)).unwrap_or(0);
            add_popup(params, k, f.label, c.labels, index, flags())
        }
        b'r' => {
            let xs = json_numbers(def).filter(|x| x.len() == 3).unwrap_or(vec![1.0, 1.0, 1.0]);
            params.add_with_flags(
                k,
                f.label,
                ae::ColorDef::setup(|c| {
                    let p = pixel8([xs[0] * f.factor, xs[1] * f.factor, xs[2] * f.factor]);
                    c.set_default(p);
                    c.set_value(p);
                }),
                flags(),
                ParamUIFlags::empty(),
            )
        }
        _ => {
            let xs = json_numbers(def).filter(|x| x.len() == 3).unwrap_or(vec![0.0, 0.0, 0.0]);
            // kk indexes the limits and the default of each component.
            #[allow(clippy::needless_range_loop)]
            for kk in 0..3 {
                let lo = if f.min[kk] == FIELD_NO_MIN { -NO_LIMIT } else { f.min[kk] };
                let hi = if f.max[kk] == FIELD_NO_MAX { NO_LIMIT } else { f.max[kk] };
                let label = component_label(f, kk);
                params.add_with_flags(
                    component_key(f, kk),
                    &label,
                    float_def(xs[kk] * f.factor, lo, hi, f.display_min.max(lo), f.display_max, precision_of(f.display_min, f.display_max)),
                    flags(),
                    ParamUIFlags::empty(),
                )?;
            }
            Ok(())
        }
    }
}

// The top level groups after Lensed, in the order of the Nuke node's tabs: DoF, then the settings tabs.
pub const TAB_DOF: Pk = Pk("tab_dof");
pub const TAB_SOURCES: Pk = Pk("tab_sources");
pub const TAB_BARREL: Pk = Pk("tab_lens");
pub const TAB_FLARE: Pk = Pk("tab_flare");
pub const TAB_CONTAMINATION: Pk = Pk("tab_contamination");
pub const TAB_SENSOR: Pk = Pk("tab_sensor");

// The top level group of a rig section's group, as the Nuke node places it: the Focus and Depth of field sections of the Flare tab go in DoF, and the Lensed tab's fields in Lensed > Lens without a group of their own (None).
// A tab of the table this plugin does not place gives Some(Pk("")), which a test rejects.
pub fn section_tab(s: &RigSection) -> Option<Pk> {
    Some(match (s.tab, s.label) {
        ("Lensed", _) => return None,
        ("Flare", "Focus" | "Depth of field") => TAB_DOF,
        ("Sources", _) => TAB_SOURCES,
        ("Barrel and hood", _) => TAB_BARREL,
        ("Flare", _) => TAB_FLARE,
        ("Contamination", _) => TAB_CONTAMINATION,
        ("Sensor", _) => TAB_SENSOR,
        _ => Pk(""),
    })
}

// The label of a rig section's group: its own, or "<label> settings" for a section named as its tab, as the Nuke node names Contamination settings.
pub fn section_label(s: &RigSection) -> String {
    if s.label == s.tab { format!("{} settings", s.label) } else { s.label.to_string() }
}

// The parts of the contamination section, each a group: the section's own fields, then each element's (contamination.<element>.*), the rig schema's elements.
pub const CONTAMINATION_PARTS: [(&str, &str, &str); 5] = [
    ("", "section_contamination_contamination_settings", "Contamination settings"),
    ("front", "section_contamination_front", "Front element"),
    ("rear", "section_contamination_rear", "Rear element"),
    ("pane", "section_contamination_pane", "Pane"),
    ("inner", "section_contamination_inner", "Inner surface"),
];

// The part of CONTAMINATION_PARTS a contamination field's rig path belongs to.
pub fn contamination_part(path: &str) -> usize {
    let element = path.strip_prefix("contamination.").and_then(|r| r.split_once('.')).map(|(e, _)| e).unwrap_or("");
    CONTAMINATION_PARTS.iter().position(|p| !p.0.is_empty() && p.0 == element).unwrap_or(0)
}

// The index in RIG_SECTIONS of the section of a tab with a label.
fn section_index(tab: &str, label: &str) -> Option<usize> {
    RIG_SECTIONS.iter().position(|s| s.tab == tab && s.label == label)
}

// The rig field of the Depth of field section that switches the stage, shown first in DoF.
const DOF_ENABLED: &str = "depthOfField.enabled";

// Defines every parameter, arranged as the Nuke node's panel: Lens, Reset to lens, Open in Lensed, Warnings, then a group per tab of the node with a group per section.
// After Effects matches the parameters of a saved project by their ids (PF_ParamDef uu.id, the crate's hash of each key), so parameters keep their keys and types wherever they sit.
pub fn setup(params: &mut ae::Parameters<Pk>, _in_data: InData) -> Result<(), Error> {
    let g = globals();
    let defaults = &g.defaults;
    let options = lens_options();
    let option_refs: Vec<&str> = options.iter().map(|s| s.as_str()).collect();
    let start = start_rig(&lenses_dir());
    let lens_default = g.library.iter().position(|e| e.rel == start).unwrap_or(g.library.len());
    let supervised = || ParamFlag::SUPERVISE | ParamFlag::CANNOT_TIME_VARY;
    let field = |params: &mut ae::Parameters<Pk>, i: usize| add_field(params, &RIG_FIELDS[i], &defaults[g.field_query[i]]);

    add_popup(params, P_LENS, "Lens", &option_refs, lens_default, supervised())?;
    add_button(params, P_RESET, "Reset to lens", "Reset")?;
    add_button(params, P_OPEN_APP, "Open in Lensed", "Open...")?;
    // The warnings of the last render, one per row, in rows that cannot be edited (show_warnings).
    params.add_group(Pk("warningsGroup"), end_key(Pk("warningsGroup")), "Warnings", false, |params| {
        for (i, k) in P_WARNINGS.iter().enumerate() {
            params.add_with_flags(
                *k,
                if i == 0 { "None" } else { " " },
                ae::CheckBoxDef::setup(|f| {
                    f.set_default(false);
                    f.set_value(false);
                }),
                ParamFlag::CANNOT_TIME_VARY,
                ParamUIFlags::DISABLED,
            )?;
        }
        Ok(())
    })?;

    // A view row that is not a layer and not lens blur (hood, sensor response) is a section row under the lens.
    // Every row is supervised: a row the user switches writes its effect's switches into the rig state.
    let section_row = |params: &mut ae::Parameters<Pk>, name: &str| add_check(params, enable_key(name), &label_of(name), row_default(name), ParamFlag::SUPERVISE);

    params.add_group(Pk("tab_lensed"), end_key(Pk("tab_lensed")), "Lensed", false, |params| {
        params.add_group(Pk("section_lens"), end_key(Pk("section_lens")), "Lens", false, |params| {
            add_button(params, P_RIG_FILE, "Rig file", "Choose...")?;
            for name in &g.view_rows {
                if !g.layers.contains(name) && name != "lensBlur" {
                    section_row(params, name)?;
                }
            }
            // The rig fields of the Lensed tab (the f-number and the zoom) sit in its Lens group, under the section rows.
            for (i, f) in RIG_FIELDS.iter().enumerate() {
                if RIG_SECTIONS[f.section].tab == "Lensed" {
                    field(params, i)?;
                }
            }
            // The lens's nominal squeeze, read only under the rig fields: a property of the lens file, not a rig override, set on each sync.
            params.add_with_flags(P_LENS_SQUEEZE, LENS_SQUEEZE_LABEL, float_def(1.0, 0.0, 100.0, 1.0, 2.0, 3), ParamFlag::CANNOT_TIME_VARY, ParamUIFlags::DISABLED)?;
            Ok(())
        })?;
        params.add_group(Pk("section_look"), end_key(Pk("section_look")), "Look", false, |params| {
            add_float(params, P_EXPOSURE, "Exposure", 0.0, -20.0, 20.0, -5.0, 5.0)?;
            add_check(params, P_FLARE_TINT, "Flare tint", false, ParamFlag::SUPERVISE)?;
            params.add(
                P_FLARE_TINT_COLOR,
                "Flare tint color",
                ae::ColorDef::setup(|c| {
                    c.set_default(pixel8([1.0, 1.0, 1.0]));
                    c.set_value(pixel8([1.0, 1.0, 1.0]));
                }),
            )?;
            let mut outputs = vec!["Composite".to_string(), "Beauty".to_string()];
            outputs.extend(g.layers.iter().cloned());
            let outputs: Vec<&str> = outputs.iter().map(|s| s.as_str()).collect();
            add_popup(params, P_OUTPUT, "Output", &outputs, 0, ParamFlag::CANNOT_TIME_VARY)?;
            add_float(params, P_GHOST_SCALE, "Ghost resolution", 0.0, 0.0, 1.0, 0.0, 1.0)?;
            let (lo, hi) = (MEMORY_SHARE_MIN, MEMORY_SHARE_MAX);
            params.add_with_flags(P_MEMORY_SHARE, "GPU memory share", float_def(MEMORY_SHARE_DEFAULT, lo, hi, lo, hi, precision_of(lo, hi)), ParamFlag::CANNOT_TIME_VARY, ParamUIFlags::empty())
        })?;
        params.add_group(Pk("section_sources"), end_key(Pk("section_sources")), "Sources", false, |params| {
            // The first look's sources: the plate when it takes the plate's sources, else the manual source alone.
            let sources = if FIRST_LOOK_PLATE { SOURCES_PLATE } else { SOURCES_MANUAL };
            add_popup(params, P_SOURCES, "Sources", &SOURCES_LABELS, sources as usize, ParamFlag::CANNOT_TIME_VARY | ParamFlag::SUPERVISE)?;
            add_float(params, P_THRESHOLD, "Threshold", 1.0, 0.0, 1e9, 0.0, 20.0)?;
            add_float(params, P_SOURCE_GAIN, "Gain", 1.0, 0.0, 1e9, 0.0, 100.0)?;
            add_check(params, P_LIGHT, "Add manual source", FIRST_LOOK_MANUAL, ParamFlag::SUPERVISE)?;
            add_check(params, P_TRACK, "Track sources", false, ParamFlag::CANNOT_TIME_VARY)?;
            // The manual source starts at the first look's place (a point default is in percent of the layer from its top left), the scene schema's manual intensity, and the first look's radius.
            let (x, y) = manual_position_default();
            params.add(
                P_LIGHT_POSITION,
                "Position",
                ae::PointDef::setup(|p| {
                    p.set_default((x, y));
                    p.set_restrict_bounds(false);
                }),
            )?;
            add_float(params, P_LIGHT_BRIGHTNESS, "Brightness", MANUAL_INTENSITY, 0.0, 1e9, 0.0, 10000f64.max(2.0 * MANUAL_INTENSITY))?;
            add_float(params, P_LIGHT_SIZE, "Size", FIRST_LOOK_MANUAL_SIZE_PX, 0.5, 1000.0, 0.5, 50.0)
        })?;
        // The Layers rows in the order of the Nuke node's Layers section: the plate, lens blur, then the registry layers; a layer the node has no row for comes last.
        params.add_group(Pk("layersGroup"), end_key(Pk("layersGroup")), "Layers", true, |params| {
            let mut rows: Vec<String> = vec!["plate".to_string(), "lensBlur".to_string()];
            rows.extend(g.layers.iter().filter(|n| *n != "plate" && *n != "response").cloned());
            for n in &g.layers {
                if !rows.contains(n) {
                    rows.push(n.clone());
                }
            }
            for name in &rows {
                if !g.layers.contains(name) {
                    if g.view_rows.contains(name) {
                        section_row(params, name)?;
                    }
                    continue;
                }
                add_check(params, enable_key(name), &label_of(name), row_default(name), ParamFlag::SUPERVISE)?;
                add_float(params, gain_key(name), &format!("{} gain", label_of(name)), 1.0, 0.0, 1e6, 0.0, 4.0)?;
            }
            // Switch sections is hidden: a saved project's value is read once by the conversion of its rows (convert_rows).
            params.add_with_flags(
                P_VIEW_ROWS,
                "Switch sections",
                ae::CheckBoxDef::setup(|f| {
                    f.set_default(false);
                    f.set_value(false);
                }),
                ParamFlag::CANNOT_TIME_VARY,
                ParamUIFlags::INVISIBLE,
            )
        })
    })?;

    // The DoF tab of the Nuke node: the stage's switch, the focus and its picker, the depth layer, then the depth of field settings.
    let focus_section = section_index("Flare", "Focus");
    let dof_section = section_index("Flare", "Depth of field");
    params.add_group(TAB_DOF, end_key(TAB_DOF), "DoF", false, |params| {
        for (i, f) in RIG_FIELDS.iter().enumerate() {
            if Some(f.section) == dof_section && f.path == DOF_ENABLED {
                field(params, i)?;
            }
        }
        // The focus: the rig's Focus distance (mm), Focus (mm), or Focus depth (mm), as Focus from chooses; Focus point picks Focus depth (mm) from the depth under it.
        params.add_group(Pk("section_focus"), end_key(Pk("section_focus")), "Focus", false, |params| {
            add_popup(params, P_FOCUS_FROM, "Focus from", &FOCUS_FROM_LABELS, FOCUS_RIG as usize, supervised())?;
            for (i, f) in RIG_FIELDS.iter().enumerate() {
                if Some(f.section) == focus_section {
                    field(params, i)?;
                }
            }
            add_float(params, P_FOCUS_DISTANCE, "Focus (mm)", 3000.0, 1e-6, FOCUS_INFINITY_MM, 100.0, 100000.0)?;
            add_float(params, P_FOCUS_DEPTH, "Focus depth (mm)", 3000.0, 1e-6, FOCUS_INFINITY_MM, 100.0, 100000.0)?;
            params.add_with_flags(
                P_FOCUS_POINT,
                "Focus point",
                ae::PointDef::setup(|p| {
                    p.set_default((50.0, 50.0));
                    p.set_restrict_bounds(false);
                }),
                ParamFlag::SUPERVISE,
                ParamUIFlags::empty(),
            )
        })?;
        // The depth image of the depth of field: a channel of another layer of the comp, stretched to this layer, in the unit chosen.
        params.add_group(Pk("section_depth"), end_key(Pk("section_depth")), "Depth", false, |params| {
            params.add(P_DEPTH_LAYER, "Depth layer", ae::LayerDef::new())?;
            add_popup(params, P_DEPTH_CHANNEL, "Depth channel", &DEPTH_CHANNEL_LABELS, 0, ParamFlag::CANNOT_TIME_VARY)?;
            add_popup(params, P_DEPTH_UNIT, "Depth unit", &DEPTH_UNIT_LABELS, DEPTH_UNIT_DEFAULT, ParamFlag::CANNOT_TIME_VARY)?;
            add_check(params, P_DEPTH_INVERSE, "Inverse depth", false, ParamFlag::CANNOT_TIME_VARY)?;
            add_check(params, P_DEPTH_RAW, "Raw depth", false, ParamFlag::CANNOT_TIME_VARY)
        })?;
        if let Some(s) = dof_section {
            let key = key(RIG_SECTIONS[s].name);
            params.add_group(key, end_key(key), &section_label(&RIG_SECTIONS[s]), true, |params| {
                for (i, f) in RIG_FIELDS.iter().enumerate() {
                    if f.section == s && f.path != DOF_ENABLED {
                        field(params, i)?;
                    }
                }
                Ok(())
            })?;
        }
        Ok(())
    })?;

    // Defines the rig field parameters of the sections of a top level group, each under its section's group; the DoF sections are placed above.
    let rig_sections = |params: &mut ae::Parameters<Pk>, tab: Pk| -> Result<(), Error> {
        for (s, section) in RIG_SECTIONS.iter().enumerate() {
            if section_tab(section) != Some(tab) || tab == TAB_DOF {
                continue;
            }
            if tab == TAB_CONTAMINATION {
                // The contamination section is split by element, each part a group.
                for (part, (_, name, label)) in CONTAMINATION_PARTS.iter().enumerate() {
                    params.add_group(key(name), end_key(key(name)), label, true, |params| {
                        for (i, f) in RIG_FIELDS.iter().enumerate() {
                            if f.section == s && contamination_part(f.path) == part {
                                field(params, i)?;
                            }
                        }
                        Ok(())
                    })?;
                }
                continue;
            }
            params.add_group(key(section.name), end_key(key(section.name)), &section_label(section), true, |params| {
                for (i, f) in RIG_FIELDS.iter().enumerate() {
                    if f.section == s {
                        field(params, i)?;
                    }
                }
                Ok(())
            })?;
        }
        Ok(())
    };

    params.add_group(TAB_SOURCES, end_key(TAB_SOURCES), "Source settings", true, |params| {
        params.add_group(Pk("section_input"), end_key(Pk("section_input")), "Input", true, |params| {
            add_popup(params, P_PLATE_SQUEEZE, "Plate", &PLATE_SQUEEZE_LABELS, 0, ParamFlag::CANNOT_TIME_VARY)?;
            add_popup(params, P_COLORSPACE, "Colorspace", &COLORSPACE_LABELS, COLORSPACE_DEFAULT as usize, ParamFlag::CANNOT_TIME_VARY)
        })?;
        params.add_group(Pk("section_3d_scene"), end_key(Pk("section_3d_scene")), "3D scene", true, |params| {
            add_button(params, P_SCENE_LIGHTS, "Scene lights", "Choose...")?;
            add_float(params, P_CAMERA_APERTURE, "Camera aperture", 0.0, 0.0, 1000.0, 0.0, 100.0)?;
            add_float(params, P_CAMERA_FOCAL, "Camera focal length", 0.0, 0.0, 100000.0, 0.0, 300.0)?;
            add_float(params, P_SCENE_UNIT, "Scene unit", 0.0, 0.0, 1e6, 0.0, 1000.0)?;
            add_popup(params, P_CAMERA_FIT, "Lens fit", &CAMERA_FIT_LABELS, 0, ParamFlag::CANNOT_TIME_VARY)
        })?;
        params.add_group(Pk("trackGroup"), end_key(Pk("trackGroup")), "Tracking", true, |params| {
            add_button(params, P_RETRACK, "Retrack", "Retrack")?;
            for t in TRACK_PARAMS {
                match t.kind {
                    b'b' => add_check(params, Pk(t.name), t.label, t.def != 0.0, ParamFlag::CANNOT_TIME_VARY)?,
                    b'i' => params.add_with_flags(
                        Pk(t.name),
                        t.label,
                        float_def(t.def, t.lo, t.hi, t.display_lo, t.display_hi, 0),
                        ParamFlag::CANNOT_TIME_VARY,
                        ParamUIFlags::empty(),
                    )?,
                    _ => params.add_with_flags(
                        Pk(t.name),
                        t.label,
                        float_def(t.def, t.lo, t.hi, t.display_lo, t.display_hi, precision_of(t.display_lo, t.display_hi)),
                        ParamFlag::CANNOT_TIME_VARY,
                        ParamUIFlags::empty(),
                    )?,
                }
            }
            Ok(())
        })?;
        rig_sections(params, TAB_SOURCES)
    })?;

    params.add_group(TAB_BARREL, end_key(TAB_BARREL), "Barrel and hood", true, |params| {
        let mut labels: Vec<&str> = BARREL_PRESETS.iter().map(|p| p.label).collect();
        labels.push(CUSTOM_PRESET);
        add_popup(params, P_BARREL_PRESET, "Barrel preset", &labels, match_preset(BARREL_PRESETS, BARREL_PRESET_CONDITIONS, defaults), supervised())?;
        rig_sections(params, TAB_BARREL)
    })?;
    params.add_group(TAB_FLARE, end_key(TAB_FLARE), "Flare", true, |params| rig_sections(params, TAB_FLARE))?;
    params.add_group(TAB_CONTAMINATION, end_key(TAB_CONTAMINATION), "Contamination", true, |params| {
        let mut labels: Vec<&str> = CONTAMINATION_PRESETS.iter().map(|p| p.label).collect();
        labels.push(CUSTOM_PRESET);
        add_popup(
            params,
            P_CONTAMINATION_PRESET,
            "Preset",
            &labels,
            match_preset(CONTAMINATION_PRESETS, CONTAMINATION_PRESET_CONDITIONS, defaults),
            supervised(),
        )?;
        rig_sections(params, TAB_CONTAMINATION)
    })?;
    params.add_group(TAB_SENSOR, end_key(TAB_SENSOR), "Sensor", true, |params| rig_sections(params, TAB_SENSOR))?;

    params.add_group(Pk("flickerGroup"), end_key(Pk("flickerGroup")), "Flicker", true, |params| {
        for f in FLICKER_PARAMS {
            match f.kind {
                b'b' => add_check(params, Pk(f.name), f.label, f.def != 0.0, ParamFlag::empty())?,
                b'i' => params.add(Pk(f.name), f.label, float_def(f.def, f.lo, f.hi, f.display_lo, f.display_hi, 0))?,
                b'l' => add_popup(params, Pk(f.name), f.label, FLICKER_LINE_LABELS, f.def as usize, ParamFlag::empty())?,
                _ => add_float(params, Pk(f.name), f.label, f.def, f.lo, f.hi, f.display_lo, f.display_hi)?,
            }
        }
        Ok(())
    })?;
    // Group keys of projects saved by earlier versions that the panel no longer uses, kept as empty invisible groups.
    for k in OBSOLETE_GROUPS {
        add_invisible_group(params, k)?;
    }
    Ok(())
}

// The Focus section's group of the Flare tab, whose field DoF > Focus holds.
pub const OBSOLETE_GROUPS: [Pk; 1] = [Pk("section_flare_focus")];

// Adds an empty group, its start and its end invisible, under the ids of its keys.
fn add_invisible_group(params: &mut ae::Parameters<Pk>, k: Pk) -> Result<(), Error> {
    for (k, kind, name) in [(k, ae::ParamType::GroupStart, " "), (end_key(k), ae::ParamType::GroupEnd, " ")] {
        params.add_customized(k, name, ae::NullDef::new(), |d| {
            d.as_mut().param_type = kind.into();
            d.set_ui_flag(ParamUIFlags::INVISIBLE, true);
            -1
        })?;
    }
    Ok(())
}

// The default of a row's switch: a view row starts as the default rig has its effect, or on when the first look switches it on; the plate and a layer with no view row start on.
pub fn row_default(name: &str) -> bool {
    let g = globals();
    if !g.view_rows.iter().any(|n| n == name) {
        return true;
    }
    FIRST_LOOK_ROWS_ON.contains(&name) || row_index(name).is_some_and(|k| g.default_rows[k])
}

// The default of the manual source's position in percent of the layer from its top left: the first look's fraction of the frame from its bottom left.
pub fn manual_position_default() -> (f32, f32) {
    ((FIRST_LOOK_MANUAL_FRAME[0] * 100.0) as f32, ((1.0 - FIRST_LOOK_MANUAL_FRAME[1]) * 100.0) as f32)
}

// ---- The effect switches ----

// The view rows the engine lets switch a rig section off but not on (VIEW_ROWS of lensed-session): a saved project with Switch sections on renders them as the row and the rig's own.
const ONLY_OFF_ROWS: [&str; 5] = ["contamination", "edgeScatter", "noise", "grain", "sensorResponse"];

// Each view row's switch as the one time conversion sets it, from the rows' switches (in the order of the view rows), Switch sections, and the rows the rig has on (rows_on).
// Switch sections off: a layer row gated the composite over the rig's section, and a row with no layer did nothing.
// Switch sections on: a row set its section, except a row that only switched off what the rig had on.
pub fn converted_rows(names: &[String], layers: &[String], enable: &[bool], switch_sections: bool, on: &[bool]) -> Vec<bool> {
    names
        .iter()
        .zip(enable.iter())
        .map(|(name, &shown)| {
            let rig = row_index(name).is_some_and(|k| on[k]);
            if !switch_sections {
                if layers.contains(name) { shown && rig } else { rig }
            } else if ONLY_OFF_ROWS.contains(&name.as_str()) {
                shown && rig
            } else {
                shown
            }
        })
        .collect()
}

// Merges a patch into a rig state's overrides; false when it does not merge.
fn merge(doc: &mut RigDoc, patch: &str) -> bool {
    match merge_overrides(&doc.rig_text(), &doc.overrides, patch) {
        Some(m) => {
            doc.overrides = m;
            true
        }
        None => false,
    }
}

// Writes a row's effect on or off as rig overrides of a rig state, as switchRow of core/switches.js writes it.
// On: the row's switches, its ROW_ON fields, the edge finish while the rig names none, and the wear level while no contamination component is on; a section the rig leaves out takes its defaults when the rig normalizes, and lensed_rig_overrides_merge gives a new depth of field section the quality it rendered with.
// Off: the row's switches that are on.
pub fn switch_row(doc: &mut RigDoc, key: &str, on: bool) {
    let Some(k) = row_index(key) else { return };
    let paths: Vec<&str> = ROW_SWITCHES[k].paths.split(' ').filter(|p| !p.is_empty()).collect();
    let rig = doc.rig_text();
    let query: Vec<&str> = paths.iter().copied().chain(CONTAMINATION_PATHS.iter().copied()).collect();
    let Some(values) = values_of(&rig, &doc.overrides, &query) else { return };
    if !on {
        for (p, v) in paths.iter().zip(values.iter()) {
            if v == "true" && !merge(doc, &patch_of(p, "false")) {
                return;
            }
        }
        return;
    }
    let finish = rows_on(&rig, &doc.overrides).is_some_and(|r| r[ROW_SWITCHES.len()]);
    let component = values[paths.len()..].iter().any(|v| v == "true");
    for p in &paths {
        if !merge(doc, &patch_of(p, "true")) {
            return;
        }
    }
    for f in ROW_ON_FIELDS.iter().filter(|f| f.key == key) {
        if !merge(doc, &patch_of(f.path, f.value)) {
            return;
        }
    }
    if key == "edgeScatter" && !finish {
        merge(doc, &patch_of("lens.edgeFinish", EDGE_SCATTER_FINISH));
    }
    if key == "contamination" && !component {
        merge(doc, CONTAMINATION_WEAR_PATCH);
    }
}

// The first look of a new instance: its rows are converted, its Mechanism follows the rig file, and each first look row the rig has off writes its switches on (the rows' switches start on by their defaults, row_default).
pub fn first_look(doc: &mut RigDoc) {
    doc.rows = ROWS_VERSION;
    doc.mechanism = MECHANISM_FOLLOWS;
    let Some(on) = rows_on(&doc.rig_text(), &doc.overrides) else { return };
    for key in FIRST_LOOK_ROWS_ON {
        if row_index(key).is_some_and(|k| !on[k]) {
            switch_row(doc, key, true);
        }
    }
}

// The rig path of Mechanism, and the Mechanism states of RigDoc mechanism.
pub const MECHANISM_PATH: &str = "iris.mechanism.enabled";
pub const MECHANISM_UNSET: u32 = 0;
pub const MECHANISM_FOLLOWS: u32 = 1;
pub const MECHANISM_KEPT_OFF: u32 = 2;

// Sets the Mechanism state of a project saved before 0.1.2 once: 2 with a rig override of Mechanism off while the rig file has it on and no override of the user's sets it on, else 1.
// A rig file that does not read sets nothing yet; true when the rig state changed.
pub fn keep_mechanism(doc: &mut RigDoc) -> bool {
    if doc.mechanism != MECHANISM_UNSET {
        return false;
    }
    let rig = doc.rig_text();
    if rig.is_empty() {
        return false;
    }
    let Some(rendered) = values_of(&rig, &doc.overrides, &[MECHANISM_PATH]) else { return false };
    // An override of the user's that switches Mechanism on stays.
    let own = values_of("", &doc.overrides, &[MECHANISM_PATH]).unwrap_or_default();
    let keep = rendered[0] == "true" && own.first().is_none_or(|v| v != "true");
    if keep && !merge(doc, &patch_of(MECHANISM_PATH, "false")) {
        return false;
    }
    doc.mechanism = if keep { MECHANISM_KEPT_OFF } else { MECHANISM_FOLLOWS };
    true
}

// Lets Mechanism follow the rig file from now on: removes the override keep_mechanism wrote and sets the Mechanism state to 1.
pub fn follow_mechanism(doc: &mut RigDoc) {
    if doc.mechanism == MECHANISM_FOLLOWS {
        return;
    }
    if doc.mechanism == MECHANISM_KEPT_OFF && !merge(doc, &patch_of(MECHANISM_PATH, "null")) {
        return;
    }
    doc.mechanism = MECHANISM_FOLLOWS;
}

// Points the rig state at another rig file, whose Mechanism it then follows; the same rig file changes nothing.
pub fn set_rig(doc: &mut RigDoc, rig: String) {
    if rig == doc.rig {
        return;
    }
    doc.rig = rig;
    follow_mechanism(doc);
}

// Reset to lens: removes every rig override, and Mechanism follows the rig file.
pub fn reset_to_lens(doc: &mut RigDoc) {
    doc.overrides.clear();
    doc.mechanism = MECHANISM_FOLLOWS;
}

// Converts the rows of a saved project once (RigDoc rows): each view row's switch as converted_rows sets it; a row whose switches are rig field parameters and that the conversion switches off writes them off; `keep` names a parameter the user just changed, which keeps its value.
pub fn convert_rows(doc: &mut RigDoc, params: &mut ae::Parameters<Pk>, keep: Option<Pk>) {
    if doc.rows >= ROWS_VERSION {
        return;
    }
    let g = globals();
    let Some(on) = rows_on(&doc.rig_text(), &doc.overrides) else { return };
    let switch_sections = check_value(params, P_VIEW_ROWS);
    let enable: Vec<bool> = g.view_rows.iter().map(|n| check_value(params, enable_key(n))).collect();
    let rows = converted_rows(&g.view_rows, &g.layers, &enable, switch_sections, &on);
    debug_log(|| format!("convert rows: switch sections {switch_sections}"));
    for (name, &shown) in g.view_rows.iter().zip(rows.iter()) {
        if keep == Some(enable_key(name)) {
            continue;
        }
        set_check(params, enable_key(name), shown);
        if !shown && (name == "sensorResponse" || name == "contamination") && row_index(name).is_some_and(|k| on[k]) {
            switch_row(doc, name, false);
        }
    }
    doc.rows = ROWS_VERSION;
}

// ---- The rig field view ----

pub(crate) fn float_value(params: &ae::Parameters<Pk>, k: Pk) -> f64 {
    params.get(k).ok().and_then(|p| p.as_float_slider().ok().map(|f| f.value())).unwrap_or(0.0)
}

pub(crate) fn check_value(params: &ae::Parameters<Pk>, k: Pk) -> bool {
    params.get(k).ok().and_then(|p| p.as_checkbox().ok().map(|f| f.value())).unwrap_or(false)
}

// A popup's choice, from 0.
pub(crate) fn popup_value(params: &ae::Parameters<Pk>, k: Pk) -> i32 {
    params.get(k).ok().and_then(|p| p.as_popup().ok().map(|f| f.value() - 1)).unwrap_or(0)
}

pub(crate) fn set_float(params: &mut ae::Parameters<Pk>, k: Pk, v: f64) {
    if let Ok(mut p) = params.get_mut(k)
        && let Ok(mut f) = p.as_float_slider_mut()
        && f.value() != v
    {
        f.set_value(v);
    }
}

pub(crate) fn set_check(params: &mut ae::Parameters<Pk>, k: Pk, v: bool) {
    if let Ok(mut p) = params.get_mut(k)
        && let Ok(mut f) = p.as_checkbox_mut()
        && f.value() != v
    {
        f.set_value(v);
    }
}

pub(crate) fn set_popup(params: &mut ae::Parameters<Pk>, k: Pk, choice: i32) {
    if let Ok(mut p) = params.get_mut(k)
        && let Ok(mut f) = p.as_popup_mut()
        && f.value() != choice + 1
    {
        f.set_value(choice + 1);
    }
}

// The value of a field's parameter as JSON in the rig's unit.
fn field_param_json(params: &ae::Parameters<Pk>, f: &RigField) -> String {
    let k = key(f.name);
    match f.kind {
        b'f' => json_double(float_value(params, k) / f.factor),
        b'i' => format!("{}", float_value(params, k).round() as i64),
        b'b' => if check_value(params, k) { "true" } else { "false" }.to_string(),
        b'c' => {
            let c = &RIG_FIELD_CHOICES[f.choices as usize];
            c.values[(popup_value(params, k).max(0) as usize).min(c.values.len() - 1)].to_string()
        }
        b'r' => {
            let rgb = params
                .get(k)
                .ok()
                .and_then(|p| p.as_color().ok().and_then(|c| c.float_value().ok().map(|v| [v.red as f64, v.green as f64, v.blue as f64])))
                .unwrap_or([1.0, 1.0, 1.0]);
            format!("[{},{},{}]", json_double(rgb[0] / f.factor), json_double(rgb[1] / f.factor), json_double(rgb[2] / f.factor))
        }
        _ => {
            let xs: Vec<String> = (0..3).map(|kk| json_double(float_value(params, component_key(f, kk)) / f.factor)).collect();
            format!("[{}]", xs.join(","))
        }
    }
}

// Whether a field's parameter shows the JSON value of the rig's unit.
fn field_param_shows(params: &ae::Parameters<Pk>, f: &RigField, value: &str) -> bool {
    let shown = field_param_json(params, f);
    match f.kind {
        b'f' | b'v' => {
            let (a, b) = if f.kind == b'f' {
                (json_number(&shown).map(|x| vec![x]), json_number(value).map(|x| vec![x]))
            } else {
                (json_numbers(&shown), json_numbers(value))
            };
            match (a, b) {
                (Some(a), Some(b)) if a.len() == b.len() => {
                    a.iter().zip(b.iter()).all(|(x, y)| (x - y).abs() * f.factor <= 1e-9 * 1.0f64.max((y * f.factor).abs()))
                }
                _ => false,
            }
        }
        // A color parameter holds 8 bits per channel, so it shows a value within half a step.
        b'r' => match (json_numbers(&shown), json_numbers(value)) {
            (Some(a), Some(b)) if a.len() == b.len() => a.iter().zip(b.iter()).all(|(x, y)| ((x - y) * f.factor).abs() <= 0.5 / 255.0 + 1e-6),
            _ => false,
        },
        b'i' => matches!((json_number(&shown), json_number(value)), (Some(x), Some(y)) if x == (y + 0.5).floor()),
        _ => json_equal(&shown, value),
    }
}

// Sets a field's parameter to the JSON value of the rig's unit; a null or a value the parameter cannot hold leaves it.
fn set_field_param(params: &mut ae::Parameters<Pk>, f: &RigField, value: &str) {
    if value == "null" || field_param_shows(params, f, value) {
        return;
    }
    let k = key(f.name);
    match f.kind {
        b'f' => {
            if let Some(v) = json_number(value) {
                set_float(params, k, v * f.factor);
            }
        }
        b'i' => {
            if let Some(v) = json_number(value) {
                set_float(params, k, (v + 0.5).floor());
            }
        }
        b'b' => {
            if value == "true" || value == "false" {
                set_check(params, k, value == "true");
            }
        }
        b'c' => {
            let c = &RIG_FIELD_CHOICES[f.choices as usize];
            if let Some(i) = c.values.iter().position(|v| json_equal(v, value)) {
                set_popup(params, k, i as i32);
            }
        }
        b'r' => {
            if let Some(xs) = json_numbers(value).filter(|x| x.len() == 3)
                && let Ok(mut p) = params.get_mut(k)
                && let Ok(mut c) = p.as_color_mut()
            {
                c.set_value(pixel8([xs[0] * f.factor, xs[1] * f.factor, xs[2] * f.factor]));
            }
        }
        _ => {
            if let Some(xs) = json_numbers(value).filter(|x| x.len() == 3) {
                // kk indexes the limits and the default of each component.
                #[allow(clippy::needless_range_loop)]
                for kk in 0..3 {
                    set_float(params, component_key(f, kk), xs[kk] * f.factor);
                }
            }
        }
    }
}

// The rig path of the Zoom parameter, a field only a lens with lens.zoom has, and of the f-number.
pub const ZOOM_PATH: &str = "lens.zoom.position";
pub const FNUMBER_PATH: &str = "iris.fNumber";
// The rig fields whose parameters animate: with keyframes the parameter's value at each frame renders (render::frame_patch), without them the rig state's value.
pub const ANIMATED_FIELDS: [&str; 2] = [FNUMBER_PATH, ZOOM_PATH];

// Whether a parameter has keyframes (PF_GetKeyframeCount).
pub fn keyed(params: &ae::Parameters<Pk>, k: Pk) -> bool {
    let Some(index) = params.index(k) else { return false };
    let in_data = params.in_data();
    ae::pf::suites::ParamUtils::new().and_then(|u| u.keyframe_count(in_data.effect_ref(), index as i32)).is_ok_and(|n| n > 0)
}

// Whether the plugin leaves a field's parameter and the rig state alone: an animated field with keyframes, whose keyframes are its values.
// A sync (after any change, a Lens choice, a Rig file, Reset to lens, or an answer of the app) does not set it, and an edit of it writes no rig override.
pub fn keeps_keys(path: &str, has_keys: bool) -> bool {
    has_keys && ANIMATED_FIELDS.contains(&path)
}

// Writes the value of each animated field without keyframes into the rig overrides where it differs from the rig state's, at a change by the user of another parameter, so the rig state holds what the control shows and renders.
// They differ after the user removes a field's keyframes, which leaves the control at a value the plugin was not told of.
pub fn adopt_animated(params: &mut ae::Parameters<Pk>, doc: &mut RigDoc, changed: Pk) {
    for (i, f) in RIG_FIELDS.iter().enumerate() {
        if ANIMATED_FIELDS.contains(&f.path) && key(f.name) != changed {
            field_edited(params, doc, i);
        }
    }
}

// Whether a field's parameter has keyframes the plugin leaves alone (keeps_keys).
fn field_keeps_keys(params: &ae::Parameters<Pk>, f: &RigField) -> bool {
    ANIMATED_FIELDS.contains(&f.path) && keeps_keys(f.path, keyed(params, key(f.name)))
}

// Sets every rig field parameter, the Lens choice, the two preset choices, and the read only Squeeze to the rig the instance renders with: the rig file under the rig overrides.
// An animated field with keyframes is left as it is (keeps_keys).
pub fn sync(params: &mut ae::Parameters<Pk>, doc: &RigDoc) {
    let g = globals();
    let text = doc.rig_text();
    let Some(values) = field_values(&text, &doc.overrides) else {
        debug_log(|| format!("sync: the rig {} or the overrides do not read", doc.rig_path()));
        return;
    };
    if let Some(squeeze) = lens_squeeze(&text) {
        set_float(params, P_LENS_SQUEEZE, squeeze);
    }
    for (i, f) in RIG_FIELDS.iter().enumerate() {
        if !field_keeps_keys(params, f) {
            set_field_param(params, f, &values[g.field_query[i]]);
        }
    }
    set_popup(params, P_LENS, lens_choice(&g.library, doc) as i32);
    set_popup(params, P_BARREL_PRESET, match_preset(BARREL_PRESETS, BARREL_PRESET_CONDITIONS, &values) as i32);
    set_popup(params, P_CONTAMINATION_PRESET, match_preset(CONTAMINATION_PRESETS, CONTAMINATION_PRESET_CONDITIONS, &values) as i32);
    // The rows whose switches are rig field parameters (sensor response, and contamination with its components) show the rig, once the rows are converted.
    if doc.rows >= ROWS_VERSION
        && let Some(on) = rows_on(&text, &doc.overrides)
    {
        for key in ["sensorResponse", "contamination"] {
            if let Some(k) = row_index(key) {
                set_check(params, enable_key(key), on[k]);
            }
        }
    }
}

// The Lens choice of a rig state: the entry of the menu whose reference or file is RigDoc.rig, else Custom rig file... (the entry after the library's).
pub fn lens_choice(library: &[LensEntry], doc: &RigDoc) -> usize {
    let path = normalized(&doc.rig_path());
    library.iter().position(|e| e.rel == doc.rig || normalized(&e.path) == path).unwrap_or(library.len())
}

// The Warnings row of a Lens choice that is not the rig state's lens, as a project saved with another lens menu restores it: the lens the instance renders, or the lens the library lacks; None when the choice is the rig's.
// After Effects allows no parameter value to change outside a user's change (UPDATE_PARAMS_UI), so the choice is set again at the next change of a parameter (sync).
pub fn lens_note(library: &[LensEntry], doc: &RigDoc, shown: i32) -> Option<String> {
    let want = lens_choice(library, doc);
    if shown == want as i32 {
        return None;
    }
    let stem = crate::report::stem;
    let text = if want < library.len() {
        format!("Renders {}", stem(&library[want].rel))
    } else if doc.resolved_rig_path().ok().is_some_and(|p| std::path::Path::new(&p).is_file()) {
        format!("Renders {}", stem(&doc.rig))
    } else {
        format!("Missing lens: {}", stem(&doc.rig))
    };
    Some(short_warning(&text))
}

// A path as compared with another: forward slashes, and on Windows lower case.
fn normalized(p: &str) -> String {
    let p = p.replace('\\', "/");
    if cfg!(windows) { p.to_lowercase() } else { p }
}

// A rig field edited on its parameter becomes a rig override, unless it is the value the rig renders with or a field with keyframes (keeps_keys); switching a contamination component on also switches the contamination section and its layer row on.
fn field_edited(params: &mut ae::Parameters<Pk>, doc: &mut RigDoc, i: usize) {
    let f = &RIG_FIELDS[i];
    if field_keeps_keys(params, f) {
        return;
    }
    let value = field_param_json(params, f);
    let rig = doc.rig_text();
    if let Some(values) = field_values(&rig, &doc.overrides) {
        let now = &values[globals().field_query[i]];
        // A lens without lens.zoom has no zoom position to override; the render ignores the parameter for it (merge_rig of lensed-session).
        if field_param_shows(params, f, now) || (f.path == ZOOM_PATH && values[globals().zoom_gaps_query] == "null") {
            return;
        }
    }
    let mut patch = patch_of(f.path, &value);
    let component = f.kind == b'b' && value == "true" && f.path.starts_with("contamination.");
    if component {
        patch = format!("{{\"contamination\":{{\"enabled\":true,{}", &patch["{\"contamination\":{".len()..]);
    }
    if let Some(merged) = merge_overrides(&rig, &doc.overrides, &patch) {
        doc.overrides = merged;
        if component {
            set_check(params, enable_key("contamination"), true);
        }
    }
    // A row switch that is a rig field (depthOfField.enabled) switched on also writes the row's ROW_ON fields.
    if value == "true" {
        for row in ROW_SWITCHES.iter().filter(|r| r.paths.split(' ').any(|p| p == f.path)) {
            for on in ROW_ON_FIELDS.iter().filter(|o| o.key == row.key) {
                merge(doc, &patch_of(on.path, on.value));
            }
        }
    }
}

// A preset chosen on a preset choice merges its patch into the rig overrides and sets its layer row; the barrel preset also sets lens.barrel.enabled, the switch of the Barrel row.
fn preset_chosen(params: &mut ae::Parameters<Pk>, doc: &mut RigDoc, barrel: bool) {
    let presets = if barrel { BARREL_PRESETS } else { CONTAMINATION_PRESETS };
    let i = popup_value(params, if barrel { P_BARREL_PRESET } else { P_CONTAMINATION_PRESET });
    if i < 0 || i as usize >= presets.len() {
        return;
    }
    let p = &presets[i as usize];
    let rig = doc.rig_text();
    if barrel {
        let enabled = format!("{{\"lens\":{{\"barrel\":{{\"enabled\":{}}}}}}}", p.enabled);
        match merge_overrides(&rig, &doc.overrides, &enabled) {
            Some(m) => doc.overrides = m,
            None => return,
        }
    }
    if let Some(m) = merge_overrides(&rig, &doc.overrides, p.patch) {
        doc.overrides = m;
        set_check(params, enable_key(if barrel { "barrel" } else { "contamination" }), p.enabled);
    }
}

// Asks for a JSON file with the system's open dialog; None when cancelled.
#[cfg(windows)]
fn choose_file(title: &str, start: &str) -> Option<String> {
    use windows_sys::Win32::UI::Controls::Dialogs::{GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW};
    let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let filter: Vec<u16> = "JSON files (*.json)\0*.json\0All files\0*.*\0\0".encode_utf16().collect();
    let title_w = wide(title);
    let start_w = wide(&start.replace('/', "\\"));
    let mut file = vec![0u16; 4096];
    let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.lpstrFilter = filter.as_ptr();
    ofn.lpstrFile = file.as_mut_ptr();
    ofn.nMaxFile = file.len() as u32;
    ofn.lpstrTitle = title_w.as_ptr();
    ofn.lpstrInitialDir = start_w.as_ptr();
    ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
    if unsafe { GetOpenFileNameW(&mut ofn) } == 0 {
        return None;
    }
    let n = file.iter().position(|&c| c == 0).unwrap_or(file.len());
    Some(String::from_utf16_lossy(&file[..n]).replace('\\', "/"))
}

#[cfg(not(windows))]
fn choose_file(_title: &str, _start: &str) -> Option<String> {
    None
}

// A user's change of a supervised parameter: the rig field view, the lens choice, the presets, and the buttons, kept on the instance's rig state.
pub fn changed(id: u64, doc: &mut RigDoc, params: &mut ae::Parameters<Pk>, k: Pk) -> Result<(), Error> {
    let g = globals();
    if k == P_RETRACK {
        // Retrack forgets the tracked frames and counts the press in the rig state.
        let s = slot(id);
        let s = s.lock().unwrap();
        if !s.engine.is_null() {
            unsafe { lf::lensed_scene_track_clear(s.engine) };
        }
        doc.epoch = doc.epoch.wrapping_add(1);
        return Ok(());
    }
    if k == P_SCENE_LIGHTS {
        if let Some(path) = choose_file("Scene lights", &lenses_dir()) {
            doc.scene_lights = path;
        }
        return Ok(());
    }
    if k == P_RIG_FILE {
        if let Some(path) = choose_file("Rig file", &lenses_dir()) {
            set_rig(doc, path);
        }
    } else if k == P_LENS {
        // A library lens chosen sets the rig file; Custom rig file... asks for a file, and the sync points the choice back at the rig's lens when it is the library's.
        let i = popup_value(params, P_LENS);
        if i >= 0 && (i as usize) < g.library.len() {
            set_rig(doc, g.library[i as usize].rel.clone());
        } else if let Some(path) = choose_file("Rig file", &lenses_dir()) {
            set_rig(doc, path);
        }
    } else if k == P_RESET {
        reset_to_lens(doc);
    } else if let Some(key) = g.view_rows.iter().find(|n| enable_key(n) == k) {
        // A row's switch is its effect's switch in the rig: switched on over a rig that has the effect off, it writes what switching the effect on writes; switched off, it writes its switches off.
        let want = check_value(params, k);
        if let (Some(on), Some(i)) = (rows_on(&doc.rig_text(), &doc.overrides), row_index(key))
            && on[i] != want
        {
            switch_row(doc, key, want);
        }
    } else if k == P_SOURCES {
        // Sources set to Manual by the user switches the manual source on.
        if popup_value(params, P_SOURCES) == SOURCES_MANUAL {
            set_check(params, P_LIGHT, true);
        }
        return Ok(());
    } else if k == P_BARREL_PRESET || k == P_CONTAMINATION_PRESET {
        preset_chosen(params, doc, k == P_BARREL_PRESET);
    } else if let Some(i) = RIG_FIELDS.iter().position(|f| f.name == k.0 || (f.kind == b'v' && (0..3).any(|kk| component_key(f, kk) == k))) {
        // Mechanism set by the user follows the rig file from now on, under the user's own override.
        if RIG_FIELDS[i].path == MECHANISM_PATH {
            follow_mechanism(doc);
        }
        field_edited(params, doc, i);
    } else {
        return Ok(());
    }
    sync(params, doc);
    Ok(())
}

// The warnings a pick of Focus point that finds no depth leaves in the Warnings rows until the next render.
const PICK_NO_LAYER: &str = "Focus point needs a depth layer; Focus depth (mm) is unchanged";
const PICK_UNCOVERED: &str = "no depth layer covers Focus point; Focus depth (mm) is unchanged";

// The Focus depth (mm) a pick sets: the depth found, kept to the range of the parameter; None when the pick found no depth.
pub fn focus_after_pick(pick: crate::render::Pick) -> Option<f64> {
    match pick {
        crate::render::Pick::Depth(d) => Some(if d.is_nan() { FOCUS_INFINITY_MM } else { d.clamp(1e-6, FOCUS_INFINITY_MM) }),
        _ => None,
    }
}

// Focus point moved by the user: reads the depth under Focus point at the current time into Focus depth (mm) and sets Focus from to Depth; without a depth there it leaves both.
// A Focus depth (mm) with keyframes takes the depth as a keyframe at the current time.
pub fn pick_focus(id: u64, doc: &RigDoc, params: &mut ae::Parameters<Pk>, in_data: InData) {
    let (pick, warning) = match crate::render::pick_depth(doc, in_data, params) {
        Ok(p @ crate::render::Pick::NoLayer) => (p, Some(PICK_NO_LAYER.to_string())),
        Ok(p @ crate::render::Pick::Uncovered) => (p, Some(PICK_UNCOVERED.to_string())),
        Ok(p) => (p, None),
        Err(Failure::Cancel) => return,
        Err(Failure::Skip(m) | Failure::Error(m)) => (crate::render::Pick::NoLayer, Some(m)),
    };
    debug_log(|| format!("pick: {pick:?}"));
    if let Some(d) = focus_after_pick(pick) {
        set_float(params, P_FOCUS_DEPTH, d);
        set_popup(params, P_FOCUS_FROM, FOCUS_DEPTH);
    }
    // The pick's warning replaces an earlier pick's in the rows of the last render.
    if let Ok(mut s) = slot(id).lock() {
        s.warnings.retain(|w| !w.starts_with("Focus point needs") && !w.starts_with("no depth layer covers"));
        if let Some(w) = warning {
            s.warnings.insert(0, w);
        }
    }
}

// The longest name After Effects shows for a parameter, in bytes, less the terminating zero.
pub const NAME_MAX: usize = 31;

// A warning as a row of the Warnings group shows it, cut to the name length: the depth of field without a depth layer, the f-number rendered for one below wide open, the closest focus, an unknown field, or the start of any other.
pub fn short_warning(w: &str) -> String {
    let text = if w.starts_with("depth of field is on") {
        "No depth layer".to_string()
    } else if w.starts_with("Focus point needs") {
        "Focus point needs depth".to_string()
    } else if w.starts_with("no depth layer covers") {
        "No depth at Focus point".to_string()
    } else if let Some(at) = w.find("iris.fNumber: ").and_then(|_| w.find("rendered at ")) {
        format!("Rendered at {}", &w[at + "rendered at ".len()..])
    } else if let Some(at) = w.find("rendered at ") {
        format!("Focus clamped to {}", &w[at + "rendered at ".len()..])
    } else if let Some(field) = w.strip_prefix("rig: ").and_then(|r| r.strip_suffix(": unknown field")) {
        format!("Unknown: {}", field.rsplit('.').next().unwrap_or(field))
    } else {
        w.trim_start_matches("rig: ").to_string()
    };
    crate::report::row(&text)
}

// The names of the Warnings rows: a missing lens and its pack, else a Lens choice restored on another entry than the rig's lens, then the warnings of the last render or why it passed the layer through; "None" in the first row when there are none.
pub fn warning_rows(lens: Vec<String>, note: Option<String>, warnings: &[String], skipped: bool) -> Vec<String> {
    let mut rows = lens;
    if rows.is_empty() {
        rows.extend(note);
        rows.extend(warnings.iter().map(|w| if skipped { crate::report::skip_row(w) } else { short_warning(w) }));
    }
    let n = P_WARNINGS.len();
    if rows.len() > n {
        let more = rows.len() - (n - 1);
        rows.truncate(n - 1);
        rows.push(short_warning(&format!("{more} more warnings")));
    }
    if rows.is_empty() {
        rows.push("None".to_string());
    }
    while rows.len() < n {
        rows.push(" ".to_string());
    }
    rows
}

// Whether each Warnings row is hidden: a row after the first that holds no warning.
pub fn hidden_rows(rows: &[String]) -> Vec<bool> {
    rows.iter().enumerate().map(|(i, name)| i > 0 && name.trim().is_empty()).collect()
}

// Hides the Warnings rows hidden_rows names and shows the others through their streams' hidden flag (AEGP_SetDynamicStreamFlag, as the SDK's Supervisor sample hides parameters).
// The flag is a user interface state, set without an undo step.
fn show_warning_rows(params: &ae::Parameters<Pk>, in_data: InData, rows: &[String]) -> Result<(), Error> {
    use ae::aegp::suites::{DynamicStream, Effect, PFInterface, Stream};
    let Some(&plugin_id) = AEGP_ID.get() else { return Err(Error::Generic) };
    let effect = PFInterface::new()?.new_effect_for_effect(in_data.effect_ref(), plugin_id)?;
    let result = (|| {
        let (streams, flags) = (Stream::new()?, DynamicStream::new()?);
        for (k, hide) in P_WARNINGS.iter().zip(hidden_rows(rows)) {
            let Some(index) = params.index(*k) else { continue };
            let stream = streams.new_effect_stream_by_index(effect, plugin_id, index as i32)?;
            flags.set_dynamic_stream_flag(&stream, ae::aegp::DynamicStreamFlags::Hidden, false, hide)?;
        }
        Ok(())
    })();
    Effect::new()?.dispose_effect(effect)?;
    result
}

// Sets the names of the Warnings rows (warning_rows), on PF_Cmd_UPDATE_PARAMS_UI and after a user's change, and hides the rows after the first that hold no warning.
// Each row's name is set on a copy of its parameter, which PF_UpdateParamUI takes.
pub fn show_warnings(id: u64, params: &mut ae::Parameters<Pk>, doc: &RigDoc, in_data: InData) {
    let (warnings, skipped) = slot(id).lock().map(|s| (s.warnings.clone(), s.skipped)).unwrap_or_default();
    let lens = crate::report::missing_lens_rows(&doc.rig, &doc.resolved_rig_path(), |p| std::path::Path::new(p).is_file());
    let note = lens_note(&globals().library, doc, popup_value(params, P_LENS));
    let rows = warning_rows(lens, note, &warnings, skipped);
    let mut results = Vec::new();
    for (k, name) in P_WARNINGS.iter().zip(rows.iter()) {
        let result = match params.get(*k) {
            Ok(p) => {
                let mut copy = ae::ParamDef::clone(&p);
                copy.set_name(name).and_then(|_| copy.update_param_ui())
            }
            Err(e) => Err(e),
        };
        results.push(format!("{name:?} {result:?}"));
    }
    let hidden = show_warning_rows(params, in_data, &rows);
    debug_log(|| format!("warnings rows: {}, hidden {:?} {hidden:?}", results.join(", "), hidden_rows(&rows)));
}

// The rig field the Rig choice of Focus from focuses at.
pub const RIG_FOCUS: Pk = Pk("rig_sensor_focusDistanceMm");

// Whether each control that applies only under another's value is enabled: the focus of the Focus from choice, Flare tint color under Flare tint, the manual source under Add manual source, and the plate's Threshold, Gain, and Track sources under a Sources choice that reads the plate.
pub fn enable_rules(focus_from: i32, flare_tint: bool, manual: bool, sources: i32) -> Vec<(Pk, bool)> {
    let plate = reads_plate(sources);
    vec![
        (RIG_FOCUS, focus_from == FOCUS_RIG),
        (P_FOCUS_DISTANCE, focus_from == FOCUS_DISTANCE),
        (P_FOCUS_DEPTH, focus_from == FOCUS_DEPTH),
        (P_FLARE_TINT_COLOR, flare_tint),
        (P_LIGHT_POSITION, manual),
        (P_LIGHT_BRIGHTNESS, manual),
        (P_LIGHT_SIZE, manual),
        (P_THRESHOLD, plate),
        (P_SOURCE_GAIN, plate),
        (P_TRACK, plate),
    ]
}

// Grays out the controls enable_rules turns off and enables the others, on PF_Cmd_UPDATE_PARAMS_UI and after a user's change; each flag is set on a copy of its parameter passed to PF_UpdateParamUI.
pub fn show_enables(params: &mut ae::Parameters<Pk>) {
    let rules = enable_rules(popup_value(params, P_FOCUS_FROM), check_value(params, P_FLARE_TINT), check_value(params, P_LIGHT), popup_value(params, P_SOURCES));
    let mut results = Vec::new();
    for (k, on) in rules {
        let Ok(p) = params.get(k) else { continue };
        if p.ui_flags().contains(ParamUIFlags::DISABLED) == !on {
            continue;
        }
        let mut copy = ae::ParamDef::clone(&p);
        copy.set_ui_flag(ParamUIFlags::DISABLED, !on);
        results.push(format!("{k:?} {on} {:?}", copy.update_param_ui()));
    }
    if !results.is_empty() {
        debug_log(|| format!("enables: {}", results.join(", ")));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A rig state on the Double Gauss of the repository's lens library, named by its absolute path.
    fn dgauss() -> RigDoc {
        RigDoc { rig: format!("{}/../../lenses/dgauss.50mm.json", env!("CARGO_MANIFEST_DIR")).replace('\\', "/"), ..Default::default() }
    }

    fn row_on(doc: &RigDoc, key: &str) -> bool {
        rows_on(&doc.rig_text(), &doc.overrides).unwrap()[row_index(key).unwrap()]
    }

    #[test]
    fn a_saved_projects_rows_convert_by_its_switch_sections() {
        let doc = dgauss();
        let on = rows_on(&doc.rig_text(), &doc.overrides).unwrap();
        let names: Vec<String> = ["primary", "barrel", "noise", "sensorResponse", "hood"].iter().map(|s| s.to_string()).collect();
        let layers: Vec<String> = ["primary", "barrel", "noise"].iter().map(|s| s.to_string()).collect();
        let all = vec![true; names.len()];
        // Switch sections off: a layer row is its switch and the rig's own, a row with no layer the rig's own.
        assert_eq!(converted_rows(&names, &layers, &all, false, &on), vec![true, false, false, false, false]);
        // Switch sections on: a row keeps its switch, except a row that could only switch off what the rig has on.
        assert_eq!(converted_rows(&names, &layers, &all, true, &on), vec![true, true, false, false, true]);
        let none = vec![false; names.len()];
        assert_eq!(converted_rows(&names, &layers, &none, false, &on), vec![false, false, false, false, false]);
    }

    // A menu entry of a lens of the repository's lens library.
    fn entry(rel: &str) -> LensEntry {
        let path = format!("{}/../../lenses/{rel}", env!("CARGO_MANIFEST_DIR")).replace('\\', "/");
        LensEntry { rel: rel.to_string(), label: rel.to_string(), path }
    }

    #[test]
    fn the_lens_choice_follows_the_rig_state_when_the_library_changes_size() {
        let doc = RigDoc { rig: "summicron-1976.50mm.json".to_string(), ..Default::default() };
        let saved = vec![entry("dgauss.50mm.json"), entry("summicron-1976.50mm.json")];
        assert_eq!(lens_choice(&saved, &doc), 1);
        assert_eq!(lens_note(&saved, &doc, 1), None);
        // A later library lists a lens before it: the saved index 1 is now another lens, which the Warnings row names, and the choice is the rig's.
        let later = vec![entry("biogon-1951.21mm.json"), entry("dgauss.50mm.json"), entry("summicron-1976.50mm.json")];
        assert_eq!(lens_choice(&later, &doc), 2);
        assert_eq!(lens_note(&later, &doc, 1).as_deref(), Some("Renders summicron-1976.50mm"));
        // The render reads RigDoc.rig, never the choice.
        assert!(doc.resolved_rig_path().unwrap().ends_with("/summicron-1976.50mm.json"));
    }

    #[test]
    fn a_lens_the_library_lacks_shows_custom_and_is_named() {
        let library = vec![entry("dgauss.50mm.json")];
        let doc = RigDoc { rig: "pack:lensed-test.missing/tessar-1902.50mm.json".to_string(), ..Default::default() };
        assert_eq!(lens_choice(&library, &doc), library.len());
        assert_eq!(lens_note(&library, &doc, library.len() as i32), None);
        assert_eq!(lens_note(&library, &doc, 0).as_deref(), Some("Missing lens: tessar-1902.50mm"));
        let gone = RigDoc { rig: "removed/removed-lens.25mm.json".to_string(), ..Default::default() };
        assert_eq!(lens_choice(&library, &gone), library.len());
        assert_eq!(lens_note(&library, &gone, 0).as_deref(), Some("Missing lens: removed-lens.25mm"));
    }

    #[test]
    fn the_warnings_rows_name_a_missing_lens_first() {
        let strs = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<String>>();
        // The saved project of a pack that is not installed: the Lens choice shows Custom rig file..., which lens_note does not name, and the rows name the pack and the lens.
        let library = vec![entry("dgauss.50mm.json")];
        let doc = RigDoc { rig: "pack:lensed-test.fixture/tessar-1902.50mm.json".to_string(), ..Default::default() };
        assert_eq!(lens_note(&library, &doc, library.len() as i32), None);
        let pack = "lens pack lensed-test.fixture is not installed (lens tessar-1902.50mm.json). Install it, or add its folder to LENSED_LENS_PATH.";
        let lens = crate::report::missing_lens_rows(&doc.rig, &Err(pack.to_string()), |_| false);
        let skipped = strs(&[pack]);
        assert_eq!(warning_rows(lens.clone(), None, &skipped, true), strs(&["No pack: lensed-test.fixture", "Missing lens: tessar-1902.50mm", " "]));
        // Without a missing lens, a skipped frame names why, and a drawn frame its warnings.
        assert_eq!(warning_rows(Vec::new(), None, &strs(&["cannot read the rig file D:/r/a.35mm.json"]), true), strs(&["Unreadable rig: a.35mm", " ", " "]));
        let four = strs(&["depth of field is on with Use depth and no depth layer is chosen, so it is not drawn", "rig: a.b: unknown field", "rig: c: unknown field", "rig: d: unknown field"]);
        assert_eq!(warning_rows(Vec::new(), None, &four, false), strs(&["No depth layer", "Unknown: b", "2 more warnings"]));
        let f = vec!["rig: iris.fNumber: f/1 is below the lens's wide open f/1.95; rendered at f/1.95".to_string()];
        assert_eq!(warning_rows(Vec::new(), None, &f, false), strs(&["Rendered at f/1.95", " ", " "]));
        assert_eq!(warning_rows(Vec::new(), Some("Renders x".to_string()), &[], false), strs(&["Renders x", " ", " "]));
        assert_eq!(warning_rows(Vec::new(), None, &[], false), strs(&["None", " ", " "]));
    }

    // The rows after the first that hold no warning are hidden; the first always shows, "None" when there is no warning.
    #[test]
    fn the_warnings_rows_without_a_warning_are_hidden() {
        let strs = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<String>>();
        assert_eq!(hidden_rows(&warning_rows(Vec::new(), None, &[], false)), [false, true, true]);
        let f = strs(&["rig: iris.fNumber: f/1 is below the lens's wide open f/1.95; rendered at f/1.95"]);
        assert_eq!(hidden_rows(&warning_rows(Vec::new(), None, &f, false)), [false, true, true]);
        let two = strs(&["depth of field is on with Use depth and no depth layer is chosen, so it is not drawn", "rig: a.b: unknown field"]);
        assert_eq!(hidden_rows(&warning_rows(Vec::new(), None, &two, false)), [false, false, true]);
        let four = strs(&["rig: a: unknown field", "rig: b: unknown field", "rig: c: unknown field", "rig: d: unknown field"]);
        assert_eq!(hidden_rows(&warning_rows(Vec::new(), None, &four, false)), [false, false, false]);
    }

    #[test]
    fn a_new_instance_opens_the_first_look_lens_or_the_default_rig() {
        let lenses = format!("{}/../../lenses", env!("CARGO_MANIFEST_DIR")).replace('\\', "/");
        assert_eq!(FIRST_LOOK_LENS, "patents/photo/US004364644_Example01P.json");
        assert_eq!(start_rig(&lenses), FIRST_LOOK_LENS);
        let empty = std::env::temp_dir().join(format!("lensed-ae-start-{}", std::process::id()));
        std::fs::create_dir_all(&empty).unwrap();
        assert_eq!(start_rig(&empty.to_string_lossy()), DEFAULT_RIG);
        let _ = std::fs::remove_dir_all(&empty);
    }

    // A new instance's parameters default to the values of the rig it opens, so Mechanism is on for the first look's lens and the default rig.
    #[test]
    fn a_new_instance_has_the_iris_mechanism_on() {
        let lenses = format!("{}/../../lenses", env!("CARGO_MANIFEST_DIR"));
        for lens in [FIRST_LOOK_LENS, DEFAULT_RIG] {
            let rig = std::fs::read_to_string(format!("{lenses}/{lens}")).unwrap();
            assert_eq!(field_values_for("iris.mechanism.enabled", 1, &rig, ""), Some(vec!["true".to_string()]), "{lens}");
        }
        // A rig file without the field, as an earlier version or a user wrote it, has it off.
        assert_eq!(field_values_for("iris.mechanism.enabled", 1, r#"{"iris":{"blades":6}}"#, ""), Some(vec!["false".to_string()]));
    }

    #[test]
    fn a_new_instance_gets_the_first_look() {
        let mut doc = dgauss();
        assert!(!row_on(&doc, "sensorResponse"));
        first_look(&mut doc);
        assert_eq!(doc.rows, ROWS_VERSION);
        assert_eq!(doc.overrides, r#"{"sensor":{"highlights":{"enabled":true},"mosaic":{"enabled":true},"olpf":{"enabled":true}}}"#);
        assert!(row_on(&doc, "sensorResponse"));
        assert_eq!(manual_position_default(), (68.0, 38.0));
        assert_eq!(MANUAL_INTENSITY, 200000.0);
        let manual: serde_json::Value = serde_json::from_str(MANUAL_EMITTER).unwrap();
        assert_eq!(manual["intensity"], 200000);
    }

    #[test]
    fn a_pick_sets_focus_depth() {
        use crate::render::Pick;
        assert_eq!(focus_after_pick(Pick::Depth(2500.0)), Some(2500.0));
        assert_eq!(focus_after_pick(Pick::Depth(f64::INFINITY)), Some(FOCUS_INFINITY_MM));
        assert_eq!(focus_after_pick(Pick::Depth(0.0)), Some(1e-6));
        // No depth leaves Focus from and Focus depth (mm).
        assert_eq!(focus_after_pick(Pick::NoLayer), None);
        assert_eq!(focus_after_pick(Pick::Uncovered), None);
        assert_eq!(FOCUS_FROM_LABELS, ["Rig", "Distance", "Depth"]);
        assert_eq!(short_warning(PICK_NO_LAYER), "Focus point needs depth");
        assert_eq!(short_warning(PICK_UNCOVERED), "No depth at Focus point");
    }

    // The labels of the groups setup defines apart from the rig sections' groups.
    const GROUP_LABELS: [&str; 18] = [
        "Warnings", "Lensed", "Lens", "Look", "Sources", "Layers", "DoF", "Focus", "Depth", "Source settings", "Input", "3D scene", "Tracking", "Barrel and hood", "Flare",
        "Contamination", "Sensor", "Flicker",
    ];

    #[test]
    fn every_rig_section_has_a_place_and_every_group_its_own_label() {
        // Each section of the table goes in a top level group, or is the Lensed tab's, whose fields sit in Lensed > Lens.
        for s in RIG_SECTIONS {
            match section_tab(s) {
                None => assert_eq!(s.tab, "Lensed"),
                Some(t) => assert!(!t.0.is_empty(), "the tab {} of {} has no group", s.tab, s.name),
            }
        }
        assert_eq!(RIG_SECTIONS.iter().filter(|s| section_tab(s) == Some(TAB_BARREL)).count(), 5);
        assert_eq!(RIG_SECTIONS.iter().filter(|s| section_tab(s) == Some(TAB_DOF)).count(), 2);
        assert_eq!(RIG_FIELDS.iter().filter(|f| section_tab(&RIG_SECTIONS[f.section]) == Some(TAB_BARREL)).count(), 29);
        let mut labels: Vec<String> = GROUP_LABELS.iter().map(|s| s.to_string()).collect();
        // The Focus section's field sits in DoF > Focus, a group of setup's own.
        for s in RIG_SECTIONS.iter().filter(|s| section_tab(s).is_some() && !(s.tab == "Flare" && s.label == "Focus")) {
            if s.tab == "Contamination" {
                labels.extend(CONTAMINATION_PARTS.iter().map(|p| p.2.to_string()));
            } else {
                labels.push(section_label(s));
            }
        }
        let mut sorted = labels.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), labels.len(), "{labels:?}");
        assert!(labels.iter().all(|l| l.len() <= NAME_MAX));
    }

    #[test]
    fn the_plugin_leaves_the_keyframes_of_the_f_number_and_zoom() {
        // Without keyframes every field follows the rig state, as before.
        assert!(!keeps_keys(FNUMBER_PATH, false));
        // With keyframes the f-number and the zoom are left to them by every sync and edit.
        assert!(keeps_keys(FNUMBER_PATH, true));
        assert!(keeps_keys(ZOOM_PATH, true));
        assert!(!keeps_keys("lens.barrel.gain", true));
        assert!(ANIMATED_FIELDS.iter().all(|p| RIG_FIELDS.iter().any(|f| f.path == *p && f.kind == b'f')));
    }

    #[test]
    fn a_rig_override_outlives_a_lens_change() {
        // An f-number written into the rig overrides on one lens is the f-number of the next lens too: a sync of a keyed f-number after a Lens change would key that override, not the new lens's own.
        let mut doc = dgauss();
        doc.overrides = merge_overrides(&doc.rig_text(), "", &patch_of(FNUMBER_PATH, "16")).unwrap();
        let other = RigDoc { rig: doc.rig.replace("dgauss.50mm.json", "biogon-1951.21mm.json"), overrides: doc.overrides.clone(), ..Default::default() };
        assert_eq!(values_of(&other.rig_text(), &other.overrides, &[FNUMBER_PATH]).unwrap(), vec!["16"]);
        assert_ne!(values_of(&other.rig_text(), "", &[FNUMBER_PATH]).unwrap(), vec!["16"]);
        assert_eq!(values_of(&doc.rig_text(), &doc.overrides, &[FNUMBER_PATH]).unwrap(), vec!["16"]);
    }

    #[test]
    fn contamination_splits_by_element() {
        assert_eq!(contamination_part("contamination.gain"), 0);
        assert_eq!(contamination_part("contamination.front.dust.level"), 1);
        assert_eq!(contamination_part("contamination.rear.haze.index"), 2);
        assert_eq!(contamination_part("contamination.pane.distanceMm"), 3);
        assert_eq!(contamination_part("contamination.inner.surface"), 4);
        let counts: Vec<usize> = (0..CONTAMINATION_PARTS.len())
            .map(|p| RIG_FIELDS.iter().filter(|f| RIG_SECTIONS[f.section].tab == "Contamination" && contamination_part(f.path) == p).count())
            .collect();
        assert_eq!(counts.iter().sum::<usize>(), 99);
        assert!(counts.iter().all(|&n| n > 0), "{counts:?}");
    }

    #[test]
    fn controls_that_do_not_apply_are_grayed_out() {
        let off = |rules: Vec<(Pk, bool)>| rules.into_iter().filter(|(_, on)| !on).map(|(k, _)| k).collect::<Vec<Pk>>();
        assert_eq!(off(enable_rules(FOCUS_RIG, true, true, SOURCES_PLATE)), vec![P_FOCUS_DISTANCE, P_FOCUS_DEPTH]);
        assert_eq!(off(enable_rules(FOCUS_DISTANCE, true, true, SOURCES_PLATE_3D)), vec![RIG_FOCUS, P_FOCUS_DEPTH]);
        assert_eq!(off(enable_rules(FOCUS_DEPTH, false, true, SOURCES_PLATE)), vec![RIG_FOCUS, P_FOCUS_DISTANCE, P_FLARE_TINT_COLOR]);
        assert_eq!(off(enable_rules(FOCUS_DEPTH, true, false, SOURCES_MANUAL)).len(), 8);
        assert_eq!(
            off(enable_rules(FOCUS_RIG, true, true, SOURCES_3D)),
            vec![P_FOCUS_DISTANCE, P_FOCUS_DEPTH, P_THRESHOLD, P_SOURCE_GAIN, P_TRACK]
        );
        assert!(RIG_FIELDS.iter().any(|f| f.name == RIG_FOCUS.0));
    }

    #[test]
    fn a_row_switched_on_writes_what_switch_row_writes() {
        let mut doc = dgauss();
        switch_row(&mut doc, "noise", true);
        assert!(doc.overrides.contains(r#""noise":{"enabled":true}"#), "{}", doc.overrides);
        switch_row(&mut doc, "edgeScatter", true);
        assert!(doc.overrides.contains(r#""edgeFinish":"inked""#) && row_on(&doc, "edgeScatter"), "{}", doc.overrides);
        switch_row(&mut doc, "contamination", true);
        assert!(row_on(&doc, "contamination"), "{}", doc.overrides);
        let values = values_of(&doc.rig_text(), &doc.overrides, &["contamination.front.dust.enabled", "contamination.front.dust.level"]).unwrap();
        assert_eq!(values, vec!["true", "600"]);
        switch_row(&mut doc, "contamination", false);
        assert!(doc.overrides.contains(r#""contamination":{"enabled":false"#) && !row_on(&doc, "contamination"), "{}", doc.overrides);
        switch_row(&mut doc, "depthOfField", true);
        let values = values_of(&doc.rig_text(), &doc.overrides, &["depthOfField.enabled", "depthOfField.fill", "depthOfField.compensateVignetting"]).unwrap();
        assert_eq!(values, vec!["true", "true", "true"]);
        switch_row(&mut doc, "noise", false);
        assert!(!row_on(&doc, "noise"));
    }

    fn mechanism(doc: &RigDoc) -> String {
        values_of(&doc.rig_text(), &doc.overrides, &[MECHANISM_PATH]).unwrap().remove(0)
    }

    fn own_mechanism(doc: &RigDoc) -> String {
        values_of("", &doc.overrides, &[MECHANISM_PATH]).unwrap().remove(0)
    }

    // A rig state saved before 0.1.2: no Mechanism state, its rows converted, and an override of the user's.
    fn saved(overrides: &str) -> RigDoc {
        RigDoc { overrides: overrides.to_string(), rows: ROWS_VERSION, ..dgauss() }
    }

    // A new instance's Mechanism follows the lens file, which has it on, and a sync later changes nothing.
    #[test]
    fn a_new_instance_lets_the_mechanism_follow_the_lens() {
        let mut doc = dgauss();
        first_look(&mut doc);
        assert_eq!(doc.mechanism, MECHANISM_FOLLOWS);
        assert_eq!(mechanism(&doc), "true");
        let before = doc.clone();
        assert!(!keep_mechanism(&mut doc));
        assert_eq!(doc, before);
    }

    // A project saved before 0.1.2 renders with Mechanism off through a rig override, keeps the user's overrides, and stays so when it is set again.
    #[test]
    fn a_saved_project_keeps_the_mechanism_off() {
        let mut doc = saved(r#"{"iris":{"fNumber":4}}"#);
        assert_eq!(mechanism(&doc), "true");
        assert!(keep_mechanism(&mut doc));
        assert_eq!(doc.mechanism, MECHANISM_KEPT_OFF);
        assert_eq!(mechanism(&doc), "false");
        assert_eq!(values_of(&doc.rig_text(), &doc.overrides, &[FNUMBER_PATH]).unwrap(), vec!["4"]);
        let kept = doc.clone();
        assert!(!keep_mechanism(&mut doc));
        assert_eq!(doc, kept);
    }

    // A saved project that switched Mechanism on, or whose rig file has it off, follows the rig file with no override written.
    #[test]
    fn a_saved_project_with_the_mechanism_on_or_a_rig_without_it_follows_it() {
        let mut on = saved(r#"{"iris":{"mechanism":{"enabled":true}}}"#);
        assert!(keep_mechanism(&mut on));
        assert_eq!((on.mechanism, mechanism(&on).as_str()), (MECHANISM_FOLLOWS, "true"));
        assert_eq!(on.overrides, r#"{"iris":{"mechanism":{"enabled":true}}}"#);
        let dir = std::env::temp_dir().join(format!("lensed-ae-mechanism-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut rig: serde_json::Value = serde_json::from_str(&dgauss().rig_text()).unwrap();
        rig["iris"].as_object_mut().unwrap().remove("mechanism");
        let path = dir.join("app_rig.json");
        std::fs::write(&path, rig.to_string()).unwrap();
        let mut without = RigDoc { rig: path.to_string_lossy().replace('\\', "/"), rows: ROWS_VERSION, ..Default::default() };
        assert!(keep_mechanism(&mut without));
        assert_eq!((without.mechanism, mechanism(&without).as_str(), without.overrides.as_str()), (MECHANISM_FOLLOWS, "false", ""));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A saved project whose rig file does not read is decided once it reads.
    #[test]
    fn a_saved_project_whose_rig_file_is_missing_decides_later() {
        let mut doc = RigDoc { rig: format!("{}/missing-lens.json", env!("CARGO_MANIFEST_DIR")).replace('\\', "/"), ..Default::default() };
        assert!(!keep_mechanism(&mut doc));
        assert_eq!((doc.mechanism, doc.overrides.as_str()), (MECHANISM_UNSET, ""));
    }

    // Another lens chosen, Reset to lens, and Mechanism switched on by hand let it follow the lens file; the same lens changes nothing.
    #[test]
    fn a_lens_chosen_reset_or_mechanism_on_lets_the_mechanism_follow_the_lens() {
        let other = entry("summicron-1976.50mm.json").path;
        let mut doc = saved(r#"{"iris":{"fNumber":4}}"#);
        keep_mechanism(&mut doc);
        let same = doc.rig.clone();
        set_rig(&mut doc, same);
        assert_eq!((doc.mechanism, mechanism(&doc).as_str()), (MECHANISM_KEPT_OFF, "false"));
        set_rig(&mut doc, other);
        assert_eq!((doc.mechanism, mechanism(&doc).as_str(), own_mechanism(&doc).as_str()), (MECHANISM_FOLLOWS, "true", "false"));
        assert_eq!(values_of(&doc.rig_text(), &doc.overrides, &[FNUMBER_PATH]).unwrap(), vec!["4"]);

        let mut reset = saved(r#"{"iris":{"fNumber":4}}"#);
        keep_mechanism(&mut reset);
        reset_to_lens(&mut reset);
        assert_eq!((reset.mechanism, mechanism(&reset).as_str(), reset.overrides.as_str()), (MECHANISM_FOLLOWS, "true", ""));

        // Mechanism set on by hand: the override is removed before the edit, which then has nothing to write.
        let mut by_hand = saved("");
        keep_mechanism(&mut by_hand);
        follow_mechanism(&mut by_hand);
        assert_eq!((by_hand.mechanism, mechanism(&by_hand).as_str()), (MECHANISM_FOLLOWS, "true"));
        // Switched off by hand again, it is the user's override, which a lens chosen keeps.
        by_hand.overrides = merge_overrides(&by_hand.rig_text(), &by_hand.overrides, &patch_of(MECHANISM_PATH, "false")).unwrap();
        set_rig(&mut by_hand, entry("summicron-1976.50mm.json").path);
        assert_eq!(mechanism(&by_hand), "false");
    }
}
