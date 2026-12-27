//! Une scène : une pièce, des objets posés dedans, et la lumière qu'ils se cachent les uns aux autres
//! (PLAN-3D, « Après la chaise »). Du calcul seul, comme `solid.rs` : le dessin est dans `renderer.rs`.
//!
//! Le milieu du sol est à (0, 0, 0). La pièce se regarde comme une maison de poupée : un mur ne se voit
//! que du dedans, celui qui est devant nous s'efface donc de lui-même, et il n'y a pas de plafond.

use std::f32::consts::TAU;

use crate::detail::{self, Shape};
use crate::solid::{cross, dot, multiply, normalize, Mat4, Material, Mesh, Paint, Vec3, Vertex, NO_IMAGE};

/// La lumière du ciel arrive de ces directions : chacune se calcule une fois.
pub const SKIES: usize = 96;

/// Où un objet est posé : son pied, en mètres, et de combien il tourne vers la gauche, en radians.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Place {
    pub at: Vec3,
    pub turn: f32,
}

impl Place {
    /// Les trois premières lignes de sa matrice : ce que lit la carte graphique, une fois par objet.
    pub fn rows(&self) -> [[f32; 4]; 3] {
        let (sin, cos) = self.turn.sin_cos();
        let [x, y, z] = self.at;
        [[cos, 0.0, sin, x], [0.0, 1.0, 0.0, y], [-sin, 0.0, cos, z]]
    }
    pub fn put(&self, p: Vec3) -> Vec3 {
        let rows = self.rows();
        [0, 1, 2].map(|i| rows[i][0] * p[0] + rows[i][1] * p[1] + rows[i][2] * p[2] + rows[i][3])
    }
    fn lean(&self, n: Vec3) -> Vec3 {
        let rows = self.rows();
        [0, 1, 2].map(|i| rows[i][0] * n[0] + rows[i][1] * n[1] + rows[i][2] * n[2])
    }
    /// L'objet, là où il est posé.
    pub fn moved(&self, mesh: &Mesh) -> Mesh {
        Mesh { vertices: mesh.vertices.iter().map(|v| Vertex { position: self.put(v.position), normal: self.lean(v.normal), ..*v }).collect(), indices: mesh.indices.clone() }
    }
}

/// Où est chaque sommet de cet objet posé là, et de quel côté il regarde : de quoi calculer la lumière qu'il
/// reçoit du ciel.
pub fn spots(mesh: &Mesh, place: Place) -> Vec<[Vec3; 2]> {
    mesh.vertices.iter().map(|v| [place.put(v.position), normalize(place.lean(v.normal))]).collect()
}

/// Un objet de la scène, et ce qu'on en montre.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub place: Place,
    /// La boule qui le contient, là où il est posé.
    pub center: Vec3,
    pub radius: f32,
    pub shapes: Vec<Shape>,
    pub level: usize,
    /// Le niveau qui s'en va, et où en est le passage, de 0 à 1.
    pub leaving: Option<(usize, f32)>,
}

impl Piece {
    pub fn new(place: Place, mesh: &Mesh, shapes: Vec<Shape>) -> Piece {
        let (center, radius) = mesh.sphere();
        // En arrivant, le plus simple : `advance` prend le bon dès l'image suivante.
        Piece { place, center: place.put(center), radius, level: shapes.len().saturating_sub(1), shapes, leaving: None }
    }
    /// Fait avancer le passage en cours, ou commence celui vers `wanted`.
    pub fn advance(&mut self, wanted: usize, part: f32) {
        if let Some((from, progress)) = self.leaving {
            self.leaving = Some((from, progress + part)).filter(|(_, progress)| *progress < 1.0);
        } else if wanted != self.level {
            self.leaving = Some((std::mem::replace(&mut self.level, wanted), 0.0));
        }
    }
    /// Le niveau qui fait ses ombres : le plus simple à moins de `error` mètres de l'objet complet. Il ne
    /// change pas quand on s'approche : les ombres se dessinent une fois pour toutes.
    pub fn shading(shapes: &[Shape], error: f32) -> usize {
        shapes.iter().rposition(|shape| shape.error <= error).unwrap_or(0)
    }
}

