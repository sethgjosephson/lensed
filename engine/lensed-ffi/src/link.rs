//! The host link of docs/SCENE.md for the plugins with an Open in Lensed button (plugins/ae, plugins/ofx): hands a frame, its lens, and its look to the Lensed app and takes them back.
//! The Nuke node's side of the same link is plugins/nuke/lensed_link.py, which this module follows field by field.
//!
//! `Link::open` writes the plate to an EXR, each depth layer to another, and a link file, `<name>.lensedlink.json`, beside them: a scene document with the rig the host renders with, the plate, the depth layers, the layer switches and gains, and a link block.
//! It starts the app on the link file (`--link <path>`), or opens a running server in a browser when no app is found, and `Link::wait` waits in a small window.
//! The app's Accept or Cancel writes `<name>.lensedreturn.json` beside the link file; `Link::edits` lists what an accepted scene sets, by name, for the host to apply to its own parameters.
//! Each press names its files by the effect and the time, and removes those of the effect's earlier presses; a rig file an answer brought stays, named by its content.
//! The app is found from the environment variable LENSED_APP (the executable), then its install folders, then its Start menu shortcut; LENSED_URL names a running server (default http://127.0.0.1:8190), used when none is found.

// Only Windows opens the app, so most of the module is unused elsewhere.
#![cfg_attr(not(windows), allow(dead_code))]

use serde_json::{json, Map, Value};
use std::ffi::c_void;

const LINK_SUFFIX: &str = ".lensedlink.json";
const RETURN_SUFFIX: &str = ".lensedreturn.json";
const PLATE_SUFFIX: &str = ".plate.exr";
// The suffix of each depth layer's file, nearest first.
const DEPTH_SUFFIXES: [&str; 3] = [".depth.exr", ".depth2.exr", ".depth3.exr"];
#[cfg(windows)]
const DEFAULT_URL: &str = "http://127.0.0.1:8190";
// The node name the app shows, and the start of the link files' names.
const NODE: &str = "lensed";

// The scene's colorspace id of each LENSED_COLORSPACE_ value.
const COLORSPACE_IDS: [&str; 3] = ["rec709", "acescg", "aces2065-1"];
// The label, the link's sources value, and the rig's sources.mode of each Sources choice, as the Nuke node sends them.
const SOURCES_LABELS: [&str; 4] = ["Plate", "3D", "Manual", "Plate + 3D"];
const LINK_SOURCES: [&str; 4] = ["plate", "3d", "manual", "plate3d"];
const SOURCE_MODES: [&str; 4] = ["luminance", "usd", "luminance", "luminance"];

/// The images of a hand-off, rows top first; an empty slice is an image the host does not have.
#[derive(Default)]
pub struct Images<'a> {
    /// The plate, three floats per pixel.
    pub plate: &'a [f32],
    pub plate_size: (usize, usize),
    /// The depth layers, nearest first and one after another: premultiplied RGBA, and the depth in mm.
    pub depth_rgba: &'a [f32],
    pub depth_mm: &'a [f32],
    pub depth_size: (usize, usize),
}

/// A shot handed to the app, from its link file to the app's answer.
pub struct Link {
    /// The link file.
    pub path: String,
    return_path: String,
    // The folder of the rig files, and the effect's part of the files' names.
    rig_folder: String,
    effect: String,
    writer: String,
    sent: Value,
    answer: Option<Value>,
    #[cfg(windows)]
    started: windows::Started,
}

/// What ended the wait for the app's answer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wait {
    Answered,
    AppClosed,
    Stopped,
}

impl Wait {
    pub fn words(self) -> &'static str {
        match self {
            Wait::Answered => "answered",
            Wait::AppClosed => "the app closed",
            Wait::Stopped => "stopped",
        }
    }
}

fn text_at<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

fn number_at(v: &Value, path: &str) -> Option<f64> {
    v.pointer(path).and_then(Value::as_f64)
}

fn bool_at(v: &Value, path: &str) -> Option<bool> {
    v.pointer(path).and_then(Value::as_bool)
}

// A gain as the app's layer rows hold it, in stops.
fn stops(gain: f64) -> f64 {
    if gain > 0.0 {
        (gain.log2() * 1e6).round() / 1e6
    } else {
        -20.0
    }
}

// Sets the member at a path of an object, making the objects on the way.
fn set_at(root: &mut Value, path: &[&str], value: Value) {
    let mut node = root;
    for part in &path[..path.len() - 1] {
        if !node.get(*part).is_some_and(Value::is_object) {
            node[*part] = Value::Object(Map::new());
        }
        node = &mut node[*part];
    }
    node[path[path.len() - 1]] = value;
}

// The layer rows of a request, {name, on, gain}: a layer has a switch and a gain, a view row that is not a layer a switch alone (a null gain).
fn layer_rows(request: &Value) -> Map<String, Value> {
    let mut rows = Map::new();
    for row in request.get("rows").and_then(Value::as_array).into_iter().flatten() {
        let on = bool_at(row, "/on").unwrap_or(true);
        let shown = match number_at(row, "/gain") {
            Some(gain) => json!({ "visible": on && gain > 0.0, "solo": false, "gain": stops(gain) }),
            None => json!({ "visible": on, "solo": false, "gain": 0.0 }),
        };
        rows.insert(text_at(row, "name").to_string(), shown);
    }
    rows
}

