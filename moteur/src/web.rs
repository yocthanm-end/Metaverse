//! Branchement sur le navigateur : la zone de dessin, les doigts (glisser, pincer), la
//! molette, la boucle d'affichage et les mesures publiées dans `window.__holo`.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{HtmlCanvasElement, PointerEvent, WheelEvent};

use crate::detail::{self, Guard, Shape};
use crate::mosaic::Mosaic;
use crate::navigation::Navigation;
use crate::renderer::{Guest, Inside, Look, Renderer};
use crate::scene::{self, Piece, Room};
use crate::solid::{Camera, Paint, Sides, Surface, Vec3};
use crate::visitor::{Body, Ground, Sight, Visitor, STEP_BACK, WALL_BACK};

/// Au-delà, les pixels coûtent cher sur un téléphone pour un gain invisible.
const DENSITY_MAX: f64 = 2.0;

/// Un objet plein : la caméra qui tourne autour de lui, et ce qu'on en montre.
struct View {
    camera: crate::solid::Camera,
    /// Sa forme, pour s'approcher de ce qui est sous les doigts.
    surface: Surface,
    /// Le geste a commencé sur l'objet vu tête en bas : il tourne dans l'autre sens, jusqu'à la fin du geste.
    turned_over: bool,
    /// On revient à l'objet entier (`rest_solid`).
    going_home: bool,
    shapes: Vec<Shape>,
    level: usize,
    /// Le niveau qui s'en va, et où en est le passage, de 0 à 1.
    leaving: Option<(usize, f32)>,
    /// Le niveau imposé, pour un essai.
    fixed: Option<usize>,
    guard: Guard,
    /// Faux quand l'adresse impose un réglage : le garde ne règle plus rien.
    free: bool,
    /// Les niveaux de l'objet qui attend ses images pour prendre la place de celui-ci.
    next: Option<(Vec<Shape>, Surface)>,
    images: Option<Pictures>,
    /// Le côté des images du fichier plus net, s'il y en a un et que la page ne l'a pas encore.
    fine: Option<u32>,
    /// On est assez près pour qu'il se voie.
    close: bool,
    /// Où est l'œil par rapport à la matière.
    place: Place,
    /// La matière traversée : sa couleur, et sa place sur les images, à l'endroit où l'on est entré.
    skin: Option<(Vec3, Paint)>,
    /// La pièce, quand c'en est une ; les objets qu'elle contient ; où chacun est posé, une fois ou plusieurs.
    room: Option<Room>,
    furniture: Vec<Furniture>,
    pieces: Vec<Piece>,
    host: Option<Host>,
}

/// Une pièce qui se visite (`Visitor`, ADR-127) : le visiteur, les avatars qu'il peut porter, et celui qu'il
/// porte ; rien, et il est un point lumineux.
struct Host {
    visitor: Visitor,
    avatars: Vec<Avatar>,
    worn: Option<usize>,
    /// La vue de la page, qu'on retrouve en sortant.
    home: Camera,
}

/// Un avatar : sa place parmi `pieces`, sa taille, et ce qui touche le sol, au milieu de son objet.
struct Avatar {
    piece: usize,
    body: Body,
    foot: Vec3,
}

/// La force du point lumineux ; la moitié de ce qu'il mesure, en mètres, et au plus par mètre de l'œil à lui.
const LAMP: f32 = 0.9;
const POINT: f32 = 0.1;
const POINT_NEAR: f32 = 0.045;

impl Host {
    /// Pose l'avatar là où est le visiteur, sur ce qui se marche (un tapis), et dit ce que la carte graphique
    /// montre de lui.
    fn pose(&self, pieces: &mut [Piece], surface: &Surface, eye: Vec3) -> Guest {
        let Host { visitor, avatars, worn, .. } = self;
        let ground = |[x, z]: [f32; 2]| surface.hit([x, 0.05, z], [0.0, -1.0, 0.0]).map_or(0.0, |fall| 0.05 - fall);
        let ([x, z], y) = (visitor.at, ground(visitor.at));
        for (i, Avatar { piece, foot, .. }) in avatars.iter().enumerate() {
            let piece = &mut pieces[*piece];
            piece.here = *worn == Some(i);
            piece.seen = piece.here && visitor.seen();
            if piece.here {
                let turned = scene::Place { at: [0.0; 3], turn: visitor.facing };
                piece.carry(scene::Place { at: crate::solid::sub([x, y, z], turned.put(*foot)), ..turned });
            }
        }
        let goal = visitor.goal().filter(|_| visitor.sight().is_some()).map_or([0.0; 4], |[x, z]| [x, ground([x, z]) + 0.01, z, 1.0]);
        match worn {
            Some(_) => Guest { foot: [x, y, z, visitor.body.wide], goal, ..Guest::default() },
            None => {
                let head = visitor.head();
                let ([x, y, z], from) = (head, crate::solid::sub(eye, head));
                // De tout près, il ne grandit plus ; et quand on arrive dans ses yeux, il a disparu.
                let away = crate::solid::dot(from, from).sqrt() - if visitor.sight() == Some(Sight::Eyes) { 0.35 } else { 0.0 };
                Guest { lamp: [x, y, z, LAMP], goal, body: [(away * POINT_NEAR).clamp(0.0, POINT), 0.0, 0.0, 0.0], ..Guest::default() }
            }
        }
    }
}

/// Un objet de la pièce : sa forme, gardée jusqu'à ce que tout soit posé, et ses images.
struct Furniture {
    mesh: crate::solid::Mesh,
    shapes: Vec<Shape>,
    pictures: Option<Pictures>,
    /// Le numéro de chacune de ses places, parmi `pieces`.
    placed: Vec<usize>,
}

#[derive(Clone, Copy, PartialEq)]
enum Place {
    Away,
    /// Assez près pour la voir en points : ce que mesure un point, en mètres.
    Close(f32),
    /// Dedans : à combien de mètres on en sort, tout droit.
    Inside(f32),
    /// Ressorti de l'autre côté : elle est dans notre dos.
    Beyond,
}

/// Dans la matière, ce qui sépare deux points, en rayons de l'objet.
const APART: f32 = 0.0013;

/// Les images de l'objet, telles que le décodeur doit les rendre : leur format, leur côté dans le
/// fichier, leur nombre par sorte, et combien des plus grandes tailles on laisse de côté.
#[derive(Clone, Copy)]
struct Pictures {
    format: &'static str,
    side: u32,
    counts: [u32; 3],
    skip: u32,
}

/// Dans une pièce, chaque objet a ses propres images : leurs places se comptent comme si elles avaient toutes
/// ce côté.
const ROOM_SIDE: f32 = 1024.0;

/// D'un niveau de détail au suivant, en secondes.
const PASSAGE: f32 = 0.25;
/// Revenir à l'objet entier : les deux tiers du chemin en ce temps, en secondes.
const HOMEWARD: f32 = 0.08;
/// Un point des images couvre autant de pixels de l'écran : des images plus fines se verraient.
const BLURRED: f32 = 1.5;

