//! Le visiteur d'une pièce (`Visitor`, ADR-127) : où il peut marcher, son chemin vers l'endroit touché, ses
//! pas, et la vue qui le suit. Du calcul seul, comme `scene.rs` ; les gestes sont dans `web/visitor.js`.
//!
//! Le sol se compte en `[x, z]`, en mètres, depuis le milieu de la pièce : vers la droite, puis vers nous.

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::f32::consts::{PI, TAU};

use crate::solid::{along, sub, Camera, Surface, Vec3};

/// Un tapis se marche dessus : ce qui est plus bas n'arrête personne.
const LOW: f32 = 0.04;
/// Le côté d'une case du sol, en mètres ; davantage dans une très grande pièce, 400 cases de côté au plus.
const CELL: f32 = 0.05;
const CELLS: f32 = 400.0;
/// En mètres par seconde : le pas ordinaire, et le plus rapide, vers un endroit lointain.
const PACE: f32 = 1.6;
const FASTEST: f32 = 4.0;
/// Le visiteur sans avatar est un point lumineux, à la taille d'une personne.
const TALL: f32 = 1.6;
const WIDE: f32 = 0.2;
/// L'angle de vue vertical quand on est dans la pièce : plus ouvert que pour regarder un objet.
const OPEN: f32 = 1.05;
/// De dos, la caméra vise un peu plus haut que lui, selon sa distance : il ne cache pas ce qu'il a devant lui.
const ABOVE: f32 = 0.13;
/// Et il lui faut cette place autour d'elle, selon sa distance aussi : elle ne se glisse pas dans une étagère.
const BERTH: f32 = 0.08;
/// Devant un meuble, il s'arrête à cette part de sa taille avant de le toucher : on le voit mieux. Devant un
/// mur nu, plus loin : de près, on ne verrait que lui.
pub const STEP_BACK: f32 = 0.3;
pub const WALL_BACK: f32 = 0.75;
/// Changer de vue, en secondes.
const TRAVEL: f32 = 0.9;

type Spot = [f32; 2];

fn apart(a: Spot, b: Spot) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Le plus court chemin d'un angle à l'autre, de -π à π.
fn around(from: f32, to: f32) -> f32 {
    (to - from + PI).rem_euclid(TAU) - PI
}

/// Le sol de la pièce, en cases : de chacune, à combien de mètres est l'obstacle le plus proche.
#[derive(Debug, Clone, Default)]
pub struct Ground {
    cell: f32,
    many: [usize; 2],
    corner: Spot,
    clear: Vec<f32>,
}

