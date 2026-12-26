//! Les objets pleins (ADR-049, PLAN-3D étapes 1 à 3) : les conventions, la caméra, les formes
//! d'essai et les couleurs. Du calcul seul, sans carte graphique : tout se vérifie sur le PC.
//! Le dessin est dans `renderer.rs` et `solid.wgsl`.
//!
//! Les conventions, dès le premier jour (ADR-049, § 3) :
//! - **1 unité = 1 mètre** ;
//! - les axes de glTF : X à droite, Y en haut, Z vers celui qui regarde (repère direct) ;
//! - une face se voit du côté où ses sommets tournent dans le sens inverse des aiguilles d'une montre ;
//! - les matrices sont rangées par colonnes, comme glTF et WGSL ;
//! - les couleurs se calculent **en linéaire** ; elles ne sont rendues en sRGB qu'à la sortie, après
//!   le rendu des couleurs « Khronos PBR Neutral ».

use std::f32::consts::{FRAC_PI_2, PI, TAU};

pub type Vec3 = [f32; 3];
/// Quatre colonnes de quatre nombres.
pub type Mat4 = [[f32; 4]; 4];

pub fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn dot(a: Vec3, b: Vec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn normalize(a: Vec3) -> Vec3 {
    let length = dot(a, a).sqrt();
    if length > 1e-12 { [a[0] / length, a[1] / length, a[2] / length] } else { [0.0, 1.0, 0.0] }
}

/// `a × b` : on applique `b`, puis `a`.
pub fn multiply(a: &Mat4, b: &Mat4) -> Mat4 {
    let mut out = [[0.0; 4]; 4];
    for (column, target) in out.iter_mut().enumerate() {
        for (row, cell) in target.iter_mut().enumerate() {
            *cell = (0..4).map(|k| a[k][row] * b[column][k]).sum();
        }
    }
    out
}

/// Un point de l'espace vu à travers une matrice : ses coordonnées à l'écran (x à droite, y en haut,
/// de -1 à 1) et sa profondeur (0 tout près, 1 au plus loin). `None` derrière l'œil.
pub fn project(m: &Mat4, p: Vec3) -> Option<Vec3> {
    let at = |row: usize| m[0][row] * p[0] + m[1][row] * p[1] + m[2][row] * p[2] + m[3][row];
    let w = at(3);
    (w > 1e-6).then(|| [at(0) / w, at(1) / w, at(2) / w])
}

/// La perspective : `fov` est l'angle de vue vertical, en radians ; la profondeur va de 0 à 1.
pub fn perspective(fov: f32, aspect: f32, near: f32, far: f32) -> Mat4 {
    let f = 1.0 / (fov / 2.0).tan();
    [[f / aspect, 0.0, 0.0, 0.0], [0.0, f, 0.0, 0.0], [0.0, 0.0, far / (near - far), -1.0], [0.0, 0.0, near * far / (near - far), 0.0]]
}

/// Le monde vu depuis `eye`, le regard sur `target`, Y en haut.
pub fn look_at(eye: Vec3, target: Vec3) -> Mat4 {
    let back = normalize(sub(eye, target));
    let right = normalize(cross([0.0, 1.0, 0.0], back));
    let up = cross(back, right);
    [
        [right[0], up[0], back[0], 0.0],
        [right[1], up[1], back[1], 0.0],
        [right[2], up[2], back[2], 0.0],
        [-dot(right, eye), -dot(up, eye), -dot(back, eye), 1.0],
    ]
}

/// L'angle de vue vertical : celui d'un regard ordinaire, sans déformer un objet proche.
pub const FOV: f32 = 0.7;

/// Aussi loin que l'on recule, en rayons de l'objet.
const FARTHEST: f32 = 400.0;

/// Une caméra qui tourne autour d'un objet : le doigt ou la souris la font tourner, deux doigts ou la
/// molette l'approchent. Elle ne traverse jamais l'objet et ne passe jamais tête en bas.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub target: Vec3,
    /// La sphère qui contient l'objet, en mètres.
    pub radius: f32,
    pub distance: f32,
    pub yaw: f32,
    pub pitch: f32,
}

