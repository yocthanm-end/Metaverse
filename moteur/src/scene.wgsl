// Une scène (`scene.rs`) : plusieurs objets, chacun à sa place, éclairés comme un objet seul
// (`solid.wgsl`, à la suite duquel ce fichier se lit), et les ombres qu'ils se font. La lumière ne bouge
// pas : ce que voit le soleil, et ce que chaque sommet voit du ciel, se calcule une fois (`light.wgsl`).

struct Lights {
    sun: mat4x4<f32>,
    // Entre deux lectures de l'ombre du soleil, en part de son image ; puis combien de lectures par côté.
    soft: vec4<f32>,
    // La lumière que le sol et les murs renvoient (`Room::glow`), puis 1.
    bounce: vec4<f32>,
    // Le visiteur (`Visitor`, ADR-127) : le milieu de son point lumineux, et la force de sa lumière ; le pied
    // de son avatar, et la moitié de sa largeur ; puis l'endroit où il va, et 1 tant qu'il y va. En x de
    // `body`, ce que mesure son point lumineux ; 0 quand on ne le voit pas.
    lamp: vec4<f32>,
    foot: vec4<f32>,
    goal: vec4<f32>,
    body: vec4<f32>,
};

@group(2) @binding(0) var<uniform> lights: Lights;
@group(2) @binding(1) var sun_map: texture_depth_2d;
@group(2) @binding(2) var sky_table: texture_2d<f32>;
@group(2) @binding(3) var closer: sampler_comparison;

struct Placed {
    // Les trois lignes de sa place, puis : habillé de ses images ; où en est le passage d'un niveau de
    // détail au suivant ; 1 pour celui qui s'en va ; sa première case dans la table, ou -1 avant d'y être.
    // Un avatar bouge : il n'y est jamais, et reçoit toujours la même part du ciel, en négatif aussi.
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
fn vs_scene(v: Vertex, p: Placed, @builtin(vertex_index) i: u32) -> Staged {
    let at = vec4<f32>(v.position, 1.0);
    var o: Staged;
    o.world = vec3<f32>(dot(p.x, at), dot(p.y, at), dot(p.z, at));
    o.normal = vec3<f32>(dot(p.x.xyz, v.normal), dot(p.y.xyz, v.normal), dot(p.z.xyz, v.normal));
    o.clip = frame.view_projection * vec4<f32>(o.world, 1.0);
    o.color = v.color;
    o.surface = v.surface;
    o.place = v.place;
    o.images = select(vec4<u32>(255u), v.images, p.state.x > 0.5);
    o.sky_seen = sky_seen(p.state.w, i32(i));
    o.state = p.state;
    return o;
}

fn sky_seen(first: f32, i: i32) -> f32 {
    if (first < 0.0) { return -first; }
    let cell = i32(first) + i;
    let light = textureLoad(sky_table, vec2<i32>(cell % 512, cell / 512), 0).rg;
    // La lumière qui rebondit d'un mur à l'autre arrive jusque sous les meubles.
    return 0.18 + 0.82 * light.r / max(light.g, 1e-3);
}

fn sun_seen(world: vec3<f32>, n: vec3<f32>) -> f32 {
    let angle = dot(n, frame.sun.xyz);
    if (angle <= 0.0) { return 1.0; }
    let from_sun = lights.sun * vec4<f32>(world + n * (0.004 + 0.012 * (1.0 - angle)), 1.0);
    let at = vec2<f32>(from_sun.x * 0.5 + 0.5, 0.5 - from_sun.y * 0.5);
    let many = i32(lights.soft.y);
    let first = -0.5 * (lights.soft.y - 1.0);
    var seen = 0.0;
    for (var y = 0; y < many; y++) {
        for (var x = 0; x < many; x++) {
            seen += textureSampleCompareLevel(sun_map, closer, at + (vec2<f32>(f32(x), f32(y)) + first) * lights.soft.x, from_sun.z);
        }
    }
    return seen / (lights.soft.y * lights.soft.y);
}

// Sous un avatar, le ciel se voit moins ; pas sur lui.
fn under(world: vec3<f32>, first: f32) -> f32 {
    let own = first < 0.0 && first > -1.0;
    if (lights.foot.w <= 0.0 || own) { return 1.0; }
    let away = (world - lights.foot.xyz) / lights.foot.w;
    return 1.0 - 0.6 * exp(-0.7 * dot(away.xz, away.xz) - max(away.y, 0.0));
}

fn around(o: Output, sky_seen: f32, first: f32) -> Around {
    // Le soleil ne fait qu'une lueur sur le parquet : plus serré, son reflet brûle, et montre les petits
    // carrés d'une image compressée. La pièce a les premières cases de la table.
    let smoothest = select(0.05, 0.5, first == 0.0);
    return Around(sun_seen(o.world, normalize(o.normal)), sky_seen * under(o.world, first), smoothest, lights.lamp, lights.bounce);
}

@fragment
fn fs_scene(o: Output, @location(6) sky_seen: f32, @location(7) @interpolate(flat) state: vec4<f32>) -> @location(0) vec4<f32> {
    return lit(o, around(o, sky_seen, state.w));
}

// Le même partage des pixels que `fs_passing`, pour cet objet seul.
@fragment
fn fs_scene_passing(o: Output, @location(6) sky_seen: f32, @location(7) @interpolate(flat) state: vec4<f32>) -> @location(0) vec4<f32> {
    let color = lit(o, around(o, sky_seen, state.w));
    if ((turn_of(o.clip) < state.y) == (state.z > 0.5)) { discard; }
    return color;
}

// Le visiteur sans avatar : un point lumineux, face à nous ; et, couché sur le sol, l'anneau de l'endroit où
// il va. Les meubles les cachent, comme le reste.
struct Glow {
    @builtin(position) clip: vec4<f32>,
    @location(0) at: vec2<f32>,
    @location(1) @interpolate(flat) ring: u32,
};

@vertex
fn vs_glow(@builtin(vertex_index) i: u32, @builtin(instance_index) ring: u32) -> Glow {
    let corner = vec2<f32>(f32(i & 1u), f32(i >> 1u)) * 2.0 - 1.0;
    var o: Glow;
    o.at = corner * select(1.6, 1.0, ring == 1u);
    o.ring = ring;
    var world = lights.lamp.xyz + (normalize(frame.right.xyz) * o.at.x + normalize(frame.up.xyz) * o.at.y) * lights.body.x;
    if (ring == 1u) { world = lights.goal.xyz + vec3<f32>(o.at.x, 0.0, o.at.y) * 0.16 * lights.goal.w; }
    o.clip = frame.view_projection * vec4<f32>(world, 1.0);
    return o;
}

@fragment
fn fs_glow(o: Glow) -> @location(0) vec4<f32> {
    let d = length(o.at);
    // Un cœur presque blanc, un bord doré : il se voit aussi devant un mur clair.
    let core = 1.0 - smoothstep(0.75, 1.0, d);
    let halo = 0.5 * exp(-1.9 * d * d) * (1.0 - smoothstep(1.2, 1.6, d));
    let circle = smoothstep(0.6, 0.72, d) * (1.0 - smoothstep(0.88, 1.0, d)) * 0.9;
    let cover = select(max(core, halo), circle, o.ring == 1u);
    let color = mix(vec3<f32>(1.0, 0.95, 0.8), vec3<f32>(1.0, 0.5, 0.08), select(smoothstep(0.35, 0.95, d), 0.8, o.ring == 1u));
    return vec4<f32>(select(color, encoded(color), frame.sun.w > 0.5) * cover, cover);
}