// The scene document the app opens: the rig the host renders with and the parameter values the engine takes apart from the rig, the plate, the depth layers, and the layer switches and gains.
fn build_scene(request: &Value, plate: Option<&str>, depth: &[String]) -> Result<Value, String> {
    let or_null = |key: &str| match text_at(request, key) {
        "" => "null".to_string(),
        t => t.to_string(),
    };
    let merged = lensed_session::session::merged_rig(text_at(request, "rig"), &or_null("overrides"), &or_null("patch"), &or_null("viewRows"))?;
    let mut rig: Value = serde_json::from_str(&merged).map_err(|e| format!("the rig does not read ({e})."))?;
    let number = |path: &str, default: f64| number_at(request, path).unwrap_or(default);
    let choice = number("/sources", 0.0).clamp(0.0, 3.0) as usize;
    let exposure = number("/exposure", 0.0);
    set_at(&mut rig, &["sources", "mode"], json!(SOURCE_MODES[choice]));
    set_at(&mut rig, &["sources", "threshold"], json!(number("/threshold", 1.0)));
    set_at(&mut rig, &["sources", "gain"], json!(number("/sourceGain", 1.0).max(0.0)));
    set_at(&mut rig, &["sources", "track", "enabled"], json!(bool_at(request, "/track").unwrap_or(false)));
    set_at(&mut rig, &["render", "exposure"], json!(exposure));
    let tint = |i: usize| number(&format!("/flareTintColor/{i}"), 1.0).max(0.0);
    set_at(&mut rig, &["render", "flareTint"], json!({ "enabled": bool_at(request, "/flareTint").unwrap_or(false), "color": [tint(0), tint(1), tint(2)] }));
    let ghost_scale = number("/ghostScale", 0.0);
    if ghost_scale > 0.0 {
        set_at(&mut rig, &["render", "ghostScale"], json!(ghost_scale.clamp(1.0 / 16.0, 1.0)));
    }
    // The manual source in the plate's pixels, x from the left and y from the bottom, as the link counts them.
    let light_on = bool_at(request, "/manual/on").unwrap_or(false);
    let manual_px = json!({
        "on": light_on,
        "x": number("/manual/x", 0.0),
        "y": number("/manual/y", 0.0),
        "sizePx": number("/manual/sizePx", 0.5).max(0.5),
        "brightness": number("/manual/brightness", 0.0),
        "width": number("/manual/width", 1.0),
        "height": number("/manual/height", 1.0),
    });
    let mut link = json!({
        "host": text_at(request, "host"),
        "node": NODE,
        "script": text_at(request, "script"),
        "frame": request.get("frame").cloned().unwrap_or(Value::Null),
        "version": 1,
        "manualPx": manual_px,
        "sources": LINK_SOURCES[choice],
        "lookOn": true,
        "pixelAspect": number("/pixelAspect", 1.0),
    });
    // A Sources choice that reads the 3D scene (3D, Plate + 3D) sends the scene's camera and lights.
    if choice == 1 || choice == 3 {
        match serde_json::from_str::<Value>(text_at(request, "sceneLights")) {
            Ok(l) if l.get("camera").is_some() => link["sceneLights"] = l,
            _ => return Err(format!("Sources is {}; set Scene lights with a camera first.", SOURCES_LABELS[choice])),
        }
    }
    let colorspace = COLORSPACE_IDS[number("/colorspace", 0.0).clamp(0.0, 2.0) as usize];
    // The app's manual emitter is the scene schema's default one, switched as Add manual source is; the link's manualPx places it.
    let mut manual: Value = serde_json::from_str(text_at(request, "manualEmitter")).map_err(|e| format!("the default manual source does not read ({e})."))?;
    manual["on"] = json!(light_on);
    Ok(json!({
        "kind": "scene",
        "name": NODE,
        "rig": rig,
        "inputs": scene_inputs(plate, depth, colorspace),
        "emitters": { "mode": "manual", "manual": [manual], "track": null, "plate": choice == 0 || choice == 3, "enabled": true },
        "frame": null,
        "view": { "exposure": exposure, "layers": { "rows": layer_rows(request) } },
        "link": link,
    }))
}

// The scene's inputs (docs/SCENE.md): the plate, and the depth layers with their depth in mm, or null without either.
fn scene_inputs(plate: Option<&str>, depth: &[String], colorspace: &str) -> Value {
    let mut inputs = Map::new();
    if let Some(p) = plate {
        inputs.insert("plate".to_string(), json!({ "path": p, "colorspace": colorspace }));
    }
    if !depth.is_empty() {
        let layers: Vec<Value> = depth.iter().map(|p| json!({ "path": p, "depthChannel": "depth.Z" })).collect();
        inputs.insert(
            "depth".to_string(),
            json!({ "layers": layers, "depthUnit": "mm", "depthFrom": "custom", "depthInverse": false, "colorspace": colorspace }),
        );
    }
    if inputs.is_empty() {
        Value::Null
    } else {
        Value::Object(inputs)
    }
}

