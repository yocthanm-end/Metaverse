//! `holo prepare chaise.gltf` (ADR-049, § 2 ; PLAN-3D, étape 4) : lit un modèle glTF 2.0 (`.gltf` ou
//! `.glb`), le vérifie, droits compris, le simplifie en plusieurs niveaux de détail, et rend un
//! `.holo3d`. La forme, les matières (couleur, rugosité, métal) et leurs images : couleur, relief,
//! surface, toutes ramenées au même côté.
//!
//! Le modèle vient souvent d'Internet : rien n'y est cru. Aucun fichier n'est lu hors de son
//! dossier, chaque taille est vérifiée avant de réserver sa place, et ce que l'outil ne sait pas
//! lire est refusé, jamais deviné.

use crate::compress::{ktx2, Kind};
use crate::holo3d::{Frame, Images, Level, Model, Packed, KINDS, MAX_IMAGES, MAX_LEVELS, MAX_MATERIALS, MAX_METRES, MAX_REPEATS, MAX_RIGHTS, MAX_TEXELS, MAX_TRIANGLES, MAX_VERTICES};
use crate::solid::{cross, dot, encoded, linear, multiply, normalize, sub, Mat4, Material, Vec3, NO_IMAGE};
use meshopt::{SimplifyOptions, VertexDataAdapter};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;

/// Le poids le plus grand d'un fichier lu : la chaise fait 1,7 Mo.
const MAX_FILE: u64 = 256 << 20;
const MAX_NODES: usize = 10_000;
/// Les images d'un modèle, toutes ensemble : 268 millions de points, seize images en 4K.
const MAX_PIXELS: u64 = 1 << 28;
const MAX_SOURCE_SIDE: u32 = 16_384;
/// Un niveau de plus n'est gardé que s'il retire au moins un cinquième des triangles.
const WORTH: f32 = 0.8;
/// Sous ce nombre de triangles, simplifier encore ne fait plus rien gagner.
const FEWEST: usize = 100;
/// L'écart le plus grand permis au niveau le plus simple, en part de la taille de l'objet.
const WORST: f32 = 0.02;

/// Le même objet pour un appareil modeste (`web/model.js` compte pareil), et le nom de son fichier.
const LIGHT: &str = "light.holo3d";
const LIGHT_PIXELS: u32 = 512;
const LIGHT_TRIANGLES: usize = 2000;
/// Le même objet vu de près : son fichier n'existe que si le modèle a des images plus fines que celles
/// du fichier principal.
const FINE: &str = "fine.holo3d";
const FINE_PIXELS: u32 = 2048;
/// La photo de l'objet, aux proportions de `Model` dans la page.
const PHOTO: &str = "jpg";
const PHOTO_SIZE: (u32, u32) = (1200, 900);

/// Ce que pèse le côté d'une surface face à sa place, quand on simplifie. Sans lui, la forme reste
/// juste mais des barreaux virent au noir : vu sur la chaise à 1 500 triangles.
const WEIGHT: f32 = 0.5;

/// Les points d'un triangle où l'on regarde ses images : seize, répartis sans toucher les bords.
const SPOTS: [[f32; 3]; 16] = {
    let mut spots = [[0.0; 3]; 16];
    let mut i = 0;
    while i < 16 {
        // Une grille de quatre sur quatre, repliée sur le triangle.
        let (u, v) = (((i % 4) as f32 + 0.5) / 4.0, ((i / 4) as f32 + 0.4) / 4.0);
        let (u, v) = if u + v > 1.0 { (1.0 - u, 1.0 - v) } else { (u, v) };
        spots[i] = [1.0 - u - v, u, v];
        i += 1;
    }
    spots
};

const IDENTITY: Mat4 = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];

/// Les triangles du modèle, posés dans le monde : trois sommets chacun (place, côté, matière, images).
type Corners = Vec<Corner>;

#[derive(Debug, Clone, Copy)]
struct Corner {
    place: Vec3,
    side: Vec3,
    matter: u8,
    /// Où il est sur les images.
    on: [f32; 2],
}

/// Une matière du modèle : ce qu'elle écrit, ses images, et la moyenne de ce que ses surfaces en montrent.
struct Matter {
    base: Material,
    color: Option<Painted>,
    surface: Option<Painted>,
    /// Le relief, et sa force.
    relief: Option<(Painted, f32)>,
    /// Les creux à l'ombre, et leur force.
    hollows: Option<(Painted, f32)>,
    /// La suite de coordonnées qui place ces images.
    coordinates: Option<String>,
    sum: [f64; 5],
    area: f64,
}

/// Une image posée sur une surface, partagée par les matières qui l'emploient.
type Painted = Rc<image::RgbImage>;

/// Un point d'une image. Elle se répète, comme le veut glTF par défaut.
fn point(image: &image::RgbImage, [u, v]: [f32; 2]) -> [u8; 3] {
    let pick = |c: f32, size: u32| ((c.rem_euclid(1.0) * size as f32) as u32).min(size - 1);
    image.get_pixel(pick(u, image.width()), pick(v, image.height())).0
}

impl Matter {
    fn finished(&self) -> Material {
        if self.area <= 0.0 {
            return self.base;
        }
        let [r, g, b, roughness, metal] = self.sum.map(|n| ((n / self.area) as f32).clamp(0.0, 1.0));
        Material { color: [r, g, b], roughness, metal }
    }

    /// La matière en un point de ses images, pour la photo.
    fn spot(&self, on: [f32; 2]) -> crate::photo::Spot {
        let mut material = self.base;
        if let Some(image) = &self.color {
            let seen = linear(point(image, on));
            material.color = [0, 1, 2].map(|c| seen[c] * self.base.color[c]);
        }
        let share = |c: u8| f32::from(c) / 255.0;
        if let Some(image) = &self.surface {
            let [_, roughness, metal] = point(image, on).map(share);
            (material.roughness, material.metal) = (roughness * self.base.roughness, metal * self.base.metal);
        }
        let relief = self.relief.as_ref().map_or([0.0; 2], |(image, force)| {
            let [right, up, _] = point(image, on).map(|c| ((f32::from(c) / 127.5 - 1.0) * force).clamp(-1.0, 1.0));
            [right, up]
        });
        let open = self.hollows.as_ref().map_or(1.0, |(image, force)| 1.0 + force * (share(point(image, on)[0]) - 1.0));
        crate::photo::Spot { material, relief, open }
    }
}

/// Le modèle préparé, et ce qu'il faut dire à l'auteur (ce qui n'a pas été gardé).
/// `pixels` : le côté des images, au plus.
pub fn prepare(file: &Path, rights: Option<&str>, pixels: u32) -> Result<(Model, Vec<String>), String> {
    let raw = Raw::read(file, rights)?;
    Ok((raw.packed(pixels)?, raw.notes))
}

/// Le modèle, lu et vérifié : ses triangles, ses matières, ses droits, et ce qu'il faut en dire.
struct Raw {
    corners: Corners,
    matters: Vec<Matter>,
    rights: String,
    notes: Vec<String>,
}

impl Raw {
    fn read(file: &Path, rights: Option<&str>) -> Result<Raw, String> {
        let source = Source::open(file)?;
        let rights = rights.or_else(|| source.json["asset"]["copyright"].as_str()).map(str::trim).filter(|r| !r.is_empty());
        let rights = rights.ok_or("ce modèle ne dit pas ses droits : ajoute --rights \"Auteur, source, licence\"")?;
        if rights.len() > MAX_RIGHTS {
            return Err(format!("les droits : {MAX_RIGHTS} octets au plus"));
        }
        let (corners, matters, notes) = source.triangles()?;
        Ok(Raw { corners, matters, rights: rights.into(), notes })
    }

    fn packed(&self, pixels: u32) -> Result<Model, String> {
        let (mut model, corner, size, places) = build(&self.corners, self.matters.iter().map(Matter::finished).collect(), &self.rights)?;
        if let Some((side, files, worn)) = pictures(&self.matters, pixels)? {
            model.images = Some(Images { side, files, corner, size, worn, places });
        }
        Ok(model)
    }

    /// Sa photo (ADR-123) : l'objet tel que le moteur le montre d'abord.
    fn photo(&self, width: u32, height: u32) -> image::RgbImage {
        let triangles: Vec<_> = self.corners.chunks_exact(3).map(|t| ([0, 1, 2].map(|i| crate::photo::Corner { place: t[i].place, side: t[i].side, on: t[i].on }), t[0].matter)).collect();
        crate::photo::photograph(&triangles, |matter, on| self.matters[usize::from(matter)].spot(on), width, height)
    }
}

/// Le côté, les images de chaque sorte, et celles de chaque matière.
type Pictures = (u32, [Vec<Vec<u8>>; KINDS], Vec<[u8; KINDS]>);