impl Ground {
    /// `size` : la largeur et la profondeur de la pièce ; `things` : les triangles des objets posés ; `tall` :
    /// la hauteur du visiteur. Ce qui est au-dessus de lui ne l'arrête pas : tout petit, il passe sous la table.
    pub fn of(size: Spot, things: impl Iterator<Item = [Vec3; 3]>, tall: f32) -> Ground {
        let cell = CELL.max(size[0].max(size[1]) / CELLS);
        let many = size.map(|side| (side / cell).ceil().max(1.0) as usize);
        let corner = [0, 1].map(|axis| -(many[axis] as f32) * cell / 2.0);
        let mut ground = Ground { cell, many, corner, clear: vec![f32::MAX; many[0] * many[1]] };
        for triangle in things {
            let heights = triangle.map(|p| p[1]);
            if heights.iter().all(|y| *y < LOW) || heights.iter().all(|y| *y > tall) {
                continue;
            }
            let flat = triangle.map(|p| [p[0], p[2]]);
            let [across, down] = [0, 1].map(|axis| {
                let (least, most) = flat.iter().fold((f32::MAX, f32::MIN), |(least, most), p| (least.min(p[axis]), most.max(p[axis])));
                let place = |at: f32| (((at - corner[axis]) / cell - 0.5).max(0.0) as usize).min(many[axis] - 1);
                place(least - cell)..=place(most + cell * 2.0)
            });
            for row in down {
                for column in across.clone() {
                    if beside(ground.middle(column, row), flat) <= cell * 0.6 {
                        ground.clear[row * many[0] + column] = 0.0;
                    }
                }
            }
        }
        ground.spread();
        // Les murs, sans passer par les cases : ils sont droits.
        for row in 0..many[1] {
            for column in 0..many[0] {
                let at = ground.middle(column, row);
                let wall = (size[0] / 2.0 - at[0].abs()).min(size[1] / 2.0 - at[1].abs());
                let clear = &mut ground.clear[row * many[0] + column];
                *clear = clear.min(wall);
            }
        }
        ground
    }
    fn middle(&self, column: usize, row: usize) -> Spot {
        [self.corner[0] + (column as f32 + 0.5) * self.cell, self.corner[1] + (row as f32 + 0.5) * self.cell]
    }
    /// De chaque case à l'obstacle le plus proche, une ligne puis une colonne à la fois (Felzenszwalb et
    /// Huttenlocher, « Distance Transforms of Sampled Functions », 2012).
    fn spread(&mut self) {
        let far = 1e12;
        let mut squares: Vec<f32> = self.clear.iter().map(|clear| if *clear == 0.0 { 0.0 } else { far }).collect();
        let [across, down] = self.many;
        let mut line = |start: usize, step: usize, count: usize| {
            let values: Vec<f32> = (0..count).map(|i| squares[start + i * step]).collect();
            // Les paraboles qui touchent le bas, et d'où chacune compte.
            let (mut lowest, mut from) = (vec![0usize], vec![f32::MIN]);
            for i in 1..count {
                loop {
                    let last = lowest[lowest.len() - 1];
                    let meet = ((values[i] + (i * i) as f32) - (values[last] + (last * last) as f32)) / (2 * (i - last)) as f32;
                    if meet <= from[from.len() - 1] && lowest.len() > 1 {
                        lowest.pop();
                        from.pop();
                        continue;
                    }
                    lowest.push(i);
                    from.push(meet);
                    break;
                }
            }
            let mut now = 0;
            for i in 0..count {
                while now + 1 < lowest.len() && from[now + 1] < i as f32 {
                    now += 1;
                }
                let away = i as f32 - lowest[now] as f32;
                squares[start + i * step] = values[lowest[now]] + away * away;
            }
        };
        (0..down).for_each(|row| line(row * across, 1, across));
        (0..across).for_each(|column| line(column, across, down));
        self.clear = squares.iter().map(|square| if *square >= far / 2.0 { f32::MAX } else { (square.sqrt() - 0.5) * self.cell }).collect();
    }
    /// La place libre autour de cet endroit, en mètres.
    pub fn clear(&self, at: Spot) -> f32 {
        let [x, z] = [0, 1].map(|axis| ((at[axis] - self.corner[axis]) / self.cell - 0.5).clamp(0.0, (self.many[axis] - 1) as f32));
        let (column, row) = (x as usize, z as usize);
        let value = |c: usize, r: usize| self.clear[r.min(self.many[1] - 1) * self.many[0] + c.min(self.many[0] - 1)];
        let (a, b) = (x - column as f32, z - row as f32);
        let top = value(column, row) * (1.0 - a) + value(column + 1, row) * a;
        let bottom = value(column, row + 1) * (1.0 - a) + value(column + 1, row + 1) * a;
        top * (1.0 - b) + bottom * b
    }
    /// S'écarte de ce qui est trop près : on glisse le long d'un meuble au lieu de s'y arrêter.
    fn slide(&self, mut at: Spot, wide: f32) -> Option<Spot> {
        for _ in 0..4 {
            let short = wide - self.clear(at);
            if short <= 1e-4 {
                return Some(at);
            }
            let slope = [[1.0, 0.0], [0.0, 1.0]].map(|[x, z]: Spot| {
                let by = |sign: f32| self.clear([at[0] + x * sign * self.cell, at[1] + z * sign * self.cell]);
                by(1.0) - by(-1.0)
            });
            let steep = slope[0].hypot(slope[1]);
            if steep < 1e-6 {
                break;
            }
            at = [at[0] + slope[0] / steep * short, at[1] + slope[1] / steep * short];
        }
        (self.clear(at) >= wide * 0.9).then_some(at)
    }
    /// L'endroit libre le plus proche de celui-ci.
    fn nearest(&self, at: Spot, wide: f32) -> Option<Spot> {
        if self.clear(at) >= wide {
            return Some(at);
        }
        let all = (0..self.clear.len()).filter(|i| self.clear[*i] >= wide).map(|i| self.middle(i % self.many[0], i / self.many[0]));
        all.min_by(|a, b| apart(*a, at).total_cmp(&apart(*b, at)))
    }
    /// Rien n'arrête un visiteur de cette largeur entre ces deux endroits, tout droit.
    fn straight(&self, a: Spot, b: Spot, wide: f32) -> bool {
        let steps = (apart(a, b) / (self.cell * 0.5)).ceil().max(1.0);
        (0..=steps as usize).all(|i| {
            let part = i as f32 / steps;
            self.clear([a[0] + (b[0] - a[0]) * part, a[1] + (b[1] - a[1]) * part]) >= wide * 0.98
        })
    }
    /// Le chemin le plus court, en contournant les meubles, jusqu'à l'endroit le plus proche de `to` où l'on
    /// peut aller : ses tournants, le dernier d'abord.
    pub fn path(&self, from: Spot, to: Spot, wide: f32) -> Vec<Spot> {
        let [across, down] = self.many;
        let place = |at: Spot| {
            let [column, row] = [0, 1].map(|axis| (((at[axis] - self.corner[axis]) / self.cell).max(0.0) as usize).min(self.many[axis] - 1));
            row * across + column
        };
        // Chaque case qu'on peut atteindre, les plus proches d'abord : le chemin fait, en millièmes de case.
        let start = place(from);
        let mut far = vec![u32::MAX; self.clear.len()];
        let mut before = vec![start; self.clear.len()];
        let mut waiting = BinaryHeap::from([Reverse((0u32, start))]);
        far[start] = 0;
        while let Some(Reverse((walked, i))) = waiting.pop() {
            if walked > far[i] {
                continue;
            }
            let (column, row) = (i % across, i / across);
            for (x, z) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1), (-1, -1), (1, -1), (-1, 1), (1, 1)] {
                let (Some(c), Some(r)) = (column.checked_add_signed(x as isize), row.checked_add_signed(z as isize)) else { continue };
                let next = r * across + c;
                if c >= across || r >= down || self.clear[next] < wide {
                    continue;
                }
                let walked = walked + if x != 0 && z != 0 { 1414 } else { 1000 };
                if walked < far[next] {
                    (far[next], before[next]) = (walked, i);
                    waiting.push(Reverse((walked, next)));
                }
            }
        }
        let middle = |i: usize| self.middle(i % across, i / across);
        // D'un meuble touché, le côté par où l'on arrive le plus vite.
        let cost = |i: usize| apart(middle(i), to) + 0.1 * self.cell * far[i] as f32 / 1000.0;
        let Some(end) = (0..far.len()).filter(|i| far[*i] < u32::MAX).min_by(|a, b| cost(*a).total_cmp(&cost(*b))) else { return Vec::new() };
        let last = if apart(middle(end), to) < self.cell && self.clear(to) >= wide { to } else { middle(end) };
        let mut cells = vec![last];
        let mut i = end;
        while i != start {
            i = before[i];
            cells.push(middle(i));
        }
        *cells.last_mut().unwrap_or(&mut [0.0; 2]) = from;
        // Tout droit dès que rien ne l'empêche : on ne garde que les tournants.
        let mut turns = vec![cells[cells.len() - 1]];
        let mut now = cells.len() - 1;
        while now > 0 {
            let next = (0..now).find(|next| self.straight(cells[now], cells[*next], wide)).unwrap_or(now - 1);
            turns.push(cells[next]);
            now = next;
        }
        turns.remove(0);
        turns.reverse();
        turns
    }
}