// Writes a depth layer as the engine takes it, rows top first: the premultiplied RGBA, and the depth in mm in depth.Z, as a 32 bit float EXR.
fn write_depth(path: &str, rgba: &[f32], mm: &[f32], w: usize, h: usize) -> bool {
    use exr::prelude::{AnyChannel, AnyChannels, FlatSamples, Image, SmallVec, WritableImage};
    if w == 0 || h == 0 || mm.len() != w * h || rgba.len() != w * h * 4 {
        return false;
    }
    let mut list: SmallVec<[AnyChannel<FlatSamples>; 4]> = SmallVec::new();
    for (c, name) in ["R", "G", "B", "A"].into_iter().enumerate() {
        list.push(AnyChannel::new(name, FlatSamples::F32(rgba.iter().skip(c).step_by(4).copied().collect())));
    }
    list.push(AnyChannel::new("depth.Z", FlatSamples::F32(mm.to_vec())));
    Image::from_channels((w, h), AnyChannels::sort(list)).write().to_file(path).is_ok()
}

// Writes the plate, rows top first and three floats per pixel, as a 32 bit float EXR.
fn write_plate(path: &str, plate: &[f32], w: usize, h: usize) -> bool {
    if w == 0 || h == 0 || plate.len() != w * h * 3 {
        return false;
    }
    exr::prelude::write_rgb_file(path, w, h, |x, y| {
        let i = (y * w + x) * 3;
        (plate[i], plate[i + 1], plate[i + 2])
    })
    .is_ok()
}

// A rig written as a rig file named by its content in `folder`, so a new rig is a new path.
fn write_rig_file(folder: &str, effect: &str, writer: &str, rig: &Value) -> Result<String, String> {
    std::fs::create_dir_all(folder).map_err(|e| format!("the folder {folder} could not be made ({e})."))?;
    let text = serde_json::to_string_pretty(&lensed_core::with_written_by(rig, writer)).map_err(|e| e.to_string())?;
    // FNV-1a over the text, which only has to tell one rig of this effect from another.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.bytes() {
        hash = (hash ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3);
    }
    let path = format!("{folder}/{effect}.{:010x}.rig.json", hash & 0xff_ffff_ffff);
    if !std::path::Path::new(&path).is_file() {
        std::fs::write(&path, text).map_err(|e| format!("the rig file {path} could not be written ({e})."))?;
    }
    Ok(path)
}

// A number of the rig the app sent back, when it differs from the one it was sent.
fn edited_number(sent: &Value, rig: &Value, path: &str) -> Option<f64> {
    let v = number_at(rig, path)?;
    let same = number_at(sent, path).is_some_and(|s| (v - s).abs() <= 1e-9 * s.abs().max(v.abs()));
    (!same).then_some(v)
}

// The leaves of an object by their dotted paths under `prefix`.
fn push_leaves(out: &mut Vec<(String, Value)>, prefix: &str, v: &Value) {
    match v {
        Value::Object(m) => m.iter().for_each(|(k, x)| push_leaves(out, &format!("{prefix}.{k}"), x)),
        _ => out.push((prefix.to_string(), v.clone())),
    }
}

// What an accepted scene sets on the host, in order, each a name and its value: the look, the sources, the manual source, and the layers.
// The rig file and the ghost resolution are set only when they were edited in the app; the Sources choice stays the host's, since the app shows what the host reads and does not change it.
// `rig_file` writes the edited rig and returns its path.
fn edits_of(scene: &Value, sent: &Value, rig_file: impl FnOnce(&Value) -> Result<String, String>) -> Result<Vec<(String, Value)>, String> {
    let mut out: Vec<(String, Value)> = Vec::new();
    let empty = Value::Null;
    let rig = scene.get("rig").filter(|v| v.is_object());
    if let Some(rig) = rig.filter(|_| bool_at(scene, "/link/lensEdited").unwrap_or(true)) {
        out.push(("rigFile".into(), json!(rig_file(rig)?)));
    }
    let rig = rig.unwrap_or(&empty);
    let sent_rig = sent.get("rig").unwrap_or(&empty);
    let ghost_edited = bool_at(scene, "/link/ghostScaleEdited").unwrap_or(true);
    let color = rig
        .pointer("/render/flareTint/color")
        .and_then(Value::as_array)
        .filter(|c| c.len() == 3)
        .map(|c| c.iter().map(|v| v.as_f64().unwrap_or(1.0)).collect::<Vec<f64>>());
    // The focus, an animated f-number or zoom, the plate's squeeze, and the scene unit of a parameter replace the rig's at every render, so an edit of one in the app is listed for the parameter.
    let list = [
        ("exposure", number_at(scene, "/view/exposure").or_else(|| number_at(rig, "/render/exposure")).map(|v| json!(v))),
        ("threshold", number_at(rig, "/sources/threshold").map(|v| json!(v))),
        ("sourceGain", number_at(rig, "/sources/gain").map(|v| json!(v))),
        ("ghostScale", number_at(rig, "/render/ghostScale").filter(|v| *v > 0.0 && ghost_edited).map(|v| json!(v))),
        ("flareTint", bool_at(rig, "/render/flareTint/enabled").map(|v| json!(v))),
        ("flareTintColor", color.map(|v| json!(v))),
        ("cameraFit", rig.pointer("/camera/fit").filter(|v| v.is_string()).cloned()),
        ("focusDistanceMm", edited_number(sent_rig, rig, "/sensor/focusDistanceMm").map(|v| json!(v))),
        ("fNumber", edited_number(sent_rig, rig, "/iris/fNumber").map(|v| json!(v))),
        ("zoomPosition", edited_number(sent_rig, rig, "/lens/zoom/position").map(|v| json!(v))),
        ("sceneUnitToMm", edited_number(sent_rig, rig, "/camera/sceneUnitToMm").filter(|v| *v > 0.0).map(|v| json!(v))),
        ("plateSqueeze", rig.pointer("/sources/plateSqueeze").filter(|v| v.is_string() && sent_rig.pointer("/sources/plateSqueeze") != Some(v)).cloned()),
    ];
    out.extend(list.into_iter().filter_map(|(name, v)| v.map(|v| (name.to_string(), v))));
    for (prefix, pointer) in [("flicker", "/flicker"), ("track", "/sources/track")] {
        if let Some(v) = rig.pointer(pointer).filter(|v| v.is_object()) {
            push_leaves(&mut out, prefix, v);
        }
    }
    // The manual source in the plate's pixels as it was sent; its position carries the plate's height, for a host whose y runs down.
    if let Some(mp) = scene.pointer("/link/manualPx").filter(|v| v.is_object()) {
        if let Some(on) = bool_at(mp, "/on") {
            out.push(("manual.on".into(), json!(on)));
        }
        if let (Some(x), Some(y), Some(height)) = (number_at(mp, "/x"), number_at(mp, "/y"), number_at(mp, "/height")) {
            out.push(("manual.position".into(), json!([x, y, height])));
        }
        for name in ["brightness", "sizePx"] {
            if let Some(v) = number_at(mp, &format!("/{name}")).filter(|v| *v > 0.0) {
                out.push((format!("manual.{name}"), json!(v)));
            }
        }
    }
    // The layer rows: a soloed row shows alone, and a gain the app changed comes back from stops, six significant digits keeping 2^log2(100) at 100.
    if let Some(rows) = scene.pointer("/view/layers/rows").and_then(Value::as_object) {
        let solo = |row: &Value| bool_at(row, "/solo").unwrap_or(false);
        let any_solo = rows.values().any(solo);
        for (name, row) in rows {
            out.push((format!("row.{name}.on"), json!(bool_at(row, "/visible").unwrap_or(true) && (!any_solo || solo(row)))));
            let stops = number_at(row, "/gain").unwrap_or(0.0);
            let was = sent.pointer("/view/layers/rows").and_then(|r| r.get(name)).and_then(|r| number_at(r, "/gain"));
            if was.is_some_and(|w| (w - stops).abs() <= 1e-9) {
                continue;
            }
            let gain = 2f64.powf(stops);
            let digits = 5 - gain.abs().log10().floor() as i32;
            let rounded = if gain > 0.0 && digits.abs() < 300 { (gain * 10f64.powi(digits)).round() / 10f64.powi(digits) } else { gain };
            out.push((format!("row.{name}.gain"), json!(rounded)));
        }
    }
    Ok(out)
}

