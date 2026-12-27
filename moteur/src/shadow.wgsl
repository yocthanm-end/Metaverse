// Ce que voit une lumière : la profondeur seule (`scene.wgsl` la relit).
@group(0) @binding(0) var<uniform> light: mat4x4<f32>;

@vertex
fn vs(@location(0) position: vec3<f32>, @location(6) x: vec4<f32>, @location(7) y: vec4<f32>, @location(8) z: vec4<f32>) -> @builtin(position) vec4<f32> {
    let at = vec4<f32>(position, 1.0);
    return light * vec4<f32>(dot(x, at), dot(y, at), dot(z, at), 1.0);
}
