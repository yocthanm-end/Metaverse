//! Ce qu'un objet montre selon sa distance (PLAN-3D, étape 8) et selon l'appareil (étape 9, ADR-049,
//! § 5). Du calcul seul, sans carte graphique : tout se vérifie sur le PC.

use std::collections::VecDeque;

/// Un niveau de détail : ses triangles, et son écart avec l'objet complet, en mètres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shape {
    pub triangles: usize,
    pub error: f32,
}

/// Au-delà d'un pixel de l'écran, un écart se verrait.
const SEEN: f32 = 1.0;
/// Entre changer pour plus fin et changer pour plus simple : sans cet espace, un doigt qui hésite
/// ferait clignoter l'objet.
const APART: f32 = 0.75;

/// Le niveau à montrer : le plus simple dont l'écart ne se voit pas, sans dépasser les triangles que
/// l'appareil peut dessiner. `pixels` : ce que mesure un mètre à l'écran ; `now` : le niveau montré.
pub fn level(shapes: &[Shape], pixels: f32, triangles: usize, now: Option<usize>) -> usize {
    let last = shapes.len().saturating_sub(1);
    let allowed = shapes.iter().position(|s| s.triangles <= triangles).unwrap_or(last);
    let simplest = |seen: f32| shapes.iter().rposition(|s| s.error * pixels <= seen).unwrap_or(0).max(allowed);
    let wanted = simplest(SEEN);
    match now.filter(|now| *now <= last && *now >= allowed) {
        // Plus simple : seulement quand son écart est nettement invisible.
        Some(now) if wanted > now => simplest(SEEN * APART).max(now),
        _ => wanted,
    }
}

fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// L'objet au loin. `solid` : ce qu'on voit encore de l'objet plein, de 1 à 0. `points` : deux
/// grilles de points, côté et opacité ; d'abord les enfants, puis leurs parents, quatre fois moins
/// nombreux. Au bout, un seul point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Far {
    pub solid: f32,
    pub points: [(u32, f32); 2],
}

/// Tant que l'œil distingue l'objet, il reste entier. Les points ne commencent que sous 26 pixels de la
/// page, la taille d'une icône ; à 8, il n'y a plus qu'eux.
const POINTS_FROM: f32 = 26.0;
const POINTS_FULL: f32 = 20.0;
const SOLID_GONE: f32 = 8.0;
/// Le plus petit point, en pixels de la page : au-dessous, quatre points n'en font plus qu'un.
const SMALLEST: f32 = 1.5;
pub const GRID_MAX: u32 = 16;

/// `size` : la largeur de l'objet à l'écran, en pixels de la page.
pub fn far(size: f32) -> Far {
    let shown = 1.0 - smooth(POINTS_FULL, POINTS_FROM, size);
    let doubled = (size / SMALLEST).max(1.0).log2().floor().min(GRID_MAX.ilog2() as f32);
    let side = 1 << doubled as u32;
    // Les enfants naissent de leur parent, et le remplacent en grossissant.
    let born = if side == 1 { 1.0 } else { smooth(1.0, 1.4, size / side as f32 / SMALLEST) };
    // Les points d'abord, puis l'objet s'efface : jamais un trou entre les deux.
    Far { solid: smooth(SOLID_GONE, POINTS_FULL, size), points: [(side, shown * born), ((side / 2).max(1), shown * (1.0 - born))] }
}

/// De tout près, la matière se fragmente : chaque point de ses images devient un point de matière dès
/// qu'il mesure autant de pixels de la page. En s'approchant encore, il en devient quatre, et ainsi de
/// suite. `solid.wgsl` compte pareil.
pub const GRAIN: f32 = 5.0;

/// Ce que mesure un point de matière, en mètres, vu à `pixels` pixels de la page par mètre ; rien tant que
/// la surface est lisse. `texel` : ce que mesure un point des images.
pub fn grain(texel: f32, pixels: f32) -> Option<f32> {
    let size = texel * pixels / GRAIN;
    (size >= 1.0 && size.is_finite()).then(|| texel / size.log2().floor().exp2())
}

/// Ce que le moteur règle selon l'appareil.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// Pixels calculés par pixel de la page, au plus.
    pub density: f64,
    /// Le côté des images de l'objet, au plus.
    pub images: u32,
    /// Les triangles de l'objet, au plus.
    pub triangles: usize,
    /// Dans la matière, le côté du cube de points dessiné autour de l'œil.
    pub beads: u32,
    /// Dans une scène, le côté de l'image des ombres du soleil.
    pub shadows: u32,
}