// The app's executable or Start menu shortcut, or None.
#[cfg(windows)]
fn find_app() -> Option<String> {
    let exists = |p: &str| std::path::Path::new(p).is_file();
    if let Some(p) = std::env::var("LENSED_APP").ok().filter(|p| exists(p)) {
        return Some(p);
    }
    let mut candidates = Vec::new();
    for var in ["LOCALAPPDATA", "ProgramFiles"] {
        if let Ok(base) = std::env::var(var) {
            candidates.push(format!("{base}\\lensed\\lensed.exe"));
            candidates.push(format!("{base}\\Programs\\lensed\\lensed.exe"));
        }
    }
    for var in ["APPDATA", "ProgramData"] {
        if let Ok(base) = std::env::var(var) {
            candidates.push(format!("{base}\\Microsoft\\Windows\\Start Menu\\Programs\\lensed.lnk"));
        }
    }
    candidates.into_iter().find(|p| exists(p))
}

// Whether a Lensed server answers at a URL of the form http://host:port.
#[cfg(windows)]
fn server_answers(url: &str) -> bool {
    use std::io::{Read, Write};
    let Some(address) = url.strip_prefix("http://") else { return false };
    let address = address.trim_end_matches('/');
    let Ok(mut addrs) = std::net::ToSocketAddrs::to_socket_addrs(address) else { return false };
    let Some(addr) = addrs.next() else { return false };
    let Ok(mut stream) = std::net::TcpStream::connect_timeout(&addr, std::time::Duration::from_secs(2)) else { return false };
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
    if stream.write_all(format!("GET /api/health HTTP/1.0\r\nHost: {address}\r\n\r\n").as_bytes()).is_err() {
        return false;
    }
    let mut head = [0u8; 16];
    matches!(stream.read(&mut head), Ok(n) if n >= 12 && &head[9..12] == b"200")
}

// A path as a URL query value.
#[cfg(windows)]
fn percent_encode(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(windows)]
mod windows {
    use super::Wait;
    use std::ffi::c_void;

    // The part of the Win32 API the link calls, declared here so the engine's workspace takes no dependency for it.
    pub type Handle = *mut c_void;
    type DialogProc = unsafe extern "system" fn(Handle, u32, usize, isize) -> isize;

    // SHELLEXECUTEINFOW.
    #[repr(C)]
    #[allow(non_snake_case)]
    struct ShellExecuteInfo {
        cbSize: u32,
        fMask: u32,
        hwnd: Handle,
        lpVerb: *const u16,
        lpFile: *const u16,
        lpParameters: *const u16,
        lpDirectory: *const u16,
        nShow: i32,
        hInstApp: Handle,
        lpIDList: *mut c_void,
        lpClass: *const u16,
        hkeyClass: Handle,
        dwHotKey: u32,
        hIcon: Handle,
        hProcess: Handle,
    }

