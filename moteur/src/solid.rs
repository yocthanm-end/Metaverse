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

use std::f32::consts::{PI, TAU};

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

/// L'angle de vue vertical : celui d'un regard ordinaire, sans déformer un objet proche.
pub const FOV: f32 = 0.7;

/// Aussi loin que l'on recule, en rayons de l'objet.
const FARTHEST: f32 = 400.0;

/// D'aussi près que l'on approche, en rayons de l'objet : l'œil reste à cette distance de la surface.
/// Le plan proche est trois fois plus près : rien de ce qu'on regarde n'est coupé.
const CLOSEST: f32 = 0.06;

/// `a + b × by`.
fn along(a: Vec3, b: Vec3, by: f32) -> Vec3 {
    [a[0] + b[0] * by, a[1] + b[1] * by, a[2] + b[2] * by]
}

/// Une caméra qui tourne autour d'un objet : le doigt ou la souris la font tourner, deux doigts ou la
/// molette l'approchent. Elle passe par-dessus et par-dessous sans jamais se bloquer ; en approchant,
/// elle ne traverse jamais la surface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    /// Ce qu'on regarde : le centre de l'objet, puis l'endroit dont on s'approche.
    pub target: Vec3,
    /// La sphère qui contient l'objet, en mètres.
    pub center: Vec3,
    pub radius: f32,
    pub distance: f32,
    pub yaw: f32,
    /// De -π à π : au-delà d'un quart de tour, on voit l'objet tête en bas.
    pub pitch: f32,
}

