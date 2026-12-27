// Les objets pleins (ADR-049) : des triangles cachés par la profondeur, éclairés par une lumière et
// par le ciel. Tout se calcule en lumière linéaire ; les couleurs ne vont à l'écran qu'à la fin.
// Les conventions et la même formule de rendu des couleurs sont dans `solid.rs`.

struct Frame {
    view_projection: mat4x4<f32>,
    eye: vec4<f32>,
    // La direction vers la lumière, et sa force.
    sun: vec4<f32>,
    // La lumière du ciel ; w vaut 1 quand l'écran attend du sRGB déjà codé.
    sky: vec4<f32>,
    // La lumière renvoyée par le sol.
    ground: vec4<f32>,
};

@group(0) @binding(0) var<uniform> frame: Frame;

struct Vertex {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
};

struct Output {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
};

@vertex
fn vs(v: Vertex) -> Output {
    var o: Output;
    o.clip = frame.view_projection * vec4<f32>(v.position, 1.0);
    o.world = v.position;
    o.normal = v.normal;
    o.color = v.color;
    return o;
}

// Khronos PBR Neutral : la même formule que `solid::neutral`.
fn neutral(c: vec3<f32>) -> vec3<f32> {
    let start = 0.8 - 0.04;
    let low = min(c.r, min(c.g, c.b));
    let offset = select(0.04, low - 6.25 * low * low, low < 0.08);
    let color = c - vec3<f32>(offset);
    let peak = max(color.r, max(color.g, color.b));
    if (peak < start) { return color; }
    let d = 1.0 - start;
    let new_peak = 1.0 - d * d / (peak + d - start);
    let g = 1.0 - 1.0 / (0.15 * (peak - new_peak) + 1.0);
    return mix(color * new_peak / peak, vec3<f32>(new_peak), g);
}

fn encoded(c: vec3<f32>) -> vec3<f32> {
    let x = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
    return select(1.055 * pow(x, vec3<f32>(1.0 / 2.4)) - 0.055, x * 12.92, x <= vec3<f32>(0.0031308));
}

@fragment
fn fs(o: Output) -> @location(0) vec4<f32> {
    let n = normalize(o.normal);
    let to_eye = normalize(frame.eye.xyz - o.world);
    let to_sun = frame.sun.xyz;
    // La lumière directe, celle du ciel et du sol, et un léger reflet.
    let direct = max(dot(n, to_sun), 0.0) * frame.sun.w;
    let around = mix(frame.ground.rgb, frame.sky.rgb, n.y * 0.5 + 0.5);
    let shine = pow(max(dot(n, normalize(to_sun + to_eye)), 0.0), 48.0) * 0.12 * frame.sun.w;
    let light = neutral(o.color * (direct + around) + vec3<f32>(shine));
    return vec4<f32>(select(light, encoded(light), frame.sky.w > 0.5), 1.0);
}