    #[cfg(test)]
    pub const SHELL_EXECUTE_INFO_SIZE: usize = std::mem::size_of::<ShellExecuteInfo>();

    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteExW(info: *mut ShellExecuteInfo) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn CloseHandle(handle: Handle) -> i32;
        fn WaitForSingleObject(handle: Handle, milliseconds: u32) -> u32;
    }

    #[link(name = "user32")]
    extern "system" {
        fn DialogBoxIndirectParamW(instance: Handle, template: *const c_void, owner: Handle, proc: Option<DialogProc>, param: isize) -> isize;
        fn EndDialog(window: Handle, result: isize) -> i32;
        fn GetWindowLongPtrW(window: Handle, index: i32) -> isize;
        fn SetWindowLongPtrW(window: Handle, index: i32, value: isize) -> isize;
        fn SetTimer(window: Handle, id: usize, milliseconds: u32, proc: Option<unsafe extern "system" fn(Handle, u32, usize, u32)>) -> usize;
        fn KillTimer(window: Handle, id: usize) -> i32;
    }

    const WAIT_OBJECT_0: u32 = 0;
    const SEE_MASK_NOCLOSEPROCESS: u32 = 0x40;
    const SW_SHOWNORMAL: i32 = 1;
    const GWLP_USERDATA: i32 = -21;
    const IDCANCEL: i32 = 2;
    const WM_INITDIALOG: u32 = 0x0110;
    const WM_COMMAND: u32 = 0x0111;
    const WM_TIMER: u32 = 0x0113;
    const WS_POPUP: u32 = 0x8000_0000;
    const WS_CHILD: u32 = 0x4000_0000;
    const WS_VISIBLE: u32 = 0x1000_0000;
    const WS_CAPTION: u32 = 0x00c0_0000;
    const WS_SYSMENU: u32 = 0x0008_0000;
    const WS_TABSTOP: u32 = 0x0001_0000;
    const DS_SETFONT: u32 = 0x40;
    const DS_MODALFRAME: u32 = 0x80;
    const DS_CENTER: u32 = 0x0800;
    const BS_DEFPUSHBUTTON: u32 = 1;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    // A started app's process, closed when dropped; None inside for a start that gave no process.
    pub struct Started(Handle);

    impl Started {
        pub fn exited(&self) -> bool {
            !self.0.is_null() && unsafe { WaitForSingleObject(self.0, 0) } == WAIT_OBJECT_0
        }
    }

    impl Drop for Started {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { CloseHandle(self.0) };
            }
        }
    }

    // Opens a file, a shortcut, or a URL with the shell, with parameters for a program; None when the shell refuses.
    pub fn shell_open(target: &str, parameters: &str) -> Option<Started> {
        let verb = wide("open");
        let file = wide(target);
        let args = wide(parameters);
        let mut info: ShellExecuteInfo = unsafe { std::mem::zeroed() };
        info.cbSize = std::mem::size_of::<ShellExecuteInfo>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS;
        info.lpVerb = verb.as_ptr();
        info.lpFile = file.as_ptr();
        info.lpParameters = if parameters.is_empty() { std::ptr::null() } else { args.as_ptr() };
        info.nShow = SW_SHOWNORMAL;
        if unsafe { ShellExecuteExW(&mut info) } == 0 {
            return None;
        }
        Some(Started(info.hProcess))
    }

    // One wait: the check its window runs on a timer, and what ended it.
    // The window holds a pointer to it, so waits on one thread nest.
    struct Waiting<'a> {
        check: &'a mut dyn FnMut() -> Option<Wait>,
        ended: Wait,
    }

    const TIMER_ID: usize = 1;
    const POLL_MS: u32 = 300;

    unsafe extern "system" fn dialog_proc(hwnd: Handle, message: u32, wparam: usize, lparam: isize) -> isize {
        // SAFETY: the window holds the pointer wait_window gave it from WM_INITDIALOG on, and wait_window returns after the window is gone.
        let waiting = unsafe { (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Waiting).as_mut() };
        let end = |w: &mut Waiting, reason: Wait| {
            w.ended = reason;
            unsafe {
                KillTimer(hwnd, TIMER_ID);
                EndDialog(hwnd, 1);
            }
        };
        match (message, waiting) {
            (WM_INITDIALOG, _) => {
                unsafe {
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, lparam);
                    SetTimer(hwnd, TIMER_ID, POLL_MS, None);
                }
                1
            }
            (WM_TIMER, Some(w)) => {
                if let Some(reason) = (w.check)() {
                    end(w, reason);
                }
                1
            }
            (WM_COMMAND, Some(w)) if (wparam & 0xffff) as i32 == IDCANCEL => {
                end(w, Wait::Stopped);
                1
            }
            _ => 0,
        }
    }

    // Appends a dialog item to a template: aligned to four bytes, with a predefined window class (0x0080 button, 0x0082 static).
    // Each argument is a field of the dialog item.
    #[allow(clippy::too_many_arguments)]
    fn push_item(t: &mut Vec<u16>, style: u32, x: i16, y: i16, cx: i16, cy: i16, id: u16, class: u16, text: &str) {
        if t.len() % 2 == 1 {
            t.push(0);
        }
        t.extend_from_slice(&[style as u16, (style >> 16) as u16, 0, 0, x as u16, y as u16, cx as u16, cy as u16, id, 0xffff, class]);
        t.extend(wide(text));
        t.push(0);
    }

    // Shows a modal window owned by `owner` with a line of text and one button, and runs `check` a few times a second until it gives a reason or the button is pressed.
    pub fn wait_window(owner: Handle, title: &str, text: &str, button: &str, check: &mut dyn FnMut() -> Option<Wait>) -> Wait {
        let style = DS_MODALFRAME | DS_CENTER | DS_SETFONT | WS_POPUP | WS_CAPTION | WS_SYSMENU;
        // DLGTEMPLATE, then no menu, the default class, the title, and the font; sizes are in dialog units.
        let mut t: Vec<u16> = vec![style as u16, (style >> 16) as u16, 0, 0, 2, 0, 0, 230, 62, 0, 0];
        t.extend(wide(title));
        t.push(9);
        t.extend(wide("Segoe UI"));
        push_item(&mut t, WS_CHILD | WS_VISIBLE, 10, 10, 210, 24, 0xffff, 0x0082, text);
        push_item(&mut t, WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_DEFPUSHBUTTON, 150, 40, 70, 14, IDCANCEL as u16, 0x0080, button);
        let mut waiting = Waiting { check, ended: Wait::Stopped };
        let data = &mut waiting as *mut Waiting as isize;
        unsafe { DialogBoxIndirectParamW(std::ptr::null_mut(), t.as_ptr().cast(), owner, Some(dialog_proc), data) };
        waiting.ended
    }
}

