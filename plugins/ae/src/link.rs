// The Open in Lensed button: hands the effect's frame, lens, and look to the Lensed app and takes them back, by the host link of docs/SCENE.md.
// The files, the app, the wait window, and the answer are those of lensed_ffi::link, which the OpenFX plugin uses too; this file reads the effect into its request and sets the effect from its edits.
//
// The button reads the frame at the current time (render::load_frame).
// Files go in `<project folder>/<project name>_lensed/`, or in the temp folder for a project that is not saved.

use crate::params::{check_value, enable_key, float_value, gain_key, pixel8, popup_value, set_check, set_float, set_popup};
use crate::render::{color_at, point_at};
use crate::*;
use lensed_ffi::link::{Images, Link};
use serde_json::{Value, json};

// The host name the app shows beside the node.
const HOST: &str = "After Effects";
// The host name this plugin records in meta.writtenBy of the rigs and scenes it writes (lensed_core with_written_by).
const WRITER: &str = "lensed-ae";

// The project's path with forward slashes, empty for a project that is not saved.
fn project_path() -> String {
    ae::aegp::suites::Project::new().and_then(|s| s.project_by_index(0).and_then(|h| s.project_path(h))).unwrap_or_default().replace('\\', "/")
}

// The folder of the link files and the rig files: beside the project, or in the temp folder for a project that is not saved.
fn session_dir(project: &str) -> String {
    let path = std::path::Path::new(project);
    match (path.parent(), path.file_stem()) {
        (Some(parent), Some(stem)) if !project.is_empty() && !parent.as_os_str().is_empty() => {
            parent.join(format!("{}_lensed", stem.to_string_lossy())).to_string_lossy().replace('\\', "/")
        }
        _ => std::env::temp_dir().join("lensed_ae").to_string_lossy().replace('\\', "/"),
    }
}

// The rows of the Layers group, in its order: a layer has a switch and a gain, a view row that is not a layer a switch alone.
fn layer_rows(params: &ae::Parameters<Pk>) -> Vec<Value> {
    let g = globals();
    let mut seen = HashSet::new();
    g.layers
        .iter()
        .chain(g.view_rows.iter())
        .filter(|name| seen.insert(*name))
        .map(|name| json!({ "name": name, "on": check_value(params, enable_key(name)), "gain": g.layers.contains(name).then(|| float_value(params, gain_key(name))) }))
        .collect()
}

// What the engine slot holds of the frame: the rig inputs as they were sent, the plate, and the depth plate, empty without a depth layer.
struct Rendered {
    rig_text: String,
    overrides: String,
    patch: String,
    view_rows: String,
    plate: Vec<f32>,
    size: (usize, usize),
    frame: i64,
    scale: (f64, f64),
    colorspace: i32,
    depth_rgba: Vec<f32>,
    depth_mm: Vec<f32>,
    depth_size: (usize, usize),
}

fn rendered(id: u64, doc: &RigDoc) -> Rendered {
    let arc = slot(id);
    let s = arc.lock().unwrap();
    let has_render = !s.rig_text.is_empty();
    let or_null = |t: &str| if t.is_empty() { "null".to_string() } else { t.to_string() };
    Rendered {
        rig_text: if has_render { s.rig_text.clone() } else { doc.rig_text() },
        overrides: if has_render { or_null(&s.overrides) } else { or_null(&doc.overrides) },
        patch: if has_render { or_null(&s.patch) } else { "null".to_string() },
        view_rows: if has_render { or_null(&s.view_rows) } else { "null".to_string() },
        plate: if s.plate.len() == s.plate_size.0 * s.plate_size.1 * 3 { s.plate.clone() } else { Vec::new() },
        size: s.plate_size,
        frame: s.plate_frame,
        scale: s.plate_scale,
        colorspace: s.plate_colorspace,
        depth_rgba: if s.depth_set { s.depth_rgba.clone() } else { Vec::new() },
        depth_mm: if s.depth_set { s.depth_mm.clone() } else { Vec::new() },
        depth_size: if s.depth_set { s.depth_size } else { (0, 0) },
    }
}

// The scale of the plate the engine slot holds over the layer, 1 without a plate.
fn plate_scale(r: &Rendered) -> (f64, f64) {
    if r.plate.is_empty() { (1.0, 1.0) } else { r.scale }
}

