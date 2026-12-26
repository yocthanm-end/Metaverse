// L'objet au loin (PLAN-3D, étape 8) : dessiné d'abord dans une petite image, dont chaque carré
// devient un point, comme les pixels d'une page dans la vue points (`mosaic.rs`). La carte graphique
// lit elle-même la petite image : rien ne revient au processeur, et rien n'a une image de retard.

struct Far {
    // La demi-largeur et la demi-hauteur du carré de l'objet, à l'écran ; le rayon du plus petit
    // point, dans la même mesure en hauteur ; 1 quand l'écran attend du sRGB déjà codé.
    square: vec2<f32>,
    least: f32,
    encode: f32,
    // Deux grilles : côté, opacité ; puis le côté de la petite image, et ce qui ne sert pas.
    first: vec2<f32>,
    second: vec2<f32>,
    side: vec4<f32>,
};

@group(0) @binding(0) var<uniform> far: Far;
@group(0) @binding(1) var small: texture_2d<f32>;

struct Output {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
};

@vertex
fn vs(@builtin(vertex_index) vi: u32, @builtin(instance_index) instance: u32) -> Output {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(-1.0, 1.0),
        vec2<f32>(-1.0, 1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
    );
    let before = u32(far.first.x) * u32(far.first.x);
    var grid = far.first;
    var i = instance;
    if (instance >= before) {
        grid = far.second;
        i = instance - before;
    }
    let count = u32(grid.x);
    let cell = vec2<u32>(i % count, i / count);
    // La couleur moyenne du carré, et la part de ce carré que l'objet couvre.
    let wide = u32(far.side.x) / count;
    var sum = vec4<f32>(0.0);
    for (var y = 0u; y < wide; y++) {
        for (var x = 0u; x < wide; x++) {
            sum += textureLoad(small, vec2<i32>(cell * wide + vec2<u32>(x, y)), 0);
        }
    }
    let cover = sum.a / f32(wide * wide);
    let margin = 1.6;
    let middle = (vec2<f32>(cell) + 0.5) / grid.x * 2.0 - 1.0;
    let half_cell = far.square / grid.x;
    let radius = half_cell * max(1.0, far.least / half_cell.y);
    var o: Output;
    // Un carré vide n'est pas dessiné : ses six coins tombent au même endroit.
    let shown = select(0.0, margin, cover * grid.y > 0.004);
    o.clip = vec4<f32>(middle * vec2<f32>(1.0, -1.0) * far.square + corners[vi] * shown * radius, 0.0, 1.0);
    o.uv = corners[vi] * margin;
    // Un barreau ne couvre presque rien de son carré : son point reste pourtant visible.
    o.color = vec4<f32>(sum.rgb / max(sum.a, 0.001), min(sqrt(cover) * 1.4, 1.0) * grid.y);
    return o;
}

fn encoded(c: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3<f32>(0.0031308));
}

// Le même disque et le même halo que `renderer.wgsl`, posés sur le ciel au lieu d'un fond noir : ils
// le cachent à mesure, sans s'ajouter à sa lumière.
@fragment
fn fs(o: Output) -> @location(0) vec4<f32> {
    let d = length(o.uv);
    let a = clamp(smoothstep(1.0, 0.55, d) + exp(-d * d * 2.2) * 0.3, 0.0, 1.0) * o.color.a;
    let color = clamp(o.color.rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(select(color, encoded(color), far.encode > 0.5), a);
}