/// D'un point à un triangle, à plat.
fn beside(p: Spot, triangle: [Spot; 3]) -> f32 {
    let side = |a: Spot, b: Spot| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
    let [a, b, c] = triangle;
    let sides = [side(a, b), side(b, c), side(c, a)];
    if sides.iter().any(|s| *s != 0.0) && (sides.iter().all(|s| *s >= 0.0) || sides.iter().all(|s| *s <= 0.0)) {
        return 0.0;
    }
    [(a, b), (b, c), (c, a)].into_iter().map(|(a, b)| {
        let along = [b[0] - a[0], b[1] - a[1]];
        let long = along[0] * along[0] + along[1] * along[1];
        let part = if long > 0.0 { (((p[0] - a[0]) * along[0] + (p[1] - a[1]) * along[1]) / long).clamp(0.0, 1.0) } else { 0.0 };
        apart(p, [a[0] + along[0] * part, a[1] + along[1] * part])
    }).fold(f32::MAX, f32::min)
}

/// La taille du visiteur : sa hauteur, et la moitié de sa largeur, en mètres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Body {
    pub tall: f32,
    pub wide: f32,
}

impl Body {
    pub const LIGHT: Body = Body { tall: TALL, wide: WIDE };
    /// Un avatar : la taille de l'objet, sans dépasser ce qui passe entre deux meubles.
    pub fn of([low, high]: [Vec3; 2]) -> Body {
        let [across, tall, deep] = sub(high, low);
        Body { tall: tall.clamp(0.05, 2.2), wide: (across.max(deep) / 2.0).clamp(0.05, 0.45) }
    }
}

/// Comment on voit la pièce quand on y est.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sight {
    Behind,
    Eyes,
}

/// Le visiteur, et sa vue.
#[derive(Debug, Clone)]
pub struct Visitor {
    ground: Ground,
    pub body: Body,
    pub at: Spot,
    /// De quel côté il regarde, en radians : 0, vers nous ; il tourne vers la gauche, comme `scene::Place`.
    pub facing: f32,
    /// Vers où il va, et à quelle allure, en mètres par seconde.
    heading: f32,
    pace: f32,
    /// Les tournants du chemin, le dernier d'abord ; et ce qu'il regarde en arrivant.
    path: Vec<Spot>,
    aim: Option<Spot>,
    /// Le pouce ou le clavier : vers la droite de l'écran, et devant ; de -1 à 1.
    push: Spot,
    /// On est dans la pièce ; sinon, on la regarde comme une maison de poupée.
    inside: Option<Sight>,
    yaw: f32,
    pitch: f32,
    /// De lui à l'œil, quand on le voit de dos : ce qu'on veut, et ce que permettent les murs.
    behind: f32,
    now: f32,
    /// D'une vue à l'autre : d'où l'on part, et où l'on en est, de 0 à 1.
    travel: Option<(Camera, f32)>,
}