// Removes the link, return, plate, and depth files of an effect's earlier presses; its rig files stay, since the project names them.
fn remove_earlier(folder: &str, effect: &str) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    let prefix = format!("{effect}_");
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with(&prefix) && [LINK_SUFFIX, RETURN_SUFFIX, PLATE_SUFFIX].iter().chain(&DEPTH_SUFFIXES).any(|s| name.ends_with(s)) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

// The scene of a return file, once the app has written it whole.
fn read_return(path: &str) -> Option<Value> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str::<Value>(&text).ok().filter(Value::is_object)
}

// The folder of the link files (`folder` of the request, or one in the temp folder named by the writer) and that of the rig files (`rigFolder`, or `edited` in the user folder of docs/PACKS.md).
fn folders(request: &Value) -> (String, String) {
    let slashes = |p: std::path::PathBuf| p.to_string_lossy().replace('\\', "/");
    let folder = match text_at(request, "folder") {
        "" => slashes(std::env::temp_dir().join(text_at(request, "writer").replace('-', "_"))),
        f => f.to_string(),
    };
    let rigs = match text_at(request, "rigFolder") {
        "" => lensed_library::Roots::from_env(None).user.map_or_else(|| folder.clone(), |u| slashes(u.join("edited"))),
        f => f.to_string(),
    };
    (folder, rigs)
}

// The files of one press, written.
struct Written {
    link_path: String,
    return_path: String,
    rig_folder: String,
    sent: Value,
}

// Writes the plate, the depth layers, and the link file of a request.
fn write_files(request: &Value, images: &Images) -> Result<Written, String> {
    if text_at(request, "rig").is_empty() {
        return Err("the rig file was not found. Choose a lens first.".to_string());
    }
    let (folder, rig_folder) = folders(request);
    std::fs::create_dir_all(&folder).map_err(|e| format!("the folder {folder} could not be made ({e})."))?;
    let effect = text_at(request, "effect");
    remove_earlier(&folder, effect);
    // The effect's files start with its id; each open adds the time, so an app window left open from an earlier press answers its own files and holds no file this press writes.
    let seconds = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let base = format!("{folder}/{effect}_{seconds}");
    let (link_path, return_path) = (format!("{base}{LINK_SUFFIX}"), format!("{base}{RETURN_SUFFIX}"));
    let plate_path = format!("{base}{PLATE_SUFFIX}");
    let plate = write_plate(&plate_path, images.plate, images.plate_size.0, images.plate_size.1).then_some(plate_path.as_str());
    let (dw, dh) = images.depth_size;
    let n = dw * dh;
    let mut depth = Vec::new();
    if n > 0 && images.depth_rgba.len() == images.depth_mm.len() * 4 {
        for ((rgba, mm), suffix) in images.depth_rgba.chunks_exact(n * 4).zip(images.depth_mm.chunks_exact(n)).zip(DEPTH_SUFFIXES) {
            let path = format!("{base}{suffix}");
            if write_depth(&path, rgba, mm, dw, dh) {
                depth.push(path);
            }
        }
    }
    let sent = build_scene(request, plate, &depth)?;
    let _ = std::fs::remove_file(&return_path);
    let text = serde_json::to_string_pretty(&lensed_core::with_written_by(&sent, text_at(request, "writer"))).map_err(|e| e.to_string())?;
    std::fs::write(&link_path, text).map_err(|e| format!("the link file {link_path} could not be written ({e})."))?;
    Ok(Written { link_path, return_path, rig_folder, sent })
}

