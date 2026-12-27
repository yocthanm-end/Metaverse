// La lumière d'une scène, une direction à la fois (`renderer/stage.rs`) : d'abord ce que voit cette lumière,
// en profondeur ; puis chaque sommet de la scène note s'il la voit, dans sa case d'une grande table. Fait
// une fois, tant que rien ne bouge ; `scene.wgsl` relit la table.

struct Light {
    view: mat4x4<f32>,
    // D'où elle vient ; w : combien de lignes a la table.
    toward: vec4<f32>,
};

@group(0) @binding(0) var<uniform> light: Light;
@group(1) @binding(0) var seen_from: texture_depth_2d;
@group(1) @binding(1) var closer: sampler_comparison;

@vertex
fn vs(@location(0) position: vec3<f32>, @location(6) x: vec4<f32>, @location(7) y: vec4<f32>, @location(8) z: vec4<f32>) -> @builtin(position) vec4<f32> {
    let at = vec4<f32>(position, 1.0);
    return light.view * vec4<f32>(dot(x, at), dot(y, at), dot(z, at), 1.0);
}

struct Gathered {
    @builtin(position) clip: vec4<f32>,
    // Ce que ce sommet reçoit de cette lumière, puis ce qu'il en recevrait si rien ne la cachait.
    @location(0) @interpolate(flat) light: vec4<f32>,
};

@vertex
fn vs_gather(@builtin(vertex_index) i: u32, @location(0) position: vec3<f32>, @location(1) normal: vec3<f32>, @location(6) x: vec4<f32>, @location(7) y: vec4<f32>, @location(8) z: vec4<f32>, @location(9) state: vec4<f32>) -> Gathered {
    let at = vec4<f32>(position, 1.0);
    let n = normalize(vec3<f32>(dot(x.xyz, normal), dot(y.xyz, normal), dot(z.xyz, normal)));
    // Un peu au-dessus de la surface : elle ne se cache pas elle-même.
    let above = vec3<f32>(dot(x, at), dot(y, at), dot(z, at)) + n * 0.015;
    let from_light = light.view * vec4<f32>(above, 1.0);
    // Ce qui arrive de biais éclaire moins ; le dessous d'un meuble voit encore un peu ce qui l'entoure.
    let weight = max(dot(n, light.toward.xyz), 0.0) + 0.05;
    let seen = textureSampleCompareLevel(seen_from, closer, vec2<f32>(from_light.x * 0.5 + 0.5, 0.5 - from_light.y * 0.5), from_light.z);
    let cell = u32(state.w) + i;
    var o: Gathered;
    o.clip = vec4<f32>((f32(cell % 512u) + 0.5) / 256.0 - 1.0, 1.0 - (f32(cell / 512u) + 0.5) / light.toward.w * 2.0, 0.0, 1.0);
    o.light = vec4<f32>(seen * weight, weight, 0.0, 0.0);
    return o;
}

@fragment
fn fs_gather(o: Gathered) -> @location(0) vec4<f32> {
    return o.light;
}
