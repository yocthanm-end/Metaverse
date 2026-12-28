//! Le ciel qui éclaire les objets pleins (ADR-049 ; PLAN-3D, étape 6). Une image, calculée par le
//! moteur au premier objet posé : rien à télécharger, la même sur tous les appareils.
//!
//! Elle a plusieurs couches. Une surface polie reflète le ciel net ; plus elle est rugueuse, plus le
//! reflet est flou : chaque couche est le ciel vu par une rugosité. La dernière est la lumière reçue
//! par une surface mate. Le moteur n'a plus qu'à lire la bonne couche.
//!
//! Le soleil n'y est pas : c'est une lumière à part (`SUN`), sinon il éclairerait deux fois.

use crate::solid::{cross, dot, normalize, Vec3};
use std::f32::consts::{PI, TAU};

pub const WIDTH: usize = 64;
pub const HEIGHT: usize = 32;
/// Les rugosités 0, 0,2 … 1. `solid.wgsl` compte les mêmes.
pub const ROUGH: usize = 6;
/// Et la lumière d'une surface mate.
pub const LAYERS: usize = ROUGH + 1;
/// Moins, et un métal mat montre des stries (vu à 64).
const SAMPLES: u32 = 256;

/// La direction vers le soleil, longue de 1, et sa couleur.
pub const SUN: Vec3 = [0.420_56, 0.747_66, 0.514_02];
pub const SUN_COLOR: Vec3 = [3.1, 2.85, 2.5];

fn mix(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

/// La lumière qui vient d'une direction, en linéaire : un ciel clair, plus pâle vers l'horizon et
/// autour du soleil, au-dessus d'un sol.
pub fn radiance(direction: Vec3) -> Vec3 {
    let height = direction[1];
    let horizon = [0.80, 0.86, 0.92];
    if height < 0.0 {
        // L'horizon n'est pas une ligne nette : le sol s'éclaircit au loin.
        return mix(horizon, [0.20, 0.17, 0.14], (-height * 6.0).min(1.0).sqrt());
    }
    let blue = mix(horizon, [0.20, 0.34, 0.62], height.sqrt());
    let near_sun = dot(direction, SUN).max(0.0).powi(8);
    let glow = near_sun * 0.5 + near_sun.powi(8) * 1.5;
    [0, 1, 2].map(|i| blue[i] + glow * SUN_COLOR[i] / SUN_COLOR[0])
}

/// Le milieu d'un point de l'image : la longitude en largeur, du zénith au sol en hauteur.
fn direction(x: usize, y: usize) -> Vec3 {
    let (around, down) = (TAU * (x as f32 + 0.5) / WIDTH as f32, PI * (y as f32 + 0.5) / HEIGHT as f32);
    [down.sin() * around.sin(), down.cos(), down.sin() * around.cos()]
}

/// Des directions bien réparties autour de la verticale, toujours les mêmes (suite de Hammersley).
/// `alpha` : l'étalement d'un reflet (rugosité au carré, loi GGX) ; `None` : tout ce qui éclaire une
/// surface mate (loi du cosinus). Un reflet arrive par sa petite facette : sa direction, et sa part.
fn lobe(alpha: Option<f32>) -> Vec<(Vec3, f32)> {
    (0..SAMPLES)
        .filter_map(|i| {
            let (u, v) = ((i as f32 + 0.5) / SAMPLES as f32, i.reverse_bits() as f32 / 2f32.powi(32));
            let (sin, cos) = (TAU * v).sin_cos();
            let tilt = match alpha {
                Some(a) => ((1.0 - u) / (1.0 + (a * a - 1.0) * u)).sqrt(),
                None => (1.0 - u).sqrt(),
            };
            let flat = (1.0 - tilt * tilt).max(0.0).sqrt();
            let facet = [flat * cos, flat * sin, tilt];
            if alpha.is_none() {
                return Some((facet, 1.0));
            }
            let from = [2.0 * tilt * facet[0], 2.0 * tilt * facet[1], 2.0 * tilt * tilt - 1.0];
            (from[2] > 0.0).then_some((from, from[2]))
        })
        .collect()
}

/// La moyenne du ciel autour d'une direction.
fn blurred(n: Vec3, lobe: &[(Vec3, f32)]) -> Vec3 {
    let side = normalize(cross(if n[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] }, n));
    let other = cross(n, side);
    let (mut sum, mut weight) = ([0.0; 3], 0.0);
    for (d, share) in lobe {
        let light = radiance([0, 1, 2].map(|k| side[k] * d[0] + other[k] * d[1] + n[k] * d[2]));
        sum = [0, 1, 2].map(|k| sum[k] + light[k] * share);
        weight += share;
    }
    sum.map(|c| c / weight)
}

