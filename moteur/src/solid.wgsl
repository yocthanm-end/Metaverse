// Les objets pleins (ADR-049) : des triangles cachés par la profondeur, éclairés par le soleil et par
// une image du ciel (`sky.rs`), selon leur matière : le modèle « métal et rugosité » de glTF 2.0. Tout se calcule en lumière linéaire ; les couleurs ne vont à l'écran qu'à la fin.
// Les conventions et la même formule de rendu des couleurs sont dans `solid.rs`.

struct Frame {
    view_projection: mat4x4<f32>,
    // w : la part de l'objet encore visible, quand il s'efface au loin.
    eye: vec4<f32>,
    // La direction vers le soleil ; w vaut 1 quand l'écran attend du sRGB déjà codé.
    sun: vec4<f32>,
    // w vaut 1 quand les images de l'objet sont prêtes ; avant, sa matière unie.
    sun_color: vec4<f32>,
    // Le regard au milieu de l'écran, puis vers son bord droit et son bord haut. middle.w : où en est
    // le passage d'un niveau de détail au suivant, de 0 à 1 ; right.w vaut 1 pour celui qui s'en va ;
    // up.w : le plus petit point de matière, en pixels de l'écran.
    middle: vec4<f32>,
    right: vec4<f32>,
    up: vec4<f32>,
    // Dans la matière : l'endroit de l'image par où l'on est entré ; ce qui sépare deux points, en mètres ;
    // combien il y en a dans chaque sens. Puis la couleur de cette matière ; w vaut 1 si l'image la donne.
    matter: vec4<f32>,
    tint: vec4<f32>,
};

@group(0) @binding(0) var<uniform> frame: Frame;
// Les couches de `sky.rs` : six rugosités, puis la lumière reçue par une surface mate.
@group(0) @binding(1) var sky: texture_2d_array<f32>;
@group(0) @binding(2) var smooth_sky: sampler;
// Les images de la matière dessinée : la couleur, le relief, la surface.
@group(1) @binding(0) var color_image: texture_2d<f32>;
@group(1) @binding(1) var relief_image: texture_2d<f32>;
@group(1) @binding(2) var surface_image: texture_2d<f32>;
@group(1) @binding(3) var smooth_image: sampler;
const ROUGH = 6;
const PI = 3.14159265;

struct Vertex {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    // La rugosité, puis le métal.
    @location(3) surface: vec2<f32>,
    // La place sur les images ; leurs numéros, 255 quand il n'y en a pas.
    @location(4) place: vec2<f32>,
    @location(5) images: vec4<u32>,
};

struct Output {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) surface: vec2<f32>,
    @location(4) place: vec2<f32>,
    @location(5) @interpolate(flat) images: vec4<u32>,
};