/// Le côté qu'auront les images : une puissance de deux, que les cartes graphiques divisent sans reste ;
/// jamais agrandies. Rien quand le modèle n'en a pas.
fn side(matters: &[Matter], pixels: u32) -> Option<u32> {
    let sources = |m: &Matter| [m.color.clone(), m.surface.clone(), m.relief.as_ref().map(|r| r.0.clone()), m.hollows.as_ref().map(|h| h.0.clone())];
    let largest = matters.iter().flat_map(sources).flatten().map(|image| image.width().max(image.height())).max()?;
    Some(1 << largest.min(pixels).max(4).ilog2())
}

/// Les images de toutes les matières, prêtes : les nombres écrits à côté (une teinte, une force) sont
/// déjà dedans, et ce que la carte graphique lit ensemble est réuni. Deux matières se les partagent.
fn pictures(matters: &[Matter], pixels: u32) -> Result<Option<Pictures>, String> {
    let Some(side) = side(matters, pixels) else { return Ok(None) };
    let whole = |share: f32| (share * 255.0).round() as u8;
    type Key = [(usize, u32); 5];
    let from = |image: Option<&Painted>, by: f32| (image.map_or(0, |image| Rc::as_ptr(image) as usize), by.to_bits());
    let (mut wanted, mut worn): ([Vec<(Key, &Matter)>; KINDS], _) = (Default::default(), Vec::new());
    for matter in matters {
        let base = matter.base;
        let hollows = matter.hollows.as_ref();
        let nothing = (0, 0);
        let keys: [Option<Key>; KINDS] = [
            matter.color.as_ref().map(|image| [from(Some(image), 1.0), from(None, base.color[0]), from(None, base.color[1]), from(None, base.color[2]), nothing]),
            matter.relief.as_ref().map(|(image, force)| [from(Some(image), *force), nothing, nothing, nothing, nothing]),
            (matter.surface.is_some() || hollows.is_some()).then(|| [from(matter.surface.as_ref(), base.roughness), from(None, base.metal), from(hollows.map(|h| &h.0), hollows.map_or(1.0, |h| h.1)), nothing, nothing]),
        ];
        let mut mine = [NO_IMAGE; KINDS];
        for (kind, key) in keys.into_iter().enumerate() {
            let Some(key) = key else { continue };
            let known = wanted[kind].iter().position(|(other, _)| *other == key);
            mine[kind] = known.unwrap_or_else(|| {
                wanted[kind].push((key, matter));
                wanted[kind].len() - 1
            }) as u8;
        }
        worn.push(mine);
    }
    let count: usize = wanted.iter().map(Vec::len).sum();
    if count > MAX_IMAGES || count as u64 * u64::from(side) * u64::from(side) > MAX_TEXELS {
        return Err(format!("{count} images de {side} points de côté, c'est trop : essaie --pixels {}", side / 2));
    }
    let resized = |image: &Painted| if image.dimensions() == (side, side) { image.as_ref().clone() } else { image::imageops::resize(image.as_ref(), side, side, image::imageops::FilterType::Triangle) };
    let points = side as usize * side as usize;
    let one = |kind: usize, matter: &Matter| -> Result<Vec<u8>, String> {
        let base = matter.base;
        match (kind, &matter.color, &matter.relief) {
            (0, Some(image), _) => {
                let mut image = resized(image).into_raw();
                if base.color != [1.0; 3] {
                    for point in image.chunks_exact_mut(3) {
                        let seen = linear([point[0], point[1], point[2]]);
                        point.copy_from_slice(&encoded([0, 1, 2].map(|c| seen[c] * base.color[c])).map(whole));
                    }
                }
                ktx2(&image, side, Kind::Color)
            }
            (1, _, Some((image, force))) => {
                let slope = |c: u8| (((f32::from(c) / 127.5 - 1.0) * force).clamp(-1.0, 1.0) * 127.5 + 127.5).round() as u8;
                let image: Vec<u8> = resized(image).into_raw().chunks_exact(3).flat_map(|p| [slope(p[0]), slope(p[0]), slope(p[0]), slope(p[1])]).collect();
                ktx2(&image, side, Kind::Relief)
            }
            _ => {
                let surface = matter.surface.as_ref().map(resized);
                let hollows = matter.hollows.as_ref().map(|(image, force)| (resized(image), *force));
                let share = |image: Option<&image::RgbImage>, i: usize, c: usize| image.map_or(1.0, |image| f32::from(image.as_raw()[i * 3 + c]) / 255.0);
                let image: Vec<u8> = (0..points)
                    .flat_map(|i| {
                        let open = hollows.as_ref().map_or(1.0, |(image, force)| 1.0 + force * (share(Some(image), i, 0) - 1.0));
                        [open, base.roughness * share(surface.as_ref(), i, 1), base.metal * share(surface.as_ref(), i, 2)].map(whole)
                    })
                    .collect();
                ktx2(&image, side, Kind::Surface)
            }
        }
    };
    let mut files: [Vec<Vec<u8>>; KINDS] = Default::default();
    for (kind, wanted) in wanted.iter().enumerate() {
        for (_, matter) in wanted {
            files[kind].push(one(kind, matter)?);
        }
    }
    Ok(Some((side, files, worn)))
}

/// La commande : `holo prepare modele.gltf [sortie.holo3d] [--rights "…"] [--pixels 1024] [--triangles 2000]`.
/// Rend ce qu'elle a fait. `--triangles` : ne garder que les niveaux qui en ont au plus autant.
pub fn command(arguments: &[String]) -> Result<String, String> {
    const USAGE: &str = "usage : holo prepare modele.gltf [sortie.holo3d] [--rights \"Auteur, source, licence\"] [--pixels 1024] [--triangles 2000]";
    let (mut files, mut rights, mut pixels, mut triangles) = (Vec::new(), None, 1024, usize::MAX);
    let mut rest = arguments.iter();
    while let Some(argument) = rest.next() {
        match argument.as_str() {
            "--rights" => rights = Some(rest.next().ok_or(USAGE)?.as_str()),
            "--pixels" => pixels = rest.next().and_then(|n| n.parse().ok()).filter(|n| (4..=crate::holo3d::MAX_IMAGE_SIDE).contains(n)).ok_or(USAGE)?,
            "--triangles" => triangles = rest.next().and_then(|n| n.parse().ok()).filter(|n| *n > 0).ok_or(USAGE)?,
            option if option.starts_with('-') => return Err(USAGE.into()),
            file => files.push(Path::new(file)),
        }
    }
    let (file, output) = match files[..] {
        [file] => (file, file.with_extension("holo3d")),
        [file, output] => (file, output.to_path_buf()),
        _ => return Err(USAGE.into()),
    };
    if output.extension().is_none_or(|e| e != "holo3d") {
        return Err(format!("{} : le fichier écrit finit par .holo3d", output.display()));
    }
    let raw = Raw::read(file, rights)?;
    let written = |output: &Path, bytes: &[u8]| std::fs::write(output, bytes).map_err(|e| format!("{} : impossible d'écrire ({e})", output.display()));
    let save = |model: &Model, output: &Path| {
        let bytes = model.write();
        // Ce qui est écrit se relit, par la lecture du moteur : jamais un fichier qu'il refuserait.
        if Model::read(&bytes)? != *model {
            return Err("le fichier préparé ne se relit pas à l'identique : défaut de l'outil".to_string());
        }
        written(output, &bytes)?;
        Ok(bytes.len())
    };
    let mut model = raw.packed(pixels)?.lighter(triangles);
    // Un objet aux trop nombreuses images garde celles de son fichier principal.
    let finer = side(&raw.matters, FINE_PIXELS).filter(|side| model.images.as_ref().is_some_and(|images| images.side < *side && images.files.iter().map(Vec::len).sum::<usize>() as u64 * u64::from(*side).pow(2) <= MAX_TEXELS));
    model.fine = finer;
    let mut said = vec![format!("{} : {}, droits : {}", output.display(), weight(save(&model, &output)?), model.rights)];
    for (i, level) in model.levels.iter().enumerate() {
        said.push(format!("  niveau {i} : {} triangles, {} sommets, écart {:.2} mm", level.indices.len() / 3, level.vertices, level.error * 1000.0));
    }
    for (i, m) in model.materials.iter().enumerate() {
        let [r, g, b] = encoded(m.color).map(|c| (c * 255.0).round() as u8);
        said.push(format!("  matière {i} : #{r:02X}{g:02X}{b:02X}, rugosité {:.2}, métal {:.2}", m.roughness, m.metal));
    }
    if let Some(images) = &model.images {
        let weigh = |kind: usize| weight(images.files[kind].iter().map(Vec::len).sum());
        said.push(format!("  images de {} points de côté : couleur {}, relief {}, surface {}", images.side, weigh(0), weigh(1), weigh(2)));
    }
    // Ce que `Model` cherche à côté du fichier (ADR-123) : le même objet pour un appareil modeste, et sa photo.
    let light = output.with_extension(LIGHT);
    let bytes = save(&raw.packed(pixels.min(LIGHT_PIXELS))?.lighter(triangles.min(LIGHT_TRIANGLES)), &light)?;
    said.push(format!("{} : {}, pour un appareil modeste", light.display(), weight(bytes)));
    if let Some(side) = finer {
        let fine = output.with_extension(FINE);
        let bytes = save(&raw.packed(side)?.lighter(triangles), &fine)?;
        said.push(format!("{} : {}, des images de {side} points de côté, téléchargé seulement de près", fine.display(), weight(bytes)));
    }
    let photo = output.with_extension(PHOTO);
    let mut jpeg = Vec::new();
    raw.photo(PHOTO_SIZE.0, PHOTO_SIZE.1).write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 85)).map_err(|e| e.to_string())?;
    written(&photo, &jpeg)?;
    said.push(format!("{} : {}, la photo qui le remplace sans 3D", photo.display(), weight(jpeg.len())));
    said.extend(raw.notes.into_iter().map(|note| format!("  à savoir : {note}")));
    Ok(said.join("\n"))
}