/// Le niveau de chaque objet : celui qui se voit d'ici (`pixels` : ce que mesure un mètre à l'écran, là où
/// est cet objet), puis, si la scène entière dépasse ce que l'appareil peut dessiner, on simplifie d'abord
/// là où cela se voit le moins.
pub fn levels(pieces: &[Piece], pixels: impl Fn(&Piece) -> f32, triangles: usize) -> Vec<usize> {
    let sizes: Vec<f32> = pieces.iter().map(&pixels).collect();
    let mut levels: Vec<usize> = pieces.iter().zip(&sizes).map(|(piece, pixels)| detail::level(&piece.shapes, *pixels, usize::MAX, Some(piece.level))).collect();
    let drawn = |levels: &[usize]| pieces.iter().zip(levels).filter_map(|(piece, level)| piece.shapes.get(*level)).map(|shape| shape.triangles).sum::<usize>();
    while drawn(&levels) > triangles {
        // Rester où l'on est coûte un peu moins que changer : deux objets semblables n'échangent pas
        // leurs niveaux à chaque pas.
        let seen = |i: usize| pieces[i].shapes.get(levels[i] + 1).map(|next| next.error * sizes[i] * if levels[i] < pieces[i].level { 0.75 } else { 1.0 });
        let Some((least, _)) = (0..pieces.len()).filter_map(|i| Some((i, seen(i)?))).min_by(|a, b| a.1.total_cmp(&b.1)) else { break };
        levels[least] += 1;
    }
    levels
}

/// Une pièce rectangulaire, en mètres : sa largeur (X), sa profondeur (Z), sa hauteur.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Room {
    pub size: [f32; 3],
    pub walls: Material,
    pub floor: Material,
    /// Ce que mesure une image du sol, en mètres ; rien quand il est d'une couleur unie.
    pub tile: Option<f32>,
}

/// Une plinthe : sa hauteur et son épaisseur, en mètres.
const SKIRTING: [f32; 2] = [0.09, 0.006];

impl Room {
    /// La boule que l'œil regarde. Les coins du plafond n'ont rien à montrer : ils sortent de l'écran, et la
    /// pièce le remplit mieux.
    pub fn ball(&self) -> (Vec3, f32) {
        let [width, depth, height] = self.size;
        ([0.0, height * 0.42, 0.0], (width * width + depth * depth + height * height).sqrt() * 0.4)
    }
    /// Ses murs, son sol et ses plinthes, tournés vers l'intérieur. `cell` : le côté des carreaux, en
    /// mètres. La lumière du ciel se calcule à chaque coin : il en faut assez pour que l'ombre d'un pied
    /// de table se voie.
    pub fn mesh(&self, cell: f32) -> Mesh {
        let [width, height, depth] = [self.size[0], self.size[2], self.size[1]];
        let (w, d) = (width / 2.0, depth / 2.0);
        let mut mesh = Mesh::default();
        let floor = |at: Vec3| self.tile.map_or(Paint::NONE, |tile| Paint { at: [at[0] / tile, at[2] / tile], images: [0, 0, 0, NO_IMAGE] });
        let plain = |_: Vec3| Paint::NONE;
        // Un coin, puis les deux côtés qui en partent ; la face regarde vers `droite × haut`.
        grid(&mut mesh, [-w, 0.0, d], [width, 0.0, 0.0], [0.0, 0.0, -depth], cell, self.floor, floor);
        let skirting = Material { color: self.walls.color.map(|c| c + (0.75 - c) * 0.6), roughness: 0.45, metal: 0.0 };
        for (corner, side) in [([-w, 0.0, -d], [width, 0.0, 0.0]), ([w, 0.0, d], [-width, 0.0, 0.0]), ([-w, 0.0, d], [0.0, 0.0, -depth]), ([w, 0.0, -d], [0.0, 0.0, depth])] as [(Vec3, Vec3); 4] {
            let up = [0.0, height, 0.0];
            grid(&mut mesh, corner, side, up, cell * 2.0, self.walls, plain);
            // Sans dessus : tourné vers le haut, il se verrait encore quand le mur s'efface.
            let out = normalize(cross(side, up)).map(|c| c * SKIRTING[1]);
            grid(&mut mesh, [0, 1, 2].map(|i| corner[i] + out[i]), side, [0.0, SKIRTING[0], 0.0], cell * 2.0, skirting, plain);
        }
        mesh
    }
}