@vertex
fn vs(v: Vertex) -> Output {
    var o: Output;
    o.clip = frame.view_projection * vec4<f32>(v.position, 1.0);
    o.world = v.position;
    o.normal = v.normal;
    o.color = v.color;
    o.surface = v.surface;
    o.place = v.place;
    o.images = v.images;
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

fn sky_layer(direction: vec3<f32>, layer: i32) -> vec3<f32> {
    let place = vec2<f32>(atan2(direction.x, direction.z) / (2.0 * PI), acos(clamp(direction.y, -1.0, 1.0)) / PI);
    return textureSampleLevel(sky, smooth_sky, place, layer, 0.0).rgb;
}

struct Behind {
    @builtin(position) clip: vec4<f32>,
    @location(0) direction: vec3<f32>,
};

// Le ciel derrière l'objet : un triangle plus grand que l'écran.
@vertex
fn vs_sky(@builtin(vertex_index) i: u32) -> Behind {
    let corner = vec2<f32>(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0);
    var o: Behind;
    o.clip = vec4<f32>(corner, 1.0, 1.0);
    o.direction = frame.middle.xyz + corner.x * frame.right.xyz + corner.y * frame.up.xyz;
    return o;
}

// Flou, comme derrière un objet photographié de près : la couche d'une rugosité de 0,4.
@fragment
fn fs_sky(o: Behind) -> @location(0) vec4<f32> {
    return vec4<f32>(blurred(o), 1.0);
}

fn blurred(o: Behind) -> vec3<f32> {
    return shown(sky_layer(normalize(o.direction), 2)).rgb;
}

// L'objet s'efface au loin : le même ciel, posé par-dessus lui.
@fragment
fn fs_veil(o: Behind) -> @location(0) vec4<f32> {
    return vec4<f32>(blurred(o), 1.0 - frame.eye.w);
}

fn shown(light: vec3<f32>) -> vec4<f32> {
    let color = neutral(light);
    return vec4<f32>(select(color, encoded(color), frame.sun.w > 0.5), 1.0);
}

// Le côté de la surface, avec le relief de son image. Les deux directions de l'image sur la surface
// se lisent d'un pixel au suivant : rien de plus à garder dans le fichier.
fn embossed(o: Output, relief: vec2<f32>) -> vec3<f32> {
    let n = normalize(o.normal);
    let across = cross(dpdy(o.world), n);
    let along = cross(n, dpdx(o.world));
    let right = dpdx(o.place);
    let down = dpdy(o.place);
    let t = across * right.x + along * down.x;
    let b = across * right.y + along * down.y;
    // WebGPU et WebGL ne comptent pas les lignes dans le même sens : le signe les met d'accord.
    let scale = sign(dot(dpdx(o.world), across)) * inverseSqrt(max(max(dot(t, t), dot(b, b)), 1e-30));
    let height = sqrt(max(1.0 - dot(relief, relief), 0.0));
    // Dans glTF, le vert monte, et la place sur l'image descend.
    return normalize((t * relief.x - b * relief.y) * scale + n * height);
}

// D'un niveau de détail au suivant : chaque pixel passe à son tour, selon un semis régulier (Jimenez,
// 2014). Les deux niveaux se partagent les pixels : ni trou, ni transparence à trier.
@fragment
fn fs_passing(o: Output) -> @location(0) vec4<f32> {
    let color = lit(o, alone());
    if ((turn_of(o.clip) < frame.middle.w) == (frame.right.w > 0.5)) { discard; }
    return color;
}

fn turn_of(clip: vec4<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(floor(clip.xy), vec2<f32>(0.06711056, 0.00583715))));
}

@fragment
fn fs(o: Output) -> @location(0) vec4<f32> {
    return lit(o, alone());
}

// La matière vue de tout près (`detail::grain`) : chaque point de ses images devient une bille à sa
// couleur ; en s'approchant encore, quatre plus petites la remplacent, chacune un peu différente.
struct Grain {
    // De 0, une surface lisse, à 1, des points.
    shown: f32,
    color: vec3<f32>,
    // La pente de la bille, dans les deux sens de l'image.
    tilt: vec2<f32>,
};

fn chance(cell: vec2<f32>) -> f32 {
    let at = vec2<u32>(vec2<i32>(cell));
    var h = (at.x * 2654435761u) ^ (at.y * 2246822519u);
    h = (h ^ (h >> 15u)) * 739982445u;
    h = h ^ (h >> 12u);
    return f32(h & 65535u) / 65535.0;
}

fn vary(at: vec2<f32>) -> f32 {
    return 0.86 + 0.28 * chance(floor(at));
}

// Une bille dans son carré : sa pente, et ce qu'elle en couvre. `pixel` : ce que mesure un pixel.
fn bead(at: vec2<f32>, pixel: f32) -> vec3<f32> {
    let away = fract(at) * 2.0 - 1.0;
    let cover = 1.0 - smoothstep(0.94 - 2.0 * pixel, 0.94 + pixel, length(away));
    return vec3<f32>(away * cover * 0.7, cover);
}

// Entre les billes, l'ombre ; elles sont plus claires d'autant, pour que la matière ne s'assombrisse pas.
fn lightness(cover: f32) -> f32 {
    return 0.3 + 1.0 * cover;
}

// La couleur de l'image au milieu de la bille.
fn bead_color(place: vec2<f32>, many: f32) -> vec3<f32> {
    let middle = (floor(place * many) + 0.5) / many;
    return textureSampleLevel(color_image, smooth_image, middle / vec2<f32>(textureDimensions(color_image)), 0.0).rgb;
}