fn weight(bytes: usize) -> String {
    if bytes < 1024 { format!("{bytes} octets") } else { format!("{:.1} Ko", bytes as f64 / 1024.0).replace('.', ",") }
}

/// Un modèle ouvert : sa description, et ses octets, chargés et vérifiés.
struct Source {
    json: Value,
    buffers: Vec<Vec<u8>>,
    folder: PathBuf,
}

impl Source {
    fn open(file: &Path) -> Result<Source, String> {
        let bytes = read_bounded(file)?;
        let (json, mut binary) = if bytes.starts_with(b"glTF") { split_glb(&bytes)? } else { (&bytes[..], None) };
        let json: Value = serde_json::from_slice(json).map_err(|e| format!("{} : ce n'est pas du glTF ({e})", file.display()))?;
        let version = json["asset"]["version"].as_str().unwrap_or("aucune");
        if !version.starts_with("2.") {
            return Err(format!("glTF version {version} : il faut la version 2"));
        }
        // Une extension obligatoire change la lecture. Celles de matière et de texture ne touchent pas la forme.
        for name in list(&json, "extensionsRequired").iter().filter_map(Value::as_str) {
            if !name.starts_with("KHR_materials_") && !name.starts_with("KHR_texture_") {
                return Err(format!("ce modèle demande l'extension « {name} », que l'outil ne lit pas : l'exporter sans compression"));
            }
        }
        let folder = file.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
        let mut buffers = Vec::new();
        let mut total = 0;
        for (i, buffer) in list(&json, "buffers").iter().enumerate() {
            let content = match buffer["uri"].as_str() {
                Some(uri) => fetch(uri, folder)?,
                None if i == 0 => binary.take().ok_or("le premier bloc de données manque")?.to_vec(),
                None => return Err(format!("le bloc de données {i} n'a pas d'adresse")),
            };
            if size(buffer, "byteLength")? > content.len() {
                return Err(format!("le bloc de données {i} est plus court qu'annoncé"));
            }
            total += content.len() as u64;
            if total > MAX_FILE {
                return Err("ce modèle est trop lourd".into());
            }
            buffers.push(content);
        }
        Ok(Source { json, buffers, folder: folder.to_path_buf() })
    }

    /// Un élément d'un tableau du modèle, par son numéro.
    fn element(&self, table: &str, number: usize) -> Result<&Value, String> {
        list(&self.json, table).get(number).ok_or_else(|| format!("{table} {number} n'existe pas"))
    }

    /// Tous les triangles de la scène, chaque objet posé à sa place.
    fn triangles(&self) -> Result<(Corners, Vec<Matter>, Vec<String>), String> {
        let mut notes = Vec::new();
        if !list(&self.json, "animations").is_empty() {
            notes.push("les animations ne sont pas gardées".to_string());
        }
        let scene = self.element("scenes", optional(&self.json, "scene")?.unwrap_or(0))?;
        let mut waiting: Vec<(usize, Mat4)> = numbers(scene, "nodes")?.into_iter().map(|n| (n, IDENTITY)).collect();
        let mut seen = vec![false; list(&self.json, "nodes").len()];
        if seen.len() > MAX_NODES {
            return Err(format!("{} nœuds : {MAX_NODES} au plus", seen.len()));
        }
        let mut corners = Corners::new();
        // Les matières employées, par leur numéro dans le modèle (`None` : une surface qui n'en nomme pas).
        let (mut matters, mut numbered, mut images) = (Vec::new(), HashMap::new(), HashMap::new());
        while let Some((number, parent)) = waiting.pop() {
            let node = self.element("nodes", number)?;
            // Un nœud n'a qu'un parent : sinon, une boucle tournerait sans fin.
            if std::mem::replace(&mut seen[number], true) {
                return Err(format!("le nœud {number} est posé deux fois"));
            }
            if !node["skin"].is_null() {
                return Err("ce modèle a un squelette : l'outil ne prépare que des objets fixes".into());
            }
            let place = multiply(&parent, &local(node)?);
            waiting.extend(numbers(node, "children")?.into_iter().map(|child| (child, place)));
            let Some(mesh) = optional(node, "mesh")? else { continue };
            for primitive in list(self.element("meshes", mesh)?, "primitives") {
                if !list(primitive, "targets").is_empty() && notes.iter().all(|n| !n.contains("déformations")) {
                    notes.push("les déformations ne sont pas gardées : la forme de repos seule".to_string());
                }
                let wanted = optional(primitive, "material")?;
                let slot = match numbered.get(&wanted) {
                    Some(slot) => *slot,
                    None => {
                        if matters.len() == MAX_MATERIALS {
                            return Err(format!("ce modèle a plus de {MAX_MATERIALS} matières"));
                        }
                        let described = wanted.map_or(Ok(&Value::Null), |number| self.element("materials", number))?;
                        if described["alphaMode"].as_str().is_some_and(|mode| mode != "OPAQUE") && notes.iter().all(|n| !n.contains("transparence")) {
                            notes.push("la transparence n'est pas gardée".to_string());
                        }
                        matters.push(self.matter(described, &mut images)?);
                        numbered.insert(wanted, matters.len() as u8 - 1);
                        matters.len() as u8 - 1
                    }
                };
                self.surface(primitive, &place, &mut corners, slot, &mut matters[usize::from(slot)])?;
            }
        }
        Ok((corners, matters, notes))
    }

    /// Une matière, avec ses images ouvertes. Les valeurs absentes sont celles de glTF : blanc, mat, métal.
    fn matter(&self, described: &Value, images: &mut HashMap<usize, Rc<image::RgbImage>>) -> Result<Matter, String> {
        let written = &described["pbrMetallicRoughness"];
        let share = |value: &Value| match value {
            Value::Null => Ok(1.0),
            value => value.as_f64().map(|n| n as f32).filter(|n| (0.0..=1.0).contains(n)).ok_or("une matière a un nombre hors de 0 à 1"),
        };
        let color = &written["baseColorFactor"];
        let base = Material {
            color: [share(&color[0])?, share(&color[1])?, share(&color[2])?],
            roughness: share(&written["roughnessFactor"])?,
            metal: share(&written["metallicFactor"])?,
        };
        let mut coordinates: Option<String> = None;
        let mut painted = |about: &Value| -> Result<Option<Painted>, String> {
            let Some(texture) = optional(about, "index")? else { return Ok(None) };
            if !about["extensions"]["KHR_texture_transform"].is_null() {
                return Err("une image est déplacée ou agrandie par le modèle (KHR_texture_transform) : l'appliquer avant de l'exporter".into());
            }
            let mine = format!("TEXCOORD_{}", optional(about, "texCoord")?.unwrap_or(0));
            if coordinates.get_or_insert_with(|| mine.clone()) != &mine {
                return Err("une matière place ses images de deux façons : l'outil n'en lit qu'une".into());
            }
            let number = optional(self.element("textures", texture)?, "source")?.ok_or("une image du modèle est dans un format que l'outil ne lit pas : JPEG ou PNG")?;
            let image = match images.get(&number) {
                Some(image) => Rc::clone(image),
                None => {
                    let left = MAX_PIXELS - images.values().map(|i| u64::from(i.width()) * u64::from(i.height())).sum::<u64>();
                    let image = Rc::new(self.image(number, left)?);
                    images.insert(number, Rc::clone(&image));
                    image
                }
            };
            Ok(Some(image))
        };
        let (relief, hollows) = (&described["normalTexture"], &described["occlusionTexture"]);
        let force = |value: &Value| if value.is_null() { Ok(1.0) } else { value.as_f64().map(|n| n as f32).filter(|n| n.abs() <= 10.0).ok_or("le relief d'une matière n'a pas de sens") };
        let (color, surface) = (painted(&written["baseColorTexture"])?, painted(&written["metallicRoughnessTexture"])?);
        let relief = painted(relief)?.map(|image| force(&relief["scale"]).map(|by| (image, by))).transpose()?;
        let hollows = painted(hollows)?.map(|image| share(&hollows["strength"]).map(|by| (image, by))).transpose()?;
        Ok(Matter { base, color, surface, relief, hollows, coordinates, sum: [0.0; 5], area: 0.0 })
    }