impl Link {
    /// Writes the files of a hand-off and starts the app on them; an error is a sentence for the user.
    /// `request` is the JSON object docs/PLUGINS.md (Host link) lists.
    #[cfg(windows)]
    pub fn open(request: &Value, images: &Images) -> Result<Link, String> {
        let w = write_files(request, images)?;
        let started = match find_app() {
            Some(app) => windows::shell_open(&app, &format!("--link \"{}\"", w.link_path)).ok_or_else(|| format!("the app {app} could not be started."))?,
            None => {
                let url = std::env::var("LENSED_URL").unwrap_or_else(|_| DEFAULT_URL.to_string());
                let url = url.trim_end_matches('/').to_string();
                if !server_answers(&url) {
                    return Err(format!("the Lensed app was not found. Install it, or set LENSED_APP to its executable.\n\nLink file: {}", w.link_path));
                }
                windows::shell_open(&format!("{url}/?link={}", percent_encode(&w.link_path)), "")
                    .ok_or_else(|| "the browser could not be opened.".to_string())?
            }
        };
        Ok(Link {
            path: w.link_path,
            return_path: w.return_path,
            rig_folder: w.rig_folder,
            effect: text_at(request, "effect").to_string(),
            writer: text_at(request, "writer").to_string(),
            sent: w.sent,
            answer: None,
            started,
        })
    }

    #[cfg(not(windows))]
    pub fn open(_request: &Value, _images: &Images) -> Result<Link, String> {
        Err("opening the Lensed app is not available on this system.".to_string())
    }

    /// Waits for the app's answer in a small modal window over `owner`, a window handle or null; the calling thread's messages are handled meanwhile.
    #[cfg(windows)]
    pub fn wait(&mut self, owner: *mut c_void) -> Wait {
        let (started, return_path) = (&self.started, &self.return_path);
        let mut answer = None;
        let mut check = || {
            // The app may close right after it writes its answer, so the file is read after the process is checked.
            let exited = started.exited();
            if let Some(scene) = read_return(return_path) {
                answer = Some(scene);
                return Some(Wait::Answered);
            }
            exited.then_some(Wait::AppClosed)
        };
        let ended = windows::wait_window(owner, "Lensed", "Editing in the Lensed app. Accept or Cancel there to come back.", "Stop waiting", &mut check);
        self.answer = answer;
        ended
    }

    #[cfg(not(windows))]
    pub fn wait(&mut self, _owner: *mut c_void) -> Wait {
        self.answer = read_return(&self.return_path);
        Wait::Stopped
    }

    /// Whether the app answered with Accept.
    pub fn accepted(&self) -> bool {
        self.answer.as_ref().is_some_and(|a| a.pointer("/link/action").and_then(Value::as_str).unwrap_or("accept") == "accept")
    }