impl View {
    /// Le niveau à montrer d'ici.
    fn wanted(&self, aspect: f32, height: f32, now: Option<usize>) -> usize {
        self.fixed.unwrap_or_else(|| detail::level(&self.shapes, self.camera.metre(aspect) * height / 2.0, self.guard.settings().triangles, now))
    }
    /// Change de niveau s'il le faut, et fait avancer le passage en cours.
    fn advance(&mut self, dt: f32, aspect: f32, height: f32) {
        if self.going_home {
            self.going_home = !self.camera.go_home(1.0 - (-dt / HOMEWARD).exp(), &self.surface);
        }
        if let Some(host) = self.host.as_mut() {
            host.visitor.advance(dt, &mut self.camera, host.home, &self.surface);
        }
        if self.room.is_some() {
            let eye = self.camera.eye();
            let away = |piece: &Piece| { let from = crate::solid::sub(piece.center, eye); crate::solid::dot(from, from).sqrt() - piece.radius };
            let pixels = |piece: &Piece| self.camera.metre_at(away(piece).max(self.camera.gap), aspect) * height / 2.0;
            let wanted = scene::levels(&self.pieces, pixels, self.guard.settings().triangles * detail::SCENE);
            for (piece, wanted) in self.pieces.iter_mut().zip(wanted) {
                piece.advance(wanted, dt / PASSAGE);
            }
        } else if let Some((from, progress)) = self.leaving {
            self.leaving = Some((from, progress + dt / PASSAGE)).filter(|(_, progress)| *progress < 1.0);
        } else {
            let wanted = self.wanted(aspect, height, Some(self.level));
            if wanted != self.level {
                self.leaving = Some((std::mem::replace(&mut self.level, wanted), 0.0));
            }
        }
    }
    /// On marche dans la pièce : les gestes sont pour le visiteur (`web/visitor.js`).
    fn walking(&self) -> bool {
        self.host.as_ref().is_some_and(|host| host.visitor.sight().is_some())
    }
    /// L'objet qui attendait est posé : on passe de l'un à l'autre en douceur.
    fn exchange(&mut self, aspect: f32, height: f32) {
        if let Some((shapes, surface)) = self.next.take() {
            (self.shapes, self.surface) = (shapes, surface);
            self.leaving = Some((self.level, 0.0));
            self.harden();
            self.level = self.wanted(aspect, height, None);
        }
    }
    /// Ce que l'œil ne traverse pas : le niveau le plus fin que l'appareil dessine de tout près.
    fn harden(&mut self) {
        let finest = self.fixed.unwrap_or_else(|| detail::level(&self.shapes, 1e9, self.guard.settings().triangles, None));
        self.surface.use_level(finest);
        self.camera.clear(&self.surface);
    }
    /// Ce qu'on voit au milieu de l'écran : la matière en points, ou une image qu'il faudrait plus fine.
    /// `half` : la demi-hauteur de l'écran, en pixels de la page ; `density` : les pixels de l'écran par
    /// pixel de la page. Vrai si l'un des deux vient de changer.
    fn look_closer(&mut self, aspect: f32, half: f32, density: f32) -> [bool; 2] {
        // En marchant, on ne s'approche pas de la matière : elle ne se montre pas en points.
        let images = if self.walking() { None } else if self.room.is_some() { Some(ROOM_SIDE) } else { self.images.map(|images| (images.side >> images.skip) as f32) };
        let ahead = images.zip(self.camera.ahead(&self.surface)).map(|(images, (depth, side))| (side / images, self.camera.metre_at(depth, aspect) * half));
        let place = if let Some(metres) = self.camera.way_out(&self.surface) {
            // Deux chiffres suffisent à la page : elle n'est pas rappelée pour rien.
            let step = 10f32.powf(metres.max(1e-6).log10().floor() - 1.0);
            Place::Inside((metres / step).ceil() * step)
        } else if self.camera.beyond(aspect, &self.surface) {
            Place::Beyond
        } else {
            ahead.and_then(|(texel, pixels)| detail::grain(texel, pixels)).map_or(Place::Away, Place::Close)
        };
        let inside = matches!(place, Place::Inside(_));
        self.skin = if inside { self.skin.or_else(|| self.surface.skin(self.camera.eye())) } else { None };
        let moved = std::mem::replace(&mut self.place, place) != place;
        let finer = self.fine.is_some_and(|side| side <= self.guard.settings().images);
        let close = !self.close && finer && ahead.is_some_and(|(texel, pixels)| texel * pixels * density >= BLURRED);
        self.close |= close;
        [moved, close]
    }
    /// Combien des plus grandes tailles des images laisser de côté, à ce palier.
    fn skip(&self, side: u32) -> u32 {
        side.ilog2().saturating_sub(self.guard.settings().images.ilog2())
    }
}

struct State {
    nav: Navigation,
    /// Quand elle est là, c'est elle qu'on affiche et qu'on manipule, à la place du monde.
    mosaic: Option<Mosaic>,
    solid: Option<View>,
    /// La vue de la mosaïque ou de l'objet à la dernière image, et depuis combien d'images elle n'a pas
    /// bougé : une vue immobile n'est pas redessinée.
    last_view: Option<[f64; 12]>,
    still_ones: u8,
    renderer: Renderer,
    canvas: HtmlCanvasElement,
    pointers: HashMap<i32, (f32, f32)>,
    /// Où chaque doigt s'est posé : un doigt qui se relève sans avoir bougé est un toucher.
    starts: HashMap<i32, (f32, f32)>,
    last_t: f64,
    first_frame_ms: Option<f64>,
    images: u32,
    worst_ms: f64,
    last_report: f64,
    last_fps: f64,
    nb_points: usize,
}

/// Point d'entrée appelé par la page : lit le fichier `.holo`, prépare la carte graphique
/// et lance la boucle d'affichage.
#[wasm_bindgen]
pub async fn start_engine(canvas: HtmlCanvasElement, source: &str, zoom_initial: f32) -> Result<(), JsValue> {
    console_error_panic_hook::set_once();
    let decl = crate::check(source).map_err(|e| JsValue::from_str(&format!("fichier .holo refusé : {e}")))?;
    launch(canvas, navigation(decl, zoom_initial), None, None).await
}

/// Un objet plein d'essai, à la place du monde (PLAN-3D, étape 3) : `cube`, `sphere` ou `both`.
/// Ouvert par l'adresse `?solid=cube` ; aucun mot du langage n'en dépend.
#[wasm_bindgen]
pub async fn start_solid(canvas: HtmlCanvasElement, shape: &str, tier: Option<String>) -> Result<(), JsValue> {
    console_error_panic_hook::set_once();
    let mesh = crate::solid::trial(shape).ok_or_else(|| JsValue::from_str("forme d'essai inconnue : cube, sphere, both, materials ou chair"))?;
    launch(canvas, Navigation::new(hidden_point("Solid")), None, Some(Solid { shapes: vec![Shape { triangles: mesh.triangles(), error: 0.0 }], mesh, tier, level: None, free: true, through: Sides::default() })).await
}

/// Ce qu'il faut pour poser un objet plein : sa surface, ses niveaux, et ce que l'adresse impose.
struct Solid {
    mesh: crate::solid::Mesh,
    shapes: Vec<Shape>,
    tier: Option<String>,
    level: Option<usize>,
    free: bool,
    through: Sides,
}

/// Un objet préparé, lu dans un fichier `.holo3d` (PLAN-3D, étape 5). Le fichier est vérifié en entier
/// avant d'arriver à la carte graphique. `tier`, `level` et `format` imposent le palier, le niveau de
/// détail et le format des images ; sinon, le moteur les choisit, et les change selon l'appareil.
///
/// L'objet se voit tout de suite, dans sa couleur unie. Rend, s'il a des images, ce qu'il faut au
/// décodeur (`web/basis/images.js`), qui les rendra à `place_images`. `through` : les côtés par où l'on
/// peut traverser sa matière (ADR-124).
#[wasm_bindgen]
pub async fn start_model(canvas: HtmlCanvasElement, bytes: &[u8], tier: Option<String>, level: Option<usize>, format: Option<String>, through: Option<String>) -> Result<JsValue, JsValue> {
    console_error_panic_hook::set_once();
    let model = crate::holo3d::Model::read(bytes).map_err(|e| JsValue::from_str(&e))?;
    let (mesh, shapes) = model.shapes();
    if let Some(level) = level.filter(|level| *level >= shapes.len()) {
        return Err(JsValue::from_str(&format!("pas de niveau {level} : cet objet en a {}, à partir de 0", shapes.len())));
    }
    // Le reste du fichier ne reste pas en mémoire à côté de l'objet.
    let (images, fine) = (model.images, model.fine);
    let free = tier.is_none() && level.is_none() && format.is_none();
    let through = Sides::read(through.as_deref().unwrap_or_default()).ok_or_else(|| JsValue::from_str("côté inconnu : all, ou top, bottom, left, right, front, back"))?;
    let tier = tier.or_else(|| (!free).then(|| "high".into()));
    launch(canvas, Navigation::new(hidden_point("Solid")), None, Some(Solid { mesh, shapes, tier, level, free, through })).await?;
    with_view(|view, renderer, _| expect_images(view, renderer, images, fine, format))
}

/// Le même objet, plus riche ou plus léger, pour un appareil qui a changé de palier : il prendra la
/// place de l'autre quand ses images seront prêtes. Rend ce qu'il faut au décodeur.
#[wasm_bindgen]
pub fn place_model(bytes: &[u8]) -> Result<JsValue, JsValue> {
    let model = crate::holo3d::Model::read(bytes).map_err(|e| JsValue::from_str(&e))?;
    let (mesh, shapes) = model.shapes();
    let wanted = with_view(|view, renderer, height| {
        renderer.place_solid(&mesh, &shapes, view.camera.through.any());
        let surface = surface_of(&mesh, &shapes);
        view.next = Some((shapes, surface));
        let wanted = expect_images(view, renderer, model.images, model.fine, None)?;
        if wanted.is_null() {
            renderer.place_next();
            view.exchange(renderer.aspect(), height);
        }
        Ok(wanted)
    })?;
    wake()?;
    Ok(wanted)
}