    /// Une image du modèle, à côté de lui ou dans ses données. Sa taille est lue avant ses points.
    fn image(&self, number: usize, left: u64) -> Result<image::RgbImage, String> {
        let described = self.element("images", number)?;
        let bytes = match described["uri"].as_str() {
            Some(uri) => fetch(uri, &self.folder)?,
            None => self.view(size(described, "bufferView")?)?.ok_or("une image sort de ses données")?.to_vec(),
        };
        let unreadable = |e: &dyn std::fmt::Display| format!("l'image {number} du modèle est illisible : JPEG ou PNG seulement ({e})");
        let open = || image::ImageReader::new(std::io::Cursor::new(&bytes)).with_guessed_format().map_err(|e| unreadable(&e));
        let (width, height) = open()?.into_dimensions().map_err(|e| unreadable(&e))?;
        if width == 0 || height == 0 || width > MAX_SOURCE_SIDE || height > MAX_SOURCE_SIDE || u64::from(width) * u64::from(height) > left {
            return Err(format!("l'image {number} du modèle est trop grande ({width} × {height})"));
        }
        Ok(open()?.decode().map_err(|e| unreadable(&e))?.into_rgb8())
    }

    /// Un morceau des données ; `None` s'il en sort.
    fn view(&self, number: usize) -> Result<Option<&[u8]>, String> {
        let view = self.element("bufferViews", number)?;
        let start = optional(view, "byteOffset")?.unwrap_or(0);
        let end = start.checked_add(size(view, "byteLength")?);
        Ok(self.buffers.get(size(view, "buffer")?).zip(end).and_then(|(buffer, end)| buffer.get(start..end)))
    }

    /// Une surface du modèle, ajoutée aux triangles.
    fn surface(&self, primitive: &Value, place: &Mat4, corners: &mut Corners, slot: u8, matter: &mut Matter) -> Result<(), String> {
        if optional(primitive, "mode")?.unwrap_or(4) != 4 {
            return Err("ce modèle a des points, des lignes ou des bandes : l'outil ne lit que des triangles séparés".into());
        }
        let attributes = &primitive["attributes"];
        let positions = self.accessor(optional(attributes, "POSITION")?.ok_or("une surface sans sommets")?, "VEC3")?;
        let normals = optional(attributes, "NORMAL")?.map(|n| self.accessor(n, "VEC3")).transpose()?;
        if normals.as_ref().is_some_and(|n| n.count != positions.count) {
            return Err("une surface n'a pas autant de côtés que de sommets".into());
        }
        let on = match &matter.coordinates {
            Some(name) => Some(self.accessor(optional(attributes, name)?.ok_or("une surface a une image, et rien ne dit où la poser")?, "VEC2")?),
            None => None,
        };
        if on.as_ref().is_some_and(|on| on.count != positions.count) {
            return Err("une surface n'a pas autant de coordonnées que de sommets".into());
        }
        let order = optional(primitive, "indices")?.map(|i| self.accessor(i, "SCALAR")).transpose()?;
        let count = order.as_ref().map_or(positions.count, |o| o.count);
        if !count.is_multiple_of(3) {
            return Err(format!("{count} sommets ne font pas des triangles entiers"));
        }
        // Compté avant de réserver : un petit fichier peut poser mille fois la même surface.
        if corners.len() + count > MAX_TRIANGLES * 3 {
            return Err(format!("ce modèle dépasse {MAX_TRIANGLES} triangles : le simplifier d'abord (Blender, « Decimate »)"));
        }
        let [x, y, z] = [0, 1, 2].map(|c| [place[c][0], place[c][1], place[c][2]]);
        let mirrored = dot(cross(x, y), z) < 0.0;
        let turn = if mirrored { -1.0 } else { 1.0 };
        // Une normale ne suit pas la matrice, mais ses cofacteurs : sinon un objet étiré s'éclaire faux.
        let (nx, ny, nz) = (cross(y, z), cross(z, x), cross(x, y));
        let mix = |a: Vec3, b: Vec3, c: Vec3, v: Vec3| [0, 1, 2].map(|i| a[i] * v[0] + b[i] * v[1] + c[i] * v[2]);
        for triangle in 0..count / 3 {
            let mut three = [([0.0; 3], None, [0.0; 2]); 3];
            for (corner, slot) in three.iter_mut().enumerate() {
                let at = triangle * 3 + corner;
                let vertex = match &order {
                    Some(order) => order.whole(at)?,
                    None => at,
                };
                if vertex >= positions.count {
                    return Err(format!("une surface nomme le sommet {vertex}, et en a {}", positions.count));
                }
                let p = mix(x, y, z, positions.vector(vertex)?);
                let p = [0, 1, 2].map(|i| p[i] + place[3][i]);
                if !p.iter().all(|c| c.abs() <= MAX_METRES) {
                    return Err(format!("un sommet est à plus de {MAX_METRES} m de l'origine, ou n'a pas de place"));
                }
                let normal = normals.as_ref().map(|n| n.vector(vertex)).transpose()?;
                let on = on.as_ref().map(|on| on.pair(vertex)).transpose()?.unwrap_or_default();
                if on.iter().any(|c| c.abs() > MAX_REPEATS) {
                    return Err(format!("une image se répète plus de {MAX_REPEATS} fois"));
                }
                *slot = (p, normal.map(|n| mix(nx, ny, nz, n).map(|c| c * turn)), on);
            }
            // Un miroir retourne les triangles : on les remet à l'endroit.
            if mirrored {
                three.swap(1, 2);
            }
            let flat = cross(sub(three[1].0, three[0].0), sub(three[2].0, three[0].0));
            // Sans côté écrit, ou avec un côté vide, la surface est à facettes (glTF 2.0, § 3.7.2.1).
            corners.extend(three.map(|(place, n, on)| Corner { place, side: normalize(n.filter(|n| n.iter().all(|c| c.is_finite()) && dot(*n, *n) > 1e-12).unwrap_or(flat)), matter: slot, on }));
            // La matière moyenne : quelques points du triangle, chacun compté pour sa part de surface.
            let part = f64::from(dot(flat, flat).sqrt()) / SPOTS.len() as f64;
            for spot in SPOTS {
                let on = [0, 1].map(|axis| three.iter().zip(spot).map(|(corner, share)| corner.2[axis] * share).sum());
                let paint = matter.color.as_ref().map_or([1.0; 3], |image| linear(point(image, on)));
                // glTF range la rugosité dans le vert et le métal dans le bleu, sans les coder en sRGB.
                let [_, rough, metal] = matter.surface.as_ref().map_or([255; 3], |image| point(image, on));
                let Material { color, roughness, metal: metallic } = matter.base;
                let seen = [color[0] * paint[0], color[1] * paint[1], color[2] * paint[2], roughness * f32::from(rough) / 255.0, metallic * f32::from(metal) / 255.0];
                for (sum, value) in matter.sum.iter_mut().zip(seen) {
                    *sum += f64::from(value) * part;
                }
                matter.area += part;
            }
        }
        Ok(())
    }

    /// Une suite de nombres du modèle ; sa place dans les données est vérifiée d'avance, en entier.
    fn accessor(&self, number: usize, shape: &str) -> Result<Numbers<'_>, String> {
        let accessor = self.element("accessors", number)?;
        let wrong = |why: &str| format!("la suite de nombres {number} : {why}");
        if !accessor["sparse"].is_null() {
            return Err(wrong("les suites à trous ne sont pas lues"));
        }
        let kind = size(accessor, "componentType")?;
        let width = match (shape, kind) {
            ("VEC3", 5126) => 12,
            ("VEC2", 5126) => 8,
            ("SCALAR", 5121) => 1,
            ("SCALAR", 5123) => 2,
            ("SCALAR", 5125) => 4,
            _ => return Err(wrong("ce type de nombres n'est pas attendu ici")),
        };
        if accessor["type"].as_str() != Some(shape) {
            return Err(wrong("sa forme n'est pas celle attendue"));
        }
        let view = optional(accessor, "bufferView")?.ok_or_else(|| wrong("pas de données"))?;
        let outside = || wrong("elle sort de ses données");
        let offset = optional(accessor, "byteOffset")?.unwrap_or(0);
        let bytes = self.view(view)?.and_then(|view| view.get(offset..)).ok_or_else(outside)?;
        let stride = optional(self.element("bufferViews", view)?, "byteStride")?.unwrap_or(width);
        let count = size(accessor, "count")?;
        let needed = count.checked_sub(1).and_then(|last| last.checked_mul(stride)?.checked_add(width));
        if stride < width || needed.is_none_or(|needed| needed > bytes.len()) {
            return Err(outside());
        }
        Ok(Numbers { bytes, stride, width, count })
    }
}

