//! La photo d'un modèle 3D (ADR-122) : ce que voit un navigateur sans JavaScript ou sans carte
//! graphique, et tout le monde avant que l'objet arrive. `holo prepare` la prend lui-même, avec la
//! caméra, le soleil et le ciel du moteur : quand la 3D la remplace, rien ne saute.
//!
//! Les mêmes formules que `solid.wgsl`, calculées ici point par point, sur le modèle d'origine.

use crate::sky;
use crate::solid::{cross, dot, encoded, neutral, normalize, sub, Camera, Material, Vec3};

/// Un coin de triangle : sa place, son côté, et où il est sur les images.
#[derive(Debug, Clone, Copy)]
pub struct Corner {
    pub place: Vec3,
    pub side: Vec3,
    pub on: [f32; 2],
}

/// La matière d'un point : ce qu'elle est, son relief (la pente à droite et vers le haut), et la part
/// du ciel qui y entre.
pub struct Spot {
    pub material: Material,
    pub relief: [f32; 2],
    pub open: f32,
}

/// Quatre mesures par point de la photo : des bords lisses.
const FINER: u32 = 2;

struct Sky(Vec<f32>);

impl Sky {
    /// Une couche du ciel dans une direction, lissée comme par la carte graphique.
    fn layer(&self, direction: Vec3, layer: usize) -> Vec3 {
        let (w, h) = (sky::WIDTH as i32, sky::HEIGHT as i32);
        let x = direction[0].atan2(direction[2]) / std::f32::consts::TAU * w as f32 - 0.5;
        let y = direction[1].clamp(-1.0, 1.0).acos() / std::f32::consts::PI * h as f32 - 0.5;
        let at = |x: i32, y: i32| {
            let start = ((layer as i32 * h + y.clamp(0, h - 1)) * w + x.rem_euclid(w)) as usize * 4;
            [self.0[start], self.0[start + 1], self.0[start + 2]]
        };
        let (left, top) = (x.floor() as i32, y.floor() as i32);
        let (across, down) = (x - x.floor(), y - y.floor());
        let corners = [(at(left, top), (1.0 - across) * (1.0 - down)), (at(left + 1, top), across * (1.0 - down)), (at(left, top + 1), (1.0 - across) * down), (at(left + 1, top + 1), across * down)];
        [0, 1, 2].map(|c| corners.iter().map(|(light, share)| light[c] * share).sum())
    }
}

fn mix(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    [0, 1, 2].map(|c| a[c] + (b[c] - a[c]) * t)
}

/// La lumière qu'un point renvoie vers l'œil : `lit`, dans `solid.wgsl`.
fn lit(sky: &Sky, spot: &Spot, n: Vec3, to_eye: Vec3) -> Vec3 {
    let halfway = normalize([0, 1, 2].map(|c| sky::SUN[c] + to_eye[c]));
    let eye_angle = dot(n, to_eye).clamp(0.001, 1.0);
    let sun_angle = dot(n, sky::SUN).max(0.0);
    let Material { color, roughness, metal } = spot.material;
    let roughness = roughness.clamp(0.05, 1.0);
    let matte = color.map(|c| c * (1.0 - metal));
    let mirror = mix([0.04; 3], color, metal);
    let a2 = roughness.powi(4);
    let facing = dot(n, halfway).max(0.0);
    let bump = facing * facing * (a2 - 1.0) + 1.0;
    let spread = a2 / (std::f32::consts::PI * bump * bump);
    let masking = 0.5 / (sun_angle * (eye_angle * eye_angle * (1.0 - a2) + a2).sqrt() + eye_angle * (sun_angle * sun_angle * (1.0 - a2) + a2).sqrt());
    let grazing = (1.0 - dot(to_eye, halfway).max(0.0)).powi(5);
    let level = roughness * (sky::ROUGH - 1) as f32;
    let below = level.floor() as usize;
    let reflected = [0, 1, 2].map(|c| 2.0 * dot(n, to_eye) * n[c] - to_eye[c]);
    let reflection = mix(sky.layer(reflected, below), sky.layer(reflected, (below + 1).min(sky::ROUGH - 1)), level.fract());
    let r = [1.0 - roughness, 0.0425 - 0.0275 * roughness, 1.04 - 0.572 * roughness, 0.022 * roughness - 0.04];
    let k = (r[0] * r[0]).min((-9.28 * eye_angle).exp2()) * r[0] + r[1];
    let around = sky.layer(n, sky::ROUGH);
    [0, 1, 2].map(|c| {
        let sun_mirror = mirror[c] + (1.0 - mirror[c]) * grazing;
        let sunlight = (matte[c] / std::f32::consts::PI * (1.0 - sun_mirror) + sun_mirror * spread * masking) * sky::SUN_COLOR[c] * sun_angle;
        let share = mirror[c] * (r[2] - 1.04 * k) + (1.04 * k + r[3]);
        sunlight + spot.open * (matte[c] * (1.0 - share) * around[c] + share * reflection[c])
    })
}

