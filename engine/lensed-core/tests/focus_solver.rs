// The focus solve of lens.focus (docs/schema/motion.md): a set sensor.z behind the plates of sensor.stack, a travel behind the infinity position, a gap whose vertices meet before its edges, and a closest focus that forms a real image.
// tests/fixtures/focus_solver/ holds two lens files with focus groups that the library does not carry: the Cooke Anamorphic/i zoom with its focus sub group G11 (surfaces 4 to 8, gaps 3 and 8 at rates -1 and 1) and US 2024/0053589 A1, Example 1 with its focus motion (gaps 1, 3, and 5) and a set sensor.z on the paraxial image of infinity.
// tests/focussolver.test.js runs the same cases through core/rig.js.

use std::path::PathBuf;

use lensed_core::{focus_z, normalize_rig_value, validate_rig, Lens};
use serde_json::{json, Value};

fn read(rel: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join(rel);
    serde_json::from_str(&std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))).unwrap()
}

fn cooke() -> Value {
    read("engine/lensed-core/tests/fixtures/focus_solver/cooke-anamorphic-zoom-focus.json")
}

fn atlas() -> Value {
    read("engine/lensed-core/tests/fixtures/focus_solver/US20240053589A1_Example01-focus.json")
}

// The Master Prime 50mm with its floating focus groups as gaps 9 (rate -1) and 12 (rate 0.0684), and sensor.z set to the plane the file's own auto focus finds at infinity.
fn master_prime() -> Value {
    let mut doc = read("lenses/masterprime-2004.50mm.json");
    let z = normalize_rig_value(&doc).unwrap()["sensor"]["z"].clone();
    doc["lens"]["focus"] = json!({ "gaps": [{ "surface": 9, "rate": -1 }, { "surface": 12, "rate": 0.0684 }] });
    doc["sensor"]["z"] = z;
    doc
}

// The two plate stack of the look check's on variant (tools/screenshots.mjs).
fn stack() -> Value {
    json!([
        { "thicknessMm": 1.45, "glass": "N-BK7", "coating": { "type": "preset", "name": "broadband-modern" }, "gapMm": 0.5, "semiDiameterMm": null },
        { "thicknessMm": 0.8, "glass": "N-BK7", "coating": { "type": "preset", "name": "broadband-modern" }, "gapMm": 0.5, "semiDiameterMm": null }
    ])
}

fn at(doc: &Value, distance: f64, plane: &str) -> Value {
    let mut v = doc.clone();
    v["sensor"]["focusDistanceMm"] = json!(distance);
    v["sensor"]["focusPlane"] = json!(plane);
    v
}

fn lens_of(v: &Value) -> Lens {
    serde_json::from_value(v["lens"].clone()).unwrap()
}

fn travel(v: &Value) -> f64 {
    v["lens"]["focus"]["travel"].as_f64().unwrap()
}

fn thickness(v: &Value, k: usize) -> f64 {
    v["lens"]["surfaces"][k]["thickness"].as_f64().unwrap()
}

fn z(v: &Value) -> f64 {
    v["sensor"]["z"].as_f64().unwrap()
}

// A normalized rig carries a set sensor.z and its plates as surfaces; normalized again it keeps every value.
#[test]
fn a_set_sensor_plane_takes_the_image_through_the_sensor_stack() {
    let mut doc = cooke();
    doc["sensor"]["stack"] = stack();
    for plane in ["best", "paraxial"] {
        for d in [999999.0, 2000.0, 600.0, 500.0] {
            let n = normalize_rig_value(&at(&doc, d, plane)).unwrap_or_else(|e| panic!("{plane} {d}: {}", e.0));
            let again = normalize_rig_value(&n).unwrap_or_else(|e| panic!("{plane} {d} again: {}", e.0));
            assert_eq!(again, n, "{plane} {d} mm normalizes to itself");
            if plane == "paraxial" {
                // The paraxial image through the lens and the plates lies on the sensor.
                let image = focus_z(&lens_of(&n), n["sensor"]["focusDistanceMm"].as_f64().unwrap(), 550.0).unwrap();
                assert!((image - z(&n)).abs() < 1e-6, "{d} mm: image {image} against sensor {}", z(&n));
            }
        }
    }
    // A set sensor.z of the file, the paraxial image of infinity without plates, takes a travel that brings the image through the plates back to it.
    let mut doc = atlas();
    doc["sensor"]["stack"] = stack();
    let bare = normalize_rig_value(&at(&atlas(), 1e9, "paraxial")).unwrap();
    let plated = normalize_rig_value(&at(&doc, 1e9, "paraxial")).unwrap();
    assert_eq!(z(&plated), z(&bare));
    assert!(travel(&bare).abs() < 1e-9 && travel(&plated) > 1.0, "travel {} without plates, {} with", travel(&bare), travel(&plated));
    let image = focus_z(&lens_of(&plated), 1e9, 550.0).unwrap();
    assert!((image - z(&plated)).abs() < 1e-6, "image {image} against sensor {}", z(&plated));
    assert_eq!(normalize_rig_value(&plated).unwrap(), plated);
}