/// Une scène a droit à plus de triangles qu'un objet seul : autant de fois plus.
pub const SCENE: usize = 5;

const DENSITIES: [f64; 3] = [2.0, 1.5, 1.0];
const IMAGES: [u32; 3] = [4096, 2048, 512];
const TRIANGLES: [usize; 3] = [12_000, 7_000, 2_000];
const BEADS: [u32; 3] = [48, 44, 26];
const SHADOWS: [u32; 3] = [2048, 2048, 1024];
/// Les paliers et leur marche : entre deux paliers, un réglage à la fois, la densité, puis les images,
/// puis les formes.
pub const TIERS: [(&str, u8); 3] = [("high", 0), ("normal", 3), ("light", 6)];
const LOWEST: u8 = 6;
/// La mémoire que le moteur s'autorise, en octets : les budgets d'ADR-049, et sa limite de refus.
const MEMORY: [u64; 3] = [300 << 20, 220 << 20, 160 << 20];

/// Combien de temps une lenteur doit durer pour compter, en millisecondes de mouvement.
const WINDOW: f32 = 3000.0;
/// Il faut assez d'images pour juger, même quand elles sont très lentes.
const ENOUGH: usize = 12;
/// Un réglage qui vient de changer n'a pas encore rendu sa mémoire : on lui laisse ce temps.
const SETTLED: f32 = 1000.0;
/// Le calme demandé avant de remonter ; il double après chaque montée ratée.
const CALM: f32 = 20_000.0;
const CALM_MAX: f32 = 320_000.0;

/// Le garde des paliers : il suit la durée des images pendant que l'objet bouge.
#[derive(Debug, Clone)]
pub struct Guard {
    step: u8,
    window: VecDeque<f32>,
    /// Depuis quand tout va bien, et combien de temps attendre avant de remonter.
    calm: f32,
    patience: f32,
    /// Depuis la dernière montée : une lenteur qui la suit de près veut dire qu'elle était de trop.
    climbed: Option<f32>,
    /// Les changements depuis le début, pour les mesures.
    pub changes: u32,
}