impl Camera {
    /// L'objet entier, un peu de côté et d'un peu haut, comme on regarde une chaise debout.
    pub fn around(target: Vec3, radius: f32) -> Camera {
        let radius = radius.max(1e-3);
        Camera { target, radius, distance: radius / (FOV / 2.0).sin() * 1.15, yaw: 0.5, pitch: 0.35 }
    }
    pub fn turn(&mut self, yaw: f32, pitch: f32) {
        self.yaw = (self.yaw + yaw).rem_euclid(TAU);
        self.pitch = (self.pitch + pitch).clamp(-FRAC_PI_2 + 0.02, FRAC_PI_2 - 0.02);
    }
    /// `factor` au-dessus de 1 rapproche. De tout près, sans entrer dans l'objet, jusqu'à
    /// ce qu'il ne soit plus qu'un point (`detail::far`).
    pub fn approach(&mut self, factor: f32) {
        if factor.is_finite() && factor > 0.0 {
            self.distance = (self.distance / factor).clamp(self.radius * 1.05, self.radius * FARTHEST);
        }
    }
    pub fn eye(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        [self.target[0] + self.distance * cp * sy, self.target[1] + self.distance * sp, self.target[2] + self.distance * cp * cy]
    }
    /// Un écran étroit (un téléphone debout) voit l'objet entier : on élargit l'angle.
    fn fov(aspect: f32) -> f32 {
        if aspect < 1.0 { 2.0 * ((FOV / 2.0).tan() / aspect.max(0.2)).atan() } else { FOV }
    }
    /// Où regarde chaque point de l'écran : le milieu, puis ce qu'on ajoute jusqu'au bord droit et
    /// jusqu'au bord haut. Le ciel se dessine avec, derrière l'objet.
    pub fn rays(&self, aspect: f32) -> [Vec3; 3] {
        let forward = normalize(sub(self.target, self.eye()));
        let right = normalize(cross(forward, [0.0, 1.0, 0.0]));
        let up = cross(right, forward);
        let height = (Camera::fov(aspect) / 2.0).tan();
        [forward, right.map(|c| c * height * aspect), up.map(|c| c * height)]
    }
    /// Ce que mesure à l'écran le bout de l'objet le plus proche : la part de la demi-hauteur que prend
    /// un mètre.
    pub fn metre(&self, aspect: f32) -> f32 {
        1.0 / ((self.distance - self.radius).max(self.radius * 0.05) * (Camera::fov(aspect) / 2.0).tan())
    }
    /// L'angle du plus petit cône qui contient l'objet, et la part de la demi-hauteur de l'écran que
    /// couvre son rayon.
    pub fn cone(&self, aspect: f32) -> (f32, f32) {
        let half = (self.radius / self.distance).min(0.99).asin();
        (half * 2.0, half.tan() / (Camera::fov(aspect) / 2.0).tan())
    }
    /// L'objet seul, dans une image carrée qu'il remplit : ce que montrent les points, de loin.
    pub fn close_up(&self) -> Mat4 {
        let (near, far) = self.depths();
        multiply(&perspective(self.cone(1.0).0, 1.0, near, far), &look_at(self.eye(), self.target))
    }
    fn depths(&self) -> (f32, f32) {
        ((self.distance - self.radius * 1.5).max(self.radius * 0.02), self.distance + self.radius * 1.5)
    }
    /// La matrice qui mène du monde à l'écran. Les plans proche et lointain serrent l'objet : la
    /// profondeur garde ainsi toute sa finesse là où il est.
    pub fn view_projection(&self, aspect: f32) -> Mat4 {
        let (near, far) = self.depths();
        multiply(&perspective(Camera::fov(aspect), aspect, near, far), &look_at(self.eye(), self.target))
    }
}

/// De quoi une surface est faite, comme dans glTF : sa couleur en linéaire ; sa rugosité, de 0 (un
/// miroir) à 1 (mate) ; 1 pour un métal, 0 pour tout le reste.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Material {
    pub color: Vec3,
    pub roughness: f32,
    pub metal: f32,
}

impl Material {
    /// Une surface peinte, ni brillante ni mate.
    pub fn paint(color: Vec3) -> Material {
        Material { color, roughness: 0.5, metal: 0.0 }
    }
}

/// Une surface sans image : la matière unie suffit.
pub const NO_IMAGE: u8 = 255;

/// Où un sommet se trouve sur ses images, et lesquelles : couleur, relief, surface.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Paint {
    pub at: [f32; 2],
    /// Un numéro par sorte d'image, ou `NO_IMAGE` ; le quatrième ne sert pas.
    pub images: [u8; 4],
}

impl Paint {
    pub const NONE: Paint = Paint { at: [0.0; 2], images: [NO_IMAGE; 4] };
}

/// Un sommet : sa place, le côté vers lequel regarde la surface, sa matière, sa place sur les images.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub position: Vec3,
    pub normal: Vec3,
    pub material: Material,
    pub paint: Paint,
}

/// Une surface faite de triangles.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

