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

/// D'aussi près que l'on approche, en rayons de l'objet : un millimètre et demi sur une chaise. On y voit
/// la matière en points (`detail::grain`).
const CLOSEST: f32 = 0.002;
/// En tournant autour d'un endroit, l'œil laisse entre lui et la matière un quart de sa distance, et
/// jamais plus que ceci, en rayons de l'objet.
const BERTH: f32 = 0.06;
/// Le plus petit pas de l'œil quand il peut traverser la matière, en rayons de l'objet et pour une approche
/// qui doublerait la taille des choses, à peu près : trois millimètres sur une chaise. Sans lui, on
/// n'arriverait jamais à la surface.
const STEP: f32 = 0.006;

/// Par quels côtés de l'objet l'œil peut entrer dans la matière (`Model(through: …)`, ADR-124). Ce sont
/// ceux de l'objet vu de face : sa gauche est à gauche de l'écran, et ils tournent avec lui.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Sides(u8);

impl Sides {
    /// Le long de X, de Y, puis de Z ; d'abord le côté des petites valeurs.
    pub const NAMES: [&str; 6] = ["left", "right", "bottom", "top", "back", "front"];

    /// `all`, ou des côtés séparés par des espaces.
    pub fn read(words: &str) -> Option<Sides> {
        if words == "all" {
            return Some(Sides(0b111111));
        }
        words.split_whitespace().try_fold(Sides::default(), |sides, word| Sides::NAMES.iter().position(|name| *name == word).map(|side| Sides(sides.0 | 1 << side)))
    }
    pub fn any(self) -> bool {
        self.0 != 0
    }
    /// L'œil vient de là : est-ce un des côtés permis ? De biais, c'est le côté le plus proche qui compte.
    fn open_to(self, from: Vec3) -> bool {
        let axis = (0..3).max_by(|a, b| from[*a].abs().total_cmp(&from[*b].abs())).unwrap_or(0);
        self.0 >> (axis * 2 + usize::from(from[axis] > 0.0)) & 1 == 1
    }
}

/// `a + b × by`.
pub fn along(a: Vec3, b: Vec3, by: f32) -> Vec3 {
    [a[0] + b[0] * by, a[1] + b[1] * by, a[2] + b[2] * by]
}

/// Une caméra qui tourne autour d'un objet : le doigt ou la souris la font tourner, deux doigts ou la
/// molette l'approchent. Elle passe par-dessus et par-dessous sans jamais se bloquer. La matière est
/// pleine : l'œil en fait le tour, et ne la traverse que si l'auteur l'a permis (`through`).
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
    /// De l'œil à la matière la plus proche, où qu'elle soit, en mètres.
    pub gap: f32,
    /// Par où l'œil peut entrer dans la matière ; nulle part, sauf demande de l'auteur.
    pub through: Sides,
    /// L'angle de vue vertical, au moins : plus ouvert quand on est dans une pièce (`visitor.rs`).
    pub open: f32,
}