/// Une pièce vide (`Room`, ADR-126) : ses murs, son sol, et la lumière qui y entre. En mètres ; les couleurs
/// s'écrivent #RRGGBB. `tiles` : un `.holo3d` dont les images couvrent le sol, répétées. Rend ce qu'il faut
/// au décodeur pour elles.
#[wasm_bindgen]
#[allow(clippy::too_many_arguments)]
pub async fn start_room(canvas: HtmlCanvasElement, width: f32, depth: f32, height: f32, walls: &str, floor: &str, tiles: Option<Vec<u8>>, tier: Option<String>) -> Result<JsValue, JsValue> {
    console_error_panic_hook::set_once();
    if ![width, depth, height].iter().all(|side| (1.0..=50.0).contains(side)) {
        return Err(JsValue::from_str("une pièce mesure de 1 à 50 mètres de côté"));
    }
    let paint = |hex: &str| {
        let value = u32::from_str_radix(hex.trim_start_matches('#'), 16).ok().filter(|_| hex.len() == 7)?;
        Some(crate::solid::Material::paint(crate::solid::linear([16, 8, 0].map(|shift| (value >> shift) as u8))))
    };
    let (Some(walls), Some(mut floor)) = (paint(walls), paint(floor)) else { return Err(JsValue::from_str("une couleur de la pièce s'écrit #RRGGBB")) };
    let (mut tile, mut images) = (None, None);
    if let Some(bytes) = tiles {
        let model = crate::holo3d::Model::read(&bytes).map_err(|e| JsValue::from_str(&e))?;
        floor = model.materials.first().copied().unwrap_or(floor);
        // Une image couvre ce que mesure le modèle.
        tile = model.mesh(0).map(|mesh| crate::solid::bounds(mesh.vertices.iter().map(|v| v.position))).map(|[low, high]| high[0] - low[0]).filter(|side| *side > 0.01 && model.images.is_some());
        images = model.images.filter(|_| tile.is_some());
    }
    let room = Room { size: [width, depth, height], walls, floor, tile };
    // L'ombre d'un pied de table doit se voir : un coin tous les six centimètres, moins dans une grande pièce.
    let mesh = room.mesh((width * depth).sqrt() / 60.0);
    let shapes = vec![Shape { triangles: mesh.triangles(), error: 0.0 }];
    let spots = scene::spots(&mesh, scene::Place::default());
    let free = tier.is_none();
    launch(canvas, Navigation::new(hidden_point("Solid")), None, Some(Solid { shapes, mesh, tier, level: None, free, through: Sides::default() })).await?;
    with_view(|view, renderer, _| {
        view.room = Some(room);
        let side = images.as_ref().map_or(ROOM_SIDE, |images| images.side as f32);
        view.surface = std::mem::take(&mut view.surface).hollow().finer(side / ROOM_SIDE);
        renderer.open_stage((view.camera.center, view.camera.radius), room.glow(), spots, view.guard.settings().shadows);
        let (center, radius) = room.ball();
        view.camera = crate::solid::Camera::around(center, radius);
        expect_images(view, renderer, images, None, None)
    })
}

/// Un objet de plus pour la pièce ; `put_piece` le posera. Rend son numéro, et ce qu'il faut au décodeur pour
/// ses images.
#[wasm_bindgen]
pub fn add_piece(bytes: &[u8]) -> Result<JsValue, JsValue> {
    let model = crate::holo3d::Model::read(bytes).map_err(|e| JsValue::from_str(&e))?;
    let (mesh, shapes) = model.shapes();
    with_view(|view, renderer, _| {
        let number = renderer.add_piece(&mesh, &shapes).ok_or_else(|| JsValue::from_str("pas de pièce où poser cet objet"))?;
        let (pictures, images) = model.images.map(|images| decoding(renderer, &images, view.skip(images.side), None)).transpose()?.unzip();
        view.furniture.push(Furniture { mesh, shapes, pictures, placed: Vec::new() });
        let added = js_sys::Object::new();
        js_sys::Reflect::set(&added, &JsValue::from_str("piece"), &JsValue::from(number as u32))?;
        js_sys::Reflect::set(&added, &JsValue::from_str("images"), &images.unwrap_or(JsValue::NULL))?;
        Ok(added.into())
    })
}

/// Pose l'objet numéro `piece`, comme l'auteur l'a écrit (`scene::Wish`) : vers la droite, vers nous, sa
/// hauteur, de combien de degrés il tourne, et le numéro de ce qui le porte (ce que cette fonction a rendu).
#[wasm_bindgen]
pub fn put_piece(piece: usize, right: f32, front: f32, up: Option<f32>, turn: f32, on: Option<usize>) -> Result<usize, JsValue> {
    let refused = || JsValue::from_str("pas de pièce, ou pas d'objet, à poser ici");
    let number = with_view(|view, renderer, _| {
        let number = view.pieces.len();
        let finest = |shapes: &[Shape]| shapes.first().map_or(0, |shape| shape.triangles);
        let support = match on {
            None => None,
            Some(on) => Some(view.furniture.iter().find(|under| under.placed.contains(&on)).map(|under| (&under.mesh, finest(&under.shapes), view.pieces[on].place)).ok_or_else(refused)?),
        };
        let (Some(room), Some(Furniture { mesh, shapes, pictures, .. })) = (view.room, view.furniture.get(piece)) else { return Err(refused()) };
        if mesh.vertices.is_empty() || ![right, front, turn, up.unwrap_or(0.0)].iter().all(|n| n.abs() <= 1000.0) {
            return Err(refused());
        }
        let place = room.settle(mesh, scene::Wish { at: [right, front], up, turn: turn.to_radians() }, support);
        let side = pictures.map_or(ROOM_SIDE, |images| (images.side >> images.skip) as f32);
        view.surface.join(Surface::of(&place.moved(mesh), &[finest(shapes)]).finer(side / ROOM_SIDE));
        view.pieces.push(Piece::new(place, mesh, shapes.clone()));
        renderer.put_piece(piece, Some(mesh), place);
        view.furniture[piece].placed.push(number);
        view.camera.clear(&view.surface);
        Ok(number)
    })?;
    redraw()?;
    Ok(number)
}

/// Tout est posé : la forme de chaque objet quitte la mémoire, elle reste sur la carte graphique.
#[wasm_bindgen]
pub fn room_furnished() -> Result<(), JsValue> {
    with_view(|view, _, _| {
        view.furniture.iter_mut().for_each(|object| object.mesh = Default::default());
        Ok(())
    })
}

/// Le visiteur arrive là (`Visitor`, ADR-127) : vers la droite, puis vers nous, en mètres. Tout est posé.
#[wasm_bindgen]
pub fn place_visitor(right: f32, front: f32) -> Result<(), JsValue> {
    with_view(|view, _, _| {
        let Some(room) = view.room.filter(|_| right.is_finite() && front.is_finite()) else { return Err(JsValue::from_str("pas de pièce à visiter")) };
        view.host = Some(Host { visitor: Visitor::new(ground(&room, &view.surface, Body::LIGHT), [right, front]), avatars: Vec::new(), worn: None, home: view.camera });
        Ok(())
    })?;
    redraw()
}

fn ground(room: &Room, surface: &Surface, body: Body) -> Ground {
    Ground::of([room.size[0], room.size[1]], surface.things(), body.tall)
}

/// Un avatar que le visiteur peut porter : l'objet numéro `piece` (`add_piece`). Rend son numéro.
#[wasm_bindgen]
pub fn add_avatar(piece: usize) -> Result<usize, JsValue> {
    with_view(|view, renderer, _| {
        let (Some(host), Some(Furniture { mesh, shapes, .. })) = (view.host.as_mut(), view.furniture.get(piece).filter(|object| !object.mesh.vertices.is_empty())) else { return Err(JsValue::from_str("pas de visiteur, ou pas d'objet, pour cet avatar")) };
        let ends = crate::solid::bounds(mesh.vertices.iter().map(|v| v.position));
        let [low, high] = ends;
        host.avatars.push(Avatar { piece: view.pieces.len(), body: Body::of(ends), foot: [(low[0] + high[0]) / 2.0, low[1], (low[2] + high[2]) / 2.0] });
        let mut worn = Piece::new(scene::Place::default(), mesh, shapes.clone());
        (worn.here, worn.seen) = (false, false);
        renderer.put_piece(piece, None, worn.place);
        view.pieces.push(worn);
        Ok(host.avatars.len() - 1)
    })
}

/// Le visiteur porte cet avatar ; sans numéro, il est un point lumineux.
#[wasm_bindgen]
pub fn choose_avatar(number: Option<usize>) -> Result<(), JsValue> {
    with_view(|view, _, _| {
        let (Some(room), Some(host)) = (view.room, view.host.as_mut()) else { return Err(JsValue::from_str("pas de visiteur")) };
        let body = match number {
            None => Body::LIGHT,
            Some(number) => host.avatars.get(number).ok_or_else(|| JsValue::from_str("avatar inconnu"))?.body,
        };
        host.worn = number;
        host.visitor.wear(body, ground(&room, &view.surface, body));
        Ok(())
    })?;
    redraw()
}

/// Entre dans la pièce, ou change de vue : de dos, ou par ses yeux. `calm` : sans mouvement. `rest_solid`
/// en sort.
#[wasm_bindgen]
pub fn enter_room(eyes: bool, calm: bool) -> Result<(), JsValue> {
    with_visitor(|visitor, camera| visitor.enter(if eyes { Sight::Eyes } else { Sight::Behind }, camera, calm))
}

/// Le pouce, ou les flèches : vers la droite de l'écran, et devant ; de -1 à 1. 0 et 0 : il s'arrête.
#[wasm_bindgen]
pub fn walk_push(right: f32, forward: f32) -> Result<(), JsValue> {
    with_visitor(|visitor, _| visitor.push([right, forward]))
}

