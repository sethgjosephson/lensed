// A host's manual source (add_manual_source, the Nuke and OpenFX light slots) has its direct path image on the frame pixel it was placed at, at infinity focus and at close focus; no test makes a GPU device.

use lensed_core::sensor::sensor_to_pixel;
use lensed_pack::optics::chief_ray_image;
use lensed_session::Session;
use serde_json::{json, Value};

// The Thalia 70 mm lookalike on a 2000 by 2000 pixel frame, sensor.z auto, focused at `focus_mm`.
fn thalia(focus_mm: f64) -> Value {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut doc: Value = serde_json::from_str(&std::fs::read_to_string(root.join("lenses/lookalike/leitz-thalia/leitz-thalia.70mm.json")).unwrap()).unwrap();
    doc["sensor"]["z"] = json!("auto");
    doc["sensor"]["focusDistanceMm"] = json!(focus_mm);
    doc["sensor"]["cols"] = json!(2000);
    doc["sensor"]["rows"] = json!(2000);
    doc
}

#[test]
fn a_manual_source_lands_on_its_pixel() {
    for focus in [1e9, 330.0] {
        let mut session = Session::deferred(None, false);
        session.set_rig_json(&thalia(focus).to_string()).unwrap();
        let pixels = [(1300.0, 1150.0), (850.0, 700.0), (1000.0, 1300.0), (1900.0, 120.0)];
        for (i, &(col, row)) in pixels.iter().enumerate() {
            session.add_manual_source(col, row, 3.0, [10.0, 10.0, 10.0], i).unwrap();
        }
        let rig = session.scene_rig().unwrap();
        for (e, &(col, row)) in session.emitters().iter().zip(&pixels) {
            let hit = chief_ray_image(&rig, e, 550.0).unwrap().expect("the chief ray reaches the sensor");
            let [c, r] = sensor_to_pixel(&rig, hit.x, hit.y);
            println!("focus {focus} mm: marker ({col}, {row}), primary image ({c:.4}, {r:.4})");
            assert!((c - col).abs() < 1e-2 && (r - row).abs() < 1e-2, "focus {focus} mm: marker ({col}, {row}), primary image ({c}, {r})");
        }
    }
}

// The After Effects link of a default effect with its manual source on (tests/fixtures/links/ae_manual.lensedlink.json): the rig, and link.manualPx in the plate's pixels.
fn ae_link() -> Value {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    serde_json::from_str(&std::fs::read_to_string(root.join("tests/fixtures/links/ae_manual.lensedlink.json")).unwrap()).unwrap()
}

// The emitter the app's host window makes of a link's manual source (hostManualEmitter in core/sources.js through sources_host_manual_emitter of lensed-wasm): the normalized rig as the app sends it, on the host's frame.
fn app_host_manual(link: &Value) -> lensed_core::Emitter {
    let mp = &link["link"]["manualPx"];
    let (cols, rows) = (mp["width"].as_f64().unwrap() as u32, mp["height"].as_f64().unwrap() as u32);
    let normalized = lensed_core::rig::normalize_rig_value(&link["rig"]).unwrap();
    let mut rig = lensed_core::Rig::from_json(&normalized.to_string()).unwrap();
    lensed_core::sensor::set_host_frame(&mut rig, cols, rows);
    let b = mp["brightness"].as_f64().unwrap();
    let row = mp["height"].as_f64().unwrap() - mp["y"].as_f64().unwrap();
    lensed_pack::optics::host_manual_emitter(&rig, mp["x"].as_f64().unwrap(), row, mp["sizePx"].as_f64().unwrap(), [b, b, b], 0).unwrap()
}

// The emitter the plugin's session makes of the same manual source, as plugins/ae/src/render.rs sets it: the rig, the plate's size as the sensor size, and the disk at its pixel.
fn session_host_manual(link: &Value) -> lensed_core::Emitter {
    let mp = &link["link"]["manualPx"];
    let mut session = Session::deferred(None, false);
    session.set_rig_json(&link["rig"].to_string()).unwrap();
    session.set_sensor_size(mp["width"].as_f64().unwrap() as u32, mp["height"].as_f64().unwrap() as u32);
    let b = mp["brightness"].as_f64().unwrap();
    let row = mp["height"].as_f64().unwrap() - mp["y"].as_f64().unwrap();
    session.add_manual_source(mp["x"].as_f64().unwrap(), row, mp["sizePx"].as_f64().unwrap(), [b, b, b], 0).unwrap();
    assert_eq!(session.emitters().len(), 1);
    session.emitters()[0].clone()
}