impl Visitor {
    /// Il arrive là, tourné vers le milieu de la pièce ; vers le fond s'il y est.
    pub fn new(ground: Ground, at: Spot) -> Visitor {
        let facing = if apart(at, [0.0; 2]) > 0.3 { (-at[0]).atan2(-at[1]) } else { PI };
        let mut visitor = Visitor { ground: Ground::default(), body: Body::LIGHT, at, facing, heading: facing, pace: 0.0, path: Vec::new(), aim: None, push: [0.0; 2], inside: None, yaw: facing + PI, pitch: 0.0, behind: 0.0, now: 0.0, travel: None };
        visitor.wear(Body::LIGHT, ground);
        visitor
    }
    /// Il change d'apparence, donc de taille : `ground` est le sol tel que ce corps le trouve.
    pub fn wear(&mut self, body: Body, ground: Ground) {
        self.at = ground.nearest(self.at, body.wide).unwrap_or(self.at);
        (self.body, self.ground) = (body, ground);
        self.path.clear();
        self.behind = self.usual();
        self.now = self.now.min(self.behind);
    }
    fn usual(&self) -> f32 {
        self.body.tall * 1.1 + self.body.wide + 0.3
    }
    /// Entre dans la pièce, ou change de vue. `from` : la vue d'où l'on part ; `calm` : sans mouvement.
    pub fn enter(&mut self, sight: Sight, from: Camera, calm: bool) {
        if self.inside.is_none() {
            (self.yaw, self.now) = (self.facing + PI, self.behind);
        }
        self.pitch = if sight == Sight::Eyes { 0.06 } else { 0.24 };
        self.inside = Some(sight);
        self.travel = (!calm).then_some((from, 0.0));
    }
    /// Ressort : on revoit la pièce entière.
    pub fn leave(&mut self, from: Camera, calm: bool) {
        self.stand();
        if self.inside.take().is_some() {
            self.travel = Some((from, if calm { 1.0 } else { 0.0 }));
        }
    }
    pub fn sight(&self) -> Option<Sight> {
        self.inside
    }
    /// Il s'arrête où il est.
    fn stand(&mut self) {
        self.path.clear();
        (self.push, self.aim, self.pace) = ([0.0; 2], None, 0.0);
    }
    pub fn push(&mut self, push: Spot) {
        let far = push[0].hypot(push[1]);
        self.push = if far > 1.0 { push.map(|p| p / far) } else { push };
        if far > 0.0 {
            self.path.clear();
            self.aim = None;
        }
    }
    /// Il va là, ou au plus près. `back` : c'est un meuble ou un mur, il s'arrête à cette part de sa taille
    /// (`STEP_BACK`, `WALL_BACK`), et le regarde.
    pub fn go(&mut self, to: Spot, back: Option<f32>) {
        self.path = self.ground.path(self.at, to, self.body.wide);
        if let Some((end, back)) = self.path.first().copied().filter(|end| apart(*end, to) > 0.05).zip(back) {
            let before = self.path.get(1).copied().unwrap_or(self.at);
            let (long, back) = (apart(before, end), self.body.tall * back);
            if long > back {
                self.path[0] = [0, 1].map(|axis| end[axis] + (before[axis] - end[axis]) * back / long);
            } else {
                self.path.remove(0);
            }
        }
        self.aim = back.map(|_| to);
    }
    /// Où il va, tant qu'il n'y est pas.
    pub fn goal(&self) -> Option<Spot> {
        self.path.first().copied()
    }
    pub fn look(&mut self, right: f32, down: f32) {
        self.aim = None;
        self.yaw = (self.yaw - right).rem_euclid(TAU);
        let (least, most) = if self.inside == Some(Sight::Eyes) { (-1.3, 1.3) } else { (-0.3, 1.3) };
        self.pitch = (self.pitch + down).clamp(least, most);
    }
    /// S'en approche, ou s'en éloigne, quand on le voit de dos.
    pub fn approach(&mut self, factor: f32) {
        let usual = self.usual();
        // Un mur la retient déjà plus près : c'est de là qu'elle s'approche.
        let far = if factor > 1.0 { self.now.min(self.behind) } else { self.behind };
        self.behind = (far / factor).clamp((usual * 0.45).min(self.behind), usual * 2.5);
    }
    pub fn moving(&self) -> bool {
        !self.path.is_empty() || self.push != [0.0; 2] || self.pace > 0.0 || self.aim.is_some()
    }
    /// Où est le milieu de ce qu'on suit : sa tête, ou le point lumineux.
    pub fn head(&self) -> Vec3 {
        [self.at[0], self.body.tall * 0.78, self.at[1]]
    }
    /// On le voit : on n'est ni dans ses yeux, ni contre lui.
    pub fn seen(&self) -> bool {
        self.inside != Some(Sight::Eyes) && (self.inside.is_none() || self.now > self.body.wide + 0.15) || self.travel.as_ref().is_some_and(|(_, part)| *part < 0.6)
    }
    /// Ses pas, pendant `dt` secondes.
    fn walk(&mut self, dt: f32) {
        let ease = |time: f32| 1.0 - (-dt / time).exp();
        let mut wanted = 0.0;
        if self.push != [0.0; 2] {
            // Devant, c'est là où regarde la caméra.
            let ((sin, cos), [right, front]) = (self.yaw.sin_cos(), self.push);
            self.heading = (right * cos - front * sin).atan2(-right * sin - front * cos);
            wanted = PACE * right.hypot(front);
        } else if let (Some(next), Some(goal)) = (self.path.last().copied(), self.goal()) {
            let left = apart(self.at, goal);
            self.heading = (next[0] - self.at[0]).atan2(next[1] - self.at[1]);
            // Plus vite vers un endroit lointain ; doucement en arrivant.
            wanted = (left / 3.0).clamp(PACE, FASTEST).min(left * 6.0 + 0.15);
            // La vue se tourne peu à peu vers où l'on va.
            self.yaw += around(self.yaw, self.heading + PI) * ease(0.5);
        }
        self.pace += (wanted - self.pace) * ease(0.09);
        if wanted == 0.0 && self.pace < 0.02 {
            self.pace = 0.0;
        }
        let mut step = self.pace * dt;
        if self.push == [0.0; 2] {
            // Le long du chemin, un tournant après l'autre.
            while let Some(next) = self.path.last().copied() {
                let left = apart(self.at, next);
                if left > step {
                    break;
                }
                (self.at, step) = (next, step - left);
                self.path.pop();
                if self.path.is_empty() {
                    (self.pace, step) = (0.0, 0.0);
                }
            }
        }
        if step > 0.0 {
            let (sin, cos) = self.heading.sin_cos();
            self.at = self.ground.slide([self.at[0] + sin * step, self.at[1] + cos * step], self.body.wide).unwrap_or(self.at);
        }
        if self.pace > 0.0 {
            self.facing = around(0.0, self.facing + around(self.facing, self.heading) * ease(0.1));
        } else if let Some(aim) = self.aim.filter(|_| self.path.is_empty()) {
            if apart(aim, self.at) < 0.05 {
                // Sur un tapis, il est déjà dessus : rien à regarder de plus.
                return self.aim = None;
            }
            let toward = (aim[0] - self.at[0]).atan2(aim[1] - self.at[1]);
            self.facing = around(0.0, self.facing + around(self.facing, toward) * ease(0.15));
            self.yaw += around(self.yaw, toward + PI) * ease(0.25);
            if around(self.yaw, toward + PI).abs() < 0.01 {
                self.aim = None;
            }
        }
    }
    /// Le temps passe : ses pas, puis la caméra. `home` : la vue de la pièce entière.
    pub fn advance(&mut self, dt: f32, camera: &mut Camera, home: Camera, surface: &Surface) {
        if self.inside.is_some() {
            self.walk(dt);
        } else if self.travel.is_none() {
            return;
        }
        let mut wanted = match self.inside {
            None => home,
            Some(Sight::Eyes) => Camera { target: [self.at[0], self.body.tall * 0.94, self.at[1]], distance: 0.0, yaw: self.yaw, pitch: self.pitch, open: OPEN, ..home },
            Some(Sight::Behind) => {
                let camera = Camera { target: self.head(), distance: 1.0, yaw: self.yaw, pitch: self.pitch, open: OPEN, ..home };
                // Un mur ou un meuble derrière lui : l'œil s'arrête avant, et revient quand la place est là.
                let [_, right, up] = camera.rays(1.0).map(|side| side.map(|c| c * BERTH / (OPEN / 2.0).tan()));
                let back = along(sub(camera.eye(), camera.target), [0.0, 1.0, 0.0], ABOVE);
                let free = [(0.0, 0.0), (1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)].into_iter().filter_map(|(a, b)| surface.wall(camera.target, along(along(back, right, a), up, b))).fold(f32::MAX, f32::min);
                let mut free = (free * 0.94 - 0.04).clamp(0.02, self.behind);
                let placed = |now: f32| Camera { target: along(camera.target, [0.0, 1.0, 0.0], ABOVE * now), distance: now, ..camera };
                // Entre ces regards, il peut rester un montant tout contre l'œil : il s'arrête plus près de lui.
                for _ in 0..16 {
                    let short = free * BERTH - surface.gap(placed(free).eye()).unwrap_or(f32::MAX);
                    if short <= 0.0 || free <= 0.02 {
                        break;
                    }
                    free = (free - short.max(0.03)).max(0.02);
                }
                self.now += (self.behind - self.now) * (1.0 - (-dt / 0.25).exp());
                if (self.behind - self.now).abs() < 2e-3 {
                    self.now = self.behind;
                }
                self.now = self.now.min(free);
                placed(self.now)
            }
        };
        if let Some((from, part)) = self.travel.take() {
            let part = part + dt / TRAVEL;
            if part < 1.0 {
                let share = part * part * (3.0 - 2.0 * part);
                let mix = |a: f32, b: f32| a + (b - a) * share;
                wanted = Camera { target: [0, 1, 2].map(|i| mix(from.target[i], wanted.target[i])), distance: mix(from.distance, wanted.distance), yaw: from.yaw + around(from.yaw, wanted.yaw) * share, pitch: mix(from.pitch, wanted.pitch), open: mix(from.open, wanted.open), ..wanted };
                self.travel = Some((from, part));
            }
        }
        *camera = wanted;
        camera.measure(surface);
        if self.seen() {
            // Lui non plus ne se coupe pas : il est souvent le plus proche de l'œil.
            let away = sub(camera.eye(), self.head());
            camera.gap = camera.gap.min((crate::solid::dot(away, away).sqrt() - self.body.wide * 1.5).max(0.03));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{Place, Room};
    use crate::solid::{cube, Material, Mesh};

    /// Une pièce de 4 m sur 3, une table basse de 1,2 m au milieu : un plateau à 40 cm, quatre pieds fins.
    fn furnished() -> (Room, Mesh, Surface) {
        let paint = Material::paint([0.5; 3]);
        let flat = |mesh: Mesh, scale: Vec3, by: Vec3| Mesh { vertices: mesh.vertices.iter().map(|v| crate::solid::Vertex { position: [0, 1, 2].map(|i| v.position[i] * scale[i] + by[i]), ..*v }).collect(), indices: mesh.indices };
        let mut table = flat(cube(1.0, paint), [1.2, 0.05, 1.2], [0.0, 0.4, 0.0]);
        for (x, z) in [(-0.55, -0.55), (0.55, -0.55), (-0.55, 0.55), (0.55, 0.55)] {
            table = table.with(flat(cube(1.0, paint), [0.04, 0.4, 0.04], [0.0, 0.2, 0.0]), [x, 0.0, z]);
        }
        let room = Room { size: [4.0, 3.0, 2.5], walls: paint, floor: paint, tile: None };
        let shell = room.mesh(0.5);
        let mut surface = Surface::of(&shell, &[shell.triangles()]).hollow();
        surface.join(Surface::of(&Place::default().moved(&table), &[table.triangles()]));
        (room, table, surface)
    }
    fn ground(surface: &Surface, tall: f32) -> Ground {
        Ground::of([4.0, 3.0], surface.things(), tall)
    }
    fn home() -> Camera {
        Camera::around([0.0, 1.0, 0.0], 2.2)
    }

    #[test]
    fn the_ground_knows_the_walls_and_the_furniture() {
        let (_, _, surface) = furnished();
        let ground = ground(&surface, TALL);
        assert!(ground.clear([0.0, 0.0]) <= 0.0, "sous la table, on ne tient pas debout");
        assert!((ground.clear([1.0, 0.0]) - 0.4).abs() < 0.05, "à 40 cm de la table : {}", ground.clear([1.0, 0.0]));
        assert!((ground.clear([1.9, 0.0]) - 0.1).abs() < 0.03, "à 10 cm du mur : {}", ground.clear([1.9, 0.0]));
        // Le coin de la table : la distance est ronde, pas carrée.
        assert!((ground.clear([0.9, 0.9]) - 0.3f32.hypot(0.3)).abs() < 0.06, "{}", ground.clear([0.9, 0.9]));
        // Une pièce vide, et une très grande : 400 cases de côté au plus.
        let empty = Ground::of([50.0, 50.0], std::iter::empty(), TALL);
        assert_eq!(empty.many, [400, 400]);
        assert!((empty.clear([0.0, 0.0]) - 25.0).abs() < 0.2);
    }

    #[test]
    fn the_path_goes_around_the_table_and_a_tiny_visitor_goes_under() {
        let (_, _, surface) = furnished();
        let tall = ground(&surface, TALL);
        let path = tall.path([-1.5, 0.0], [1.5, 0.0], WIDE);
        assert!(path.len() >= 2 && apart(path[0], [1.5, 0.0]) < 0.01, "{path:?}");
        let mut at = [-1.5, 0.0];
        let mut long = 0.0;
        for next in path.iter().rev() {
            assert!(tall.straight(at, *next, WIDE), "le chemin passe dans la table");
            long += apart(at, *next);
            at = *next;
        }
        assert!(long > 3.3 && long < 3.9, "au plus court : {long}");
        // Quinze centimètres de haut : tout droit, dessous.
        let tiny = ground(&surface, 0.15);
        assert_eq!(tiny.path([-1.5, 0.0], [1.5, 0.0], 0.07), vec![[1.5, 0.0]]);
        // Un endroit pris, ou dehors : au plus près.
        let beside = tall.path([-1.5, 0.0], [0.0, 0.0], WIDE)[0];
        assert!((beside[0] + 0.8).abs() < 0.08 && beside[1].abs() < 0.3, "{beside:?}");
        assert!(tall.path([-1.5, 0.0], [9.0, 9.0], WIDE)[0][0] <= 1.82);
    }

    #[test]
    fn walking_never_enters_the_furniture_nor_the_walls() {
        let (_, _, surface) = furnished();
        for start in 0..8 {
            let mut visitor = Visitor::new(ground(&surface, TALL), [-1.5, 1.0]);
            let mut camera = home();
            visitor.enter(Sight::Behind, camera, true);
            visitor.look(start as f32 * TAU / 8.0, 0.0);
            for step in 0..600 {
                visitor.push([if step % 200 < 50 { 0.6 } else { 0.0 }, 1.0]);
                if step % 90 == 0 {
                    visitor.look(0.8, 0.0);
                }
                let before = visitor.at;
                visitor.advance(1.0 / 60.0, &mut camera, home(), &surface);
                assert!(visitor.ground.clear(visitor.at) >= WIDE * 0.89, "départ {start}, pas {step} : {:?}", visitor.at);
                assert!(apart(before, visitor.at) < 0.06, "un saut de {}", apart(before, visitor.at));
                let eye = camera.eye();
                assert!(!surface.inside(eye), "l'œil est dans un meuble");
                assert!(camera.gap > 0.01, "l'œil touche un meuble : {}", camera.gap);
                assert!(eye[0].abs() < 2.0 && eye[2].abs() < 1.5 || eye[1] > 2.4, "l'œil a traversé un mur : {eye:?}");
            }
            visitor.push([0.0; 2]);
            (0..60).for_each(|_| visitor.advance(1.0 / 60.0, &mut camera, home(), &surface));
            assert!(!visitor.moving(), "il s'arrête");
        }
    }

    #[test]
    fn the_camera_settles_wherever_he_stands() {
        // Derrière lui, une étagère contre un mur : des montants de 3 cm, tous les 40 cm. La caméra ne se colle
        // à aucun, se pose, et ne tremble pas.
        let paint = Material::paint([0.5; 3]);
        let board = |wide: f32, deep: f32| Mesh { vertices: cube(1.0, paint).vertices.iter().map(|v| crate::solid::Vertex { position: [v.position[0] * wide, v.position[1] * 2.4 + 1.2, v.position[2] * deep], ..*v }).collect(), indices: cube(1.0, paint).indices };
        let shelf = (-5..6).fold(board(4.4, 0.03), |all, i| all.with(board(0.03, 0.3), [i as f32 * 0.4, 0.0, -0.15]));
        let shelf = Mesh { vertices: shelf.vertices.iter().map(|v| crate::solid::Vertex { position: [v.position[0], v.position[1], v.position[2] + 1.1], ..*v }).collect(), indices: shelf.indices };
        let surface = Surface::of(&shelf, &[shelf.triangles()]);
        let mut close = 0;
        for spot in 0..60 {
            let mut visitor = Visitor::new(ground(&surface, TALL), [-1.0 + spot as f32 / 30.0, 0.0]);
            let mut camera = home();
            visitor.enter(Sight::Behind, camera, true);
            (visitor.yaw, visitor.pitch) = (spot as f32 * 0.01 - 0.3, 0.1);
            (0..200).for_each(|_| visitor.advance(1.0 / 60.0, &mut camera, home(), &surface));
            assert!(camera.gap > 0.03, "à {} de l'étagère", camera.gap);
            close += usize::from(visitor.now < visitor.behind);
            let settled = camera;
            for _ in 0..20 {
                visitor.advance(1.0 / 60.0, &mut camera, home(), &surface);
                assert_eq!(camera, settled, "elle tremble, vue de {:?}", visitor.at);
            }
        }
        assert!(close > 10, "l'étagère n'a gêné la caméra que {close} fois");
    }

    #[test]
    fn a_touch_on_the_floor_brings_him_there() {
        let (_, _, surface) = furnished();
        let mut visitor = Visitor::new(ground(&surface, TALL), [-1.5, 0.0]);
        // Il arrive tourné vers le milieu : ici, vers la droite.
        assert!((visitor.facing - PI / 2.0).abs() < 1e-4, "{}", visitor.facing);
        let mut camera = home();
        visitor.enter(Sight::Eyes, camera, false);
        visitor.go([1.5, 0.0], None);
        let mut frames = 0;
        while visitor.moving() && frames < 1000 {
            visitor.advance(1.0 / 60.0, &mut camera, home(), &surface);
            frames += 1;
        }
        assert!(apart(visitor.at, [1.5, 0.0]) < 0.01 && (100..240).contains(&frames), "{:?} en {frames} images", visitor.at);
        assert!((camera.eye()[1] - TALL * 0.94).abs() < 1e-3, "à hauteur d'yeux");
        assert_eq!(visitor.goal(), None);
        // Vers la table : il s'arrête devant, et la regarde.
        visitor.go([0.0, 0.0], Some(STEP_BACK));
        (0..300).for_each(|_| visitor.advance(1.0 / 60.0, &mut camera, home(), &surface));
        assert!((visitor.at[0] - 0.8 - TALL * STEP_BACK).abs() < 0.08, "{:?}", visitor.at);
        assert!(around(camera.yaw, PI / 2.0 + visitor.at[1] / visitor.at[0]).abs() < 0.3, "il regarde la table : {}", camera.yaw);
        // Il y est déjà : il se tourne, sans bouger.
        let (at, yaw) = (visitor.at, camera.yaw);
        visitor.look(2.0, 0.0);
        visitor.go([0.0, 0.0], Some(STEP_BACK));
        (0..300).for_each(|_| visitor.advance(1.0 / 60.0, &mut camera, home(), &surface));
        assert!(apart(at, visitor.at) < 0.1 && around(camera.yaw, yaw).abs() < 0.1 && !visitor.moving(), "{:?}, {} et non {yaw}", visitor.at, camera.yaw);
        // Vers un mur nu : il s'arrête bien plus loin, on ne voit pas que lui.
        let wall = visitor.ground.corner[1];
        visitor.go([visitor.at[0], wall], Some(WALL_BACK));
        (0..300).for_each(|_| visitor.advance(1.0 / 60.0, &mut camera, home(), &surface));
        assert!((0.9..1.6).contains(&(visitor.at[1] - wall)), "{:?}, le mur à {wall}", visitor.at);
        // Le pouce reprend la main.
        visitor.go([-1.5, 0.0], None);
        visitor.push([0.0, -1.0]);
        assert_eq!(visitor.goal(), None);
    }

    #[test]
    fn forward_is_where_the_camera_looks() {
        let empty = || Ground::of([20.0, 20.0], std::iter::empty(), TALL);
        let surface = Surface::default();
        for turn in 0..8 {
            let mut visitor = Visitor::new(empty(), [0.0, 0.0]);
            let mut camera = home();
            visitor.enter(Sight::Behind, camera, true);
            visitor.look(turn as f32 * TAU / 8.0, 0.0);
            visitor.push([0.0, 1.0]);
            (0..60).for_each(|_| visitor.advance(1.0 / 60.0, &mut camera, home(), &surface));
            let (eye, head) = (camera.eye(), visitor.head());
            // Il s'éloigne tout droit de l'œil, qui le suit.
            let toward = [head[0] - eye[0], head[2] - eye[2]];
            let went = visitor.at;
            assert!(apart(went, [0.0; 2]) > 1.2, "{went:?}");
            assert!((toward[0] * went[1] - toward[1] * went[0]).abs() < 1e-3 && toward[0] * went[0] + toward[1] * went[1] > 0.0, "{turn} : {toward:?}, {went:?}");
            // À droite, c'est à droite de l'écran.
            let from = visitor.at;
            visitor.push([1.0, 0.0]);
            (0..60).for_each(|_| visitor.advance(1.0 / 60.0, &mut camera, home(), &surface));
            let right = [visitor.at[0] - from[0], visitor.at[1] - from[1]];
            assert!(went[0] * right[1] - went[1] * right[0] > 1.0, "{turn} : {right:?}");
        }
    }

    #[test]
    fn a_pinch_brings_the_camera_closer_even_against_a_wall() {
        // Trois mètres derrière lui, puis soixante-dix centimètres : le mur retient la caméra, et l'on s'approche encore.
        let room = Room { size: [4.0, 6.0, 2.5], walls: Material::paint([0.5; 3]), floor: Material::paint([0.5; 3]), tile: None };
        let shell = room.mesh(0.5);
        let surface = Surface::of(&shell, &[shell.triangles()]).hollow();
        for (front, wall) in [(0.0, false), (1.4, true)] {
            let mut visitor = Visitor::new(Ground::of([4.0, 6.0], std::iter::empty(), TALL), [0.0, front]);
            let mut camera = home();
            visitor.enter(Sight::Behind, camera, true);
            let mut settle = |visitor: &mut Visitor| { (0..120).for_each(|_| visitor.advance(1.0 / 60.0, &mut camera, home(), &surface)); camera.distance };
            let usual = settle(&mut visitor);
            assert_eq!(usual < visitor.behind - 0.05, wall, "{usual} et {}", visitor.behind);
            visitor.approach(1.3);
            let near = settle(&mut visitor);
            assert!((near - usual / 1.3).abs() < 0.02, "{front} : de {usual} à {near}");
            visitor.approach(1.0 / 3.0);
            assert!(settle(&mut visitor) > near + 0.1);
        }
    }

    #[test]
    fn leaving_shows_the_whole_room_again() {
        let (_, _, surface) = furnished();
        let mut visitor = Visitor::new(ground(&surface, TALL), [1.2, 1.0]);
        let mut camera = home();
        visitor.advance(0.1, &mut camera, home(), &surface);
        assert_eq!(camera, home(), "tant qu'on n'entre pas, rien ne bouge");
        visitor.enter(Sight::Behind, camera, false);
        (0..90).for_each(|_| visitor.advance(1.0 / 60.0, &mut camera, home(), &surface));
        assert!(camera.open > 1.0 && camera.distance < 2.3, "{camera:?}");
        visitor.leave(camera, false);
        (0..90).for_each(|_| visitor.advance(1.0 / 60.0, &mut camera, home(), &surface));
        assert!((camera.distance - home().distance).abs() < 1e-4 && camera.open == 0.0 && visitor.sight().is_none());
        // Un avatar change de taille : il ne reste pas coincé là où le petit passait.
        let mut visitor = Visitor::new(ground(&surface, 0.15), [0.0, 0.0]);
        visitor.wear(Body { tall: 0.15, wide: 0.07 }, ground(&surface, 0.15));
        assert!(apart(visitor.at, [0.0; 2]) < 0.3);
        visitor.wear(Body::LIGHT, ground(&surface, TALL));
        assert!(visitor.ground.clear(visitor.at) >= WIDE);
    }
}