    /// What an accepted answer sets on the host, in order, each a name and its value (docs/PLUGINS.md, Host link); an edited lens is written as a rig file.
    pub fn edits(&self) -> Result<Vec<(String, Value)>, String> {
        let Some(scene) = self.answer.as_ref().filter(|_| self.accepted()) else { return Ok(Vec::new()) };
        edits_of(scene, &self.sent, |rig| write_rig_file(&self.rig_folder, &self.effect, &self.writer, rig))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn the_shell_execute_struct_has_the_size_of_the_windows_sdk() {
        assert_eq!(windows::SHELL_EXECUTE_INFO_SIZE, if cfg!(target_pointer_width = "64") { 112 } else { 60 });
    }

    #[test]
    fn a_number_the_app_left_alone_is_not_edited() {
        let sent = json!({ "sensor": { "focusDistanceMm": 435.0 } });
        let path = "/sensor/focusDistanceMm";
        assert_eq!(edited_number(&sent, &json!({ "sensor": { "focusDistanceMm": 435 } }), path), None);
        assert_eq!(edited_number(&sent, &json!({ "sensor": { "focusDistanceMm": 2235 } }), path), Some(2235.0));
        assert_eq!(edited_number(&sent, &json!({}), path), None);
        assert_eq!(edited_number(&json!({}), &sent, path), Some(435.0));
    }

    // A request on the library's double Gauss, its files in `folder`.
    fn request(folder: &str) -> Value {
        let rig = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../lenses/dgauss.50mm.json")).unwrap();
        json!({
            "host": "Test host", "writer": "lensed-test", "effect": "lensed_test", "folder": folder, "rigFolder": folder, "frame": 7,
            "rig": rig, "overrides": "{\"iris\":{\"blades\":6}}", "patch": "", "viewRows": "",
            "sources": 0, "exposure": 0.5, "threshold": 2.0, "sourceGain": 1.0, "track": true, "flareTint": false, "flareTintColor": [1, 1, 1], "ghostScale": 0,
            "manual": { "on": true, "x": 1.0, "y": 0.5, "sizePx": 2.0, "brightness": 100, "width": 2, "height": 2 },
            "manualEmitter": "{\"on\":false,\"xDeg\":4.5}", "pixelAspect": 1.0, "sceneLights": "", "colorspace": 1,
            "rows": [{ "name": "ghosts", "on": true, "gain": 2.0 }, { "name": "plate", "on": true, "gain": 0.0 }, { "name": "distortion", "on": false, "gain": null }]
        })
    }

    fn scratch(name: &str) -> String {
        let dir = std::env::temp_dir().join(format!("lensed_link_{name}_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.to_string_lossy().replace('\\', "/")
    }

    #[test]
    fn a_request_writes_the_plate_the_depth_layers_and_the_link_file() {
        let folder = scratch("files");
        std::fs::write(format!("{folder}/lensed_test_1.plate.exr"), "earlier").unwrap();
        std::fs::write(format!("{folder}/lensed_test.00.rig.json"), "kept").unwrap();
        let plate: Vec<f32> = (0..12).map(|i| i as f32).collect();
        let rgba: Vec<f32> = (0..2 * 2 * 2 * 4).map(|i| i as f32 * 0.25).collect();
        let mm = [505.0f32, 2301.0, 4961.0, f32::INFINITY, 1.0, 2.0, 3.0, 4.0];
        let images = Images { plate: &plate, plate_size: (2, 2), depth_rgba: &rgba, depth_mm: &mm, depth_size: (2, 2) };
        let w = write_files(&request(&folder), &images).unwrap();
        assert!(!std::path::Path::new(&format!("{folder}/lensed_test_1.plate.exr")).exists());
        assert!(std::path::Path::new(&format!("{folder}/lensed_test.00.rig.json")).exists());
        let scene: Value = serde_json::from_str(&std::fs::read_to_string(&w.link_path).unwrap()).unwrap();
        assert_eq!(scene["link"]["host"], "Test host");
        assert_eq!(scene["link"]["frame"], 7);
        assert_eq!(scene["link"]["sources"], "plate");
        assert_eq!(scene["link"]["manualPx"]["x"], 1.0);
        assert_eq!(scene["rig"]["iris"]["blades"], 6);
        assert_eq!(scene["rig"]["sources"]["threshold"], 2.0);
        assert_eq!(scene["emitters"]["manual"][0]["on"], true);
        assert_eq!(scene["view"]["layers"]["rows"]["ghosts"], json!({ "visible": true, "solo": false, "gain": 1.0 }));
        assert_eq!(scene["view"]["layers"]["rows"]["plate"]["visible"], false);
        assert_eq!(scene["inputs"]["plate"]["colorspace"], "acescg");
        assert_eq!(scene["inputs"]["depth"]["depthUnit"], "mm");
        let layers = scene["inputs"]["depth"]["layers"].as_array().unwrap();
        assert_eq!(layers.len(), 2);
        let values = |path: &Value, name: &str| {
            let image = exr::prelude::read_first_flat_layer_from_file(path.as_str().unwrap()).unwrap();
            let c = image.layer_data.channel_data.list.iter().find(|c| c.name.to_string() == name).unwrap();
            c.sample_data.values_as_f32().collect::<Vec<f32>>()
        };
        assert_eq!(values(&scene["inputs"]["plate"]["path"], "G"), [1.0, 4.0, 7.0, 10.0]);
        assert_eq!(values(&layers[0]["path"], "depth.Z"), mm[..4]);
        assert_eq!(values(&layers[0]["path"], "G"), [0.25, 1.25, 2.25, 3.25]);
        assert_eq!(values(&layers[1]["path"], "depth.Z"), mm[4..]);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_scene_source_needs_a_camera_and_a_frame_without_images_has_no_inputs() {
        let folder = scratch("scene");
        let mut r = request(&folder);
        r["sources"] = json!(1);
        assert_eq!(write_files(&r, &Images::default()).err().unwrap(), "Sources is 3D; set Scene lights with a camera first.");
        r["sceneLights"] = json!("{\"camera\":{\"focalLength\":50}}");
        let w = write_files(&r, &Images::default()).unwrap();
        assert_eq!(w.sent["link"]["sceneLights"]["camera"]["focalLength"], 50);
        assert!(w.sent["inputs"].is_null());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn an_accepted_scene_lists_what_it_sets() {
        let sent = json!({ "rig": { "iris": { "fNumber": 4 }, "sensor": { "focusDistanceMm": 1000 } }, "view": { "layers": { "rows": { "ghosts": { "gain": 1.0 }, "glare": { "gain": 0.0 } } } } });
        let mut back = json!({
            "rig": { "iris": { "fNumber": 2.8 }, "sensor": { "focusDistanceMm": 1000.0 }, "render": { "ghostScale": 0.5 }, "sources": { "threshold": 3, "track": { "enabled": true } }, "flicker": { "mains": { "depth": 0.2 } } },
            "view": { "exposure": 1.5, "layers": { "rows": { "ghosts": { "visible": true, "solo": false, "gain": 1.0 }, "glare": { "visible": true, "solo": true, "gain": 2.0 } } } },
            "link": { "lensEdited": true, "ghostScaleEdited": false, "manualPx": { "on": false, "x": 3, "y": 4, "height": 10, "sizePx": 5, "brightness": 6 } }
        });
        let list = edits_of(&back, &sent, |_| Ok("a.rig.json".into())).unwrap();
        let want = [
            ("rigFile", json!("a.rig.json")),
            ("exposure", json!(1.5)),
            ("threshold", json!(3.0)),
            ("fNumber", json!(2.8)),
            ("flicker.mains.depth", json!(0.2)),
            ("track.enabled", json!(true)),
            ("manual.on", json!(false)),
            ("manual.position", json!([3.0, 4.0, 10.0])),
            ("manual.brightness", json!(6.0)),
            ("manual.sizePx", json!(5.0)),
            ("row.ghosts.on", json!(false)),
            ("row.glare.on", json!(true)),
            ("row.glare.gain", json!(4.0)),
        ];
        assert_eq!(list, want.map(|(k, v)| (k.to_string(), v)));
        back["link"]["lensEdited"] = json!(false);
        assert!(!edits_of(&back, &sent, |_| panic!("no rig file")).unwrap().iter().any(|(k, _)| k == "rigFile"));
    }
}
