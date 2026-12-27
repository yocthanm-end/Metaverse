//! Les dessins (`.wgsl`) se lisent, sont valides, et se traduisent pour WebGL 2 : une faute se voit ici en
//! une seconde, et non sur un écran noir après la construction du moteur.

use naga::back::glsl;
use naga::valid::{Capabilities, ValidationFlags, Validator};

fn check(name: &str, source: &str) -> usize {
    let module = naga::front::wgsl::parse_str(source).unwrap_or_else(|e| panic!("{name} : {}", e.emit_to_string(source)));
    let info = Validator::new(ValidationFlags::all(), Capabilities::empty()).validate(&module).unwrap_or_else(|e| panic!("{name} : {}", e.emit_to_string(source)));
    for entry in &module.entry_points {
        let options = glsl::Options { version: glsl::Version::new_gles(300), ..Default::default() };
        let pipeline = glsl::PipelineOptions { shader_stage: entry.stage, entry_point: entry.name.clone(), multiview: None };
        let mut written = String::new();
        glsl::Writer::new(&mut written, &module, &info, &options, &pipeline, naga::proc::BoundsCheckPolicies::default())
            .and_then(|mut writer| writer.write())
            .unwrap_or_else(|e| panic!("{name}, {} ne passe pas en WebGL 2 : {e}", entry.name));
    }
    module.entry_points.len()
}

#[test]
fn every_drawing_is_valid_and_reaches_webgl() {
    let solid = include_str!("../src/solid.wgsl");
    assert!(check("solid.wgsl", solid) >= 9);
    // La scène se lit à la suite d'un objet seul (`renderer/stage.rs`).
    assert!(check("scene.wgsl", &[solid, include_str!("../src/scene.wgsl")].concat()) >= 12);
    for (name, source) in [("far.wgsl", include_str!("../src/far.wgsl")), ("renderer.wgsl", include_str!("../src/renderer.wgsl")), ("light.wgsl", include_str!("../src/light.wgsl"))] {
        assert!(check(name, source) >= 1);
    }
}