// The request of the link (docs/PLUGINS.md, Host link): the rig inputs of the frame and the parameter values the engine takes apart from the rig.
fn request(id: u64, doc: &RigDoc, params: &ae::Parameters<Pk>, in_data: &InData, r: &Rendered) -> Value {
    let project = project_path();
    let folder = session_dir(&project);
    // The manual source in the plate's pixels, x from the left and y from the bottom; without a plate the layer's own size stands in.
    let scale = plate_scale(r);
    let (w, h) = if r.plate.is_empty() { (in_data.width().max(1) as f64, in_data.height().max(1) as f64) } else { (r.size.0 as f64, r.size.1 as f64) };
    let (x, y) = point_at(params, P_LIGHT_POSITION);
    json!({
        "host": HOST,
        "writer": WRITER,
        "effect": format!("lensed_{:08x}", id & 0xffff_ffff),
        "folder": folder,
        "rigFolder": folder,
        "script": project,
        "frame": r.frame,
        "rig": r.rig_text,
        "overrides": r.overrides,
        "patch": r.patch,
        "viewRows": r.view_rows,
        "sources": popup_value(params, P_SOURCES),
        "exposure": float_value(params, P_EXPOSURE),
        "threshold": float_value(params, P_THRESHOLD),
        "sourceGain": float_value(params, P_SOURCE_GAIN),
        "track": check_value(params, P_TRACK),
        "flareTint": check_value(params, P_FLARE_TINT),
        "flareTintColor": color_at(params, P_FLARE_TINT_COLOR),
        "ghostScale": float_value(params, P_GHOST_SCALE),
        "manual": {
            "on": check_value(params, P_LIGHT),
            "x": x * scale.0,
            "y": h - y * scale.1,
            "sizePx": float_value(params, P_LIGHT_SIZE) * scale.0,
            "brightness": float_value(params, P_LIGHT_BRIGHTNESS),
            "width": w,
            "height": h,
        },
        "manualEmitter": MANUAL_EMITTER,
        "pixelAspect": crate::render::ratio(in_data.pixel_aspect_ratio()),
        "sceneLights": std::fs::read_to_string(&doc.scene_lights).unwrap_or_default(),
        "colorspace": r.colorspace,
        "rows": layer_rows(params),
    })
}