// `place` : l'endroit sur l'image, compté en points de celle-ci.
fn grain(place: vec2<f32>) -> Grain {
    let step = max(length(dpdx(place)), length(dpdy(place)));
    // Un point de l'image, compté en plus petits points de matière.
    let wide = 1.0 / max(step * frame.up.w, 1e-9);
    var g = Grain(smoothstep(0.6, 1.1, wide), vec3<f32>(0.0), vec2<f32>(0.0));
    if (g.shown > 0.0) {
        let level = log2(max(wide, 1.0));
        let whole = min(floor(level), 12.0);
        let many = f32(1u << u32(whole));
        // Les quatre suivantes arrivent quand il y a la place.
        let coming = smoothstep(0.55, 1.0, level - whole);
        let now = bead(place * many, step * many);
        let next = bead(place * many * 2.0, step * many * 2.0);
        // Chacune varie un peu, comme la bille dont elle vient.
        let parent = select(vary(place * many * 0.5), 1.0, whole < 0.5);
        let own = select(vary(place * many), 1.0, whole < 0.5);
        g.color = mix(bead_color(place, many) * parent * own * lightness(now.z), bead_color(place, many * 2.0) * own * vary(place * many * 2.0) * lightness(next.z), coming);
        g.tilt = mix(now.xy, next.xy, coming);
    }
    return g;
}

// Ce qui entoure un objet, dans une scène.
struct Around {
    // La part de leur lumière que rien ne cache.
    sun_seen: f32,
    sky_seen: f32,
    // Le reflet du soleil n'est jamais plus serré que cette rugosité.
    smoothest: f32,
    // Où est le point lumineux d'un visiteur (`Visitor`, ADR-127), et sa force ; 0 quand il n'y en a pas.
    lamp: vec4<f32>,
    // La lumière que le sol et les murs renvoient ; w vaut 1 dans une pièce.
    bounce: vec4<f32>,
};

// Un objet seul. Sous 0,05, l'éclat du soleil serait plus petit qu'un pixel et scintillerait.
fn alone() -> Around {
    return Around(1.0, 1.0, 0.05, vec4<f32>(0.0), vec4<f32>(0.0));
}