struct Numbers<'a> {
    bytes: &'a [u8],
    stride: usize,
    width: usize,
    count: usize,
}

impl Numbers<'_> {
    fn at(&self, i: usize) -> Result<&[u8], String> {
        let start = i * self.stride;
        self.bytes.get(start..start + self.width).ok_or_else(|| "une suite de nombres est trop courte".to_string())
    }
    fn whole(&self, i: usize) -> Result<usize, String> {
        Ok(self.at(i)?.iter().rev().fold(0, |value, byte| value << 8 | usize::from(*byte)))
    }
    fn pair(&self, i: usize) -> Result<[f32; 2], String> {
        let bytes = self.at(i)?;
        Ok([0, 4].map(|k| f32::from_le_bytes([bytes[k], bytes[k + 1], bytes[k + 2], bytes[k + 3]])).map(|c| if c.is_finite() { c } else { 0.0 }))
    }
    fn vector(&self, i: usize) -> Result<Vec3, String> {
        let bytes = self.at(i)?;
        Ok([0, 4, 8].map(|k| f32::from_le_bytes([bytes[k], bytes[k + 1], bytes[k + 2], bytes[k + 3]])))
    }
}

/// La place d'un nœud par rapport à son parent : une matrice, ou déplacer × tourner × agrandir.
fn local(node: &Value) -> Result<Mat4, String> {
    fn read<const N: usize>(node: &Value, key: &str) -> Result<Option<[f32; N]>, String> {
        if node[key].is_null() {
            return Ok(None);
        }
        let values: Vec<f32> = list(node, key).iter().filter_map(|v| v.as_f64().map(|v| v as f32)).filter(|v| v.is_finite()).collect();
        values.try_into().map(Some).map_err(|_| format!("la place d'un nœud est mal écrite (« {key} »)"))
    }
    if let Some(m) = read::<16>(node, "matrix")? {
        return Ok(std::array::from_fn(|column| std::array::from_fn(|row| m[column * 4 + row])));
    }
    let t = read::<3>(node, "translation")?.unwrap_or([0.0; 3]);
    let [x, y, z, w] = read::<4>(node, "rotation")?.unwrap_or([0.0, 0.0, 0.0, 1.0]);
    let s = read::<3>(node, "scale")?.unwrap_or([1.0; 3]);
    let turn = [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y + z * w), 2.0 * (x * z - y * w)],
        [2.0 * (x * y - z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z + x * w)],
        [2.0 * (x * z + y * w), 2.0 * (y * z - x * w), 1.0 - 2.0 * (x * x + y * y)],
    ];
    let column = |c: usize| [turn[c][0] * s[c], turn[c][1] * s[c], turn[c][2] * s[c], 0.0];
    Ok([column(0), column(1), column(2), [t[0], t[1], t[2], 1.0]])
}

/// Les triangles rangés : sommets communs réunis, triangles plats retirés, niveaux de détail.
/// Rend aussi le carré où se trouvent les sommets sur les images, et leur place dedans.
type Built = (Model, [f32; 2], [f32; 2], Vec<[u16; 2]>);

fn build(corners: &Corners, materials: Vec<Material>, rights: &str) -> Result<Built, String> {
    let (mut low, mut high) = ([f32::MAX; 3], [f32::MIN; 3]);
    let (mut left, mut right) = ([f32::MAX; 2], [f32::MIN; 2]);
    for Corner { place, on, .. } in corners {
        for axis in 0..3 {
            low[axis] = low[axis].min(place[axis]);
            high[axis] = high[axis].max(place[axis]);
        }
        for axis in 0..2 {
            left[axis] = left[axis].min(on[axis]);
            right[axis] = right[axis].max(on[axis]);
        }
    }
    let side = sub(high, low).into_iter().fold(0.0, f32::max);
    if corners.is_empty() || side < 1e-6 {
        return Err("ce modèle n'a rien à montrer".into());
    }
    if side > MAX_METRES {
        return Err(format!("ce modèle fait {side} m : {MAX_METRES} m au plus"));
    }
    let frame = Frame { corner: low, side };
    let size = [0, 1].map(|axis| right[axis] - left[axis]);
    let step = |on: [f32; 2]| [0, 1].map(|axis| if size[axis] > 0.0 { ((on[axis] - left[axis]) / size[axis] * 65535.0).round() as u16 } else { 0 });
    let mut known: HashMap<(Packed, u8, [u16; 2]), u32> = HashMap::new();
    let mut vertices: Vec<Packed> = Vec::new();
    let mut matter: Vec<u8> = Vec::new();
    let mut steps: Vec<[u16; 2]> = Vec::new();
    let mut finest = Vec::with_capacity(corners.len());
    for triangle in corners.chunks_exact(3) {
        let packed = [0, 1, 2].map(|i| (frame.pack(triangle[i].place, triangle[i].side), step(triangle[i].on)));
        let same = |a: usize, b: usize| packed[a].0[..3] == packed[b].0[..3];
        if same(0, 1) || same(1, 2) || same(2, 0) {
            continue;
        }
        // Un triangle est d'une seule matière : là où deux se touchent, chacune garde ses sommets.
        let slot = triangle[0].matter;
        finest.extend(packed.map(|(v, on)| *known.entry((v, slot, on)).or_insert_with(|| {
            vertices.push(v);
            steps.push(on);
            matter.push(slot);
            vertices.len() as u32 - 1
        })));
    }
    if finest.is_empty() {
        return Err("ce modèle n'a rien à montrer".into());
    }
    if vertices.len() > MAX_VERTICES {
        return Err(format!("ce modèle a {} sommets différents : {MAX_VERTICES} au plus", vertices.len()));
    }
    let places: Vec<Vec3> = vertices.iter().map(|v| frame.place(v)).collect();
    // Ce qui compte en plus de la forme : le côté de la surface, et sa place sur les images.
    let kept: Vec<[f32; 5]> = vertices
        .iter()
        .zip(&steps)
        .map(|(v, on)| {
            let [x, y, z] = crate::holo3d::direction(v[3], v[4]);
            [x, y, z, f32::from(on[0]) / 65535.0 * size[0], f32::from(on[1]) / 65535.0 * size[1]]
        })
        .collect();
    let unlocked = vec![false; vertices.len()];
    let adapter = VertexDataAdapter::new(bytemuck::cast_slice(&places), 12, 0).map_err(|e| e.to_string())?;
    // Chaque niveau part de l'objet complet : son écart se compte depuis lui, pas depuis le niveau d'avant.
    // C'est l'estimation de meshoptimizer, en mètres ; elle compte aussi les côtés changés.
    let mut shapes = vec![(finest, 0.0f32)];
    while shapes.len() < MAX_LEVELS {
        let (previous, least) = shapes.last().map(|(indices, error)| (indices.len(), *error)).unwrap_or_default();
        let target = previous / 6 * 3;
        if target < FEWEST * 3 {
            break;
        }
        let mut error = 0.0;
        let simpler = meshopt::simplify_with_attributes_and_locks(&shapes[0].0, &adapter, bytemuck::cast_slice(&kept), &[WEIGHT; 5], 20, &unlocked, target, side * WORST, SimplifyOptions::ErrorAbsolute | SimplifyOptions::Prune, Some(&mut error));
        if simpler.is_empty() || simpler.len() as f32 > previous as f32 * WORTH {
            break;
        }
        shapes.push((simpler, error.max(least)));
    }
    for (indices, _) in &mut shapes {
        *indices = meshopt::optimize_vertex_cache(indices, vertices.len());
    }
    // Les sommets du niveau le plus simple d'abord, puis ceux que chaque niveau plus fin ajoute.
    let mut order = vec![u32::MAX; vertices.len()];
    let mut sorted = Vec::with_capacity(vertices.len());
    let mut sorted_matter = Vec::with_capacity(vertices.len());
    let mut sorted_steps = Vec::with_capacity(vertices.len());
    let mut levels = Vec::new();
    for (mut indices, error) in shapes.into_iter().rev() {
        for index in &mut indices {
            let old = *index as usize;
            if order[old] == u32::MAX {
                order[old] = sorted.len() as u32;
                sorted.push(vertices[old]);
                sorted_matter.push(matter[old]);
                sorted_steps.push(steps[old]);
            }
            *index = order[old];
        }
        levels.push(Level { indices, vertices: sorted.len(), error });
    }
    levels.reverse();
    if materials.len() == 1 {
        sorted_matter.clear();
    }
    let model = Model { rights: rights.into(), frame, vertices: sorted, materials, matter: sorted_matter, images: None, fine: None, levels };
    Ok((model, left, size, sorted_steps))
}

fn list<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value[key].as_array().map_or(&[], Vec::as_slice)
}