/// Un rectangle, en carreaux d'au plus `cell` mètres de côté.
fn grid(mesh: &mut Mesh, corner: Vec3, right: Vec3, up: Vec3, cell: f32, material: Material, paint: impl Fn(Vec3) -> Paint) {
    let many = |side: Vec3| (dot(side, side).sqrt() / cell).ceil().clamp(1.0, 256.0) as u32;
    let (across, high) = (many(right), many(up));
    let normal = normalize(cross(right, up));
    let base = mesh.vertices.len() as u32;
    for row in 0..=high {
        for column in 0..=across {
            let (a, b) = (column as f32 / across as f32, row as f32 / high as f32);
            let position = [0, 1, 2].map(|i| corner[i] + right[i] * a + up[i] * b);
            mesh.vertices.push(Vertex { position, normal, material, paint: paint(position) });
        }
    }
    for row in 0..high {
        for column in 0..across {
            let at = base + row * (across + 1) + column;
            let above = at + across + 1;
            mesh.indices.extend([at, at + 1, above + 1, at, above + 1, above]);
        }
    }
}

/// D'où vient la lumière du ciel : des directions réparties sur la moitié haute, en spirale.
pub fn skies() -> [Vec3; SKIES] {
    std::array::from_fn(|i| {
        let up = 0.12 + 0.86 * (i as f32 + 0.5) / SKIES as f32;
        let around = i as f32 * TAU * 0.618_034;
        let flat = (1.0 - up * up).sqrt();
        [flat * around.cos(), up, flat * around.sin()]
    })
}