#[test]
fn the_app_makes_the_host_manual_source_the_session_makes() {
    let link = ae_link();
    let session = session_host_manual(&link);
    let app = app_host_manual(&link);
    assert_eq!(app, session, "the app's host manual source and the session's");
    // A source on the frame: a disk of 3 pixels counts 28 pixels, and its flicker is manual:0.
    assert_eq!(session.pixel_count, Some(28));
    assert_eq!(session.manual_index, Some(0));
    assert!(session.bbox.is_none() && !session.carried && session.light_path.is_none());
    println!("{}", serde_json::to_string_pretty(&session).unwrap());
}

// The emitter the session makes for the link is the one recorded in tests/fixtures/links/ae_manual.emitter.json, which tests/hostsources.test.js checks the app's JavaScript against.
#[test]
fn the_host_manual_source_matches_its_record() {
    let link = ae_link();
    let session = session_host_manual(&link);
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let record: lensed_core::Emitter = serde_json::from_str(&std::fs::read_to_string(root.join("tests/fixtures/links/ae_manual.emitter.json")).unwrap()).unwrap();
    assert_eq!(session, record);
}

// The emitter the app's host window makes of a manual source at pixel (col, row) of a frame of cols by rows pixels, on the rig document `doc` (set_host_frame, then host_manual_emitter).
fn app_manual_on(doc: &Value, cols: u32, rows: u32, col: f64, row: f64) -> (lensed_core::Rig, lensed_core::Emitter) {
    let normalized = lensed_core::rig::normalize_rig_value(doc).unwrap();
    let mut rig = lensed_core::Rig::from_json(&normalized.to_string()).unwrap();
    lensed_core::sensor::set_host_frame(&mut rig, cols, rows);
    let e = lensed_pack::optics::host_manual_emitter(&rig, col, row, 3.0, [10.0, 10.0, 10.0], 0).unwrap();
    (rig, e)
}

// The session's emitter of the same manual source, with the frame as the host's sensor size.
fn session_manual_on(doc: &Value, cols: u32, rows: u32, col: f64, row: f64) -> (lensed_core::Rig, lensed_core::Emitter) {
    let mut session = Session::deferred(None, false);
    session.set_rig_json(&doc.to_string()).unwrap();
    session.set_sensor_size(cols, rows);
    session.add_manual_source(col, row, 3.0, [10.0, 10.0, 10.0], 0).unwrap();
    (session.scene_rig().unwrap(), session.emitters()[0].clone())
}

// On a portrait frame the sensor of the spherical 36 by 24 mm rig turns (sensor.turn, docs/schema/sensor.md, Frame) in the app's host window as in the session, so the app's manual source is the session's.
// The app's rig is either the host's rig as sent or the rig after the app set the plate's frame on it (sensor.turn true, the sensor written turned).
#[test]
fn the_app_makes_the_session_manual_source_on_a_portrait_frame() {
    let link = ae_link();
    let (cols, rows, col, row) = (1080u32, 1920u32, 400.0, 1300.0);
    let (session_rig, session) = session_manual_on(&link["rig"], cols, rows, col, row);
    assert_eq!([session_rig.sensor.width, session_rig.sensor.height], [36.0 * 1080.0 / 1920.0, 36.0], "the session's turned sensor");
    let (app_rig, app) = app_manual_on(&link["rig"], cols, rows, col, row);
    assert_eq!([app_rig.sensor.width, app_rig.sensor.height], [session_rig.sensor.width, session_rig.sensor.height]);
    assert_eq!(app, session, "the app's manual source on the host's rig and the session's");
    let mut framed = link["rig"].clone();
    framed["sensor"]["cols"] = json!(cols);
    framed["sensor"]["rows"] = json!(rows);
    framed["sensor"]["width"] = json!(session_rig.sensor.width);
    framed["sensor"]["height"] = json!(session_rig.sensor.height);
    framed["sensor"]["turn"] = json!(true);
    let (framed_rig, framed_app) = app_manual_on(&framed, cols, rows, col, row);
    assert_eq!([framed_rig.sensor.width, framed_rig.sensor.height], [session_rig.sensor.width, session_rig.sensor.height]);
    assert_eq!(framed_app, session, "the app's manual source on the rig it framed and the session's");
    // The source lands on its pixel of the turned frame.
    let hit = chief_ray_image(&session_rig, &session, 550.0).unwrap().expect("the chief ray reaches the sensor");
    let [c, r] = sensor_to_pixel(&session_rig, hit.x, hit.y);
    assert!((c - col).abs() < 1e-2 && (r - row).abs() < 1e-2, "marker ({col}, {row}), primary image ({c}, {r})");
    // A sensor width set by hand (sensor.turn false) stays the horizontal side in both.
    let mut typed = link["rig"].clone();
    typed["sensor"]["turn"] = json!(false);
    let (typed_session_rig, typed_session) = session_manual_on(&typed, cols, rows, col, row);
    assert_eq!(typed_session_rig.sensor.width, 36.0);
    assert_eq!(app_manual_on(&typed, cols, rows, col, row).1, typed_session);
}