fn optional(value: &Value, key: &str) -> Result<Option<usize>, String> {
    match &value[key] {
        Value::Null => Ok(None),
        number => number.as_u64().and_then(|n| usize::try_from(n).ok()).map(Some).ok_or_else(|| format!("« {key} » n'est pas un nombre entier")),
    }
}

fn size(value: &Value, key: &str) -> Result<usize, String> {
    optional(value, key)?.ok_or_else(|| format!("« {key} » manque"))
}

fn numbers(value: &Value, key: &str) -> Result<Vec<usize>, String> {
    list(value, key).iter().map(|n| n.as_u64().and_then(|n| usize::try_from(n).ok()).ok_or_else(|| format!("« {key} » : un numéro est mal écrit"))).collect()
}

fn read_bounded(file: &Path) -> Result<Vec<u8>, String> {
    let unreadable = |e: std::io::Error| format!("{} : illisible ({e})", file.display());
    let about = std::fs::metadata(file).map_err(unreadable)?;
    if !about.is_file() {
        return Err(format!("{} : ce n'est pas un fichier", file.display()));
    }
    if about.len() > MAX_FILE {
        return Err(format!("{} : plus de {} Mo", file.display(), MAX_FILE >> 20));
    }
    std::fs::read(file).map_err(unreadable)
}

/// Un `.glb` : un en-tête, la description, puis les données.
fn split_glb(bytes: &[u8]) -> Result<(&[u8], Option<&[u8]>), String> {
    let short = || "fichier .glb coupé".to_string();
    let number = |at: usize| Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?) as usize);
    if number(4) != Some(2) {
        return Err("ce .glb n'est pas à la version 2".into());
    }
    let (mut json, mut binary, mut at) = (None, None, 12);
    while at < bytes.len() {
        let (length, kind) = (number(at).ok_or_else(short)?, bytes.get(at + 4..at + 8).ok_or_else(short)?);
        let content = (at + 8).checked_add(length).and_then(|end| bytes.get(at + 8..end)).ok_or_else(short)?;
        match kind {
            b"JSON" if json.is_none() => json = Some(content),
            b"BIN\0" if binary.is_none() => binary = Some(content),
            _ => {}
        }
        at += 8 + length;
    }
    Ok((json.ok_or_else(short)?, binary))
}

/// Les données nommées par le modèle : écrites dans l'adresse, ou un fichier **du même dossier**.
fn fetch(uri: &str, folder: &Path) -> Result<Vec<u8>, String> {
    if let Some(data) = uri.strip_prefix("data:") {
        let (_, text) = data.split_once(";base64,").ok_or("des données écrites dans le modèle, mais pas en base64")?;
        return base64(text).ok_or_else(|| "des données en base64 mal écrites".to_string());
    }
    let refused = || format!("« {uri} » : le modèle ne peut lire que des fichiers rangés avec lui");
    let name = percent_decoded(uri).ok_or_else(refused)?;
    // « : » et « \ » : une adresse du web, ou un disque de Windows.
    if name.contains([':', '\\', '\0']) || !Path::new(&name).components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir)) {
        return Err(refused());
    }
    let path = folder.join(&name);
    let missing = |e: std::io::Error| format!("{} : illisible ({e})", path.display());
    // Un lien peut mener ailleurs : c'est le vrai chemin qui compte.
    if !path.canonicalize().map_err(missing)?.starts_with(folder.canonicalize().map_err(missing)?) {
        return Err(refused());
    }
    read_bounded(&path)
}

fn percent_decoded(text: &str) -> Option<String> {
    let mut out = Vec::new();
    let mut bytes = text.bytes();
    while let Some(byte) = bytes.next() {
        out.push(if byte == b'%' {
            let digit = |b: Option<u8>| char::from(b?).to_digit(16);
            (digit(bytes.next())? * 16 + digit(bytes.next())?) as u8
        } else {
            byte
        });
    }
    String::from_utf8(out).ok()
}