/// Tourne la tête, en radians : comme un doigt qui glisse vers la droite et vers le bas.
#[wasm_bindgen]
pub fn walk_look(right: f32, down: f32) -> Result<(), JsValue> {
    with_visitor(|visitor, _| visitor.look(right, down))
}

/// S'approche du visiteur, quand on le voit de dos (`factor` au-dessus de 1), ou s'en éloigne.
#[wasm_bindgen]
pub fn walk_closer(factor: f32) -> Result<(), JsValue> {
    with_visitor(|visitor, _| visitor.approach(factor))
}

/// Le visiteur va à l'endroit touché, en pixels de la page ; un meuble : devant lui.
#[wasm_bindgen]
pub fn walk_to(x: f32, y: f32) -> Result<(), JsValue> {
    with_state(|state| {
        let (at, aspect) = seen_at(&state.canvas, x, y);
        let View { camera, surface, room: Some(room), host: Some(host), .. } = state.solid.as_mut().ok_or_else(|| JsValue::from_str("pas de pièce"))? else { return Ok(()) };
        let (eye, toward) = (camera.eye(), camera.toward(at, aspect));
        if let Some(far) = surface.hit(eye, toward) {
            let at = crate::solid::along(eye, toward, far);
            let back = if room.on_wall(at) { WALL_BACK } else { STEP_BACK };
            host.visitor.go([at[0], at[2]], (at[1] > 0.05).then_some(back));
        }
        Ok(())
    })?;
    wake()
}

/// Le visiteur va devant l'objet numéro `place` (ce que `put_piece` a rendu).
#[wasm_bindgen]
pub fn walk_to_piece(place: usize) -> Result<(), JsValue> {
    with_view(|view, _, _| {
        if let (Some(host), Some(piece)) = (view.host.as_mut(), view.pieces.get(place)) {
            host.visitor.go([piece.center[0], piece.center[2]], Some(STEP_BACK));
        }
        Ok(())
    })?;
    wake()
}

/// Il marche encore.
#[wasm_bindgen]
pub fn is_walking() -> bool {
    with_view(|view, _, _| Ok(view.host.as_ref().is_some_and(|host| host.visitor.moving()))).unwrap_or(false)
}

fn with_visitor(f: impl FnOnce(&mut Visitor, Camera)) -> Result<(), JsValue> {
    with_view(|view, _, _| {
        if let Some(host) = view.host.as_mut() {
            f(&mut host.visitor, view.camera);
        }
        Ok(())
    })?;
    wake()
}

/// Comme `await_images`, pour cet objet de la pièce.
#[wasm_bindgen]
pub fn await_piece(piece: usize) -> Result<Option<u32>, JsValue> {
    with_view(|view, _, _| {
        let Some(images) = view.furniture.get(piece).and_then(|object| object.pictures) else { return Ok(None) };
        let skip = view.skip(images.side);
        view.furniture[piece].pictures = Some(Pictures { skip, ..images });
        Ok(Some(skip).filter(|skip| *skip != images.skip))
    })
}

/// Les images d'un objet de la pièce, décodées pour cette carte graphique.
#[wasm_bindgen]
pub fn dress_piece(piece: usize, color: &[u8], relief: &[u8], surface: &[u8]) -> Result<(), JsValue> {
    with_view(|view, renderer, _| {
        let Pictures { format, side, counts, skip } = view.furniture.get(piece).and_then(|object| object.pictures).ok_or_else(|| JsValue::from_str("aucune image n'est attendue"))?;
        renderer.place_images(Some(piece), format, side >> skip, [(counts[0], color), (counts[1], relief), (counts[2], surface)]).map_err(|e| JsValue::from_str(&e))
    })?;
    redraw()
}

/// Une vue immobile se redessine : ce qu'elle montre vient de changer.
fn redraw() -> Result<(), JsValue> {
    with_state(|state| { state.last_view = None; Ok(()) })?;
    wake()
}

fn surface_of(mesh: &crate::solid::Mesh, shapes: &[Shape]) -> Surface {
    Surface::of(mesh, &shapes.iter().map(|shape| shape.triangles).collect::<Vec<_>>())
}

/// Note les images que l'objet attend, et prépare ce qu'il faut au décodeur ; rien s'il n'en a pas.
/// `fine` : le côté des images du fichier plus net, s'il y en a un à côté de celui-ci.
fn expect_images(view: &mut View, renderer: &Renderer, images: Option<crate::holo3d::Images>, fine: Option<u32>, format: Option<String>) -> Result<JsValue, JsValue> {
    (view.fine, view.close) = (fine, false);
    let Some(images) = images else {
        view.images = None;
        return Ok(JsValue::NULL);
    };
    let (pictures, wanted) = decoding(renderer, &images, view.skip(images.side), format)?;
    view.images = Some(pictures);
    Ok(wanted)
}

/// Ce qu'on attend du décodeur, et ce qu'il faut lui donner.
fn decoding(renderer: &Renderer, images: &crate::holo3d::Images, skip: u32, format: Option<String>) -> Result<(Pictures, JsValue), JsValue> {
    let format = renderer.image_format(format.as_deref());
    let wanted = js_sys::Object::new();
    let set = |key: &str, value: JsValue| js_sys::Reflect::set(&wanted, &JsValue::from_str(key), &value);
    set("format", JsValue::from_str(format))?;
    set("side", JsValue::from(images.side))?;
    set("skip", JsValue::from(skip))?;
    let kinds = images.files.iter().map(|files| files.iter().map(|file| js_sys::Uint8Array::from(&file[..])).collect::<js_sys::Array>()).collect::<js_sys::Array>();
    set("kinds", kinds.into())?;
    Ok((Pictures { format, side: images.side, counts: [0, 1, 2].map(|kind| images.files[kind].len() as u32), skip }, wanted.into()))
}

/// Les images que l'objet attend de nouveau, après un changement de palier : combien des plus grandes
/// tailles laisser de côté. Rien si celles qu'il porte conviennent.
#[wasm_bindgen]
pub fn await_images() -> Result<Option<u32>, JsValue> {
    with_view(|view, _, _| {
        let waiting = view.next.is_some();
        let side = view.images.map(|images| images.side);
        let skip = side.map(|side| view.skip(side));
        Ok(view.images.as_mut().zip(skip).filter(|(images, skip)| waiting || images.skip != *skip).map(|(images, skip)| {
            images.skip = skip;
            skip
        }))
    })
}

/// Les images de l'objet, décodées pour cette carte graphique : couleur, relief, surface. Rend ce
/// qu'elles pèsent dans sa mémoire, en octets.
#[wasm_bindgen]
pub fn place_images(color: &[u8], relief: &[u8], surface: &[u8]) -> Result<f64, JsValue> {
    let weight = with_state(|state| {
        let height = state.canvas.height() as f32;
        let view = state.solid.as_mut().ok_or_else(|| JsValue::from_str("pas d'objet à couvrir"))?;
        let Pictures { format, side, counts, skip } = view.images.ok_or_else(|| JsValue::from_str("aucune image n'est attendue"))?;
        state.renderer.place_images(None, format, side >> skip, [(counts[0], color), (counts[1], relief), (counts[2], surface)]).map_err(|e| JsValue::from_str(&e))?;
        view.exchange(state.renderer.aspect(), height);
        // L'objet immobile se redessine, avec ses images.
        state.last_view = None;
        Ok((color.len() + relief.len() + surface.len()) as f64)
    })?;
    wake()?;
    Ok(weight)
}

/// Appelle `listener` avec les réglages (`tier`, `density`, `images`, `triangles`) quand le garde des
/// paliers en change un, et avec `close` quand on est assez près pour voir des images plus fines : la
/// page prépare alors ce qui manque à l'objet.
#[wasm_bindgen]
pub fn on_settings(listener: js_sys::Function) {
    SETTINGS.with(|s| *s.borrow_mut() = Some(listener));
}

/// Appelle `listener` quand l'œil change de place par rapport à la matière, avec un mot et des mètres :
/// `close`, assez près pour la voir en points, et ce que mesure un point ; `inside`, dedans, et à combien on
/// en sort ; `beyond`, ressorti de l'autre côté ; rien quand il s'en est éloigné.
#[wasm_bindgen]
pub fn on_matter(listener: js_sys::Function) {
    MATTER.with(|m| *m.borrow_mut() = Some(listener));
}

fn with_state<T>(f: impl FnOnce(&mut State) -> Result<T, JsValue>) -> Result<T, JsValue> {
    STATE.with(|e| f(&mut e.borrow().as_ref().ok_or_else(|| JsValue::from_str("le moteur n'est pas encore démarré"))?.borrow_mut()))
}

/// L'objet affiché, avec la carte graphique et la hauteur de la zone de dessin, en pixels.
fn with_view<T>(f: impl FnOnce(&mut View, &mut Renderer, f32) -> Result<T, JsValue>) -> Result<T, JsValue> {
    with_state(|state| {
        let height = state.canvas.height() as f32;
        f(state.solid.as_mut().ok_or_else(|| JsValue::from_str("pas d'objet plein sur cette page"))?, &mut state.renderer, height)
    })
}