impl Guard {
    pub fn new(tier: &str) -> Option<Guard> {
        let (_, step) = TIERS.into_iter().find(|(name, _)| *name == tier)?;
        Some(Guard { step, window: VecDeque::new(), calm: 0.0, patience: CALM, climbed: None, changes: 0 })
    }
    pub fn step(&self) -> u8 {
        self.step
    }
    /// Le palier dont tous les réglages sont au moins atteints.
    pub fn tier(&self) -> &'static str {
        TIERS[self.rank()].0
    }
    fn rank(&self) -> usize {
        usize::from(self.step).div_ceil(3)
    }
    pub fn settings(&self) -> Settings {
        let step = usize::from(self.step);
        Settings { density: DENSITIES[(step + 2) / 3], images: IMAGES[(step + 1) / 3], triangles: TRIANGLES[step / 3], beads: BEADS[step / 3], shadows: SHADOWS[step / 3] }
    }

    /// Une image a duré `ms` ; le moteur occupe `memory` octets. Vrai si un réglage vient de changer.
    pub fn frame(&mut self, ms: f32, memory: u64) -> bool {
        if !ms.is_finite() || ms <= 0.0 {
            return false;
        }
        self.window.push_back(ms);
        let mut total: f32 = self.window.iter().sum();
        while total - self.window[0] >= WINDOW && self.window.len() > ENOUGH {
            total -= self.window.pop_front().unwrap_or_default();
        }
        self.climbed = self.climbed.map(|since| since + ms);
        let judged = total >= WINDOW && self.window.len() >= ENOUGH;
        // L'image du milieu, pas la moyenne : un à-coup, même long, ne la change pas.
        let mut sorted: Vec<f32> = self.window.iter().copied().collect();
        sorted.sort_by(f32::total_cmp);
        let middle = sorted[sorted.len() / 2];
        // Soixante images par seconde ; trente suffisent sous le palier normal, pourvu qu'elles tiennent.
        let slow = if self.step > 3 { 1000.0 / 27.0 } else { 1000.0 / 50.0 };
        let full = memory as f64 > MEMORY[self.rank()] as f64 * 0.9;
        if self.step < LOWEST && ((judged && middle > slow) || (full && total >= SETTLED)) {
            if self.climbed.is_some_and(|since| since < CALM) {
                self.patience = (self.patience * 2.0).min(CALM_MAX);
            }
            self.climbed = None;
            return self.go(self.step + 1);
        }
        let late = sorted.iter().filter(|ms| **ms > 1000.0 / 50.0).count();
        self.calm = if middle <= 1000.0 / 55.0 && late * 20 <= sorted.len() { self.calm + ms } else { 0.0 };
        if self.step > 0 && self.calm >= self.patience && (memory as f64) < MEMORY[usize::from(self.step - 1).div_ceil(3)] as f64 * 0.7 {
            self.climbed = Some(0.0);
            return self.go(self.step - 1);
        }
        false
    }

    fn go(&mut self, step: u8) -> bool {
        self.step = step;
        // On juge le nouveau réglage sur ses propres images.
        self.window.clear();
        self.calm = 0.0;
        self.changes += 1;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHAIR: [Shape; 4] = [Shape { triangles: 11_866, error: 0.0 }, Shape { triangles: 5_933, error: 0.0015 }, Shape { triangles: 2_966, error: 0.0042 }, Shape { triangles: 1_482, error: 0.0158 }];

    #[test]
    fn a_level_changes_only_when_nobody_sees_it() {
        assert_eq!(level(&CHAIR, 2000.0, 12_000, None), 0, "de tout près, l'objet complet");
        assert_eq!(level(&CHAIR, 200.0, 12_000, None), 2);
        assert_eq!(level(&CHAIR, 10.0, 12_000, None), 3);
        // L'appareil borne les triangles, même de près ; un objet trop lourd montre son plus simple.
        assert_eq!(level(&CHAIR, 2000.0, 7_000, Some(0)), 1);
        assert_eq!(level(&CHAIR, 2000.0, 100, None), 3);
        assert_eq!(level(&CHAIR[..1], 2000.0, 100, None), 0);
        // En reculant puis en revenant, l'écart ne se voit jamais, et un doigt qui hésite ne fait rien changer.
        let (mut now, mut changes) = (0, Vec::new());
        for i in (0..2000).chain((0..2000).rev()) {
            let pixels = 2000.0 * 0.996f32.powi(i);
            let next = level(&CHAIR, pixels, 12_000, Some(now));
            assert!(CHAIR[next].error * pixels <= SEEN, "{pixels} : niveau {next}");
            if next != now {
                changes.push((now, next, pixels));
                now = next;
            }
        }
        assert_eq!(changes.iter().map(|c| c.1).collect::<Vec<_>>(), [1, 2, 3, 2, 1, 0]);
        for (down, up) in [(0, 5), (1, 4), (2, 3)] {
            assert!(changes[up].2 > changes[down].2 * 1.2, "{changes:?}");
        }
    }

    #[test]
    fn far_away_the_object_becomes_points_then_one_point_without_a_jump() {
        // Grande comme une icône, la chaise est encore entière.
        assert_eq!(far(27.0).solid, 1.0);
        assert!(far(27.0).points.iter().all(|(_, opacity)| *opacity == 0.0));
        let mut before = far(40.0);
        let mut size = 40.0f32;
        while size > 1.0 {
            size *= 0.998;
            let now = far(size);
            let points: f32 = now.points.iter().map(|p| p.1).sum();
            assert!(now.solid >= 1.0 || size < POINTS_FULL);
            assert!(now.solid + points >= 0.999, "un trou à {size}");
            // Chaque grille arrive et repart doucement.
            for grid in [16, 8, 4, 2, 1] {
                let seen = |far: &Far| far.points.iter().filter(|p| p.0 == grid).map(|p| p.1).sum::<f32>();
                assert!((seen(&now) - seen(&before)).abs() < 0.05, "la grille {grid} saute à {size}");
            }
            assert!((now.solid - before.solid).abs() < 0.05);
            before = now;
        }
        assert_eq!(before, Far { solid: 0.0, points: [(1, 1.0), (1, 0.0)] });
    }

    #[test]
    fn up_close_each_point_becomes_four() {
        // Un point d'image d'un millimètre : lisse à 4 pixels, puis un point, puis quatre fois plus.
        assert_eq!(grain(0.001, 4000.0), None);
        assert_eq!(grain(0.001, 5100.0), Some(0.001));
        assert_eq!(grain(0.001, 9900.0), Some(0.001));
        assert_eq!(grain(0.001, 10_100.0), Some(0.0005));
        assert_eq!(grain(0.001, 161_000.0), Some(0.001 / 32.0));
        assert_eq!(grain(0.0, f32::INFINITY), None, "un objet sans images");
    }

    /// Combien de changements en `seconds` secondes d'images de `ms`.
    fn run(guard: &mut Guard, seconds: f32, ms: f32) -> u32 {
        let before = guard.changes;
        for _ in 0..(seconds * 1000.0 / ms) as usize {
            guard.frame(ms, 0);
        }
        guard.changes - before
    }

    #[test]
    fn each_step_moves_one_setting_in_the_agreed_order() {
        let mut guard = Guard::new("high").unwrap();
        let mut steps = vec![guard.settings()];
        for _ in 0..1000 {
            if guard.frame(45.0, 0) {
                steps.push(guard.settings());
            }
        }
        assert_eq!((steps.len(), guard.tier()), (7, "light"));
        for (i, pair) in steps.windows(2).enumerate() {
            let moved = [pair[0].density > pair[1].density, pair[0].images > pair[1].images, pair[0].triangles > pair[1].triangles];
            assert_eq!(moved, [i % 3 == 0, i % 3 == 1, i % 3 == 2], "marche {i}");
        }
        assert_eq!(Guard::new("normal").unwrap().settings(), Settings { density: 1.5, images: 2048, triangles: 7_000, beads: 44, shadows: 2048 });
        assert_eq!(steps[6], Settings { density: 1.0, images: 512, triangles: 2_000, beads: 26, shadows: 1024 });
        assert!(Guard::new("ultra").is_none());
    }

    #[test]
    fn the_guard_ignores_a_hiccup_and_reacts_to_a_lasting_slowness() {
        let mut guard = Guard::new("normal").unwrap();
        run(&mut guard, 10.0, 16.7);
        // Une demi-seconde bloquée, puis quelques images lentes : rien ne bouge.
        assert!(!guard.frame(500.0, 0));
        assert_eq!(run(&mut guard, 1.0, 40.0), 0);
        assert_eq!(run(&mut guard, 5.0, 16.7), 0);
        // Une lenteur qui dure : un réglage, en quelques secondes.
        assert_eq!(run(&mut guard, 4.0, 30.0), 1);
        assert_eq!(guard.step(), 4);
        // Trente images par seconde stables suffisent alors.
        assert_eq!(run(&mut guard, 60.0, 33.4), 0);
    }

    #[test]
    fn the_guard_climbs_slowly_and_learns_from_a_climb_too_many() {
        let mut guard = Guard::new("light").unwrap();
        assert_eq!(run(&mut guard, 19.0, 16.7), 0);
        assert_eq!(run(&mut guard, 2.0, 16.7), 1, "après vingt secondes de calme");
        // Cette marche est de trop : elle redescend, et attend ensuite deux fois plus.
        assert_eq!(run(&mut guard, 4.0, 45.0), 1);
        assert_eq!(guard.step(), 6);
        assert_eq!(run(&mut guard, 38.0, 16.7), 0);
        assert_eq!(run(&mut guard, 6.0, 16.7), 1);
        // Un écran à 120 images par seconde monte aussi, jusqu'en haut, et pas plus loin.
        assert_eq!(run(&mut guard, 1000.0, 8.3), 5);
        assert_eq!(guard.tier(), "high");
    }

    #[test]
    fn the_guard_watches_the_memory_even_when_frames_are_fast() {
        let mut guard = Guard::new("normal").unwrap();
        assert!((0..100).all(|_| !guard.frame(16.7, 190 << 20)));
        assert!(guard.frame(16.7, 200 << 20));
        assert_eq!(guard.step(), 4);
        assert!((0..50).all(|_| !guard.frame(16.7, 200 << 20)), "le temps de rendre la mémoire");
        // Il ne remonte pas vers un palier que la mémoire remplirait.
        let mut guard = Guard::new("light").unwrap();
        for _ in 0..10_000 {
            assert!(!guard.frame(16.7, 140 << 20) || guard.step() > 3);
        }
    }
}