// Sets the effect from the edits of an accepted answer (docs/PLUGINS.md, Host link).
fn apply_edits(edits: &[(String, Value)], doc: &mut RigDoc, params: &mut ae::Parameters<Pk>, r: &Rendered) {
    let g = globals();
    if let Some((_, path)) = edits.iter().find(|(name, _)| name == "rigFile") {
        doc.rig = path.as_str().unwrap_or_default().to_string();
        // The app's rig was the rig file with the overrides and the section switches in it, so the new rig file holds them, and its Mechanism is followed.
        doc.overrides.clear();
        doc.mechanism = params::MECHANISM_FOLLOWS;
    }
    let rows_back = rows_on(&doc.rig_text(), &doc.overrides);
    let scale = plate_scale(r);
    for (name, value) in edits {
        let number = value.as_f64();
        let on = value.as_bool();
        match (name.as_str(), number, on) {
            ("exposure", Some(v), _) => set_float(params, P_EXPOSURE, v),
            ("threshold", Some(v), _) => set_float(params, P_THRESHOLD, v),
            ("sourceGain", Some(v), _) => set_float(params, P_SOURCE_GAIN, v),
            ("ghostScale", Some(v), _) => set_float(params, P_GHOST_SCALE, v),
            ("flareTint", _, Some(b)) => set_check(params, P_FLARE_TINT, b),
            ("flareTintColor", ..) => {
                let c = |i: usize| value.get(i).and_then(Value::as_f64).unwrap_or(1.0);
                if let Ok(mut p) = params.get_mut(P_FLARE_TINT_COLOR)
                    && let Ok(mut color) = p.as_color_mut()
                {
                    color.set_value(pixel8([c(0), c(1), c(2)]));
                }
            }
            ("cameraFit", ..) => {
                if let Some(i) = CAMERA_FIT_VALUES.iter().position(|v| value == v) {
                    set_popup(params, P_CAMERA_FIT, i as i32);
                }
            }
            ("focusDistanceMm", Some(v), _) if popup_value(params, P_FOCUS_FROM) != FOCUS_RIG => {
                set_popup(params, P_FOCUS_FROM, FOCUS_DISTANCE);
                set_float(params, P_FOCUS_DISTANCE, v.clamp(1e-6, FOCUS_INFINITY_MM));
            }
            // An f-number or zoom changed in the app goes to its parameter when it has keyframes, as a keyframe at the current time; without keyframes the new rig file holds it.
            ("fNumber" | "zoomPosition", Some(v), _) => {
                let path = if name == "fNumber" { params::FNUMBER_PATH } else { params::ZOOM_PATH };
                if let Some(f) = RIG_FIELDS.iter().find(|f| f.path == path).filter(|f| params::keyed(params, Pk(f.name))) {
                    set_float(params, Pk(f.name), (v * f.factor).clamp(f.min[0], f.max[0]));
                }
            }
            ("sceneUnitToMm", Some(v), _) if float_value(params, P_SCENE_UNIT) > 0.0 => set_float(params, P_SCENE_UNIT, v),
            ("plateSqueeze", ..) => set_popup(params, P_PLATE_SQUEEZE, if value == "squeezed" { 2 } else { 1 }),
            ("track.enabled", _, Some(b)) => set_check(params, P_TRACK, b),
            ("manual.on", _, Some(b)) => set_check(params, P_LIGHT, b),
            // The manual source back from the plate's pixels to the layer's.
            ("manual.position", ..) => {
                let c = |i: usize| value.get(i).and_then(Value::as_f64).unwrap_or(0.0);
                if let Ok(mut p) = params.get_mut(P_LIGHT_POSITION) {
                    if let Ok(mut point) = p.as_point_mut() {
                        point.set_value(((c(0) / scale.0) as f32, ((c(2) - c(1)) / scale.1) as f32));
                    }
                    p.set_value_changed();
                }
            }
            ("manual.brightness", Some(v), _) => set_float(params, P_LIGHT_BRIGHTNESS, v),
            ("manual.sizePx", Some(v), _) => set_float(params, P_LIGHT_SIZE, v / scale.0),
            _ => {}
        }
        if let Some(f) = name.strip_prefix("flicker.").and_then(|field| FLICKER_PARAMS.iter().find(|f| f.field == field)) {
            match (f.kind, number, on) {
                (b'b', _, Some(b)) => set_check(params, Pk(f.name), b),
                (b'l', Some(hz), _) => {
                    if let Some(i) = FLICKER_LINE_HZ.iter().position(|&h| h == hz.round() as i64) {
                        set_popup(params, Pk(f.name), i as i32);
                    }
                }
                (b'i', Some(x), _) => set_float(params, Pk(f.name), x.round()),
                (b'b', ..) => {}
                (_, Some(x), _) => set_float(params, Pk(f.name), x),
                _ => {}
            }
        }
        if let Some(t) = name.strip_prefix("track.").and_then(|field| TRACK_PARAMS.iter().find(|t| t.field == field)) {
            match (t.kind, number, on) {
                (b'b', _, Some(b)) => set_check(params, Pk(t.name), b),
                (b'i', Some(x), _) => set_float(params, Pk(t.name), x.round()),
                (b'b', ..) => {}
                (_, Some(x), _) => set_float(params, Pk(t.name), x),
                _ => {}
            }
        }
        let Some((row, part)) = name.strip_prefix("row.").and_then(|n| n.rsplit_once('.')) else { continue };
        let is_layer = g.layers.iter().any(|l| l == row);
        let is_view = g.view_rows.iter().any(|l| l == row);
        match (part, number, on) {
            ("on", _, Some(b)) if is_layer || is_view => {
                // A view row's switch is its effect's switch in the rig, so it follows the rig that came back; the plate and a layer with no view row follow the row.
                let shown = match (row_index(row).filter(|_| is_view), &rows_back) {
                    (Some(k), Some(on)) => on[k],
                    _ => b,
                };
                set_check(params, enable_key(row), shown);
            }
            ("gain", Some(v), _) if is_layer => set_float(params, gain_key(row), v),
            _ => {}
        }
    }
}

// Hands the effect's frame and look to the app, waits for its answer, and applies an accepted one; an error is a sentence for the user.
pub fn open_in_app(id: u64, doc: &mut RigDoc, params: &mut ae::Parameters<Pk>, in_data: InData) -> Result<(), String> {
    match crate::render::load_frame(id, doc, in_data, params) {
        Ok(()) => {}
        Err(Failure::Cancel) => return Ok(()),
        Err(Failure::Skip(message) | Failure::Error(message)) => return Err(format!("the frame could not be sent to the app: {message}.")),
    }
    let r = rendered(id, doc);
    let images = Images { plate: &r.plate, plate_size: r.size, depth_rgba: &r.depth_rgba, depth_mm: &r.depth_mm, depth_size: r.depth_size };
    let mut link = Link::open(&request(id, doc, params, &in_data, &r), &images)?;
    debug_log(|| format!("link: wrote {}, plate {} by {}, depth {} by {}", link.path, r.size.0, r.size.1, r.depth_size.0, r.depth_size.1));
    let owner = ae::aegp::suites::Utility::new().and_then(|u| u.main_hwnd()).unwrap_or(std::ptr::null_mut());
    let ended = link.wait(owner as _);
    debug_log(|| format!("link: wait ended, {}", ended.words()));
    if !link.accepted() {
        return Ok(());
    }
    apply_edits(&link.edits()?, doc, params, &r);
    params::sync(params, doc);
    Ok(())
}