impl Mesh {
    pub fn triangles(&self) -> usize {
        self.indices.len() / 3
    }
    /// Ajoute une autre surface, déplacée de `by`.
    pub fn with(mut self, other: Mesh, by: Vec3) -> Mesh {
        let base = self.vertices.len() as u32;
        self.vertices.extend(other.vertices.into_iter().map(|v| Vertex { position: [v.position[0] + by[0], v.position[1] + by[1], v.position[2] + by[2]], ..v }));
        self.indices.extend(other.indices.into_iter().map(|i| i + base));
        self
    }
    /// Le centre et le rayon d'une sphère qui contient tout : ce que la caméra regarde.
    pub fn sphere(&self) -> (Vec3, f32) {
        let (mut low, mut high) = ([f32::MAX; 3], [f32::MIN; 3]);
        for v in &self.vertices {
            for axis in 0..3 {
                low[axis] = low[axis].min(v.position[axis]);
                high[axis] = high[axis].max(v.position[axis]);
            }
        }
        if self.vertices.is_empty() {
            return ([0.0; 3], 1.0);
        }
        let center = [(low[0] + high[0]) / 2.0, (low[1] + high[1]) / 2.0, (low[2] + high[2]) / 2.0];
        let radius = self.vertices.iter().map(|v| { let d = sub(v.position, center); dot(d, d) }).fold(0.0, f32::max).sqrt();
        (center, radius)
    }
}

/// Un cube centré, de `side` mètres de côté.
pub fn cube(side: f32, material: Material) -> Mesh {
    let h = side / 2.0;
    let mut mesh = Mesh::default();
    // Chaque face a ses quatre sommets : une arête vive n'est pas arrondie par la lumière.
    for (normal, right, up) in [
        ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        ([0.0, 0.0, -1.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        ([1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]),
        ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]),
        ([0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, -1.0]),
        ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
    ] as [(Vec3, Vec3, Vec3); 6]
    {
        let base = mesh.vertices.len() as u32;
        for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let at = |axis: usize| h * (normal[axis] + x * right[axis] + y * up[axis]);
            mesh.vertices.push(Vertex { position: [at(0), at(1), at(2)], normal, material, paint: Paint::NONE });
        }
        mesh.indices.extend([0, 1, 2, 0, 2, 3].map(|i| base + i));
    }
    mesh
}

/// Une boule de `radius` mètres : `around` quartiers, `up` étages.
pub fn sphere(radius: f32, around: u32, up: u32, material: Material) -> Mesh {
    let (around, up) = (around.clamp(3, 512), up.clamp(2, 256));
    let mut mesh = Mesh::default();
    for level in 0..=up {
        let polar = PI * level as f32 / up as f32;
        for quarter in 0..=around {
            let angle = TAU * quarter as f32 / around as f32;
            let normal = [polar.sin() * angle.sin(), polar.cos(), polar.sin() * angle.cos()];
            mesh.vertices.push(Vertex { position: [normal[0] * radius, normal[1] * radius, normal[2] * radius], normal, material, paint: Paint::NONE });
        }
    }
    let row = around + 1;
    for level in 0..up {
        for quarter in 0..around {
            let a = level * row + quarter;
            let below = a + row;
            // Aux pôles, un des deux triangles serait plat : on ne le fabrique pas.
            if level > 0 {
                mesh.indices.extend([a, below + 1, a + 1]);
            }
            if level < up - 1 {
                mesh.indices.extend([a, below, below + 1]);
            }
        }
    }
    mesh
}

/// Les formes d'essai de l'étape 3, ouvertes par `?solid=…`. Aucun mot du langage : ils se
/// choisissent après la chaise (étape 11).
pub fn trial(name: &str) -> Option<Mesh> {
    let gold = Material::paint(linear([0xE9, 0xB4, 0x4C]));
    let green = Material::paint(linear([0x3F, 0x9A, 0x78]));
    match name {
        "cube" => Some(cube(1.0, gold)),
        "sphere" => Some(sphere(0.5, 64, 32, gold)),
        // La boule est devant le cube, et dessinée la première : sans profondeur, le cube la
        // recouvrirait. Vue de dos, c'est le cube qui la cache.
        "both" => Some(sphere(0.35, 64, 32, gold).with(cube(1.0, green), [0.0, 0.0, -1.1])),
        // Les matières (étape 6) : en haut un métal, en bas une peinture ; de poli à mat, vers la droite.
        "materials" => Some((0..10).fold(Mesh::default(), |all, i| {
            let (column, metal) = ((i % 5) as f32, if i < 5 { 1.0 } else { 0.0 });
            let color = if i < 5 { linear([0xFF, 0xD9, 0x9A]) } else { linear([0xB0, 0x30, 0x28]) };
            let ball = sphere(0.45, 64, 32, Material { color, roughness: column / 4.0, metal });
            all.with(ball, [column - 2.0, metal - 0.5, 0.0])
        })),
        _ => None,
    }
}

