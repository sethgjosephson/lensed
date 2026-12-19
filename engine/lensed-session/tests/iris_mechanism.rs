// With the iris mechanism on, every way a host changes the f-number packs the opening of the new f-number: the scene equals the one a new session packs for that f-number.
// The rig document, a patch (the frame f-number of the OpenFX and After Effects plugins), an animated f-number, a normalized rig as the app's native viewport sets it, and a draft are each checked after a pack at another f-number.
// No test makes a GPU device.

use lensed_core::Rig;
use lensed_pack::draft::DraftSettings;
use lensed_pack::{gate, PackedScene};
use lensed_session::Session;
use serde_json::{json, Value};

fn doc(f: f64) -> Value {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(root.join("lenses/dgauss.50mm.json")).unwrap()).unwrap();
    v["iris"]["mechanism"] = json!({ "enabled": true });
    v["iris"]["fNumber"] = json!(f);
    v["sensor"]["cols"] = json!(160);
    v["sensor"]["rows"] = json!(90);
    v
}

fn session() -> Session {
    let mut s = Session::deferred(None, false);
    s.set_emitters(vec![gate::emitter_at(6.0, 4.0, 0.3, 24.0)]);
    s
}

// The scene a new session packs for the document at f-number f.
fn fresh(f: f64, draft: Option<DraftSettings>) -> PackedScene {
    let mut s = session();
    s.set_draft(draft);
    s.set_rig_json(&doc(f).to_string()).unwrap();
    s.pack().unwrap()
}

fn check(label: &str, f: f64, packed: &PackedScene, want: &PackedScene) {
    assert_eq!((packed.paraxial.iris_scale, &packed.iris), (want.paraxial.iris_scale, &want.iris), "{label} at f/{f}: the iris");
    assert!(packed == want, "{label} at f/{f}: the packed scene differs from a new session's");
}

#[test]
fn every_f_number_edit_packs_the_mechanism_opening_of_the_new_f_number() {
    let scales: Vec<f64> = [2.8, 8.0].iter().map(|&f| fresh(f, None).paraxial.iris_scale).collect();
    assert!(scales[0] > scales[1] * 2.0, "the opening closes from f/2.8 to f/8: {scales:?}");

    // The rig document set again.
    let mut s = session();
    s.set_rig_json(&doc(2.8).to_string()).unwrap();
    s.pack().unwrap();
    s.set_rig_json(&doc(8.0).to_string()).unwrap();
    check("rig document", 8.0, &s.pack().unwrap(), &fresh(8.0, None));

    // A patch over the rig.
    let mut s = session();
    s.set_rig_json(&doc(2.8).to_string()).unwrap();
    s.pack().unwrap();
    s.patch_rig(r#"{"iris":{"fNumber":8}}"#).unwrap();
    check("patch", 8.0, &s.pack().unwrap(), &fresh(8.0, None));

    // An animated f-number.
    let mut animated = doc(2.8);
    animated["animation"] = json!({ "channels": [{ "path": "iris.fNumber", "source": "keys", "keys": [{ "frame": 1, "value": 2.8 }, { "frame": 2, "value": 8 }] }] });
    let mut s = session();
    s.set_frame(1).unwrap();
    s.set_rig_json(&animated.to_string()).unwrap();
    s.pack().unwrap();
    s.set_frame(2).unwrap();
    assert_eq!(s.pack().unwrap().paraxial.iris_scale, fresh(8.0, None).paraxial.iris_scale, "animated f-number at frame 2");

    // A normalized rig, carrying lens.irisScale, as the app's native viewport sets it.
    let mut s = session();
    for f in [2.8, 8.0] {
        let page = lensed_core::normalize_rig_value(&doc(f)).unwrap();
        let scene = lensed_core::scene::normalize_scene(&json!({ "lensed": 1, "kind": "scene", "rig": page })).unwrap();
        s.set_rig(Rig::from_value(&scene["rig"]).and_then(|r| r.normalize()).unwrap());
        check("normalized rig", f, &s.pack().unwrap(), &fresh(f, None));
    }

    // A draft.
    let mut s = session();
    s.set_draft(Some(DraftSettings::default()));
    s.set_rig_json(&doc(2.8).to_string()).unwrap();
    s.pack().unwrap();
    s.set_rig_json(&doc(8.0).to_string()).unwrap();
    check("draft", 8.0, &s.pack().unwrap(), &fresh(8.0, Some(DraftSettings::default())));
}