/// Le monde n'est pas affiché sous une mosaïque ou un objet plein ; il lui faut pourtant un point.
fn hidden_point(name: &str) -> crate::universe::PointDecl {
    crate::universe::PointDecl { name: name.into(), seed: 1, light: 0.0, shatter: 1, color: None, palette: Vec::new() }
}

/// Affiche une image comme une mosaïque de points, un point par pixel (voir `mosaique.rs`).
/// `couleurs` contient quatre octets par pixel : rouge, vert, bleu, opacité.
#[wasm_bindgen]
pub async fn start_mosaic(canvas: HtmlCanvasElement, colors: Vec<u8>, width: u32, height: u32, source: Option<String>, already_enlarged: Option<f64>) -> Result<(), JsValue> {
    console_error_panic_hook::set_once();
    let (view_w, view_h) = view_size(&canvas);
    let mosaic = Mosaic::new(width, height, colors, 1, view_w, view_h, remaining_settings(source, already_enlarged)?).ok_or_else(|| JsValue::from_str("image mal décrite : il faut largeur × hauteur × 4 octets"))?;
    launch(canvas, Navigation::new(hidden_point("Mosaic")), Some(mosaic), None).await
}

/// Où est la mosaïque : centre (x, y, en pixels de l'image), pixels d'écran par pixel
/// d'image, opacité des points (0 : on voit l'image, 1 : on voit les points), niveau de
/// morcellement, nombre de points dessinés, lacet, tangage, distance de l'œil en pixels,
/// échelle où l'on voit la page entière.
/// Vide s'il n'y a pas de mosaïque.
#[wasm_bindgen]
pub fn mosaic_camera() -> Vec<f64> {
    STATE.with(|e| {
        e.borrow()
            .as_ref()
            .and_then(|state| {
                let state = state.borrow();
                let (_, view_h) = view_size(&state.canvas);
                state.mosaic.as_ref().map(|m| {
                    vec![m.cx, m.cy, m.scale, m.points_opacity(), f64::from(m.level()), state.nb_points as f64, m.yaw, m.pitch, crate::mosaic::distance(view_h), m.rest_scale]
                })
            })
            .unwrap_or_default()
    })
}


/// Les réglages de vue, une fois décompté le grossissement déjà fait par le zoom ordinaire :
/// `Zoom(max:)` borne le zoom entier, pas seulement la vue points.
fn remaining_settings(source: Option<String>, already_enlarged: Option<f64>) -> Result<crate::view::Settings, JsValue> {
    let mut r = crate::web_page::settings_of(source)?;
    r.zoom_max = (r.zoom_max / already_enlarged.unwrap_or(1.0).max(1.0)).max(1.0);
    Ok(r)
}


fn with_mosaic(f: impl FnOnce(&mut Mosaic)) {
    STATE.with(|e| {
        if let Some(state) = e.borrow().as_ref() {
            if let Some(m) = state.borrow_mut().mosaic.as_mut() {
                f(m);
            }
        }
    });
    let _ = wake();
}

/// Affiche une mosaïque alors que le moteur tourne déjà : la page devient des points.
#[wasm_bindgen]
pub fn place_mosaic(colors: Vec<u8>, width: u32, height: u32, source: Option<String>, already_enlarged: Option<f64>) -> Result<(), JsValue> {
    let settings = remaining_settings(source, already_enlarged)?;
    STATE.with(|e| match e.borrow().as_ref() {
        Some(state) => {
            let mut state = state.borrow_mut();
            let (view_w, view_h) = view_size(&state.canvas);
            let mosaic = Mosaic::new(width, height, colors, 1, view_w, view_h, settings);
            state.mosaic = Some(mosaic.ok_or_else(|| JsValue::from_str("image mal décrite : il faut largeur × hauteur × 4 octets"))?);
            drop(state);
            wake()
        }
        None => Err(JsValue::from_str("le moteur n'est pas encore démarré")),
    })
}

/// Retire la mosaïque : le moteur affiche de nouveau son monde.
#[wasm_bindgen]
pub fn remove_mosaic() {
    STATE.with(|e| {
        if let Some(state) = e.borrow().as_ref() {
            state.borrow_mut().mosaic = None;
        }
    });
    let _ = wake();
}

/// Quel endroit de la page se trouve sous ce point de l'écran : x et y, en pixels de l'image.
/// Vide s'il n'y a pas de mosaïque, ou si l'on vise à côté de la page.
#[wasm_bindgen]
pub fn mosaic_under(x: f64, y: f64) -> Vec<f64> {
    STATE.with(|e| {
        e.borrow()
            .as_ref()
            .and_then(|state| {
                let state = state.borrow();
                let (view_w, view_h) = view_size(&state.canvas);
                let m = state.mosaic.as_ref()?;
                let [ux, uy] = m.on_page(x - view_w / 2.0, y - view_h / 2.0, crate::mosaic::distance(view_h))?;
                Some(vec![m.cx + ux / m.scale, m.cy + uy / m.scale])
            })
            .unwrap_or_default()
    })
}

/// Choisit ce que fait un glissement sur la mosaïque : tourner la page, ou la déplacer.
#[wasm_bindgen]
pub fn mosaic_turn(active: bool) {
    with_mosaic(|m| m.rotate = active);
}

/// Fait tourner la page de la mosaïque (en radians) : on la voit de biais.
#[wasm_bindgen]
pub fn mosaic_pivot(yaw: f64, pitch: f64) {
    with_mosaic(|m| m.pivot(yaw, pitch));
}

/// Remet la page de la mosaïque de face.
#[wasm_bindgen]
pub fn mosaic_front() {
    with_mosaic(Mosaic::front_facing);
}

/// La taille de la zone de dessin, en pixels de la page.
fn view_size(canvas: &HtmlCanvasElement) -> (f64, f64) {
    (f64::from(canvas.client_width()).max(1.0), f64::from(canvas.client_height()).max(1.0))
}

/// Un endroit de l'écran, tel que la caméra le voit : de -1 à 1, x à droite, y en haut ; et la forme de
/// la zone de dessin.
fn seen_at(canvas: &HtmlCanvasElement, x: f32, y: f32) -> ([f32; 2], f32) {
    let zone = canvas.get_bounding_client_rect();
    let (width, height) = (zone.width().max(1.0) as f32, zone.height().max(1.0) as f32);
    ([(x - zone.left() as f32) / width * 2.0 - 1.0, 1.0 - (y - zone.top() as f32) / height * 2.0], width / height)
}

async fn launch(canvas: HtmlCanvasElement, nav: Navigation, mosaic: Option<Mosaic>, solid: Option<Solid>) -> Result<(), JsValue> {
    adjust_size(&canvas, DENSITY_MAX);
    let (mut renderer, canvas) = Renderer::new_one(canvas).await?;
    let solid = solid.map(|Solid { mesh, shapes, tier, level, free, through }| {
        // Le palier de départ dépend de ce que l'appareil sait faire, jamais de son nom (ADR-049, § 5).
        let tier = tier.unwrap_or_else(|| if renderer.backend == "WebGPU" { "normal" } else { "light" }.into());
        let guard = Guard::new(&tier).ok_or_else(|| JsValue::from_str("palier inconnu : high, normal ou light"))?;
        renderer.place_solid(&mesh, &shapes, through.any());
        let (center, radius) = mesh.sphere();
        let mut view = View { camera: crate::solid::Camera { through, ..crate::solid::Camera::around(center, radius) }, surface: surface_of(&mesh, &shapes), turned_over: false, going_home: false, shapes, level: 0, leaving: None, fixed: level, guard, free, next: None, images: None, fine: None, close: false, place: Place::Away, skin: None, room: None, furniture: Vec::new(), pieces: Vec::new(), host: None };
        view.harden();
        view.level = view.wanted(renderer.aspect(), canvas.height() as f32, None);
        Ok::<View, JsValue>(view)
    }).transpose()?;
    let state = Rc::new(RefCell::new(State {
        nav,
        mosaic,
        solid,
        last_view: None,
        still_ones: 0,
        renderer,
        canvas: canvas.clone(),
        pointers: HashMap::new(),
        starts: HashMap::new(),
        last_t: 0.0,
        first_frame_ms: None,
        images: 0,
        worst_ms: 0.0,
        last_report: 0.0,
        last_fps: 0.0,
        nb_points: 0,
    }));
    wire(&canvas, &state)?;
    cycle(state)
}

/// Prépare la visite d'un point, en partant d'un zoom donné : par petits pas, pour franchir
/// les seuils d'entrée exactement comme le ferait un pincement.
fn navigation(decl: crate::universe::PointDecl, zoom_initial: f32) -> Navigation {
    let mut nav = Navigation::new(decl);
    let mut remaining = zoom_initial.max(0.0);
    while remaining > 0.0 {
        let step = remaining.min(0.25);
        nav.zoom_in(step);
        remaining -= step;
    }
    nav.advance_time(10.0);
    nav
}