/// Une couleur du web (sRGB, de 0 à 255) en linéaire : la lumière s'additionne juste.
pub fn linear(srgb: [u8; 3]) -> Vec3 {
    srgb.map(|c| {
        let c = f32::from(c) / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    })
}

/// Le chemin inverse, pour l'écran.
pub fn encoded(linear: Vec3) -> Vec3 {
    linear.map(|c| {
        let c = c.clamp(0.0, 1.0);
        if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
    })
}

/// Khronos PBR Neutral : les couleurs ordinaires restent celles de l'auteur, seules les très vives
/// sont ramenées dans l'écran, sans virer. La même formule est dans `solid.wgsl`.
pub fn neutral(color: Vec3) -> Vec3 {
    const START: f32 = 0.8 - 0.04;
    const DESATURATION: f32 = 0.15;
    let low = color[0].min(color[1]).min(color[2]);
    let offset = if low < 0.08 { low - 6.25 * low * low } else { 0.04 };
    let color = color.map(|c| c - offset);
    let peak = color[0].max(color[1]).max(color[2]);
    if peak < START {
        return color;
    }
    let d = 1.0 - START;
    let new_peak = 1.0 - d * d / (peak + d - START);
    let g = 1.0 - 1.0 / (DESATURATION * (peak - new_peak) + 1.0);
    color.map(|c| c * new_peak / peak * (1.0 - g) + new_peak * g)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    #[test]
    fn the_axes_are_those_of_gltf_and_one_unit_is_one_metre() {
        // De face, à quatre mètres : X à droite, Y en haut, Z vers l'œil.
        let camera = Camera { target: [0.0; 3], radius: 1.0, distance: 4.0, yaw: 0.0, pitch: 0.0 };
        let eye = camera.eye();
        assert!(near(eye[0], 0.0) && near(eye[1], 0.0) && near(eye[2], 4.0), "{eye:?}");
        let m = camera.view_projection(1.0);
        let center = project(&m, [0.0; 3]).unwrap();
        assert!(near(center[0], 0.0) && near(center[1], 0.0), "{center:?}");
        assert!(project(&m, [0.5, 0.0, 0.0]).unwrap()[0] > 0.0);
        assert!(project(&m, [0.0, 0.5, 0.0]).unwrap()[1] > 0.0);
        // Ce qui est plus près de l'œil a une profondeur plus petite.
        let (front, back) = (project(&m, [0.0, 0.0, 1.0]).unwrap()[2], project(&m, [0.0, 0.0, -1.0]).unwrap()[2]);
        assert!(0.0 < front && front < center[2] && center[2] < back && back < 1.0, "{front} {} {back}", center[2]);
        // Un mètre à quatre mètres : la hauteur attendue, calculée à la main.
        let height = project(&m, [0.0, 1.0, 0.0]).unwrap()[1];
        assert!(near(height, 1.0 / (4.0 * (FOV / 2.0).tan())), "{height}");
        assert!(project(&m, [0.0, 0.0, 5.0]).is_none(), "derrière l'œil");
    }

    #[test]
    fn the_camera_keeps_the_object_in_view_and_never_enters_it() {
        for aspect in [0.45, 1.0, 1.8] {
            let mut camera = Camera::around([2.0, 1.0, -3.0], 0.8);
            for step in 0..24 {
                camera.turn(0.3, if step % 2 == 0 { 0.5 } else { -0.7 });
                let m = camera.view_projection(aspect);
                for (x, y, z) in [(0.8, 0.0, 0.0), (-0.8, 0.0, 0.0), (0.0, 0.8, 0.0), (0.0, -0.8, 0.0), (0.0, 0.0, 0.8), (0.0, 0.0, -0.8)] {
                    let p = project(&m, [2.0 + x, 1.0 + y, -3.0 + z]).unwrap();
                    assert!(p[0].abs() <= 1.0 && p[1].abs() <= 1.0 && (0.0..=1.0).contains(&p[2]), "{aspect} {p:?}");
                }
            }
        }
        let mut camera = Camera::around([0.0; 3], 1.0);
        camera.approach(1e9);
        assert!(camera.distance >= camera.radius, "on n'entre pas dans l'objet");
        camera.approach(1e-9);
        assert!(camera.distance <= camera.radius * FARTHEST);
        camera.approach(f32::NAN);
        assert!(camera.distance.is_finite());
        camera.turn(0.0, 100.0);
        assert!(camera.pitch < FRAC_PI_2, "jamais tête en bas");
    }

    #[test]
    fn the_far_image_lies_exactly_over_the_object() {
        for aspect in [0.45, 1.8] {
            let mut camera = Camera::around([2.0, 1.0, -3.0], 0.8);
            camera.approach(0.1);
            camera.turn(0.7, 0.2);
            let (_, half) = camera.cone(aspect);
            for place in [[2.3, 1.5, -3.2], [1.6, 0.6, -2.7]] {
                let screen = project(&camera.view_projection(aspect), place).unwrap();
                let small = project(&camera.close_up(), place).unwrap();
                assert!(small[0].abs() <= 1.0 && small[1].abs() <= 1.0);
                assert!((small[0] * half / aspect - screen[0]).abs() < 1e-4 && (small[1] * half - screen[1]).abs() < 1e-4, "{small:?} {screen:?}");
            }
        }
    }

    #[test]
    fn the_sky_turns_with_the_camera() {
        // Un point vu par un rayon retombe, par la matrice, au même endroit de l'écran.
        for aspect in [0.45, 1.8] {
            let mut camera = Camera::around([2.0, 1.0, -3.0], 0.8);
            camera.turn(2.1, -0.6);
            let ([middle, right, up], eye) = (camera.rays(aspect), camera.eye());
            for (x, y) in [(0.0, 0.0), (1.0, 1.0), (-0.5, 0.8)] {
                let place = [0, 1, 2].map(|i| eye[i] + camera.distance * (middle[i] + x * right[i] + y * up[i]));
                let seen = project(&camera.view_projection(aspect), place).unwrap();
                assert!(near(seen[0], x) && near(seen[1], y), "{seen:?} au lieu de {x}, {y}");
            }
        }
    }

    #[test]
    fn every_face_looks_outwards() {
        for (name, triangles) in [("cube", 12), ("sphere", 2 * 64 * 31), ("both", 12 + 2 * 64 * 31)] {
            let mesh = trial(name).unwrap();
            assert_eq!(mesh.triangles(), triangles, "{name}");
            for t in mesh.indices.chunks(3) {
                let [a, b, c] = [0, 1, 2].map(|i| mesh.vertices[t[i] as usize]);
                let face = cross(sub(b.position, a.position), sub(c.position, a.position));
                assert!(dot(face, a.normal) > 0.0, "{name} : une face tournée vers l'intérieur, {t:?}");
                assert!(near(dot(a.normal, a.normal), 1.0));
            }
        }
        assert!(trial("chair").is_none());
        let (center, radius) = trial("cube").unwrap().sphere();
        assert!(center.iter().all(|c| near(*c, 0.0)) && near(radius, 0.75f32.sqrt()));
    }

    #[test]
    fn colours_are_computed_in_linear_light() {
        assert!(near(linear([255, 0, 128])[0], 1.0) && near(linear([255, 0, 128])[1], 0.0));
        // Un gris moyen du web vaut 21 % de lumière, pas 50 %.
        assert!((linear([128, 128, 128])[0] - 0.2159).abs() < 1e-3);
        for c in [0u8, 1, 12, 76, 180, 254, 255] {
            assert!((encoded(linear([c, c, c]))[0] * 255.0 - f32::from(c)).abs() < 0.02, "{c}");
        }
        // Une couleur ordinaire passe presque intacte ; une très vive reste dans l'écran, sans virer.
        let plain = neutral([0.3, 0.2, 0.1]);
        assert!(plain.iter().zip([0.26, 0.16, 0.06]).all(|(a, b)| near(*a, b)), "{plain:?}");
        let bright = neutral([12.0, 6.0, 1.0]);
        assert!(bright.iter().all(|c| (0.0..=1.0).contains(c)) && bright[0] > bright[1] && bright[1] > bright[2], "{bright:?}");
        assert_eq!(neutral([0.0; 3]), [0.0; 3]);
    }

    #[test]
    fn a_matrix_product_applies_the_right_one_first() {
        let move_right: Mat4 = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [3.0, 0.0, 0.0, 1.0]];
        let double: Mat4 = [[2.0, 0.0, 0.0, 0.0], [0.0, 2.0, 0.0, 0.0], [0.0, 0.0, 2.0, 0.0], [0.0, 0.0, 0.0, 1.0]];
        assert_eq!(project(&multiply(&move_right, &double), [1.0, 0.0, 0.0]).unwrap(), [5.0, 0.0, 0.0]);
        assert_eq!(project(&multiply(&double, &move_right), [1.0, 0.0, 0.0]).unwrap(), [8.0, 0.0, 0.0]);
    }
}