impl Camera {
    /// L'objet entier, un peu de côté et d'un peu haut, comme on regarde une chaise debout.
    pub fn around(target: Vec3, radius: f32) -> Camera {
        let radius = radius.max(1e-3);
        let distance = Camera::home(radius);
        Camera { target, center: target, radius, distance, yaw: 0.5, pitch: 0.35, gap: distance - radius, through: Sides::default(), open: 0.0 }
    }
    /// D'où l'on voit l'objet entier.
    fn home(radius: f32) -> f32 {
        radius / (FOV / 2.0).sin() * 1.15
    }
    pub fn turn(&mut self, yaw: f32, pitch: f32, surface: &Surface) {
        let from = self.eye();
        self.yaw = (self.yaw + yaw).rem_euclid(TAU);
        self.pitch = (self.pitch + pitch + PI).rem_euclid(TAU) - PI;
        if !self.may_enter(from, surface) {
            return self.clear(surface);
        }
        self.measure(surface);
    }
    /// L'œil, parti de `from`, peut être là où il est, même dans la matière : il y était déjà, ou il vient
    /// d'un côté permis.
    fn may_enter(&self, from: Vec3, surface: &Surface) -> bool {
        self.through.any() && (self.through.open_to(sub(from, self.eye())) || surface.inside(from))
    }
    /// Reculer n'est jamais arrêté quand la matière se traverse : on repasse par où l'on est venu.
    fn back_off(&mut self, surface: &Surface) {
        if self.through.any() { self.measure(surface) } else { self.clear(surface) }
    }
    /// L'œil allait entrer dans la matière : il recule jusqu'à en sortir, sans quitter des yeux ce qu'il
    /// regarde. Comme une main posée sur un objet, il ne passe pas au travers.
    pub fn clear(&mut self, surface: &Surface) {
        let berth = (self.distance * 0.25).min(self.radius * BERTH).min(self.gap).max(self.radius * CLOSEST / 2.0);
        self.distance += surface.way_out(self.eye(), self.basis()[2], berth);
        self.measure(surface);
    }
    pub fn measure(&mut self, surface: &Surface) {
        self.gap = surface.gap(self.eye()).unwrap_or((self.away() - self.radius).max(self.radius * BERTH));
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
            self.back_off(surface);
            return;
        }
        if factor <= 1.0 {
            // Reculer ramène peu à peu le regard au centre : il y est quand on voit l'objet entier.
            let back = (wanted - self.distance) / (home - self.distance).max(1e-6);
            self.target = along(self.target, sub(self.center, self.target), back);
            self.distance = wanted;
            self.back_off(surface);
            return;
        }
        // De plus loin, on vient d'abord là d'où l'on voit l'objet entier.
        let factor = factor / (self.distance / home).max(1.0);
        self.distance = self.distance.min(home);
        let eye = self.eye();
        let (forward, under) = (self.rays(aspect)[0], self.toward(at, aspect));
        if self.through.any() && surface.inside(eye) {
            // Dans la matière, on va droit vers sa sortie, sous les doigts.
            return self.cross(factor, under, surface.wall(eye, under).unwrap_or(0.0), [0.0; 3], surface);
        }
        let ahead = surface.hit(eye, forward);
        // Tout près, on tourne autour de ce qu'on a devant soi, pas d'un point en l'air avant lui.
        if let Some(depth) = ahead.filter(|depth| self.distance < self.radius && *depth > self.distance) {
            (self.target, self.distance) = (along(eye, forward, depth), depth);
        }
        let aimed = surface.hit(eye, under).map(|depth| (under, depth));
        let found = match aimed {
            // Rien sous les doigts, et la matière tout près : on en ressort. On s'en écarte d'abord un peu.
            None if self.through.any() && self.gap < self.radius * BERTH / 2.0 => return self.cross(factor, under, self.gap * 2.0, [0.0; 3], surface),
            None => self.beside(at, aspect, surface),
            found => found,
        };
        let (toward, depth, closest) = match found {
            // Une matière qui se traverse : elle vient d'abord sous les doigts, si elle n'y est pas.
            Some((toward, depth)) if self.through.open_to(toward.map(|c| -c)) => return self.cross(factor, toward, depth, sub(toward, under), surface),
            Some((toward, depth)) => (toward, depth, CLOSEST),
            // Ressorti de l'autre côté : plus rien devant, on s'arrête là.
            None if self.through.any() => return,
            // Rien nulle part : on n'avance pas jusqu'à se perdre dans le vide.
            None => (forward, self.distance, 0.3),
        };
        let mut factor = factor.min(depth / (self.radius * closest)).max(1.0);
        let place = along(eye, toward, depth);
        // L'œil va droit vers cet endroit. Sur les côtés non plus, il ne frôle rien de trop près.
        let berth = (self.radius * CLOSEST / 2.0).min(self.gap);
        let free = |eye: Vec3| surface.gap(eye).is_none_or(|gap| gap >= berth);
        for _ in 0..12 {
            if free(along(place, sub(eye, place), 1.0 / factor)) {
                break;
            }
            factor = factor.sqrt();
        }
        // Cet endroit reste sous les doigts.
        self.target = along(place, sub(self.target, place), 1.0 / factor);
        self.distance = (self.distance / factor).max(self.radius * 1e-4);
        if aimed.is_none() {
            // Il n'y était pas : il glisse vers le milieu de l'écran, si la voie est libre.
            let eye = self.eye();
            let toward = sub(place, eye);
            let aside = along(toward, forward, -dot(toward, forward) / dot(forward, forward));
            let slid = along(eye, aside, 1.0 - 1.0 / factor);
            if free(slid) && surface.hit(slid, sub(place, slid)).is_some_and(|part| part > 0.99) {
                self.target = along(self.target, aside, 1.0 - 1.0 / factor);
            }
        }
        // Passer près d'autre chose n'arrête pas l'approche : ici, l'œil ne sort que de la matière.
        self.gap = surface.gap(self.eye()).map_or(self.gap, |gap| gap.min(self.gap));
        self.clear(surface);
    }
    /// Rien en `at` : la matière la plus proche à l'écran, cherchée en cercles. Dans quelle direction elle
    /// est, et à combien de fois elle.
    fn beside(&self, at: [f32; 2], aspect: f32, surface: &Surface) -> Option<(Vec3, f32)> {
        let (eye, [forward, right, up]) = (self.eye(), self.rays(aspect));
        (0..64).find_map(|i| {
            let (wide, turn) = (0.1 * 1.5f32.powi(i / 8), (i % 8) as f32 * TAU / 8.0);
            let toward = along(along(forward, right, at[0] + wide * turn.cos() / aspect), up, at[1] + wide * turn.sin());
            surface.hit(eye, toward).map(|depth| (toward, depth))
        })
    }
    /// Avance dans cette direction vers une surface qui se traverse, à `depth` fois elle : cet endroit reste
    /// sous les doigts, puis on passe au travers. `aside` : de combien il en est écarté, s'il n'y est pas
    /// encore. Dans la matière, l'œil tourne ensuite sur place.
    fn cross(&mut self, factor: f32, toward: Vec3, depth: f32, aside: Vec3, surface: &Surface) {
        let (least, forward, part) = (self.radius * STEP, self.basis()[2].map(|c| -c), 1.0 - 1.0 / factor);
        let eye = along(along(self.eye(), toward, part * depth.max(least)), aside, (part * 3.0).min(1.0) * depth);
        self.distance = if surface.inside(eye) { least } else { (self.distance / factor).max(least) };
        self.target = along(eye, forward, self.distance);
        self.measure(surface);
    }
    /// L'œil est dans la matière : de combien de mètres avancer tout droit pour en sortir.
    pub fn way_out(&self, surface: &Surface) -> Option<f32> {
        let eye = self.eye();
        (self.through.any() && surface.inside(eye)).then(|| surface.way_out(eye, self.basis()[2].map(|c| -c), 0.0))
    }
    /// On est ressorti de l'autre côté : la matière est là, tout près, mais on lui tourne le dos.
    pub fn beyond(&self, aspect: f32, surface: &Surface) -> bool {
        self.through.any() && self.gap < self.radius * BERTH && self.ahead(surface).is_none() && self.beside([0.0; 2], aspect, surface).is_none()
    }
    /// Revient à l'objet entier, en douceur : `part` de 0 à 1 du chemin. Vrai quand on y est.
    pub fn go_home(&mut self, part: f32, surface: &Surface) -> bool {
        let home = Camera::home(self.radius);
        self.target = along(self.target, sub(self.center, self.target), part);
        self.distance += (home - self.distance) * part;
        let there = (self.distance / home - 1.0).abs() < 2e-3;
        if there {
            (self.target, self.distance) = (self.center, home);
        }
        self.back_off(surface);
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
    fn fov(&self, aspect: f32) -> f32 {
        let whole = if aspect < 1.0 { 2.0 * ((FOV / 2.0).tan() / aspect.max(0.2)).atan() } else { FOV };
        whole.max(self.open)
    }
    /// Où regarde chaque point de l'écran : le milieu, puis ce qu'on ajoute jusqu'au bord droit et
    /// jusqu'au bord haut. Le ciel se dessine avec, derrière l'objet.
    pub fn rays(&self, aspect: f32) -> [Vec3; 3] {
        let [right, up, back] = self.basis();
        let height = (self.fov(aspect) / 2.0).tan();
        [back.map(|c| -c), right.map(|c| c * height * aspect), up.map(|c| c * height)]
    }
    /// Où regarde cet endroit de l'écran, de -1 à 1, x à droite, y en haut.
    pub fn toward(&self, at: [f32; 2], aspect: f32) -> Vec3 {
        let [forward, right, up] = self.rays(aspect);
        along(along(forward, right, at[0]), up, at[1])
    }
    /// Ce que mesure à l'écran le bout de l'objet le plus proche : la part de la demi-hauteur que prend
    /// un mètre.
    pub fn metre(&self, aspect: f32) -> f32 {
        self.metre_at(self.gap, aspect)
    }
    /// La même mesure, à cette distance de l'œil.
    pub fn metre_at(&self, depth: f32, aspect: f32) -> f32 {
        1.0 / (depth.max(1e-6) * (self.fov(aspect) / 2.0).tan())
    }
    /// Au milieu de l'écran : à quelle distance est la matière, et combien de mètres y couvre le côté de
    /// ses images. Rien quand on regarde à côté.
    pub fn ahead(&self, surface: &Surface) -> Option<(f32, f32)> {
        surface.met(self.eye(), self.basis()[2].map(|c| -c))
    }
    /// L'angle du plus petit cône qui contient l'objet, et la part de la demi-hauteur de l'écran que
    /// couvre son rayon.
    pub fn cone(&self, aspect: f32) -> (f32, f32) {
        let half = (self.radius / self.distance).min(0.99).asin();
        (half * 2.0, half.tan() / (self.fov(aspect) / 2.0).tan())
    }
    /// L'objet seul, dans une image carrée qu'il remplit : ce que montrent les points, de loin.
    pub fn close_up(&self) -> Mat4 {
        let (near, far) = self.depths();
        multiply(&perspective(self.cone(1.0).0, 1.0, near, far), &self.look())
    }
    fn depths(&self) -> (f32, f32) {
        // Le coin de l'écran voit de biais : à moins de la moitié de l'écart, rien n'est jamais coupé.
        ((self.gap * 0.45).max(self.radius * 1e-4), self.away() + self.radius * 1.5)
    }
    /// La matrice qui mène du monde à l'écran. Les plans proche et lointain serrent l'objet : la
    /// profondeur garde ainsi toute sa finesse là où il est.
    pub fn view_projection(&self, aspect: f32) -> Mat4 {
        let (near, far) = self.depths();
        multiply(&perspective(self.fov(aspect), aspect, near, far), &self.look())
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

/// La forme seule de l'objet, gardée pour savoir ce qui est sous le doigt, et pour que l'œil n'entre pas
/// dans la matière.
#[derive(Debug, Clone, Default)]
pub struct Surface {
    points: Vec<Vec3>,
    /// La couleur de chacun, et sa place sur les images.
    skins: Vec<(Vec3, Paint)>,
    /// Pour chaque niveau de détail, ses triangles, et la boule qui contient chaque groupe de voisins :
    /// on ne regarde de près que les groupes utiles.
    levels: Vec<(Vec<u32>, Vec<(Vec3, f32)>)>,
    /// Le niveau qui compte : le plus fin que l'appareil dessine.
    level: usize,
    /// Les premiers points sont ceux d'une pièce (`scene.rs`) : on la voit, mais elle est creuse.
    hollow: usize,
}

const GROUP: usize = 32;

fn length(a: Vec3) -> f32 {
    dot(a, a).sqrt()
}

/// L'endroit d'un triangle le plus proche d'un point (Ericson, « Real-Time Collision Detection », 5.1.5).
fn nearest(p: Vec3, [a, b, c]: [Vec3; 3]) -> Vec3 {
    let (ab, ac) = (sub(b, a), sub(c, a));
    let (d1, d2) = (dot(ab, sub(p, a)), dot(ac, sub(p, a)));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let (d3, d4) = (dot(ab, sub(p, b)), dot(ac, sub(p, b)));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let (d5, d6) = (dot(ab, sub(p, c)), dot(ac, sub(p, c)));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return along(a, ab, d1 / (d1 - d3));
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return along(a, ac, d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 >= d3 && d5 >= d6 {
        return along(b, sub(c, b), (d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let all = va + vb + vc;
    along(along(a, ab, vb / all), ac, vc / all)
}

impl Surface {
    /// `levels` : combien de triangles a chaque niveau, à la suite dans cette surface.
    pub fn of(mesh: &Mesh, levels: &[usize]) -> Surface {
        let points: Vec<Vec3> = mesh.vertices.iter().map(|v| v.position).collect();
        let mut rest = &mesh.indices[..];
        let levels = levels.iter().map(|triangles| {
            let (corners, others) = rest.split_at((triangles * 3).min(rest.len()));
            rest = others;
            let ball = |corners: &[u32]| {
                let sum = corners.iter().fold([0.0; 3], |sum, i| along(sum, points[*i as usize], 1.0));
                let middle = sum.map(|c| c / corners.len() as f32);
                (middle, corners.iter().map(|i| length(sub(points[*i as usize], middle))).fold(0.0, f32::max))
            };
            (corners.to_vec(), corners.chunks(GROUP * 3).map(ball).collect())
        }).collect();
        Surface { points, skins: mesh.vertices.iter().map(|v| (v.material.color, v.paint)).collect(), levels, level: 0, hollow: 0 }
    }
    /// Ses murs arrêtent le regard, et n'enferment pas de matière : l'œil peut être des deux côtés.
    pub fn hollow(mut self) -> Surface {
        self.hollow = self.points.len();
        self
    }
    /// Ses images ont `finer` fois plus de points de côté que celles auxquelles on la compare.
    pub fn finer(mut self, finer: f32) -> Surface {
        for (_, paint) in &mut self.skins {
            paint.at = paint.at.map(|c| c * finer);
        }
        self
    }
    /// Ajoute le niveau le plus fin d'une autre surface.
    pub fn join(&mut self, other: Surface) {
        let base = self.points.len() as u32;
        self.points.extend(other.points);
        self.skins.extend(other.skins);
        let (Some((corners, balls)), Some((more, others))) = (self.levels.first_mut(), other.levels.into_iter().next()) else { return };
        // Les groupes gardent leur compte : le dernier se complète avec un triangle sans surface.
        if let Some(last) = corners.last().copied() {
            corners.resize(corners.len().next_multiple_of(GROUP * 3), last);
        }
        corners.extend(more.into_iter().map(|i| i + base));
        balls.extend(others);
    }
    /// Les triangles des objets posés dans une pièce, sans elle.
    pub fn things(&self) -> impl Iterator<Item = [Vec3; 3]> + '_ {
        let corners = self.levels.get(self.level).map_or(&[][..], |(corners, _)| corners);
        corners.chunks_exact(3).filter(|corners| corners[0] as usize >= self.hollow).map(|corners| [0, 1, 2].map(|i| self.points[corners[i] as usize]))
    }
    /// Le niveau le plus fin que l'appareil dessine : c'est lui que l'œil ne traverse pas.
    pub fn use_level(&mut self, level: usize) {
        self.level = level;
    }
    /// Les groupes de triangles que `useful` retient, d'après la boule qui les contient.
    fn groups(&self, useful: impl Fn(Vec3, f32) -> bool) -> impl Iterator<Item = &[u32]> {
        self.levels.get(self.level).into_iter().flat_map(|(corners, balls)| corners.chunks(GROUP * 3).zip(balls)).filter(move |(_, (middle, radius))| useful(*middle, *radius)).map(|(corners, _)| corners)
    }
    /// Tout ce que ce regard rencontre, dans le désordre : à combien de fois `toward`, de face ou de dos,
    /// et les coins du triangle.
    fn meet(&self, eye: Vec3, toward: Vec3, mut found: impl FnMut(f32, bool, &[u32])) {
        let speed = dot(toward, toward);
        let near = |middle: Vec3, radius: f32| {
            let from = sub(middle, eye);
            let side = cross(from, toward);
            dot(side, side) <= radius * radius * speed * 1.001 && dot(from, toward) >= -radius * speed.sqrt()
        };
        for corners in self.groups(near).flat_map(|group| group.chunks_exact(3)) {
            let [a, b, c] = [0, 1, 2].map(|i| self.points[corners[i] as usize]);
            let (ab, ac) = (sub(b, a), sub(c, a));
            let across = cross(toward, ac);
            let facing = dot(ab, across);
            if facing == 0.0 {
                continue;
            }
            let from = sub(eye, a);
            let u = dot(from, across) / facing;
            let turned = cross(from, ab);
            let v = dot(toward, turned) / facing;
            let far = dot(ac, turned) / facing;
            if u >= 0.0 && v >= 0.0 && u + v <= 1.0 && far > 0.0 {
                found(far, facing > 0.0, corners);
            }
        }
    }
    /// Où ce regard rencontre la surface d'abord : combien de fois `toward` depuis `eye`. Une face vue
    /// de dos ne se dessine pas : elle n'arrête pas le regard.
    pub fn hit(&self, eye: Vec3, toward: Vec3) -> Option<f32> {
        self.met(eye, toward).map(|(far, _)| far)
    }
    /// La même rencontre, et combien de mètres y couvre le côté des images de l'objet.
    fn met(&self, eye: Vec3, toward: Vec3) -> Option<(f32, f32)> {
        let mut first: Option<(f32, [usize; 3])> = None;
        self.meet(eye, toward, |far, front, corners| {
            if front && first.is_none_or(|(nearest, _)| far < nearest) {
                first = Some((far, [0, 1, 2].map(|i| corners[i] as usize)));
            }
        });
        first.map(|(far, [a, b, c])| {
            let across = cross(sub(self.points[b], self.points[a]), sub(self.points[c], self.points[a]));
            let [[ax, ay], [bx, by], [cx, cy]] = [a, b, c].map(|i| self.skins[i].1.at);
            let images = ((bx - ax) * (cy - ay) - (cx - ax) * (by - ay)).abs();
            (far, if images > 0.0 { (length(across) / images).sqrt() } else { 0.0 })
        })
    }
    /// La première surface dans cette direction, de face ou de dos.
    pub fn wall(&self, eye: Vec3, toward: Vec3) -> Option<f32> {
        let mut first: Option<f32> = None;
        self.meet(eye, toward, |far, _, _| first = Some(first.map_or(far, |nearest| nearest.min(far))));
        first
    }
    /// Ce point est dans la matière. Trois directions comptent chacune ce qu'on y quitte et ce qu'on y
    /// rencontre ; un regard qui frôle une arête peut se tromper : la majorité l'emporte.
    pub fn inside(&self, point: Vec3) -> bool {
        let votes = [[0.31, 0.89, 0.33], [-0.72, 0.21, 0.66], [0.13, -0.95, -0.28]].iter().filter(|toward| {
            let mut count = 0;
            self.meet(point, **toward, |_, front, _| count += if front { -1 } else { 1 });
            count > 0
        });
        votes.count() >= 2
    }
    /// La matière la plus proche de ce point : sa couleur, et sa place sur les images.
    pub fn skin(&self, point: Vec3) -> Option<(Vec3, Paint)> {
        let (_, corners) = self.nearest_to(point)?;
        let skins = corners.map(|i| self.skins[i as usize]);
        // Le milieu du triangle : ses bords touchent parfois un autre morceau de l'image.
        let at = [0, 1].map(|axis| skins.iter().map(|(_, paint)| paint.at[axis]).sum::<f32>() / 3.0);
        Some((skins[0].0, Paint { at, ..skins[0].1 }))
    }
    /// La distance d'un point à la matière ; rien quand il n'y en a pas.
    pub fn gap(&self, point: Vec3) -> Option<f32> {
        self.nearest_to(point).map(|(gap, _)| gap)
    }
    fn nearest_to(&self, point: Vec3) -> Option<(f32, [u32; 3])> {
        // Au plus loin, le bout opposé de la boule la plus proche.
        let least = self.levels.get(self.level)?.1.iter().map(|(middle, radius)| length(sub(*middle, point)) + radius).fold(f32::MAX, f32::min);
        let best = std::cell::Cell::new(least * least * 1.001);
        let mut found = None;
        let near = |middle: Vec3, radius: f32| {
            let least = (length(sub(middle, point)) - radius).max(0.0);
            least * least <= best.get()
        };
        for corners in self.groups(near).flat_map(|group| group.chunks_exact(3)) {
            let away = sub(point, nearest(point, [0, 1, 2].map(|i| self.points[corners[i] as usize])));
            if dot(away, away) <= best.get() {
                best.set(dot(away, away));
                found = Some([corners[0], corners[1], corners[2]]);
            }
        }
        found.map(|corners| (best.get().sqrt(), corners))
    }
    /// De combien avancer dans cette direction (de longueur 1) pour être hors de la matière, à `berth` de
    /// toute surface. Zéro quand on y est déjà.
    ///
    /// Dedans ou dehors se compte sur le chemin qui reste : on sort de la matière par une face vue de dos,
    /// on y entre par une face vue de face.
    pub fn way_out(&self, from: Vec3, toward: Vec3, berth: f32) -> f32 {
        let mut walls: Vec<(f32, bool)> = Vec::new();
        self.meet(from, toward, |far, front, corners| {
            if corners[0] as usize >= self.hollow {
                walls.push((far, front));
            }
        });
        walls.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Une arête touche deux triangles : ce n'est qu'une rencontre.
        walls.dedup_by(|b, a| a.1 == b.1 && b.0 - a.0 < 1e-6);
        let mut at = 0.0;
        for _ in 0..256 {
            let inside: i32 = walls.iter().filter(|(far, _)| *far > at).map(|(_, front)| if *front { -1 } else { 1 }).sum();
            if let Some((next, _)) = walls.iter().find(|(far, _)| *far > at).filter(|_| inside > 0) {
                at = *next;
                continue;
            }
            match self.gap(along(from, toward, at)) {
                Some(room) if room < berth * 0.999 => at += (berth - room).max(berth * 0.1),
                _ => return at,
            }
        }
        at
    }
}

/// Une surface faite de triangles.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

/// Les deux coins de la boîte qui contient ces points.
pub fn bounds(points: impl Iterator<Item = Vec3>) -> [Vec3; 2] {
    points.fold([[f32::MAX; 3], [f32::MIN; 3]], |[low, high], p| [[0, 1, 2].map(|i| low[i].min(p[i])), [0, 1, 2].map(|i| high[i].max(p[i]))])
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
        let [low, high] = bounds(self.vertices.iter().map(|v| v.position));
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
        let camera = Camera { target: [0.0; 3], center: [0.0; 3], radius: 1.0, distance: 4.0, yaw: 0.0, pitch: 0.0, gap: 3.0, through: Sides::default(), open: 0.0 };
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
                camera.turn(0.3, if step % 2 == 0 { 0.5 } else { -0.7 }, &Surface::default());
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
                camera.turn(yaw, pitch, &Surface::default());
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
            camera.turn(0.0, TAU / 8.0, &Surface::default());
        }
        assert!(near(camera.pitch, start.pitch));
    }

    #[test]
    fn what_is_under_the_fingers_stays_there_down_to_the_surface_and_back() {
        let ball = sphere(0.8, 64, 32, Material::paint([0.5; 3]));
        let surface = Surface::of(&ball, &[ball.triangles()]);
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
                assert!(camera.gap >= 0.8 * CLOSEST / 2.0, "l'œil n'entre pas dans l'objet");
            }
            assert!(camera.gap < 0.8 * CLOSEST * 1.5, "tout près de la surface : {}", camera.gap);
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
    fn the_matter_is_measured_from_outside_and_from_inside() {
        let block = cube(1.0, Material::paint([0.5; 3]));
        let surface = Surface::of(&block, &[block.triangles()]);
        for (point, gap) in [([2.0, 0.0, 0.0], 1.5), ([0.1, 0.7, 0.2], 0.2), ([0.0, 0.1, 0.0], 0.4), ([1.5, 1.5, 0.0], 2f32.sqrt()), ([1.5, 1.5, 1.5], 3f32.sqrt())] {
            assert!(near(surface.gap(point).unwrap(), gap), "{point:?} : {:?}", surface.gap(point));
        }
        assert!(Surface::default().gap([0.0; 3]).is_none());
        // Dehors, et assez loin : on ne bouge pas. Dedans : on sort, et l'on garde l'écart demandé.
        assert_eq!(surface.way_out([0.0, 0.0, 0.7], [0.0, 0.0, 1.0], 0.1), 0.0);
        assert!((surface.way_out([0.1, 0.2, 0.0], [0.0, 0.0, 1.0], 0.1) - 0.6).abs() < 2e-3);
        assert!((surface.way_out([0.1, 0.2, 0.52], [0.0, 0.0, 1.0], 0.1) - 0.08).abs() < 2e-3);
        // Deux blocs à la suite : la place entre les deux suffit, ou ne suffit pas.
        let two = block.clone().with(cube(1.0, Material::paint([0.5; 3])), [0.0, 0.0, 1.4]);
        let surface = Surface::of(&two, &[two.triangles()]);
        assert!((surface.way_out([0.1, 0.2, 0.0], [0.0, 0.0, 1.0], 0.1) - 0.6).abs() < 2e-3);
        assert!((surface.way_out([0.1, 0.2, 0.0], [0.0, 0.0, 1.0], 0.3) - 2.2).abs() < 2e-3);
    }

    /// De tout près, on tourne autour de la chaise dans tous les sens : l'œil reste dehors, et rien de ce
    /// qu'il voit n'est coupé.
    #[test]
    fn the_eye_goes_round_the_matter_and_never_through_it() {
        let (mesh, shapes) = crate::holo3d::Model::read(include_bytes!("../mondes/chaise.holo3d")).unwrap().shapes();
        let surface = Surface::of(&mesh, &shapes.iter().map(|s| s.triangles).collect::<Vec<_>>());
        let (center, radius) = mesh.sphere();
        let (mut moved, mut pushed) = (0, 0);
        for start in 0..24 {
            let mut camera = Camera::around(center, radius);
            camera.turn(start as f32 * 0.7, start as f32 * 1.3, &surface);
            let at = [(start % 5) as f32 * 0.2 - 0.4, (start % 7) as f32 * 0.15 - 0.45];
            for _ in 0..[30, 60, 120][start % 3] {
                camera.approach(1.06, at, 0.45, &surface);
            }
            let close = camera.distance;
            for step in 0..80 {
                let before = camera.eye();
                camera.turn([0.11, -0.07, 0.0][step / 27], [0.04, 0.09, -0.12][step / 27], &surface);
                assert!(!surface.inside(camera.eye()), "départ {start}, pas {step} : l'œil est dans la matière");
                assert!(camera.gap >= radius * CLOSEST * 0.49, "départ {start}, pas {step} : {}", camera.gap);
                assert!(near(camera.gap, surface.gap(camera.eye()).unwrap()));
                moved += usize::from(length(sub(camera.eye(), before)) > 0.0);
            }
            pushed += usize::from(camera.distance > close * 1.01);
        }
        assert!(moved > 1900 && pushed >= 12, "{moved} pas, {pushed} fois repoussé");
    }

    /// D'où que l'on vienne, et où que l'on pince, vide ou bois, on finit tout près de la matière : ce que
    /// l'œil frôle en passant ne l'arrête pas.
    #[test]
    fn approaching_never_stops_half_way() {
        let (mesh, shapes) = crate::holo3d::Model::read(include_bytes!("../mondes/chaise.holo3d")).unwrap().shapes();
        let surface = Surface::of(&mesh, &shapes.iter().map(|s| s.triangles).collect::<Vec<_>>());
        let (center, radius) = mesh.sphere();
        let mut seed = 7u64;
        let mut chance = || {
            seed = seed * 16807 % 2147483647;
            seed as f32 / 2147483647.0 * 2.0 - 1.0
        };
        let mut far = Vec::new();
        for start in 0..120 {
            let mut camera = Camera::around(center, radius);
            camera.turn(chance() * 3.0, chance() * 1.5, &surface);
            for steps in [16, 80] {
                let at = [chance() * 0.8, chance() * 0.7];
                for _ in 0..steps {
                    camera.approach(1.13, at, 0.5, &surface);
                }
                if steps == 16 {
                    camera.turn(chance() * 0.8, chance() * 0.6, &surface);
                }
            }
            if camera.gap > radius * CLOSEST * 2.0 {
                far.push((start, camera.gap / radius));
            }
        }
        assert!(far.is_empty(), "{} approches arrêtées en chemin : {far:?}", far.len());
    }

    /// `Model(through:)` : la matière se traverse de partout, ou seulement par les côtés permis ; sinon elle
    /// reste pleine.
    #[test]
    fn the_matter_can_be_crossed_only_from_the_sides_the_author_allows() {
        let block = cube(1.0, Material::paint([0.5; 3]));
        let surface = Surface::of(&block, &[block.triangles()]);
        let (center, radius) = block.sphere();
        // Chaque direction : de quel angle on regarde, et le côté du cube qu'on a devant soi.
        let ways = [("front", 0.0, 0.0), ("right", PI / 2.0, 0.0), ("back", PI, 0.0), ("left", -PI / 2.0, 0.0), ("top", 0.1, PI / 2.0), ("bottom", 0.1, -PI / 2.0)];
        // Le chemin de l'œil : dans la matière à un moment ; ressorti, et où.
        let travel = |through: &str, yaw: f32, pitch: f32| {
            let mut camera = Camera { yaw, pitch, through: Sides::read(through).unwrap(), ..Camera::around(center, radius) };
            let start = camera.eye();
            let (mut inside, mut last) = (0, start);
            for step in 0..260 {
                camera.approach(1.06, [0.0; 2], 0.5, &surface);
                let eye = camera.eye();
                assert!(length(sub(eye, last)) < 0.35 && eye.iter().all(|c| c.is_finite()), "{through}, pas {step} : un saut de {last:?} à {eye:?}");
                assert_eq!(camera.way_out(&surface).is_some(), surface.inside(eye));
                inside += usize::from(surface.inside(eye));
                last = eye;
            }
            (inside, dot(start, last) < 0.0 && !surface.inside(last), camera)
        };
        for (side, yaw, pitch) in ways {
            for through in ["all", side] {
                let (inside, out, mut camera) = travel(through, yaw, pitch);
                assert!(inside > 20 && out, "{through} par {side} : {inside} pas dedans, ressorti : {out}");
                assert!(camera.beyond(0.5, &surface), "{side} : de l'autre côté, il n'y a plus rien devant");
                assert!(camera.gap < radius * BERTH, "{side} : on reste tout près de la sortie, {}", camera.gap);
                // En reculant, on repasse par la matière, sans saut, jusqu'à revoir l'objet entier.
                let (mut last, mut again) = (camera.eye(), 0);
                while camera.distance < Camera::home(radius) {
                    camera.approach(1.0 / 1.06, [0.0; 2], 0.5, &surface);
                    assert!(length(sub(camera.eye(), last)) < 0.35);
                    last = camera.eye();
                    again += usize::from(surface.inside(last));
                }
                assert!(again > 5 && camera.target == center, "{side} : {again}");
            }
            for others in ways.iter().filter(|(other, ..)| *other != side).map(|(other, ..)| *other).chain([""]) {
                let (inside, _, camera) = travel(others, yaw, pitch);
                assert!(inside == 0 && camera.gap < radius * CLOSEST * 1.5, "« {others} » n'ouvre pas {side} : {inside}");
            }
        }
        // De biais, entre deux côtés permis, on passe aussi ; s'ils sont fermés, non.
        for (yaw, pitch) in [(PI / 4.0, 0.0), (0.0, PI / 4.0), (0.8, 0.6), (2.5, -0.7), (4.0, 1.2)] {
            assert!(travel("all", yaw, pitch).1, "{yaw} {pitch}");
        }
        assert!(travel("front right", PI / 4.0 + 0.02, 0.0).1 && travel("front right", PI / 4.0 - 0.02, 0.0).1);
        assert_eq!(travel("back left", PI / 4.0 + 0.02, 0.0).0, 0);
        assert!(Sides::read("top under").is_none() && !Sides::read("").unwrap().any());
    }

    /// La vraie chaise : de partout, on entre dans le bois et on en ressort, sans rester pris dedans, et
    /// l'on revient à la chaise entière.
    #[test]
    fn the_chair_can_be_crossed_from_everywhere() {
        let (mesh, shapes) = crate::holo3d::Model::read(include_bytes!("../mondes/chaise.holo3d")).unwrap().shapes();
        let surface = Surface::of(&mesh, &shapes.iter().map(|s| s.triangles).collect::<Vec<_>>());
        let (center, radius) = mesh.sphere();
        for start in 0..40 {
            let mut camera = Camera { through: Sides::read("all").unwrap(), ..Camera::around(center, radius) };
            camera.turn(start as f32 * 0.7, start as f32 * 1.3, &surface);
            let at = [(start % 5) as f32 * 0.1 - 0.2, (start % 7) as f32 * 0.1 - 0.3];
            let (mut entered, mut left, mut was) = (0, 0, false);
            // Assez pour traverser une fois ; puis jusqu'à sortir du morceau où l'on se trouve.
            for step in 0..400 {
                if step > 200 && !was {
                    break;
                }
                camera.approach(1.08, at, 0.45, &surface);
                let now = surface.inside(camera.eye());
                entered += usize::from(now && !was);
                left += usize::from(was && !now);
                was = now;
            }
            assert!(entered >= 1 && left == entered, "départ {start} : entré {entered} fois, ressorti {left} fois");
            assert!((0..400).any(|_| camera.go_home(0.1, &surface)) && camera.target == center);
        }
        // La couleur du bois traversé vient de ses images.
        let (_, paint) = surface.skin(center).unwrap();
        assert!(paint.images[0] != NO_IMAGE && paint.at.iter().all(|c| (-0.01..1.01).contains(c)), "{paint:?}");
    }

    /// Au clavier, on s'approche du milieu de l'écran : s'il tombe dans un vide de l'objet, la matière la
    /// plus proche y vient.
    #[test]
    fn aiming_at_a_hole_leads_to_the_matter_next_to_it() {
        let pair = cube(0.4, Material::paint([0.5; 3])).with(cube(0.4, Material::paint([0.5; 3])), [1.0, 0.0, 0.0]);
        let surface = Surface::of(&pair, &[pair.triangles()]);
        let (center, radius) = pair.sphere();
        let mut camera = Camera { yaw: 0.0, pitch: 0.0, ..Camera::around(center, radius) };
        assert!(camera.ahead(&surface).is_none(), "le vide entre les deux cubes");
        for _ in 0..80 {
            camera.approach(1.15, [0.0; 2], 0.6, &surface);
        }
        let (depth, _) = camera.ahead(&surface).expect("la matière est au milieu de l'écran");
        assert!(depth < radius * 0.01 && camera.gap >= radius * CLOSEST * 0.49, "{depth} {}", camera.gap);
    }

    #[test]
    fn going_home_finds_the_whole_object_again() {
        let ball = sphere(0.8, 32, 16, Material::paint([0.5; 3]));
        let surface = Surface::of(&ball, &[ball.triangles()]);
        let start = Camera::around([0.0; 3], 0.8);
        let mut camera = start;
        camera.approach(30.0, [0.2, 0.2], 1.0, &surface);
        assert!(camera.distance < 0.4, "{}", camera.distance);
        let steps = (0..200).take_while(|_| !camera.go_home(0.2, &surface)).count();
        assert!(steps < 60, "{steps}");
        assert_eq!(Camera { gap: start.gap, ..camera }, start);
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
            camera.turn(0.7, 0.2, &Surface::default());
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
            camera.turn(2.1, -0.6, &Surface::default());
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

    /// `cargo` accepte ces mots, Chrome les refuse, et l'écran reste noir.
    #[test]
    fn the_drawing_programs_use_no_reserved_word() {
        const RESERVED: &str = " abstract active as asm async attribute auto await become cast catch class common compile const_cast constructor crate debugger decltype delete demote do dynamic_cast enum explicit export extends extern external fallthrough filter final finally friend from fxgroup get goto handle highp impl implements import inline instanceof interface layout lowp macro match mediump meta mod module move mut mutable namespace new nil noexcept noinline null nullptr of operator package packoffset pass patch point precise precision premerge priv protected pub public readonly ref regardless register require resource restrict self set shared sizeof smooth snorm static static_assert std subroutine super target template this throw trait try type typedef typeid typename typeof union unless unorm unsafe unsized use using varying virtual volatile where with writeonly yield ";
        for (file, program) in [("solid", include_str!("solid.wgsl")), ("far", include_str!("far.wgsl")), ("renderer", include_str!("renderer.wgsl"))] {
            for (line, text) in program.lines().enumerate() {
                let code = text.split("//").next().unwrap_or("");
                for word in code.split(|c: char| !c.is_alphanumeric() && c != '_').filter(|word| !word.is_empty()) {
                    assert!(!RESERVED.contains(&format!(" {word} ")), "{file}.wgsl, ligne {} : « {word} » est réservé", line + 1);
                }
            }
        }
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