// The file's sensor.z is the paraxial image of infinity; the plane of best focus at f/2.8 lies in front of it, so infinity focuses with the groups behind their infinity position.
#[test]
fn the_travel_runs_behind_the_infinity_position() {
    let far = normalize_rig_value(&at(&atlas(), 1e9, "best")).unwrap();
    assert!(travel(&far) < -0.05 && travel(&far) > -1.0, "travel {}", travel(&far));
    // Gap 1 opens with the travel, so it closes behind the infinity position; here it stays open.
    assert!(thickness(&far, 1) > 0.0 && thickness(&far, 1) < 8.3);
    assert!(far["lens"]["focus"].get("clamp").is_none());
    assert_eq!(normalize_rig_value(&far).unwrap(), far);
    let near = normalize_rig_value(&at(&atlas(), 1000.0, "best")).unwrap();
    assert!(travel(&near) > 10.0, "travel at 1000 mm {}", travel(&near));

    // With sensor.z "auto" the sensor keeps its distance behind the last surface, which moves forward with the primary lens component, so a closer focus takes a travel further behind the infinity position, down to where gap 1 shuts.
    let mut doc = atlas();
    doc["sensor"]["z"] = json!("auto");
    let mid = normalize_rig_value(&at(&doc, 20000.0, "paraxial")).unwrap();
    assert!(travel(&mid) < -1.0 && mid["lens"]["focus"].get("clamp").is_none(), "travel at 20000 mm {}", travel(&mid));
    let clamped = normalize_rig_value(&at(&doc, 2000.0, "paraxial")).unwrap();
    let closest = clamped["lens"]["focus"]["clamp"]["closestMm"].as_f64().unwrap();
    assert_eq!(clamped["lens"]["focus"]["clamp"]["requestedMm"], json!(2000.0));
    assert!(closest > 2000.0 && closest < 20000.0, "closest focus {closest} mm");
    assert_eq!(clamped["sensor"]["focusDistanceMm"], json!(closest));
    assert!(thickness(&clamped, 1) >= 0.0 && thickness(&clamped, 1) < 1.0, "gap 1 at the back end {}", thickness(&clamped, 1));
    assert_eq!(validate_rig(&clamped).warnings.len(), 1);
    assert_eq!(normalize_rig_value(&clamped).unwrap(), clamped);
}

// Gap 9 of the Master Prime lies between a surface of radius -196.68 mm and one of 46.639 mm, whose edges stand 11.8 mm farther apart than their vertices: the gap shuts where the vertices meet.
#[test]
fn a_gap_whose_vertices_meet_first_shuts_at_its_vertices() {
    let doc = master_prime();
    let rest = thickness(&doc, 9);
    for plane in ["best", "paraxial"] {
        let clamped = normalize_rig_value(&at(&doc, 200.0, plane)).unwrap_or_else(|e| panic!("{plane}: {}", e.0));
        assert!((travel(&clamped) - rest).abs() < 1e-9, "{plane}: the travel ends where gap 9 shuts: {}", travel(&clamped));
        assert!(thickness(&clamped, 9).abs() < 1e-9);
        let closest = clamped["lens"]["focus"]["clamp"]["closestMm"].as_f64().unwrap();
        assert!(closest > 200.0 && closest < 300.0, "{plane}: closest focus {closest} mm");
        assert_eq!(normalize_rig_value(&clamped).unwrap(), clamped);
        let reached = normalize_rig_value(&at(&doc, 300.0, plane)).unwrap();
        assert!(travel(&reached) > 5.0 && travel(&reached) < rest && reached["lens"]["focus"].get("clamp").is_none());
    }
    // The paraxial image of infinity lies behind the plane the file's best focus sets, so infinity takes a travel behind the infinity position, where gap 12 narrows.
    let far = normalize_rig_value(&at(&doc, 1e9, "paraxial")).unwrap();
    assert!(travel(&far) < 0.0 && thickness(&far, 12) < 1.0 && thickness(&far, 12) > 0.9, "travel {}", travel(&far));
}

// The Zoom-Nikkor's first group has no gap that closes, so its travel runs to the length of the lens; at the tele end no travel focuses 150 mm, and at the back end the paraxial image passes through infinity before 150 mm, so that end has no closest focus.
#[test]
fn a_closest_focus_forms_a_real_image() {
    let mut doc = read("lenses/zoom-nikkor-1981.80mm.json");
    doc["lens"]["zoom"]["position"] = json!(1.0);
    for plane in ["best", "paraxial"] {
        let err = normalize_rig_value(&at(&doc, 150.0, plane)).unwrap_err();
        assert_eq!(err.0, "lens.focus: no travel of its gaps brings sensor.focusDistanceMm to the sensor", "{plane}");
    }
}