fn lit(o: Output, around: Around) -> vec4<f32> {
    // Les parenthèses comptent : sans elles, WebGPU lit « < » comme le début d'un type.
    let has = select(vec3<bool>(false), (o.images.xyz < vec3<u32>(255u)), frame.sun_color.w > 0.5);
    // Lues même quand elles ne servent pas : une image ne se lit pas derrière une condition.
    let painted = textureSample(color_image, smooth_image, o.place).rgb;
    let relief = textureSample(relief_image, smooth_image, o.place).ra * 2.0 - 1.0;
    let worn = textureSample(surface_image, smooth_image, o.place).rgb;
    let points = grain(o.place * vec2<f32>(textureDimensions(color_image)));
    let shown_points = select(0.0, points.shown, has.x);
    let base = mix(select(o.color, painted, has.x), points.color, shown_points);
    // Le vert du relief monte, la place sur l'image descend.
    let slope = select(vec2<f32>(0.0), relief, has.y) + points.tilt * vec2<f32>(1.0, -1.0) * shown_points;
    let n = select(normalize(o.normal), embossed(o, slope), has.y || shown_points > 0.0);
    let surface = select(vec3<f32>(1.0, o.surface), worn, has.z);
    let to_eye = normalize(frame.eye.xyz - o.world);
    let to_sun = frame.sun.xyz;
    let halfway = normalize(to_sun + to_eye);
    let eye_angle = clamp(dot(n, to_eye), 0.001, 1.0);
    let sun_angle = max(dot(n, to_sun), 0.0);
    let roughness = clamp(surface.y, 0.05, 1.0);
    let metal = surface.z;
    // Un métal n'a que des reflets, à sa couleur ; le reste reflète 4 % et montre sa couleur.
    let matte = base * (1.0 - metal);
    let mirror = mix(vec3<f32>(0.04), base, metal);

    // Le soleil : GGX, Smith et Schlick, les formules de glTF 2.0 (annexe B).
    let sun_rough = max(roughness, around.smoothest);
    let a = sun_rough * sun_rough;
    let a2 = a * a;
    let facing = max(dot(n, halfway), 0.0);
    let bump = facing * facing * (a2 - 1.0) + 1.0;
    let spread = a2 / (PI * bump * bump);
    let masking = 0.5 / (sun_angle * sqrt(eye_angle * eye_angle * (1.0 - a2) + a2) + eye_angle * sqrt(sun_angle * sun_angle * (1.0 - a2) + a2));
    let grazing = pow(1.0 - max(dot(to_eye, halfway), 0.0), 5.0);
    let sun_mirror = mirror + (1.0 - mirror) * grazing;
    let sunlight = (matte / PI * (1.0 - sun_mirror) + sun_mirror * spread * masking) * frame.sun_color.rgb * sun_angle;

    // Le ciel : la couche de sa rugosité pour le reflet, la dernière pour la surface mate.
    let level = roughness * f32(ROUGH - 1);
    let below = i32(floor(level));
    let reflected = reflect(-to_eye, n);
    let mirrored = mix(sky_layer(reflected, below), sky_layer(reflected, min(below + 1, ROUGH - 1)), fract(level));
    // Dans une pièce, le ciel n'est qu'au-dessus : à hauteur d'horizon, il y a les autres murs.
    let above = mix(1.0, 0.65 + 0.3 * n.y, around.bounce.w);
    let reflection = mix(mirrored, around.bounce.rgb, around.bounce.w * (1.0 - smoothstep(0.1, 0.7, reflected.y)));
    // La part du reflet qui arrive à l'œil : l'approximation de Karis (Unreal, 2014), sans image de plus.
    let r = roughness * vec4<f32>(-1.0, -0.0275, -0.572, 0.022) + vec4<f32>(1.0, 0.0425, 1.04, -0.04);
    let k = min(r.x * r.x, exp2(-9.28 * eye_angle)) * r.x + r.y;
    let share = mirror * (-1.04 * k + r.z) + (1.04 * k + r.w);
    // Le ciel n'entre pas dans les creux que l'image de surface met à l'ombre.
    let skylight = surface.x * (matte * (1.0 - share) * sky_layer(n, ROUGH) * above + share * reflection);

    // Le reste vient du sol et des murs, moins dans un recoin.
    let bounced = matte * around.bounce.rgb * (surface.x * (1.0 - above) * (0.3 + 0.7 * around.sky_seen));

    let to_lamp = around.lamp.xyz - o.world;
    let lamp_far = dot(to_lamp, to_lamp);
    let lamplight = matte * vec3<f32>(1.0, 0.7, 0.38) * (around.lamp.w * max(dot(n, to_lamp), 0.0) * inverseSqrt(max(lamp_far, 1e-4)) / (lamp_far + 0.2));

    return shown(sunlight * around.sun_seen + skylight * around.sky_seen + bounced + lamplight);
}

// Dans la matière (ADR-124) : l'œil a passé la surface. Autour de lui, des points à la couleur de
// l'endroit où il est entré, chacun à sa place dans l'objet ; au bout, la paroi par où l'on ressort.
struct Bead {
    @builtin(position) clip: vec4<f32>,
    @location(0) at: vec2<f32>,
    // Où lire sa couleur ; puis sa clarté, et la part que la brume en cache.
    @location(1) @interpolate(flat) place: vec2<f32>,
    @location(2) @interpolate(flat) shade: vec2<f32>,
};

fn chances(cell: vec3<i32>) -> vec4<f32> {
    let at = vec3<u32>(cell);
    var h = (at.x * 2654435761u) ^ (at.y * 2246822519u) ^ (at.z * 3266489917u);
    h = (h ^ (h >> 15u)) * 739982445u;
    h = (h ^ (h >> 12u)) * 695872825u;
    h = h ^ (h >> 15u);
    let more = (h ^ (h >> 11u)) * 2654435761u;
    return vec4<f32>(vec4<u32>(h & 1023u, (h >> 10u) & 1023u, (h >> 20u) & 1023u, more >> 22u)) / 1023.0;
}

// Jusqu'où l'on voit dans la matière : un peu plus de la moitié du cube de points.
fn sight() -> f32 {
    return frame.matter.z * frame.matter.w * 0.58;
}

