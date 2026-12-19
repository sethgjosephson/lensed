// An f-number below the lens's wide open one renders at the wide open f-number, and the session's rig warnings say so; no test makes a GPU device.

use lensed_session::Session;
use serde_json::{json, Value};

fn lens_file(path: &str) -> Value {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    serde_json::from_str(&std::fs::read_to_string(root.join(path)).unwrap()).unwrap()
}

// The rig warnings of a session that renders the double Gauss at f-number `n`.
fn warnings_at(n: f64) -> Vec<String> {
    let mut doc = lens_file("lenses/dgauss.50mm.json");
    doc["iris"]["fNumber"] = json!(n);
    let mut session = Session::deferred(None, false);
    session.set_rig_json(&doc.to_string()).unwrap();
    session.rig_warnings().to_vec()
}

#[test]
fn an_f_number_below_wide_open_is_named_with_the_f_number_rendered() {
    let rig = lensed_core::Rig::from_value(&lens_file("lenses/dgauss.50mm.json")).unwrap();
    let para = lensed_core::sensor::paraxial_trace(&rig.lens, lensed_core::rig::AUTO_FOCUS_LAMBDA_NM).unwrap();
    let open = lensed_core::iris::open_f_number(&rig.lens, &para);
    let below = warnings_at(1.0);
    let line = below.iter().find(|w| w.starts_with("iris.fNumber: ")).unwrap_or_else(|| panic!("no f-number warning in {below:?}"));
    assert!(line.starts_with("iris.fNumber: f/1 is below the lens's wide open f/"), "{line}");
    let rendered = line.rsplit("rendered at f/").next().unwrap().parse::<f64>().unwrap();
    assert!((rendered - open).abs() < 0.01, "rendered at f/{rendered}, wide open f/{open}");
    // At or above wide open the iris closes as asked and nothing is named.
    for n in [open, open + 0.5, 8.0] {
        let w = warnings_at(n);
        assert!(!w.iter().any(|w| w.starts_with("iris.fNumber")), "f/{n}: {w:?}");
    }
}