/// Remplace le monde affiché par celui d'un autre point, sans relancer la carte graphique.
#[wasm_bindgen]
pub fn change_world(source: &str, zoom_initial: f32) -> Result<(), JsValue> {
    let decl = crate::check(source).map_err(|e| JsValue::from_str(&format!("fichier .holo refusé : {e}")))?;
    STATE.with(|e| match e.borrow().as_ref() {
        Some(state) => {
            state.borrow_mut().nav = navigation(decl, zoom_initial);
            wake()
        }
        None => Err(JsValue::from_str("le moteur n'est pas encore démarré")),
    })
}

/// Où poser la page dans le monde, pour la vue personnage : voir `Navigation::surface`.
/// Vide tant que le moteur n'est pas démarré.
#[wasm_bindgen]
pub fn surface() -> Vec<f32> {
    STATE.with(|e| e.borrow().as_ref().map(|state| state.borrow().nav.surface().to_vec()).unwrap_or_default())
}


fn adjust_size(canvas: &HtmlCanvasElement, most: f64) -> bool {
    let density = web_sys::window().map(|w| w.device_pixel_ratio()).unwrap_or(1.0).min(most);
    let width = (f64::from(canvas.client_width()) * density).round().max(1.0) as u32;
    let height = (f64::from(canvas.client_height()) * density).round().max(1.0) as u32;
    if canvas.width() != width || canvas.height() != height {
        canvas.set_width(width);
        canvas.set_height(height);
        return true;
    }
    false
}

fn wire(canvas: &HtmlCanvasElement, state: &Rc<RefCell<State>>) -> Result<(), JsValue> {
    let listen = |name: &str, f: Box<dyn FnMut(PointerEvent)>| -> Result<(), JsValue> {
        let c = Closure::wrap(f);
        canvas.add_event_listener_with_callback(name, c.as_ref().unchecked_ref())?;
        keep(c);
        Ok(())
    };

    let e = state.clone();
    listen(
        "pointerdown",
        Box::new(move |ev: PointerEvent| {
            ev.prevent_default();
            let mut state = e.borrow_mut();
            let pos = (ev.client_x() as f32, ev.client_y() as f32);
            let first = state.pointers.is_empty();
            if let Some(view) = state.solid.as_mut() {
                view.going_home = false;
                if first {
                    view.turned_over = view.camera.upside_down();
                }
            }
            state.pointers.insert(ev.pointer_id(), pos);
            state.starts.insert(ev.pointer_id(), pos);
        }),
    )?;

    let e = state.clone();
    listen(
        "pointermove",
        Box::new(move |ev: PointerEvent| {
            let mut state = e.borrow_mut();
            let id = ev.pointer_id();
            if !state.pointers.contains_key(&id) {
                return;
            }
            let new_one = (ev.client_x() as f32, ev.client_y() as f32);
            let old = state.pointers[&id];
            let height = f64::from(state.canvas.client_height()).max(1.0) as f32;
            if state.solid.as_ref().is_some_and(View::walking) {
                // `web/visitor.js` s'en occupe.
            } else if state.pointers.len() >= 2 {
                // Pincer : le rapport des écartements donne le zoom.
                let other = *state.pointers.iter().find(|(k, _)| **k != id).map(|(_, v)| v).unwrap();
                let d_before = ((old.0 - other.0).powi(2) + (old.1 - other.1).powi(2)).sqrt().max(1.0);
                let d_after = ((new_one.0 - other.0).powi(2) + (new_one.1 - other.1).powi(2)).sqrt().max(1.0);
                let (view_w, view_h) = view_size(&state.canvas);
                let state = &mut *state;
                if let Some(View { camera, surface, .. }) = state.solid.as_mut() {
                    // Ce qui est entre les deux doigts y reste.
                    let (at, aspect) = seen_at(&state.canvas, (new_one.0 + other.0) / 2.0, (new_one.1 + other.1) / 2.0);
                    camera.approach(d_after / d_before, at, aspect, surface);
                } else { match state.mosaic.as_mut() {
                    // Le milieu des deux doigts reste sur le même point de l'image.
                    Some(m) => m.zoom_in(f64::from(d_after / d_before), f64::from(new_one.0 + other.0) / 2.0, f64::from(new_one.1 + other.1) / 2.0, view_w, view_h),
                    None => state.nav.zoom_in((d_after / d_before).log2() * 1.1),
                } }
            } else {
                let state = &mut *state;
                if let Some(View { camera, turned_over, surface, .. }) = state.solid.as_mut() {
                    // L'objet suit le doigt : la hauteur de l'écran lui fait faire un demi-tour.
                    let half_turn = std::f32::consts::PI / height;
                    let across = (new_one.0 - old.0) * half_turn;
                    camera.turn(if *turned_over { across } else { -across }, (new_one.1 - old.1) * half_turn, surface);
                } else { match state.mosaic.as_mut() {
                    // Glisser avec le bouton droit, avec Maj, ou en mode « tourner » : la page
                    // tourne, on la voit de biais. Sinon, glisser la déplace.
                    Some(m) if m.rotate || ev.shift_key() || ev.buttons() & 2 != 0 => {
                        m.pivot(f64::from(new_one.0 - old.0) * 0.005, -f64::from(new_one.1 - old.1) * 0.005)
                    }
                    Some(m) => m.translate(f64::from(new_one.0 - old.0), f64::from(new_one.1 - old.1)),
                    // Glisser : on tourne le monde.
                    None => {
                        let dx = (new_one.0 - old.0) / height;
                        let dy = (new_one.1 - old.1) / height;
                        state.nav.rotate(-dx * 2.4, -dy * 2.4);
                    }
                } }
            }
            state.pointers.insert(id, new_one);
        }),
    )?;

    for name in ["pointerup", "pointercancel", "pointerleave"] {
        let e = state.clone();
        listen(
            name,
            Box::new(move |ev: PointerEvent| {
                let mut state = e.borrow_mut();
                let id = ev.pointer_id();
                let start_value = state.starts.remove(&id);
                let single = state.pointers.len() == 1;
                state.pointers.remove(&id);
                // Un toucher : un seul doigt, relevé à moins de 10 pixels de là où il s'est posé.
                if let Some((x0, y0)) = start_value {
                    let (x, y) = (ev.client_x() as f32, ev.client_y() as f32);
                    if state.mosaic.is_none() && state.solid.is_none() && single && name == "pointerup" && (x - x0).hypot(y - y0) < 10.0 {
                        let width = f64::from(state.canvas.client_width()).max(1.0) as f32;
                        let height = f64::from(state.canvas.client_height()).max(1.0) as f32;
                        let aspect = state.renderer.aspect();
                        let vx = (x / width * 2.0 - 1.0) * aspect;
                        let vy = -(y / height * 2.0 - 1.0);
                        state.nav.aim_screen(vx, vy, aspect);
                    }
                }
            }),
        )?;
    }

    let e = state.clone();
    let wheel = Closure::<dyn FnMut(WheelEvent)>::new(move |ev: WheelEvent| {
        ev.prevent_default();
        let mut state = e.borrow_mut();
        let (view_w, view_h) = view_size(&state.canvas);
        let state = &mut *state;
        if state.solid.as_ref().is_some_and(View::walking) {
            return;
        }
        if let Some(View { camera, surface, going_home, .. }) = state.solid.as_mut() {
            // Un pincement sur un pavé tactile arrive avec Ctrl, par petits pas : on les grossit.
            let step = if ev.ctrl_key() && ev.delta_y().abs() < 50.0 { ev.delta_y() * 6.0 } else { ev.delta_y() };
            let (at, aspect) = seen_at(&state.canvas, ev.client_x() as f32, ev.client_y() as f32);
            *going_home = false;
            camera.approach(2f32.powf(-(step as f32) * 0.0018), at, aspect, surface);
            return;
        }
        match state.mosaic.as_mut() {
            Some(m) => {
                // Un pincement arrive comme une molette avec Ctrl, par petits pas : on les grossit.
                let step = if ev.ctrl_key() && ev.delta_y().abs() < 50.0 { ev.delta_y() * 6.0 } else { ev.delta_y() };
                // Zoom(speed:) règle la molette de la main ; un zoom envoyé par la page (deux
                // doigts, approche d'un point) suit exactement ce qu'elle demande.
                let speed = if ev.is_trusted() { m.speed() } else { 1.0 };
                m.zoom_in(2f64.powf(-step * 0.003 * speed), f64::from(ev.client_x()), f64::from(ev.client_y()), view_w, view_h)
            }
            None => state.nav.zoom_in(-(ev.delta_y() as f32) * 0.0018),
        }
    });
    let options = web_sys::AddEventListenerOptions::new();
    options.set_passive(false);
    canvas.add_event_listener_with_callback_and_add_event_listener_options("wheel", wheel.as_ref().unchecked_ref(), &options)?;
    keep(wheel);

    // Tout geste sur la zone de dessin relance la boucle si elle s'était arrêtée.
    for name in ["pointerdown", "pointermove", "pointerup", "wheel"] {
        let wakeup = Closure::<dyn FnMut(web_sys::MouseEvent)>::new(move |ev: web_sys::MouseEvent| {
            // Une souris qui passe sans bouton enfoncé ne change rien à la vue.
            if name != "pointermove" || ev.buttons() != 0 {
                let _ = wake();
            }
        });
        canvas.add_event_listener_with_callback(name, wakeup.as_ref().unchecked_ref())?;
        keep(wakeup);
    }
    Ok(())
}

