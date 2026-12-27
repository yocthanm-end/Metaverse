// Une scène (`scene.rs`) : plusieurs objets, chacun à sa place, éclairés comme un objet seul
// (`solid.wgsl`, à la suite duquel ce fichier se lit), et les ombres qu'ils se font. La lumière ne bouge
// pas : ce que voit le soleil, et ce que voit le ciel de seize côtés, se dessine une fois, puis se lit.

struct Lights {
    sun: mat4x4<f32>,
    skies: array<mat4x4<f32>, 16>,
    toward: array<vec4<f32>, 16>,
    // Entre deux lectures de l'ombre du soleil, en part de son image ; puis combien de lectures par côté.
    soft: vec4<f32>,
};

@group(2) @binding(0) var<uniform> lights: Lights;
@group(2) @binding(1) var sun_map: texture_depth_2d;
@group(2) @binding(2) var sky_maps: texture_depth_2d_array;
@group(2) @binding(3) var closer: sampler_comparison;

struct Placed {
    // Les trois lignes de sa place, puis : habillé de ses images ; où en est le passage d'un niveau de
    // détail au suivant ; 1 pour celui qui s'en va.
    @location(6) x: vec4<f32>,
    @location(7) y: vec4<f32>,
    @location(8) z: vec4<f32>,
    @location(9) state: vec4<f32>,
};

struct Staged {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) surface: vec2<f32>,
    @location(4) place: vec2<f32>,
    @location(5) @interpolate(flat) images: vec4<u32>,
    // La part du ciel que les objets ne cachent pas.
    @location(6) sky_seen: f32,
    @location(7) @interpolate(flat) state: vec4<f32>,
};

@vertex
fn vs_scene(v: Vertex, p: Placed) -> Staged {
    let at = vec4<f32>(v.position, 1.0);
    var o: Staged;
    o.world = vec3<f32>(dot(p.x, at), dot(p.y, at), dot(p.z, at));
    o.normal = vec3<f32>(dot(p.x.xyz, v.normal), dot(p.y.xyz, v.normal), dot(p.z.xyz, v.normal));
    o.clip = frame.view_projection * vec4<f32>(o.world, 1.0);
    o.color = v.color;
    o.surface = v.surface;
    o.place = v.place;
    o.images = select(vec4<u32>(255u), v.images, p.state.x > 0.5);
    o.sky_seen = sky_seen(o.world, normalize(o.normal));
    o.state = p.state;
    return o;
}

// Où ce point tombe dans l'image d'une lumière, et à quelle profondeur.
fn in_light(light: mat4x4<f32>, world: vec3<f32>) -> vec3<f32> {
    let at = light * vec4<f32>(world, 1.0);
    return vec3<f32>(at.x * 0.5 + 0.5, 0.5 - at.y * 0.5, at.z);
}

fn sky_seen(world: vec3<f32>, n: vec3<f32>) -> f32 {
    // Un peu au-dessus de la surface : elle ne se cache pas elle-même.
    let from = world + n * 0.03;
    var seen = 0.0;
    var whole = 0.0;
    for (var i = 0; i < 16; i++) {
        // Ce qui arrive de biais éclaire moins ; le dessous d'un meuble voit encore un peu ce qui l'entoure.
        let weight = max(dot(n, lights.toward[i].xyz), 0.0) + 0.05;
        let at = in_light(lights.skies[i], from);
        seen += weight * textureSampleCompareLevel(sky_maps, closer, at.xy, i, at.z);
        whole += weight;
    }
    // La lumière qui rebondit d'un mur à l'autre arrive jusque sous les meubles.
    return 0.18 + 0.82 * seen / whole;
}

fn sun_seen(world: vec3<f32>, n: vec3<f32>) -> f32 {
    let angle = dot(n, frame.sun.xyz);
    if (angle <= 0.0) { return 1.0; }
    let at = in_light(lights.sun, world + n * (0.004 + 0.012 * (1.0 - angle)));
    let many = i32(lights.soft.y);
    let first = -0.5 * (lights.soft.y - 1.0);
    var seen = 0.0;
    for (var y = 0; y < many; y++) {
        for (var x = 0; x < many; x++) {
            seen += textureSampleCompareLevel(sun_map, closer, at.xy + (vec2<f32>(f32(x), f32(y)) + first) * lights.soft.x, at.z);
        }
    }
    return seen / (lights.soft.y * lights.soft.y);
}

@fragment
fn fs_scene(o: Output, @location(6) sky_seen: f32) -> @location(0) vec4<f32> {
    return lit(o, sun_seen(o.world, normalize(o.normal)), sky_seen);
}

// Le même partage des pixels que `fs_passing`, pour cet objet seul.
@fragment
fn fs_scene_passing(o: Output, @location(6) sky_seen: f32, @location(7) @interpolate(flat) state: vec4<f32>) -> @location(0) vec4<f32> {
    let color = lit(o, sun_seen(o.world, normalize(o.normal)), sky_seen);
    if ((turn_of(o.clip) < state.y) == (state.z > 0.5)) { discard; }
    return color;
}