/// La pente d'une surface, posée sur elle : `embossed`, dans `solid.wgsl`, sur le triangle entier.
fn embossed(triangle: &[Corner; 3], n: Vec3, relief: [f32; 2]) -> Vec3 {
    let [a, b, c] = triangle;
    let (e, f) = (sub(b.place, a.place), sub(c.place, a.place));
    let (u, v) = ([b.on[0] - a.on[0], b.on[1] - a.on[1]], [c.on[0] - a.on[0], c.on[1] - a.on[1]]);
    let (across, along) = (cross(f, n), cross(n, e));
    let t = [0, 1, 2].map(|i| across[i] * u[0] + along[i] * v[0]);
    let b = [0, 1, 2].map(|i| across[i] * u[1] + along[i] * v[1]);
    let scale = dot(t, t).max(dot(b, b)).max(1e-30).sqrt().recip();
    let height = (1.0 - relief[0] * relief[0] - relief[1] * relief[1]).max(0.0).sqrt();
    normalize([0, 1, 2].map(|i| (t[i] * relief[0] - b[i] * relief[1]) * scale + n[i] * height))
}

/// `triangles` : trois coins, et ce qu'il faut à `matter` pour dire la matière d'un point de l'image.
pub fn photograph<T: Copy>(triangles: &[([Corner; 3], T)], matter: impl Fn(T, [f32; 2]) -> Spot, width: u32, height: u32) -> image::RgbImage {
    let (w, h) = (width * FINER, height * FINER);
    let aspect = w as f32 / h as f32;
    let (mut low, mut high) = ([f32::MAX; 3], [f32::MIN; 3]);
    let places = || triangles.iter().flat_map(|(corners, _)| corners.iter().map(|corner| corner.place));
    for place in places() {
        low = [0, 1, 2].map(|c| low[c].min(place[c]));
        high = [0, 1, 2].map(|c| high[c].max(place[c]));
    }
    let center = [0, 1, 2].map(|c| (low[c] + high[c]) / 2.0);
    let radius = places().map(|place| { let d = sub(place, center); dot(d, d) }).fold(0.0, f32::max).sqrt();
    let camera = Camera::around(center, radius);
    let view = camera.view_projection(aspect);
    // Le triangle le plus proche derrière chaque mesure : sa proximité, son numéro, la part de deux coins.
    let mut nearest = vec![(0.0f32, u32::MAX, [0.0f32; 2]); (w * h) as usize];
    for (number, (corners, _)) in triangles.iter().enumerate() {
        // Un coin à l'écran, et l'inverse de sa distance : lui seul varie droit le long d'un triangle.
        let seen = corners.map(|corner| {
            let at = |row: usize| (0..3).map(|c| view[c][row] * corner.place[c]).sum::<f32>() + view[3][row];
            let near = 1.0 / at(3);
            ([(at(0) * near + 1.0) / 2.0 * w as f32, (1.0 - at(1) * near) / 2.0 * h as f32], near)
        });
        let [(a, near_a), (b, near_b), (c, near_c)] = seen;
        let edge = |p: [f32; 2], q: [f32; 2], r: [f32; 2]| (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
        // Vu de face, un triangle tourne dans ce sens ; de dos, on ne le voit pas.
        let area = edge(a, c, b);
        if area <= 0.0 {
            continue;
        }
        let bounds = |axis: usize, most: u32| {
            let all = [a[axis], b[axis], c[axis]];
            let (low, high) = (all.into_iter().fold(f32::MAX, f32::min), all.into_iter().fold(f32::MIN, f32::max));
            (low.max(0.0) as u32, (high.max(0.0) as u32 + 1).min(most))
        };
        let ((left, right), (top, bottom)) = (bounds(0, w), bounds(1, h));
        for y in top..bottom {
            for x in left..right {
                let p = [x as f32 + 0.5, y as f32 + 0.5];
                let share = [edge(p, c, b) / area, edge(p, a, c) / area, edge(p, b, a) / area];
                if share.iter().any(|s| *s < 0.0) {
                    continue;
                }
                let near = share[0] * near_a + share[1] * near_b + share[2] * near_c;
                let place = &mut nearest[(y * w + x) as usize];
                if near > place.0 {
                    *place = (near, number as u32, [share[1] * near_b / near, share[2] * near_c / near]);
                }
            }
        }
    }
    let sky = Sky(sky::image());
    let eye = camera.eye();
    let [middle, to_right, to_top] = camera.rays(aspect);
    let color = |x: u32, y: u32| {
        let (_, number, [second, third]) = nearest[(y * w + x) as usize];
        let light = match triangles.get(number as usize) {
            // Le ciel derrière l'objet, flou : la même couche que `fs_sky`.
            None => {
                let (across, up) = ((x as f32 + 0.5) / w as f32 * 2.0 - 1.0, 1.0 - (y as f32 + 0.5) / h as f32 * 2.0);
                sky.layer(normalize([0, 1, 2].map(|c| middle[c] + across * to_right[c] + up * to_top[c])), 2)
            }
            Some((corners, what)) => {
                let share = [1.0 - second - third, second, third];
                let blend = |of: fn(&Corner) -> Vec3| [0, 1, 2].map(|c| (0..3).map(|i| of(&corners[i])[c] * share[i]).sum::<f32>());
                let on = [0, 1].map(|c| (0..3).map(|i| corners[i].on[c] * share[i]).sum::<f32>());
                let spot = matter(*what, on);
                let n = normalize(blend(|corner| corner.side));
                let n = if spot.relief == [0.0; 2] { n } else { embossed(corners, n, spot.relief) };
                lit(&sky, &spot, n, normalize(sub(eye, blend(|corner| corner.place))))
            }
        };
        encoded(neutral(light))
    };
    image::RgbImage::from_fn(width, height, |x, y| {
        let mut sum = [0.0f32; 3];
        for i in 0..FINER * FINER {
            let seen = color(x * FINER + i % FINER, y * FINER + i / FINER);
            sum = [0, 1, 2].map(|c| sum[c] + seen[c]);
        }
        image::Rgb(sum.map(|c| (c / (FINER * FINER) as f32 * 255.0).round() as u8))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un carré droit devant l'œil, face à lui, son image à l'endroit : le haut de l'image en haut.
    fn square(from: Vec3, side: f32) -> [[Corner; 3]; 2] {
        let camera = Camera::around([0.0; 3], 1.0);
        let [forward, right, up] = camera.rays(1.0).map(normalize);
        let at = |x: f32, y: f32| Corner {
            place: [0, 1, 2].map(|c| from[c] + (right[c] * x + up[c] * y) * side),
            side: forward.map(|c| -c),
            on: [(x + 1.0) / 2.0, (1.0 - y) / 2.0],
        };
        let [a, b, c, d] = [at(-1.0, -1.0), at(1.0, -1.0), at(1.0, 1.0), at(-1.0, 1.0)];
        [[a, b, c], [a, c, d]]
    }

    fn plain(color: Vec3) -> Spot {
        Spot { material: Material { color, roughness: 0.9, metal: 0.0 }, relief: [0.0; 2], open: 1.0 }
    }

    #[test]
    fn the_nearest_surface_hides_the_others_and_the_image_stands_upright() {
        let toward = normalize(Camera::around([0.0; 3], 1.0).eye());
        let (near, far) = (square(toward.map(|c| c * 0.3), 0.3), square(toward.map(|c| c * -0.3), 0.8));
        // Le petit carré, devant, est écrit d'abord : sans profondeur, le grand le recouvrirait.
        let mut triangles: Vec<_> = near.map(|t| (t, 0)).into();
        triangles.extend(far.map(|t| (t, 1)));
        // Le grand est bleu en haut et vert en bas.
        let matter = |what, on: [f32; 2]| plain(if what == 0 { [0.8, 0.05, 0.05] } else if on[1] < 0.5 { [0.05, 0.05, 0.8] } else { [0.05, 0.8, 0.05] });
        let photo = photograph(&triangles, matter, 80, 60);
        let strongest = |x, y| { let p = photo.get_pixel(x, y).0; (0..3).max_by_key(|c| p[*c]).unwrap() };
        assert_eq!([strongest(40, 30), strongest(40, 14), strongest(40, 46)], [0, 2, 1]);
        // Dans un coin, le ciel : clair.
        assert!(photo.get_pixel(1, 1).0.iter().all(|c| *c > 90), "{:?}", photo.get_pixel(1, 1));
        // De dos, un triangle ne se voit pas, comme dans le moteur.
        let back: Vec<_> = near.map(|[a, b, c]| ([a, c, b], 0)).into();
        let photo = photograph(&back, matter, 80, 60);
        let p = photo.get_pixel(40, 30).0;
        assert!(p[0] < p[1].saturating_mul(2), "{p:?}");
    }

    #[test]
    fn a_relief_leans_the_surface_the_way_gltf_says() {
        // Le rouge penche vers la droite de l'image ; le vert, vers son haut.
        let [triangle, _] = square([0.0; 3], 1.0);
        let [_, right, up] = Camera::around([0.0; 3], 1.0).rays(1.0).map(normalize);
        let n = triangle[0].side;
        assert!(dot(embossed(&triangle, n, [0.5, 0.0]), right) > 0.45);
        assert!(dot(embossed(&triangle, n, [0.0, 0.5]), up) > 0.45);
        // Une image posée en miroir penche dans son sens à elle.
        let mirrored = triangle.map(|corner| Corner { on: [1.0 - corner.on[0], corner.on[1]], ..corner });
        assert!(dot(embossed(&mirrored, n, [0.5, 0.0]), right) < -0.45);
    }
}