/// Garde un écouteur tant que la zone de dessin sert (`stop`).
fn keep<T: ?Sized + 'static>(listener: Closure<T>) {
    LISTENERS.with(|l| l.borrow_mut().push(Box::new(listener)));
}

thread_local! {
    static LISTENERS: RefCell<Vec<Box<dyn std::any::Any>>> = const { RefCell::new(Vec::new()) };
    /// La boucle d'affichage, gardée ici pour pouvoir la relancer après une pause.
    static LOOP: RefCell<Option<Closure<dyn FnMut(f64)>>> = const { RefCell::new(None) };
    /// La page, prévenue quand le garde des paliers change un réglage.
    static SETTINGS: RefCell<Option<js_sys::Function>> = const { RefCell::new(None) };
    /// La page, prévenue quand on entre dans la matière et quand on en sort.
    static MATTER: RefCell<Option<js_sys::Function>> = const { RefCell::new(None) };
    static PAUSED: Cell<bool> = const { Cell::new(false) };
    /// Vrai quand la boucle s'est arrêtée d'elle-même parce que rien ne bougeait.
    static AT_REST: Cell<bool> = const { Cell::new(false) };
    /// Combien d'images ont été dessinées depuis le démarrage : sert à vérifier la sobriété.
    static IMAGES: Cell<u32> = const { Cell::new(0) };
    static STATE: RefCell<Option<Rc<RefCell<State>>>> = const { RefCell::new(None) };
}

/// Met le monde en pause, ou le relance. En pause, plus rien n'est calculé ni dessiné :
/// le processeur, la carte graphique et la batterie se reposent.
#[wasm_bindgen]
pub fn pause(active: bool) -> Result<(), JsValue> {
    let before = PAUSED.with(|p| p.replace(active));
    if before && !active {
        AT_REST.with(|r| r.set(false));
        // À la reprise, on repart du temps présent : pas de saut d'animation.
        STATE.with(|e| {
            if let Some(state) = e.borrow().as_ref() {
                let mut state = state.borrow_mut();
                state.last_t = 0.0;
                state.last_report = 0.0;
                state.images = 0;
            }
        });
        LOOP.with(|b| match b.borrow().as_ref() {
            Some(c) => request_frame(c),
            None => Ok(()),
        })?;
    }
    Ok(())
}

/// Rend ce que le dessin occupe, mémoire et carte graphique : un `Model` sorti de l'écran laisse la
/// place à un autre, et ce moteur peut repartir sur une autre zone de dessin. La page retire d'abord
/// l'ancienne, et attend deux images : la boucle d'avant s'est alors arrêtée.
#[wasm_bindgen]
pub fn stop() {
    SETTINGS.with(|s| s.borrow_mut().take());
    MATTER.with(|m| m.borrow_mut().take());
    LISTENERS.with(|l| l.borrow_mut().clear());
    if let Some(state) = STATE.with(|e| e.borrow_mut().take()) {
        state.borrow().renderer.release();
    }
}

/// Tourne l'objet au clavier : en radians, comme un doigt qui glisse vers la droite et vers le bas.
#[wasm_bindgen]
pub fn turn_solid(right: f32, down: f32) -> Result<(), JsValue> {
    with_view(|view, _, _| {
        view.going_home = false;
        view.camera.turn(if view.camera.upside_down() { right } else { -right }, down, &view.surface);
        Ok(())
    })?;
    wake()
}

/// S'approche de l'objet (`factor` au-dessus de 1), ou s'en éloigne.
#[wasm_bindgen]
pub fn approach_solid(factor: f32) -> Result<(), JsValue> {
    with_view(|view, renderer, _| {
        view.going_home = false;
        view.camera.approach(factor, [0.0; 2], renderer.aspect(), &view.surface);
        Ok(())
    })?;
    wake()
}

/// Revient à l'objet entier, en douceur, sans changer le côté d'où on le regarde ; ou sort de la pièce qu'on
/// visite. `calm` : sans mouvement.
#[wasm_bindgen]
pub fn rest_solid(calm: Option<bool>) -> Result<(), JsValue> {
    with_view(|view, _, _| {
        match view.host.as_mut() {
            Some(host) if host.visitor.sight().is_some() => host.visitor.leave(view.camera, calm.unwrap_or(false)),
            Some(_) => {}
            None => view.going_home = true,
        }
        Ok(())
    })?;
    wake()
}

fn cycle(state: Rc<RefCell<State>>) -> Result<(), JsValue> {
    STATE.with(|e| *e.borrow_mut() = Some(state));
    AT_REST.with(|r| r.set(false));
    let closing = Closure::new(move |t: f64| {
        if PAUSED.with(|p| p.get()) {
            return;
        }
        // Le dessin a pu être rendu (`stop`) depuis l'image d'avant.
        let Some(state) = STATE.with(|e| e.borrow().clone()) else { return };
        match image(&state, t) {
            Err(e) => {
                web_sys::console::error_1(&e);
                return;
            }
            // Rien n'a bougé : la boucle s'arrête, jusqu'au prochain geste. Plus rien n'est
            // calculé ni dessiné, la machine se repose.
            Ok(false) => {
                AT_REST.with(|r| r.set(true));
                return;
            }
            Ok(true) => {}
        }
        let suite = LOOP.with(|b| match b.borrow().as_ref() {
            Some(c) => request_frame(c),
            None => Ok(()),
        });
        if let Err(e) = suite {
            web_sys::console::error_1(&e);
        }
    });
    LOOP.with(|b| *b.borrow_mut() = Some(closing));
    LOOP.with(|b| match b.borrow().as_ref() {
        Some(c) => request_frame(c),
        None => Ok(()),
    })
}

/// Relance la boucle d'affichage si elle s'était arrêtée faute de mouvement.
#[wasm_bindgen]
pub fn wake() -> Result<(), JsValue> {
    if AT_REST.with(|r| r.replace(false)) && !PAUSED.with(|p| p.get()) {
        LOOP.with(|b| match b.borrow().as_ref() {
            Some(c) => request_frame(c),
            None => Ok(()),
        })?;
    }
    Ok(())
}

/// Combien d'images le moteur a dessinées depuis son démarrage.
#[wasm_bindgen]
pub fn frames_drawn() -> u32 {
    IMAGES.with(|i| i.get())
}

fn request_frame(c: &Closure<dyn FnMut(f64)>) -> Result<(), JsValue> {
    web_sys::window().ok_or("pas de fenêtre")?.request_animation_frame(c.as_ref().unchecked_ref())?;
    Ok(())
}