/// Ce que le ciel donne à une surface mate, tournée par là.
pub fn on_matte(n: Vec3) -> Vec3 {
    blurred(n, &lobe(None))
}

/// L'image entière, couche après couche : quatre nombres par point (rouge, vert, bleu, 1).
pub fn image() -> Vec<f32> {
    let mut out = Vec::with_capacity(LAYERS * WIDTH * HEIGHT * 4);
    for layer in 0..LAYERS {
        let lobe = lobe((layer < ROUGH).then_some((layer as f32 / (ROUGH - 1) as f32).powi(2)));
        for (y, x) in (0..HEIGHT).flat_map(|y| (0..WIDTH).map(move |x| (y, x))) {
            let n = direction(x, y);
            let light = if layer == 0 { radiance(n) } else { blurred(n, &lobe) };
            out.extend([light[0], light[1], light[2], 1.0]);
        }
    }
    out
}

/// Un nombre sur 16 bits, la forme que toute carte graphique sait lisser. Pour des lumières : jamais
/// négatif, au plus 65 504 ; les plus petites que 0,00006 valent zéro.
pub fn half(value: f32) -> u16 {
    if value.is_nan() || value < 6.104e-5 {
        return 0;
    }
    ((value.min(65504.0).to_bits() - (112 << 23)) >> 13) as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(image: &[f32], layer: usize, x: usize, y: usize) -> Vec3 {
        let start = (layer * HEIGHT * WIDTH + y * WIDTH + x) * 4;
        [image[start], image[start + 1], image[start + 2]]
    }

    #[test]
    fn the_sky_lights_from_above_and_blurs_with_roughness() {
        let image = image();
        assert_eq!(image.len(), LAYERS * WIDTH * HEIGHT * 4);
        assert!((dot(SUN, SUN) - 1.0).abs() < 1e-4);
        assert!(image.iter().all(|c| c.is_finite() && (0.0..8.0).contains(c)));
        // Une surface mate reçoit plus d'en haut que d'en bas, et le ciel y est bleu, le sol chaud.
        let (up, down) = (at(&image, ROUGH, 0, 0), at(&image, ROUGH, 0, HEIGHT - 1));
        assert!(up[2] > up[0] && down[0] > down[2] * 0.9 && up[1] > down[1] * 1.3, "{up:?} {down:?}");
        // Chaque couche est plus floue que la précédente : l'écart entre le plus clair et le plus sombre diminue.
        let spread = |layer: usize| {
            let greens: Vec<f32> = (0..HEIGHT).flat_map(|y| (0..WIDTH).map(move |x| (x, y))).map(|(x, y)| at(&image, layer, x, y)[1]).collect();
            greens.iter().copied().fold(0.0, f32::max) - greens.iter().copied().fold(f32::MAX, f32::min)
        };
        for layer in 1..ROUGH {
            assert!(spread(layer) < spread(layer - 1), "couche {layer} : {} puis {}", spread(layer - 1), spread(layer));
        }
    }

    #[test]
    fn a_matte_surface_receives_the_true_average_of_the_sky() {
        // La même moyenne, calculée autrement : tout le ciel, point par point, par la loi du cosinus.
        for (x, y) in [(3, 2), (20, 15), (40, 28)] {
            let n = direction(x, y);
            let (mut sum, mut weight) = (0.0, 0.0);
            for (i, j) in (0..256).flat_map(|i| (0..128).map(move |j| (i, j))) {
                let (around, down) = (TAU * (i as f32 + 0.5) / 256.0, PI * (j as f32 + 0.5) / 128.0);
                let from = [down.sin() * around.sin(), down.cos(), down.sin() * around.cos()];
                let share = dot(from, n).max(0.0) * down.sin();
                sum += radiance(from)[1] * share;
                weight += share;
            }
            let found = blurred(n, &lobe(None))[1];
            assert!((found - sum / weight).abs() < 0.04 * found, "{found} au lieu de {}", sum / weight);
        }
    }

    #[test]
    fn half_numbers_are_exact_enough() {
        assert_eq!((half(1.0), half(0.0), half(-3.0), half(f32::NAN), half(1e9)), (0x3C00, 0, 0, 0, 0x7BFF));
        for value in [0.001f32, 0.2, 0.5, 0.77, 3.1, 100.0] {
            let bits = half(value);
            let back = 2f32.powi(i32::from(bits >> 10) - 15) * (1.0 + f32::from(bits & 0x3FF) / 1024.0);
            assert!((back - value).abs() <= value / 1000.0, "{value} → {back}");
        }
    }
}