impl Camera {
    /// L'objet entier, un peu de côté et d'un peu haut, comme on regarde une chaise debout.
    pub fn around(target: Vec3, radius: f32) -> Camera {
        let radius = radius.max(1e-3);
        Camera { target, center: target, radius, distance: Camera::home(radius), yaw: 0.5, pitch: 0.35 }
    }
    /// D'où l'on voit l'objet entier.
    fn home(radius: f32) -> f32 {
        radius / (FOV / 2.0).sin() * 1.15
    }
    pub fn turn(&mut self, yaw: f32, pitch: f32) {
        self.yaw = (self.yaw + yaw).rem_euclid(TAU);
        self.pitch = (self.pitch + pitch + PI).rem_euclid(TAU) - PI;
    }
    /// L'objet est vu tête en bas : pour qu'il suive le doigt, il tourne alors dans l'autre sens.
    pub fn upside_down(&self) -> bool {
        self.pitch.cos() < 0.0
    }
    /// `factor` au-dessus de 1 rapproche de ce qui se voit en `at` (de -1 à 1, x à droite, y en haut) :
    /// cet endroit reste sous les doigts. Jusqu'à toucher presque la surface ; en reculant, on retrouve
    /// l'objet entier, puis il n'est plus qu'un point (`detail::far`).
    pub fn approach(&mut self, factor: f32, at: [f32; 2], aspect: f32, surface: &Surface) {
        if !factor.is_finite() || factor <= 0.0 {
            return;
        }
        let home = Camera::home(self.radius);
        let wanted = (self.distance / factor).min(self.radius * FARTHEST);
        if wanted >= home {
            (self.target, self.distance) = (self.center, wanted);
            return;
        }
        if factor <= 1.0 {
            // Reculer ramène peu à peu le regard au centre : il y est quand on voit l'objet entier.
            let back = (wanted - self.distance) / (home - self.distance).max(1e-6);
            self.target = along(self.target, sub(self.center, self.target), back);
            self.distance = wanted;
            return;
        }
        // De plus loin, on vient d'abord là d'où l'on voit l'objet entier.
        let factor = factor / (self.distance / home).max(1.0);
        self.distance = self.distance.min(home);
        let eye = self.eye();
        let [forward, right, up] = self.rays(aspect);
        let ahead = surface.hit(eye, forward);
        // Tout près, on tourne autour de ce qu'on a devant soi, pas d'un point en l'air avant lui.
        if let Some(depth) = ahead.filter(|depth| self.distance < self.radius && *depth > self.distance) {
            (self.target, self.distance) = (along(eye, forward, depth), depth);
        }
        let toward = along(along(forward, right, at[0]), up, at[1]);
        let (toward, depth, closest) = match (surface.hit(eye, toward), ahead) {
            (Some(depth), _) => (toward, depth, CLOSEST),
            (None, Some(depth)) => (forward, depth, CLOSEST),
            // Rien devant : on n'avance pas jusqu'à se perdre dans le vide.
            (None, None) => (forward, self.distance, 0.3),
        };
        let factor = factor.min(depth / (self.radius * closest)).max(1.0);
        let place = along(eye, toward, depth);
        self.target = along(place, sub(self.target, place), 1.0 / factor);
        self.distance = (self.distance / factor).max(self.radius * 1e-3);
    }
    /// Revient à l'objet entier, en douceur : `part` de 0 à 1 du chemin. Vrai quand on y est.
    pub fn go_home(&mut self, part: f32) -> bool {
        let home = Camera::home(self.radius);
        self.target = along(self.target, sub(self.center, self.target), part);
        self.distance += (home - self.distance) * part;
        let there = (self.distance / home - 1.0).abs() < 2e-3;
        if there {
            (self.target, self.distance) = (self.center, home);
        }
        there
    }
    /// À droite, en haut et vers l'œil. Calculés d'après les angles : il n'y a pas de couture quand on
    /// regarde l'objet d'aplomb.
    fn basis(&self) -> [Vec3; 3] {
        let ((sy, cy), (sp, cp)) = (self.yaw.sin_cos(), self.pitch.sin_cos());
        [[cy, 0.0, -sy], [-sp * sy, cp, -sp * cy], [cp * sy, sp, cp * cy]]
    }
    pub fn eye(&self) -> Vec3 {
        along(self.target, self.basis()[2], self.distance)
    }
    /// De l'œil au centre de l'objet.
    fn away(&self) -> f32 {
        let from = sub(self.eye(), self.center);
        dot(from, from).sqrt()
    }
    /// Le monde vu depuis l'œil.
    fn look(&self) -> Mat4 {
        let ([right, up, back], eye) = (self.basis(), self.eye());
        [
            [right[0], up[0], back[0], 0.0],
            [right[1], up[1], back[1], 0.0],
            [right[2], up[2], back[2], 0.0],
            [-dot(right, eye), -dot(up, eye), -dot(back, eye), 1.0],
        ]
    }
    /// Un écran étroit (un téléphone debout) voit l'objet entier : on élargit l'angle.
    fn fov(aspect: f32) -> f32 {
        if aspect < 1.0 { 2.0 * ((FOV / 2.0).tan() / aspect.max(0.2)).atan() } else { FOV }
    }
    /// Où regarde chaque point de l'écran : le milieu, puis ce qu'on ajoute jusqu'au bord droit et
    /// jusqu'au bord haut. Le ciel se dessine avec, derrière l'objet.
    pub fn rays(&self, aspect: f32) -> [Vec3; 3] {
        let [right, up, back] = self.basis();
        let height = (Camera::fov(aspect) / 2.0).tan();
        [back.map(|c| -c), right.map(|c| c * height * aspect), up.map(|c| c * height)]
    }
    /// Ce que mesure à l'écran le bout de l'objet le plus proche : la part de la demi-hauteur que prend
    /// un mètre.
    pub fn metre(&self, aspect: f32) -> f32 {
        1.0 / ((self.away() - self.radius).max(self.radius * CLOSEST) * (Camera::fov(aspect) / 2.0).tan())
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
        multiply(&perspective(self.cone(1.0).0, 1.0, near, far), &self.look())
    }
    fn depths(&self) -> (f32, f32) {
        let away = self.away();
        ((away - self.radius * 1.5).max(self.radius * CLOSEST / 3.0), away + self.radius * 1.5)
    }
    /// La matrice qui mène du monde à l'écran. Les plans proche et lointain serrent l'objet : la
    /// profondeur garde ainsi toute sa finesse là où il est.
    pub fn view_projection(&self, aspect: f32) -> Mat4 {
        let (near, far) = self.depths();
        multiply(&perspective(Camera::fov(aspect), aspect, near, far), &self.look())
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

/// La forme seule de l'objet, gardée pour savoir ce qui est sous le doigt.
#[derive(Debug, Clone, Default)]
pub struct Surface {
    points: Vec<Vec3>,
    corners: Vec<u32>,
}

impl Surface {
    /// Les `triangles` premiers de cette surface : son niveau le plus fin.
    pub fn of(mesh: &Mesh, triangles: usize) -> Surface {
        Surface { points: mesh.vertices.iter().map(|v| v.position).collect(), corners: mesh.indices[..(triangles * 3).min(mesh.indices.len())].to_vec() }
    }
    /// Où ce regard rencontre la surface d'abord : combien de fois `toward` depuis `eye`. Une face vue
    /// de dos ne se dessine pas : elle n'arrête pas le regard.
    pub fn hit(&self, eye: Vec3, toward: Vec3) -> Option<f32> {
        let mut nearest = f32::MAX;
        for corners in self.corners.chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|i| self.points[corners[i] as usize]);
            let (ab, ac) = (sub(b, a), sub(c, a));
            let across = cross(toward, ac);
            let facing = dot(ab, across);
            if facing <= 0.0 {
                continue;
            }
            let from = sub(eye, a);
            let u = dot(from, across);
            let turned = cross(from, ab);
            let v = dot(toward, turned);
            if u < 0.0 || v < 0.0 || u + v > facing {
                continue;
            }
            let far = dot(ac, turned) / facing;
            if far > 0.0 && far < nearest {
                nearest = far;
            }
        }
        (nearest < f32::MAX).then_some(nearest)
    }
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
        let camera = Camera { target: [0.0; 3], center: [0.0; 3], radius: 1.0, distance: 4.0, yaw: 0.0, pitch: 0.0 };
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
        camera.approach(1e-9, [0.0; 2], 1.0, &Surface::default());
        assert!(camera.distance <= camera.radius * FARTHEST);
        camera.approach(f32::NAN, [0.0; 2], 1.0, &Surface::default());
        assert!(camera.distance.is_finite());
    }

    #[test]
    fn the_object_turns_all_the_way_round_without_stopping_or_jumping() {
        let start = Camera::around([2.0, 1.0, -3.0], 0.8);
        for (yaw, pitch) in [(0.0, 0.05), (0.0, -0.05), (0.03, 0.04)] {
            let (mut camera, mut upside, mut path) = (start, 0, 0.0);
            let place = [2.3, 1.2, -2.9];
            let mut before = project(&camera.view_projection(0.5), place).unwrap();
            for _ in 0..(TAU / 0.04) as usize {
                camera.turn(yaw, pitch);
                let now = project(&camera.view_projection(0.5), place).unwrap();
                let step = (now[0] - before[0]).hypot(now[1] - before[1]);
                assert!(step < 0.06, "un saut de {step} à {}", camera.pitch);
                (before, path) = (now, path + step);
                upside += usize::from(camera.upside_down());
            }
            assert!(path > 0.3 && upside > 50, "l'objet est vu tête en bas pendant la moitié du tour");
        }
        // Un tour entier ramène à la même vue.
        let mut camera = start;
        for _ in 0..8 {
            camera.turn(0.0, TAU / 8.0);
        }
        assert!(near(camera.pitch, start.pitch));
    }

    #[test]
    fn what_is_under_the_fingers_stays_there_down_to_the_surface_and_back() {
        let ball = sphere(0.8, 64, 32, Material::paint([0.5; 3]));
        let surface = Surface::of(&ball, ball.triangles());
        let from_front = Camera { yaw: 0.0, pitch: 0.0, ..Camera::around([0.0; 3], 0.8) };
        assert!((surface.hit(from_front.eye(), [0.0, 0.0, -1.0]).unwrap() - (from_front.distance - 0.8)).abs() < 1e-3);
        assert!(surface.hit(from_front.eye(), [0.0, 1.0, -1.0]).is_none(), "à côté");
        assert!(surface.hit([0.0; 3], [0.0, 0.0, -1.0]).is_none(), "de l'intérieur, tout est vu de dos");
        for aspect in [0.45, 1.8] {
            let mut camera = Camera::around([0.0; 3], 0.8);
            let at = [0.3, -0.2];
            let toward = camera.rays(aspect);
            let toward = along(along(toward[0], toward[1], at[0]), toward[2], at[1]);
            let place = along(camera.eye(), toward, surface.hit(camera.eye(), toward).unwrap());
            for _ in 0..200 {
                camera.approach(1.05, at, aspect, &surface);
                let seen = project(&camera.view_projection(aspect), place).unwrap();
                assert!((seen[0] - at[0]).abs() < 5e-3 && (seen[1] - at[1]).abs() < 5e-3, "{seen:?}");
                assert!((0.0..1.0).contains(&seen[2]), "coupé par un plan : {seen:?}");
                assert!(dot(camera.eye(), camera.eye()).sqrt() > 0.8, "l'œil n'entre pas dans l'objet");
            }
            let gap = dot(camera.eye(), camera.eye()).sqrt() - 0.8;
            assert!(gap < 0.8 * CLOSEST * 1.1, "tout près de la surface : {gap}");
            // Reculer : le regard revient au centre, sans saut, et l'objet entier se retrouve.
            let mut before = camera.target;
            while camera.distance < 5.0 {
                camera.approach(1.0 / 1.05, [0.9, 0.9], aspect, &surface);
                let moved = sub(camera.target, before);
                assert!(dot(moved, moved).sqrt() < 0.1, "{moved:?}");
                before = camera.target;
            }
            assert_eq!(camera.target, [0.0; 3]);
        }
    }

    #[test]
    fn going_home_finds_the_whole_object_again() {
        let ball = sphere(0.8, 32, 16, Material::paint([0.5; 3]));
        let surface = Surface::of(&ball, ball.triangles());
        let start = Camera::around([0.0; 3], 0.8);
        let mut camera = start;
        camera.approach(30.0, [0.2, 0.2], 1.0, &surface);
        assert!(camera.distance < 0.2);
        let steps = (0..200).take_while(|_| !camera.go_home(0.2)).count();
        assert!(steps < 60, "{steps}");
        assert_eq!(camera, start);
        // Dans le vide, à côté de l'objet, on n'avance pas jusqu'à se perdre.
        let mut camera = start;
        camera.approach(1e9, [0.0; 2], 1.0, &Surface::default());
        assert!(near(camera.distance, 0.8 * 0.3));
    }

    #[test]
    fn the_far_image_lies_exactly_over_the_object() {
        for aspect in [0.45, 1.8] {
            let mut camera = Camera::around([2.0, 1.0, -3.0], 0.8);
            camera.approach(0.1, [0.0; 2], aspect, &Surface::default());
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