fn haze(away: f32) -> f32 {
    return smoothstep(0.1, 1.0, away / sight());
}

fn matter_color(place: vec2<f32>, level: f32) -> vec3<f32> {
    let painted = textureSampleLevel(color_image, smooth_image, place, level).rgb;
    return select(frame.tint.rgb, painted, frame.tint.w * frame.sun_color.w > 0.5);
}

fn deep() -> vec3<f32> {
    return matter_color(frame.matter.xy, 5.0) * 0.4;
}

@vertex
fn vs_bead(@builtin(vertex_index) corner: u32, @builtin(instance_index) instance: u32) -> Bead {
    // Un seul triangle autour de chaque point : deux fois moins de travail qu'un carré.
    var corners = array<vec2<f32>, 3>(vec2<f32>(-1.7321, -1.0), vec2<f32>(1.7321, -1.0), vec2<f32>(0.0, 2.0));
    let wide = frame.matter.z;
    let many = i32(frame.matter.w);
    let i = i32(instance);
    // Le cube suit l'œil, un peu en avant ; chaque point garde sa place dans l'objet.
    let forward = normalize(frame.middle.xyz);
    let first = vec3<i32>(floor((frame.eye.xyz + forward * sight() * 0.55) / wide)) - vec3<i32>(many / 2);
    let turn = vec3<i32>(i % many, (i / many) % many, i / (many * many));
    let cell = first + (((turn - first) % many) + many) % many;
    let luck = chances(cell);
    let own = chances(cell + vec3<i32>(7919));
    let middle = (vec3<f32>(cell) + luck.xyz) * wide;
    let away = distance(middle, frame.eye.xyz);
    // Un point que l'œil traverse rapetisse : il ne se coupe pas d'un coup.
    let size = wide * (0.06 + 0.13 * luck.w * luck.w) * smoothstep(0.3, 2.5, away / wide);
    let at = corners[corner] * 1.15;
    let seen = away < sight() && dot(middle - frame.eye.xyz, forward) > 0.0;
    var o: Bead;
    o.clip = frame.view_projection * vec4<f32>(middle + (normalize(frame.right.xyz) * at.x + normalize(frame.up.xyz) * at.y) * size, 1.0);
    if (!seen) { o.clip = vec4<f32>(2.0, 2.0, 2.0, 1.0); }
    o.at = at;
    o.place = frame.matter.xy + (own.xy - 0.5) * 0.02;
    o.shade = vec2<f32>(0.55 + 0.9 * own.z, haze(away));
    return o;
}

@fragment
fn fs_bead(o: Bead) -> @location(0) vec4<f32> {
    let from_middle = length(o.at);
    let edge = max(fwidth(from_middle), 1e-4);
    let cover = 1.0 - smoothstep(1.0 - edge, 1.0 + edge, from_middle);
    if (cover <= 0.0) { discard; }
    // Une petite bille, éclairée comme l'objet : le soleil d'un côté, un peu de jour partout.
    let depth = sqrt(max(1.0 - from_middle * from_middle, 0.0));
    let n = normalize(frame.right.xyz) * o.at.x + normalize(frame.up.xyz) * o.at.y - normalize(frame.middle.xyz) * depth;
    let light = 0.7 + 1.8 * max(dot(n, frame.sun.xyz), 0.0) + 0.6 * depth;
    let color = mix(matter_color(o.place, 0.0) * o.shade.x * light, deep(), o.shade.y);
    return vec4<f32>(shown(color).rgb, cover);
}

// La paroi, vue du dedans : la même matière, que le jour traverse un peu.
@fragment
fn fs_inside(o: Output) -> @location(0) vec4<f32> {
    let has = (o.images.x < 255u) && (frame.sun_color.w > 0.5);
    let painted = textureSample(color_image, smooth_image, o.place).rgb;
    let points = grain(o.place * vec2<f32>(textureDimensions(color_image)));
    let base = select(o.color, mix(painted, points.color, points.shown), has);
    let away = distance(o.world, frame.eye.xyz);
    return shown(mix(base * 1.7, deep(), haze(away)));
}