fn base64(text: &str) -> Option<Vec<u8>> {
    let text = text.trim_end_matches('=');
    let mut out = Vec::with_capacity(text.len() / 4 * 3 + 2);
    let (mut held, mut bits) = (0u32, 0);
    for byte in text.bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        held = held << 6 | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((held >> bits) as u8);
            held &= (1 << bits) - 1;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solid::{cube, sphere, Mesh};
    use serde_json::json;
    use std::path::PathBuf;

    const PLAIN: Material = Material { color: [1.0; 3], roughness: 1.0, metal: 1.0 };

    /// Un dossier à part pour chaque essai, effacé à la fin.
    struct Folder(PathBuf);
    impl Folder {
        fn new(name: &str) -> Folder {
            let path = std::env::temp_dir().join(format!("holo-prepare-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Folder(path)
        }
        fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
            let path = self.0.join(name);
            std::fs::write(&path, bytes).unwrap();
            path
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Une surface en glTF : sa description, et ses données (places, côtés, puis numéros).
    fn gltf(mesh: &Mesh) -> (Value, Vec<u8>) {
        let mut data: Vec<u8> = Vec::new();
        data.extend(mesh.vertices.iter().flat_map(|v| v.position).flat_map(f32::to_le_bytes));
        data.extend(mesh.vertices.iter().flat_map(|v| v.normal).flat_map(f32::to_le_bytes));
        data.extend(mesh.indices.iter().flat_map(|i| i.to_le_bytes()));
        let (vertices, each) = (mesh.vertices.len(), mesh.vertices.len() * 12);
        let description = json!({
            "asset": { "version": "2.0", "copyright": "Essai, CC0" },
            "scene": 0, "scenes": [{ "nodes": [0] }], "nodes": [{ "mesh": 0 }],
            "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0, "NORMAL": 1 }, "indices": 2 }] }],
            "accessors": [
                { "bufferView": 0, "componentType": 5126, "type": "VEC3", "count": vertices },
                { "bufferView": 1, "componentType": 5126, "type": "VEC3", "count": vertices },
                { "bufferView": 2, "componentType": 5125, "type": "SCALAR", "count": mesh.indices.len() }],
            "bufferViews": [
                { "buffer": 0, "byteLength": each }, { "buffer": 0, "byteOffset": each, "byteLength": each },
                { "buffer": 0, "byteOffset": each * 2, "byteLength": mesh.indices.len() * 4 }],
            "buffers": [{ "uri": "objet%201.bin", "byteLength": data.len() }],
        });
        (description, data)
    }

    fn prepared(folder: &Folder, description: &Value, data: &[u8]) -> Result<(Model, Vec<String>), String> {
        folder.file("objet 1.bin", data);
        prepare(&folder.file("objet.gltf", description.to_string().as_bytes()), None, 1024)
    }

    fn outwards(mesh: &Mesh) {
        for t in mesh.indices.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|i| mesh.vertices[t[i] as usize]);
            assert!(dot(cross(sub(b.position, a.position), sub(c.position, a.position)), a.normal) > 0.0, "une face à l'envers : {t:?}");
        }
    }

    #[test]
    fn a_ball_gets_levels_of_detail_with_their_error_in_metres() {
        let folder = Folder::new("ball");
        let (description, data) = gltf(&sphere(0.5, 96, 64, PLAIN));
        let (model, notes) = prepared(&folder, &description, &data).unwrap();
        assert!(notes.is_empty() && model.rights == "Essai, CC0");
        assert_eq!(model.levels[0].indices.len() / 3, 2 * 96 * 63);
        assert!(model.levels.len() >= 4, "{} niveaux", model.levels.len());
        for (i, pair) in model.levels.windows(2).enumerate() {
            assert!(pair[1].indices.len() as f32 <= pair[0].indices.len() as f32 * WORTH && pair[1].vertices < pair[0].vertices && pair[1].error >= pair[0].error, "niveau {}", i + 1);
        }
        for (i, level) in model.levels.iter().enumerate() {
            let mesh = model.mesh(i).unwrap();
            // L'écart mesuré ici, au centre de chaque triangle, contre celui que le fichier annonce.
            let worst = mesh.indices.chunks(3).map(|t| {
                let center = [0, 1, 2].map(|axis| t.iter().map(|v| mesh.vertices[*v as usize].position[axis]).sum::<f32>() / 3.0);
                0.5 - dot(center, center).sqrt()
            }).fold(0.0, f32::max);
            assert!(worst <= level.error * 2.0 + 0.001, "niveau {i} : écart {worst}, annoncé {}", level.error);
            assert!(mesh.vertices.iter().all(|v| (dot(v.position, v.position).sqrt() - 0.5).abs() < 1e-4));
        }
        assert_eq!(Model::read(&model.write()).unwrap(), model);
        // Le même modèle donne le même fichier, octet pour octet.
        assert_eq!(prepared(&folder, &description, &data).unwrap().0.write(), model.write());
    }

    #[test]
    fn nodes_place_turn_stretch_and_mirror_the_object() {
        let folder = Folder::new("nodes");
        let (mut description, data) = gltf(&cube(1.0, PLAIN));
        // Un quart de tour autour de Y, puis un parent qui étire en X, retourne en miroir et déplace.
        let half = std::f32::consts::FRAC_1_SQRT_2;
        description["scenes"][0]["nodes"] = json!([1]);
        description["nodes"] = json!([
            { "mesh": 0, "rotation": [0.0, half, 0.0, half], "scale": [1.0, 1.0, 4.0] },
            { "children": [0], "scale": [-1.0, 2.0, 1.0], "translation": [10.0, 0.0, 0.0] }]);
        let (model, _) = prepared(&folder, &description, &data).unwrap();
        let mesh = model.mesh(0).unwrap();
        assert_eq!((mesh.triangles(), mesh.vertices.len()), (12, 24));
        outwards(&mesh);
        for v in &mesh.vertices {
            let [x, y, z] = v.position;
            assert!(((x - 10.0).abs() - 2.0).abs() < 1e-3 && (y.abs() - 1.0).abs() < 1e-3 && (z.abs() - 0.5).abs() < 1e-3, "{:?}", v.position);
        }
        // Sans côtés écrits, l'objet est à facettes : ceux d'un cube, justement.
        description["meshes"][0]["primitives"][0]["attributes"].as_object_mut().unwrap().remove("NORMAL");
        let flat = prepared(&folder, &description, &data).unwrap().0.mesh(0).unwrap();
        assert_eq!(flat.vertices.len(), 24);
        outwards(&flat);
    }

    #[test]
    fn a_glb_and_embedded_data_give_the_same_object() {
        let folder = Folder::new("glb");
        let (mut description, data) = gltf(&cube(1.0, PLAIN));
        let wanted = prepared(&folder, &description, &data).unwrap().0;
        description["buffers"][0].as_object_mut().unwrap().remove("uri");
        let mut text = description.to_string().into_bytes();
        text.resize(text.len().next_multiple_of(4), b' ');
        let mut glb = b"glTF".to_vec();
        glb.extend(2u32.to_le_bytes());
        glb.extend((28 + text.len() as u32 + data.len() as u32).to_le_bytes());
        for (kind, content) in [(b"JSON", &text), (b"BIN\0", &data)] {
            glb.extend((content.len() as u32).to_le_bytes());
            glb.extend(kind);
            glb.extend(content);
        }
        assert_eq!(prepare(&folder.file("objet.glb", &glb), None, 1024).unwrap().0, wanted);
        for end in [4, 11, 19, 40, glb.len() - 1] {
            assert!(prepare(&folder.file("coupe.glb", &glb[..end]), None, 1024).is_err(), "coupé à {end}");
        }
        const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let written: String = data.chunks(3).flat_map(|c| {
            let held = c.iter().fold(0u32, |v, b| v << 8 | u32::from(*b)) << (8 * (3 - c.len()));
            (0..=c.len()).map(move |i| char::from(LETTERS[(held >> (18 - 6 * i) & 63) as usize]))
        }).collect();
        description["buffers"][0]["uri"] = json!(format!("data:application/octet-stream;base64,{written}"));
        assert_eq!(prepared(&folder, &description, &data).unwrap().0, wanted);
        assert_eq!(base64("SG9sbw==").unwrap(), b"Holo");
        assert!(base64("SG9*").is_none());
    }

    #[test]
    fn a_hostile_model_is_refused_with_its_reason() {
        let folder = Folder::new("hostile");
        // Le modèle est dans un sous-dossier : le secret juste au-dessus existe vraiment.
        folder.file("secret.bin", &[0; 4096]);
        let inside = Folder(folder.0.join("modele"));
        std::fs::create_dir_all(&inside.0).unwrap();
        let folder = &inside;
        let (good, data) = gltf(&cube(1.0, PLAIN));
        let refused = |path: &str, value: Value, why: &str| {
            let mut hostile = good.clone();
            *hostile.pointer_mut(path).unwrap_or_else(|| panic!("{path}")) = value;
            let error = prepared(folder, &hostile, &data).expect_err(path);
            assert!(error.contains(why), "{path} : {error}");
        };
        for uri in ["../secret.bin", "%2e%2e/secret.bin", "/etc/passwd", "C:\\secret.bin", "https://exemple.org/a.bin", "a/../../secret.bin"] {
            refused("/buffers/0/uri", json!(uri), "rangés avec lui");
        }
        refused("/buffers/0/byteLength", json!(1_000_000), "plus court qu'annoncé");
        refused("/accessors/0/count", json!(u64::MAX), "sort de ses données");
        refused("/accessors/0/count", json!(0), "sort de ses données");
        refused("/accessors/0/count", json!(-3), "n'est pas un nombre entier");
        refused("/bufferViews/0/byteLength", json!(u64::MAX), "sort de ses données");
        refused("/accessors/0/count", json!(4), "pas autant de côtés");
        refused("/accessors/2/componentType", json!(5126), "ce type de nombres");
        refused("/accessors/2/count", json!(35), "triangles entiers");
        refused("/nodes/0", json!({ "mesh": 0, "children": [0] }), "posé deux fois");
        refused("/nodes/0", json!({ "mesh": 7 }), "meshes 7 n'existe pas");
        refused("/nodes/0", json!({ "mesh": 0, "skin": 0 }), "squelette");
        refused("/nodes/0", json!({ "mesh": 0, "scale": [1e9, 1, 1] }), "de l'origine");
        refused("/nodes/0", json!({ "mesh": 0, "scale": [0, 0, 0] }), "rien à montrer");
        refused("/nodes/0", json!({ "mesh": 0, "matrix": [1, 2] }), "mal écrite");
        refused("/meshes/0/primitives/0/indices", json!(9), "accessors 9 n'existe pas");
        refused("/asset/version", json!("1.0"), "version 2");
        refused("/asset/copyright", json!(" "), "--rights");
        let mut packed = good.clone();
        packed["extensionsRequired"] = json!(["KHR_draco_mesh_compression"]);
        assert!(prepared(folder, &packed, &data).unwrap_err().contains("KHR_draco"));
        // Une petite surface posée des milliers de fois : comptée avant d'être fabriquée.
        let mut bomb = good.clone();
        bomb["meshes"][0]["primitives"] = Value::Array(vec![good["meshes"][0]["primitives"][0].clone(); 30_000]);
        assert!(prepared(folder, &bomb, &data).unwrap_err().contains("triangles"));
        // Un numéro de sommet et une place abîmés dans les données elles-mêmes.
        let mut wrong = data.clone();
        let last = wrong.len() - 4;
        wrong[last..].copy_from_slice(&9999u32.to_le_bytes());
        assert!(prepared(folder, &good, &wrong).unwrap_err().contains("9999"));
        let mut wrong = data.clone();
        wrong[..4].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(prepared(folder, &good, &wrong).unwrap_err().contains("n'a pas de place"));
        assert!(prepare(&folder.file("a.gltf", "[".repeat(100_000).as_bytes()), None, 1024).unwrap_err().contains("pas du glTF"));
    }

    /// Un cube dont une image dit la couleur : rouge à gauche, bleu à droite ; il n'en montre que la gauche.
    fn painted() -> (Value, Vec<u8>) {
        let (mut description, mut data) = gltf(&cube(1.0, PLAIN));
        let start = data.len();
        data.extend((0..24).flat_map(|i| [0.1 + 0.3 * (i % 2) as f32, 0.5]).flat_map(f32::to_le_bytes));
        description["bufferViews"].as_array_mut().unwrap().push(json!({ "buffer": 0, "byteOffset": start, "byteLength": 24 * 8 }));
        description["accessors"].as_array_mut().unwrap().push(json!({ "bufferView": 3, "componentType": 5126, "type": "VEC2", "count": 24 }));
        description["buffers"][0]["byteLength"] = json!(data.len());
        description["meshes"][0]["primitives"][0]["attributes"]["TEXCOORD_0"] = json!(3);
        description["meshes"][0]["primitives"][0]["material"] = json!(0);
        description["images"] = json!([{ "uri": "couleur.png" }, { "uri": "surface.png" }]);
        description["textures"] = json!([{ "source": 0 }, { "source": 1 }]);
        description["materials"] = json!([{ "pbrMetallicRoughness": { "baseColorTexture": { "index": 0 }, "baseColorFactor": [0.5, 1, 1, 1], "metallicRoughnessTexture": { "index": 1 }, "metallicFactor": 0.5 } }]);
        (description, data)
    }

    fn picture(folder: &Folder, name: &str, left: [u8; 3], right: [u8; 3]) {
        image::RgbImage::from_fn(8, 4, |x, _| image::Rgb(if x < 4 { left } else { right })).save(folder.0.join(name)).unwrap();
    }

    #[test]
    fn a_material_is_what_its_surfaces_show_of_its_images() {
        let folder = Folder::new("matter");
        let (mut description, data) = painted();
        picture(&folder, "couleur.png", [255, 0, 0], [0, 0, 255]);
        picture(&folder, "surface.png", [9, 51, 255], [9, 255, 0]);
        let (model, _) = prepared(&folder, &description, &data).unwrap();
        let [Material { color, roughness, metal }] = model.materials[..] else { panic!("{:?}", model.materials) };
        let near = |a: f32, b: f32| (a - b).abs() < 1e-4;
        assert!(near(color[0], 0.5) && near(color[1], 0.0) && near(color[2], 0.0), "la moitié rouge seule, et son facteur : {color:?}");
        assert!(near(roughness, 0.2) && near(metal, 0.5), "{roughness} {metal}");
        // Ses images : la couleur avec son facteur, la surface avec le sien, pas de relief ; huit points de côté.
        let images = model.images.as_ref().unwrap();
        assert_eq!((images.side, &images.worn), (8, &vec![[0, NO_IMAGE, 0]]));
        assert_eq!([0, 1, 2].map(|kind| images.files[kind].len()), [1, 0, 1]);
        assert!(near(images.corner[0], 0.1) && near(images.size[0], 0.3) && near(images.corner[1], 0.5) && near(images.size[1], 0.0));
        for vertex in model.mesh(0).unwrap().vertices {
            assert!((near(vertex.paint.at[0], 0.1) || near(vertex.paint.at[0], 0.4)) && near(vertex.paint.at[1], 0.5), "{:?}", vertex.paint);
        }
        // Une seconde matière, les mêmes images : elles ne sont pas écrites deux fois ; une autre teinte, si.
        let mut shared = description.clone();
        let mut other = shared["materials"][0].clone();
        other["normalTexture"] = json!({ "index": 0, "scale": 0.5 });
        other["pbrMetallicRoughness"]["baseColorFactor"] = json!([1, 1, 1, 1]);
        shared["materials"].as_array_mut().unwrap().push(other);
        let mut again = shared["meshes"][0]["primitives"][0].clone();
        again["material"] = json!(1);
        shared["meshes"][0]["primitives"].as_array_mut().unwrap().push(again);
        let (both, _) = prepared(&folder, &shared, &data).unwrap();
        let images = both.images.unwrap();
        assert_eq!((&images.worn, [0, 1, 2].map(|kind| images.files[kind].len())), (&vec![[0, NO_IMAGE, 0], [1, 0, 0]], [2, 1, 1]));
        // Une seconde surface, sans matière nommée : celle de glTF par défaut ; chacune garde la sienne.
        let mut second = description["meshes"][0]["primitives"][0].clone();
        second.as_object_mut().unwrap().remove("material");
        description["meshes"].as_array_mut().unwrap().push(json!({ "primitives": [second] }));
        description["nodes"] = json!([{ "mesh": 0 }, { "mesh": 1, "translation": [3, 0, 0] }]);
        description["scenes"][0]["nodes"] = json!([0, 1]);
        let (two, _) = prepared(&folder, &description, &data).unwrap();
        assert_eq!((two.materials.len(), two.matter.len()), (2, two.vertices.len()));
        for vertex in two.mesh(0).unwrap().vertices {
            assert_eq!(vertex.material, if vertex.position[0] > 1.5 { PLAIN } else { model.materials[0] });
        }
        assert_eq!(Model::read(&two.write()).unwrap(), two);
    }

    #[test]
    fn finer_images_go_to_a_file_of_their_own() {
        let folder = Folder::new("fine");
        let (mut description, data) = painted();
        description["asset"]["copyright"] = json!("Moi, CC0");
        picture(&folder, "couleur.png", [255, 0, 0], [0, 0, 255]);
        picture(&folder, "surface.png", [9, 51, 255], [9, 255, 0]);
        folder.file("objet 1.bin", &data);
        let file = folder.file("cube.gltf", description.to_string().as_bytes()).display().to_string();
        let read = |name: &str| Model::read(&std::fs::read(folder.0.join(name)).unwrap()).unwrap();
        // Des images de huit points de côté ; quatre dans le fichier principal.
        let said = command(&[file.clone(), "--pixels".into(), "4".into()]).unwrap();
        assert!(said.contains("cube.fine.holo3d") && said.contains("8 points de côté"), "{said}");
        let (main, fine) = (read("cube.holo3d"), read("cube.fine.holo3d"));
        assert_eq!((main.fine, main.images.unwrap().side), (Some(8), 4));
        assert_eq!((fine.fine, fine.images.unwrap().side, &fine.levels), (None, 8, &main.levels));
        assert_eq!(read("cube.light.holo3d").fine, None);
        // Le fichier principal les a déjà toutes : rien d'autre à annoncer.
        assert!(!command(&[file]).unwrap().contains("cube.fine.holo3d"));
        assert_eq!(read("cube.holo3d").fine, None);
    }

    #[test]
    fn a_hostile_picture_is_refused() {
        let folder = Folder::new("picture");
        let (description, data) = painted();
        picture(&folder, "surface.png", [0; 3], [0; 3]);
        assert!(prepared(&folder, &description, &data).unwrap_err().contains("couleur.png"), "l'image manque");
        folder.file("couleur.png", b"pas une image");
        assert!(prepared(&folder, &description, &data).unwrap_err().contains("illisible"));
        // Un petit fichier qui annonce 60 000 points de côté : refusé sur sa taille, sans la réserver.
        picture(&folder, "couleur.png", [0; 3], [0; 3]);
        let mut huge = std::fs::read(folder.0.join("couleur.png")).unwrap();
        huge[16..24].copy_from_slice(&[0, 0, 0xEA, 0x60, 0, 0, 0xEA, 0x60]);
        folder.file("couleur.png", &huge);
        assert!(prepared(&folder, &description, &data).is_err());
        picture(&folder, "couleur.png", [0; 3], [0; 3]);
        let mut outside = description.clone();
        outside["images"][0]["uri"] = json!("../couleur.png");
        assert!(prepared(&folder, &outside, &data).unwrap_err().contains("rangés avec lui"));
        let mut lost = description.clone();
        lost["meshes"][0]["primitives"][0]["attributes"].as_object_mut().unwrap().remove("TEXCOORD_0");
        assert!(prepared(&folder, &lost, &data).unwrap_err().contains("où la poser"));
        let mut moved = description.clone();
        moved["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"]["extensions"] = json!({ "KHR_texture_transform": { "scale": [2, 2] } });
        assert!(prepared(&folder, &moved, &data).unwrap_err().contains("déplacée ou agrandie"));
        let mut twice = description.clone();
        twice["materials"][0]["pbrMetallicRoughness"]["metallicRoughnessTexture"]["texCoord"] = json!(1);
        assert!(prepared(&folder, &twice, &data).unwrap_err().contains("deux façons"));
        let mut mad = description;
        mad["materials"][0]["pbrMetallicRoughness"]["roughnessFactor"] = json!(7);
        assert!(prepared(&folder, &mad, &data).unwrap_err().contains("hors de 0 à 1"));
    }

    #[test]
    fn the_command_writes_a_file_the_engine_reads() {
        let folder = Folder::new("command");
        let (mut description, data) = gltf(&sphere(0.5, 32, 16, PLAIN));
        description["asset"].as_object_mut().unwrap().remove("copyright");
        description["animations"] = json!([{}]);
        folder.file("objet 1.bin", &data);
        let file = folder.file("boule.gltf", description.to_string().as_bytes()).display().to_string();
        assert!(command(&[file.clone()]).unwrap_err().contains("--rights"), "les droits sont obligatoires");
        assert!(!folder.0.join("boule.holo3d").exists(), "rien n'est écrit sans les droits");
        let said = command(&[file.clone(), "--rights".into(), "Moi, CC0".into()]).unwrap();
        assert!(said.contains("niveau 0 : 960 triangles") && said.contains("Moi, CC0") && said.contains("animations"), "{said}");
        let model = Model::read(&std::fs::read(folder.0.join("boule.holo3d")).unwrap()).unwrap();
        assert_eq!(model.rights, "Moi, CC0");
        // Ce que `Model` cherche à côté : le même objet en léger, et sa photo (ADR-123).
        let light = Model::read(&std::fs::read(folder.0.join("boule.light.holo3d")).unwrap()).unwrap();
        assert!(light.frame == model.frame && light.levels[0].indices.len() <= LIGHT_TRIANGLES * 3);
        let photo = image::open(folder.0.join("boule.jpg")).unwrap();
        assert_eq!((photo.width(), photo.height()), PHOTO_SIZE);
        assert!(model.fine.is_none() && !folder.0.join("boule.fine.holo3d").exists(), "sans images, rien de plus net");
        assert!(command(&[file.clone(), file]).unwrap_err().contains(".holo3d"), "jamais par-dessus le modèle");
        assert!(command(&[]).unwrap_err().contains("usage"));
    }
}