/// Dessine une image. Rend faux quand il n'y a plus rien à redessiner.
fn image(state: &Rc<RefCell<State>>, t: f64) -> Result<bool, JsValue> {
    let mut e = state.borrow_mut();
    let dt = if e.last_t > 0.0 { ((t - e.last_t) / 1000.0).min(0.1) as f32 } else { 0.0 };
    let frame_duration = if e.last_t > 0.0 { t - e.last_t } else { 0.0 };
    if e.last_t == 0.0 && e.first_frame_ms.is_some() {
        // Après un repos, les mesures repartent : il n'est pas une image lente.
        (e.last_report, e.images, e.worst_ms) = (t, 0, 0.0);
    }
    e.last_t = t;

    let density = e.solid.as_ref().map_or(DENSITY_MAX, |view| view.guard.settings().density);
    let resized = adjust_size(&e.canvas, density);
    if resized {
        let (l, h) = (e.canvas.width(), e.canvas.height());
        e.renderer.resize(l, h);
    }
    // Une mosaïque ne bouge que si on la touche : immobile depuis quelques images, on ne la
    // redessine plus. (Un monde, lui, vit : ses points pulsent.)
    // Un objet plein non plus : sa lumière ne bouge pas.
    let (view_w, view_h) = view_size(&e.canvas);
    let (aspect, height) = (e.renderer.aspect(), e.canvas.height() as f32);
    let mut news = [false; 2];
    if let Some(view) = e.solid.as_mut() {
        view.advance(dt, aspect, height);
        news = view.look_closer(aspect, view_h as f32 / 2.0, height / view_h as f32);
    }
    // La lumière d'une scène se calcule en quelques images.
    let unlit = e.renderer.unlit();
    let view = match (&e.solid, &e.mosaic) {
        (Some(View { camera: c, level, leaving, pieces, host, .. }), _) => {
            // Un passage en cours, celui de l'objet ou d'un objet de la pièce, demande une image de plus.
            let passage = leaving.iter().chain(pieces.iter().filter_map(|piece| piece.leaving.as_ref())).map(|(_, progress)| 2.0 - f64::from(*progress)).sum::<f64>() + 1000.0 * unlit as f64;
            let [x, y, z] = c.eye().map(f64::from);
            // Le visiteur bouge parfois sans la caméra : il tourne sur lui-même.
            let [right, front, facing] = host.as_ref().map_or([0.0; 3], |Host { visitor, .. }| [f64::from(visitor.at[0]), f64::from(visitor.at[1]), f64::from(visitor.facing)]);
            Some([f64::from(c.yaw), f64::from(c.pitch), x, y, z, *level as f64, passage, view_w, view_h, right, front, facing])
        }
        (None, Some(m)) => Some([m.cx, m.cy, m.scale, m.yaw, m.pitch, view_w, view_h, 0.0, 0.0, 0.0, 0.0, 0.0]),
        (None, None) => None,
    };
    if frame_duration == 0.0 && e.solid.as_ref().is_some_and(|view| view.host.is_some()) {
        // Il vient de repartir, et n'a pas encore bougé.
        e.still_ones = 0;
    }
    if view.is_some() && view == e.last_view && !resized {
        e.still_ones = e.still_ones.saturating_add(1);
        if e.still_ones > 3 {
            // Le dernier état, tel qu'il reste à l'écran.
            publish(&e, e.last_fps)?;
            e.last_t = 0.0;
            return Ok(false);
        }
    } else {
        e.still_ones = 0;
    }
    e.last_view = view;
    IMAGES.with(|i| i.set(i.get().wrapping_add(1)));
    e.nav.advance_time(dt);
    let sprites = match (&e.solid, &e.mosaic) {
        (Some(_), _) => Vec::new(),
        (None, Some(m)) => m.sprites(view_w, view_h),
        (None, None) => e.nav.sprites(aspect),
    };
    let state = &mut *e;
    let guest = state.solid.as_mut().and_then(|View { host, pieces, surface, camera, .. }| host.as_ref().map(|host| host.pose(pieces, surface, camera.eye()))).unwrap_or_default();
    let look = state.solid.as_ref().map(|view| {
        let size = view.camera.cone(aspect).1 * view_h as f32;
        (&view.camera, Look { level: view.level, leaving: view.leaving, far: detail::far(if view.room.is_some() { f32::MAX } else { size }), half_height: view_h as f32 / 2.0, grain: !view.walking(), inside: view.skin.map(|skin| Inside { skin, apart: view.camera.radius * APART, beads: view.guard.settings().beads }), scene: view.room.map(|_| (view.pieces.clone(), view.guard.settings().shadows, guest)) })
    });
    state.nb_points = state.renderer.draw(&sprites, look.as_ref().map(|(camera, look)| (*camera, look)), (t / 1000.0) as f32)?;
    // Le garde des paliers juge les images qui se suivent, pendant un mouvement.
    let memory = state.renderer.memory() + wasm_memory();
    let changed = state.solid.as_mut().is_some_and(|view| view.free && view.guard.frame(frame_duration as f32, memory));
    if let Some(view) = state.solid.as_mut().filter(|_| changed) {
        view.harden();
    }

    // La première image s'annonce tout de suite : une vue immobile se repose aussitôt après.
    let first = e.first_frame_ms.is_none();
    if first {
        e.first_frame_ms = Some(t);
    }
    e.images += 1;
    e.worst_ms = e.worst_ms.max(frame_duration);
    if first || t - e.last_report >= 500.0 {
        let seconds = ((t - e.last_report) / 1000.0).max(0.001);
        let fps = f64::from(e.images) / seconds;
        e.last_fps = fps;
        publish(&e, fps)?;
        e.images = 0;
        e.worst_ms = 0.0;
        e.last_report = t;
    }
    let [moved, close] = news;
    if changed || moved || close {
        let view = e.solid.as_ref().map(|view| (view.guard.tier(), view.guard.settings(), view.close, view.place));
        publish(&e, e.last_fps)?;
        // La page peut rappeler le moteur aussitôt : il ne doit plus être occupé.
        drop(e);
        let Some((tier, settings, close_now, place)) = view else { return Ok(true) };
        if let Some(listener) = SETTINGS.with(|s| s.borrow().clone()).filter(|_| changed || close) {
            let o = js_sys::Object::new();
            for (key, value) in [("tier", JsValue::from_str(tier)), ("density", settings.density.into()), ("images", settings.images.into()), ("triangles", (settings.triangles as u32).into()), ("close", close_now.into())] {
                js_sys::Reflect::set(&o, &JsValue::from_str(key), &value)?;
            }
            listener.call1(&JsValue::NULL, &o)?;
        }
        if let Some(listener) = MATTER.with(|m| m.borrow().clone()).filter(|_| moved) {
            let (word, metres) = match place {
                Place::Away => (JsValue::UNDEFINED, 0.0),
                Place::Close(metres) => ("close".into(), metres),
                Place::Inside(metres) => ("inside".into(), metres),
                Place::Beyond => ("beyond".into(), 0.0),
            };
            listener.call2(&JsValue::NULL, &word, &f64::from(metres).into())?;
        }
    }
    Ok(true)
}

/// Ce que le moteur occupe dans la mémoire de l'onglet, en octets.
fn wasm_memory() -> u64 {
    let memory: js_sys::WebAssembly::Memory = wasm_bindgen::memory().unchecked_into();
    u64::from(memory.buffer().unchecked_into::<js_sys::ArrayBuffer>().byte_length())
}

/// Écrit les mesures dans `window.__holo`, que la page affiche et copie.
fn publish(e: &State, fps: f64) -> Result<(), JsValue> {
    let o = js_sys::Object::new();
    let place = |key: &str, v: JsValue| js_sys::Reflect::set(&o, &JsValue::from_str(key), &v).map(|_| ());
    place("backend", JsValue::from_str(e.renderer.backend))?;
    // Des noms anglais (ADR-060), ceux que lisent la page (sortir d'un monde en dézoomant) et le
    // rapport des mesures (`web/measures.js`).
    place("fps", JsValue::from_f64((fps * 10.0).round() / 10.0))?;
    place("worst_ms", JsValue::from_f64((e.worst_ms * 10.0).round() / 10.0))?;
    place("depth", JsValue::from_f64(e.nav.depth() as f64))?;
    place("path", JsValue::from_str(&e.nav.path()))?;
    place("seed", JsValue::from_str(&e.nav.current_seed().to_string()))?;
    place("drawn_points", JsValue::from_f64(e.nb_points as f64))?;
    let view = e.solid.as_ref();
    let triangles = |view: &View| view.shapes[view.level].triangles + view.pieces.iter().filter(|piece| piece.seen).map(|piece| piece.shapes[piece.level].triangles).sum::<usize>();
    place("triangles", JsValue::from_f64(view.map_or(0, triangles) as f64))?;
    if let Some(view) = view {
        // Le niveau de détail, et le palier : ce que le moteur a réglé pour cet appareil.
        place("level", JsValue::from_f64(view.level as f64))?;
        place("tier", JsValue::from_str(view.guard.tier()))?;
        place("tier_step", JsValue::from_f64(f64::from(view.guard.step())))?;
        place("tier_changes", JsValue::from_f64(f64::from(view.guard.changes)))?;
        place("density", JsValue::from_f64(view.guard.settings().density))?;
        place("images_side", JsValue::from_f64(view.images.map_or(0.0, |images| f64::from(images.side >> images.skip))))?;
        let millimetres = |metres: f32| JsValue::from_f64(f64::from(metres) * 1000.0);
        place("point_mm", millimetres(if let Place::Close(metres) = view.place { metres } else { 0.0 }))?;
        place("way_out_mm", millimetres(if let Place::Inside(metres) = view.place { metres } else { 0.0 }))?;
        place("beyond", JsValue::from_bool(view.place == Place::Beyond))?;
        place("gap_mm", JsValue::from_f64(f64::from(view.camera.gap) * 1000.0))?;
        if let Some(Host { visitor, worn, .. }) = &view.host {
            // Où il est, de quel côté il regarde et de quel côté est la caméra ; sa vue ; son avatar.
            let numbers = [visitor.at[0], visitor.at[1], visitor.facing, view.camera.yaw].map(|n| JsValue::from_f64(f64::from(n)));
            place("visitor", numbers.iter().collect::<js_sys::Array>().into())?;
            place("sight", visitor.sight().map_or(JsValue::UNDEFINED, |sight| JsValue::from_str(if sight == Sight::Eyes { "eyes" } else { "behind" })))?;
            place("avatar", worn.map_or(JsValue::NULL, |worn| JsValue::from_f64(worn as f64)))?;
        }
        place("memory_mb", JsValue::from_f64(((e.renderer.memory() + wasm_memory()) as f64 / 1048576.0).round()))?;
    }
    place("zoom", JsValue::from_f64((f64::from(e.nav.zoom) * 100.0).round() / 100.0))?;
    place("width", JsValue::from_f64(f64::from(e.canvas.width())))?;
    place("height", JsValue::from_f64(f64::from(e.canvas.height())))?;
    place("first_frame_ms", JsValue::from_f64(e.first_frame_ms.unwrap_or(0.0).round()))?;
    let window = web_sys::window().ok_or("pas de fenêtre")?;
    js_sys::Reflect::set(&window, &JsValue::from_str("__holo"), &o)?;
    Ok(())
}
