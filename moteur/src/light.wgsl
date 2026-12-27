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
// Où est chaque sommet ; et, autant de lignes plus bas, de quel côté il regarde.
@group(1) @binding(2) var spots: texture_2d<f32>;

@vertex
fn vs(@location(0) position: vec3<f32>, @location(6) x: vec4<f32>, @location(7) y: vec4<f32>, @location(8) z: vec4<f32>) -> @builtin(position) vec4<f32> {
    let at = vec4<f32>(position, 1.0);
    return light.view * vec4<f32>(dot(x, at), dot(y, at), dot(z, at), 1.0);
}

// Toute la table à la fois : un triangle plus grand qu'elle.
@vertex
fn vs_table(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

// Une case : ce que son sommet reçoit de cette lumière, puis ce qu'il en recevrait si rien ne la cachait.
@fragment
fn fs_table(@builtin(position) clip: vec4<f32>) -> @location(0) vec4<f32> {
    let cell = vec2<i32>(clip.xy);
    let n = textureLoad(spots, cell + vec2<i32>(0, i32(light.toward.w)), 0).xyz;
    // Un peu au-dessus de la surface : elle ne se cache pas elle-même.
    let above = textureLoad(spots, cell, 0).xyz + n * 0.015;
    let at = light.view * vec4<f32>(above, 1.0);
    // Ce qui arrive de biais éclaire moins ; le dessous d'un meuble voit encore un peu ce qui l'entoure.
    let weight = max(dot(n, light.toward.xyz), 0.0) + 0.05;
    let seen = textureSampleCompareLevel(seen_from, closer, vec2<f32>(at.x * 0.5 + 0.5, 0.5 - at.y * 0.5), at.z);
    return vec4<f32>(seen * weight, weight, 0.0, 0.0);
}