/// La scène vue depuis une lumière très lointaine, dans la direction `toward` : tout ce que contient cette
/// sphère tient dans l'image ; la profondeur va de 0, près de la lumière, à 1.
pub fn from_light(toward: Vec3, center: Vec3, radius: f32) -> Mat4 {
    let back = normalize(toward);
    let aside = if back[1].abs() > 0.99 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let right = normalize(cross(aside, back));
    let up = cross(back, right);
    let look = [
        [right[0], up[0], back[0], 0.0],
        [right[1], up[1], back[1], 0.0],
        [right[2], up[2], back[2], 0.0],
        [-dot(right, center), -dot(up, center), -dot(back, center), 1.0],
    ];
    let flat = 1.0 / radius;
    multiply(&[[flat, 0.0, 0.0, 0.0], [0.0, flat, 0.0, 0.0], [0.0, 0.0, -0.5 * flat, 0.0], [0.0, 0.0, 0.5, 1.0]], &look)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solid::{project, sub, Camera, Surface};

    fn near(a: Vec3, b: Vec3) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-4)
    }
    fn room(tile: Option<f32>) -> Room {
        Room { size: [4.0, 3.0, 2.5], walls: Material::paint([0.7; 3]), floor: Material::paint([0.3, 0.2, 0.1]), tile }
    }

    #[test]
    fn an_object_turns_to_the_left_then_goes_to_its_place() {
        let place = Place { at: [1.0, 0.5, -2.0], turn: TAU / 4.0 };
        // Ce qui était à sa droite regarde maintenant vers le fond ; ce qui était devant, vers la droite.
        assert!(near(place.put([1.0, 0.0, 0.0]), [1.0, 0.5, -3.0]));
        assert!(near(place.put([0.0, 0.0, 1.0]), [2.0, 0.5, -2.0]));
        let moved = place.moved(&Mesh { vertices: vec![Vertex { position: [0.0; 3], normal: [0.0, 0.0, 1.0], material: Material::paint([0.5; 3]), paint: Paint::NONE }], indices: vec![] });
        assert!(near(moved.vertices[0].normal, [1.0, 0.0, 0.0]) && near(moved.vertices[0].position, place.at));
        assert_eq!(spots(&moved, Place::default()), [[place.at, moved.vertices[0].normal]]);
        assert_eq!(Place::default().rows(), [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]]);
    }

    /// Chaque face d'une pièce regarde vers son milieu : le mur devant l'œil ne se dessine pas.
    #[test]
    fn a_room_is_seen_from_inside_only() {
        for cell in [0.05, 0.5, 100.0] {
            let mesh = room(Some(2.0)).mesh(cell);
            let middle = [0.0, 1.2, 0.0];
            for corners in mesh.indices.chunks_exact(3) {
                let [a, b, c] = [0, 1, 2].map(|i| mesh.vertices[corners[i] as usize].position);
                let face = cross(sub(b, a), sub(c, a));
                assert!(dot(face, face) > 0.0, "un triangle plat");
                assert!(dot(face, mesh.vertices[corners[0] as usize].normal) > 0.0, "la face et sa lumière ne regardent pas du même côté");
                assert!(dot(face, sub(middle, a)) > 0.0, "{a:?}");
            }
            let (low, high) = mesh.vertices.iter().fold(([f32::MAX; 3], [f32::MIN; 3]), |(low, high), v| ([0, 1, 2].map(|i| low[i].min(v.position[i])), [0, 1, 2].map(|i| high[i].max(v.position[i]))));
            assert!(near(low, [-2.0, 0.0, -1.5]) && near(high, [2.0, 2.5, 1.5]));
        }
        // Le sol porte ses images, à leur taille ; pas les murs.
        let mesh = room(Some(2.0)).mesh(1.0);
        let tiled: Vec<&Vertex> = mesh.vertices.iter().filter(|v| v.paint.images[0] == 0).collect();
        assert!(!tiled.is_empty() && tiled.iter().all(|v| v.position[1] == 0.0 && v.paint.at == [v.position[0] / 2.0, v.position[2] / 2.0]));
        assert!(room(None).mesh(1.0).vertices.iter().all(|v| v.paint == Paint::NONE));
    }

    #[test]
    fn a_light_sees_the_whole_scene_and_what_is_nearer_to_it_first() {
        let (center, radius) = ([0.3, 1.0, -0.2], 2.5);
        for toward in skies().into_iter().chain([crate::sky::SUN, [0.0, 1.0, 0.0]]) {
            assert!((dot(toward, toward) - 1.0).abs() < 1e-3 && toward[1] > 0.1, "le ciel est au-dessus : {toward:?}");
            let light = from_light(toward, center, radius);
            for around in skies().into_iter().flat_map(|d| [d, d.map(|c| -c)]) {
                let seen = project(&light, [0, 1, 2].map(|i| center[i] + around[i] * radius)).unwrap();
                assert!(seen[0].abs() <= 1.001 && seen[1].abs() <= 1.001 && (-0.001..=1.001).contains(&seen[2]), "{seen:?}");
            }
            let depth = |by: f32| project(&light, [0, 1, 2].map(|i| center[i] + toward[i] * by)).unwrap();
            assert!(depth(1.0)[2] < depth(-1.0)[2]);
            assert!((depth(1.0)[0] - depth(-1.0)[0]).abs() < 1e-5, "deux points sur le même rayon se cachent");
        }
    }

    #[test]
    fn a_scene_too_heavy_is_simplified_first_where_nobody_sees_it() {
        let shapes = vec![Shape { triangles: 10_000, error: 0.0 }, Shape { triangles: 5_000, error: 0.002 }, Shape { triangles: 1_000, error: 0.01 }];
        let piece = |x: f32| {
            let mut piece = Piece::new(Place { at: [x, 0.0, 0.0], turn: 0.0 }, &crate::solid::cube(1.0, Material::paint([0.5; 3])), shapes.clone());
            piece.level = 0;
            piece
        };
        let mut pieces = vec![piece(1.0), piece(2.0), piece(8.0)];
        let pixels = |piece: &Piece| 2000.0 / piece.center[0];
        assert_eq!(levels(&pieces, pixels, usize::MAX), [0, 0, 1], "au loin, le plus simple suffit");
        assert_eq!(levels(&pieces, pixels, 20_000), [0, 1, 1]);
        assert_eq!(levels(&pieces, pixels, 10), [2, 2, 2], "au bout, tout est au plus simple");
        assert!(levels(&[], pixels, 0).is_empty());
        // Deux objets presque à la même distance : celui qui est déjà simplifié le reste.
        pieces.truncate(2);
        (pieces[0].center[0], pieces[1].center[0], pieces[0].level) = (1.0, 1.05, 1);
        assert_eq!(levels(&pieces, pixels, 15_000), [1, 0]);
        // Un passage va au bout avant qu'un autre commence.
        pieces[1].advance(2, 0.5);
        assert_eq!((pieces[1].level, pieces[1].leaving), (2, Some((0, 0.0))));
        pieces[1].advance(0, 0.6);
        pieces[1].advance(0, 0.6);
        assert_eq!((pieces[1].level, pieces[1].leaving), (2, None));
        assert_eq!([0.0, 0.002, 1.0].map(|error| Piece::shading(&shapes, error)), [0, 1, 2]);
    }

    /// On tourne autour de la pièce, on entre, on s'approche d'un meuble, on ressort : l'œil ne se perd pas
    /// et n'entre jamais dans le meuble.
    #[test]
    fn the_eye_visits_the_room_without_entering_the_furniture() {
        let place = Place { at: [0.8, 0.25, -0.6], turn: 0.4 };
        let block = place.moved(&crate::solid::cube(0.5, Material::paint([0.5; 3])));
        let shell = room(None).mesh(100.0);
        let (center, radius) = shell.sphere();
        let mut surface = Surface::of(&shell, &[shell.triangles()]).hollow();
        surface.join(Surface::of(&block, &[block.triangles()]));
        let furniture = Surface::of(&block, &[block.triangles()]);
        for start in 0..12 {
            let mut camera = Camera::around(center, radius);
            camera.turn(start as f32 * TAU / 12.0, 0.0, &surface);
            for step in 0..60 {
                let at = [((start * 7 + step) % 5) as f32 * 0.2 - 0.4, ((start * 3 + step) % 7) as f32 * 0.1 - 0.3];
                match step % 6 {
                    5 => camera.turn(0.3, if step % 4 == 0 { 0.2 } else { -0.15 }, &surface),
                    4 if step > 40 => camera.approach(0.6, at, 0.6, &surface),
                    _ => camera.approach(1.25, at, 0.6, &surface),
                }
                let eye = camera.eye();
                assert!(eye.iter().all(|c| c.is_finite()) && camera.distance > 0.0 && camera.gap >= 0.0);
                assert!(!furniture.inside(eye), "départ {start}, pas {step} : l'œil est dans le meuble");
            }
            for _ in 0..80 {
                camera.go_home(0.3, &surface);
            }
            assert!(near(camera.target, center), "on retrouve la pièce entière");
        }
        // De dessous, le sol ne se voit pas, et ne repousse pas l'œil.
        let mut camera = Camera::around(center, radius);
        camera.turn(0.0, -1.6, &surface);
        assert!(camera.eye()[1] < -1.0, "{:?}", camera.eye());
        // De dehors, on entre par le mur qu'on ne voit pas, jusqu'au meuble.
        let mut camera = Camera::around(center, radius);
        for _ in 0..40 {
            camera.approach(1.2, [0.1, -0.1], 1.6, &surface);
        }
        let eye = camera.eye();
        assert!(eye[0].abs() < 2.0 && eye[1] > 0.0 && eye[1] < 2.5 && eye[2].abs() < 1.5, "{eye:?}");
    }
}
