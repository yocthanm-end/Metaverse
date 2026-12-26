//! `holo prepare chaise.gltf` (ADR-049, § 2 ; PLAN-3D, étape 4) : lit un modèle glTF 2.0 (`.gltf` ou
//! `.glb`), le vérifie, droits compris, le simplifie en plusieurs niveaux de détail, et rend un
//! `.holo3d`. La géométrie seule : la matière et les textures viennent aux étapes 6 et 7.
//!
//! Le modèle vient souvent d'Internet : rien n'y est cru. Aucun fichier n'est lu hors de son
//! dossier, chaque taille est vérifiée avant de réserver sa place, et ce que l'outil ne sait pas
//! lire est refusé, jamais deviné.

use crate::holo3d::{Frame, Level, Model, Packed, MAX_LEVELS, MAX_METRES, MAX_RIGHTS, MAX_TRIANGLES, MAX_VERTICES};
use crate::solid::{cross, dot, multiply, normalize, sub, Mat4, Vec3};
use meshopt::{SimplifyOptions, VertexDataAdapter};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Component, Path};

/// Le poids le plus grand d'un fichier lu : la chaise fait 1,7 Mo.
const MAX_FILE: u64 = 256 << 20;
const MAX_NODES: usize = 10_000;
/// Un niveau de plus n'est gardé que s'il retire au moins un cinquième des triangles.
const WORTH: f32 = 0.8;
/// Sous ce nombre de triangles, simplifier encore ne fait plus rien gagner.
const FEWEST: usize = 100;
/// L'écart le plus grand permis au niveau le plus simple, en part de la taille de l'objet.
const WORST: f32 = 0.02;

/// Ce que pèse le côté d'une surface face à sa place, quand on simplifie. Sans lui, la forme reste
/// juste mais des barreaux virent au noir : vu sur la chaise à 1 500 triangles.
const WEIGHT: f32 = 0.5;

const IDENTITY: Mat4 = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];

/// Les triangles du modèle, posés dans le monde : trois sommets chacun (place, côté).
type Corners = Vec<(Vec3, Vec3)>;

/// Le modèle préparé, et ce qu'il faut dire à l'auteur (ce qui n'a pas été gardé).
pub fn prepare(file: &Path, rights: Option<&str>) -> Result<(Model, Vec<String>), String> {
    let source = Source::open(file)?;
    let rights = rights.or_else(|| source.json["asset"]["copyright"].as_str()).map(str::trim).filter(|r| !r.is_empty());
    let rights = rights.ok_or("ce modèle ne dit pas ses droits : ajoute --rights \"Auteur, source, licence\"")?;
    if rights.len() > MAX_RIGHTS {
        return Err(format!("les droits : {MAX_RIGHTS} octets au plus"));
    }
    let (corners, notes) = source.triangles()?;
    Ok((build(&corners, rights)?, notes))
}

/// La commande : `holo prepare modele.gltf [sortie.holo3d] [--rights "…"]`. Rend ce qu'elle a fait.
pub fn command(arguments: &[String]) -> Result<String, String> {
    const USAGE: &str = "usage : holo prepare modele.gltf [sortie.holo3d] [--rights \"Auteur, source, licence\"]";
    let (mut files, mut rights) = (Vec::new(), None);
    let mut rest = arguments.iter();
    while let Some(argument) = rest.next() {
        match argument.as_str() {
            "--rights" => rights = Some(rest.next().ok_or(USAGE)?.as_str()),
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
    let (model, notes) = prepare(file, rights)?;
    let bytes = model.write();
    // Ce qui est écrit se relit, par la lecture du moteur : jamais un fichier qu'il refuserait.
    if Model::read(&bytes)? != model {
        return Err("le fichier préparé ne se relit pas à l'identique : défaut de l'outil".into());
    }
    std::fs::write(&output, &bytes).map_err(|e| format!("{} : impossible d'écrire ({e})", output.display()))?;
    let mut said = vec![format!("{} : {}, droits : {}", output.display(), weight(bytes.len()), model.rights)];
    for (i, level) in model.levels.iter().enumerate() {
        said.push(format!("  niveau {i} : {} triangles, {} sommets, écart {:.2} mm", level.indices.len() / 3, level.vertices, level.error * 1000.0));
    }
    said.extend(notes.into_iter().map(|note| format!("  à savoir : {note}")));
    Ok(said.join("\n"))
}

fn weight(bytes: usize) -> String {
    if bytes < 1024 { format!("{bytes} octets") } else { format!("{:.1} Ko", bytes as f64 / 1024.0).replace('.', ",") }
}

/// Un modèle ouvert : sa description, et ses octets, chargés et vérifiés.
struct Source {
    json: Value,
    buffers: Vec<Vec<u8>>,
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
        Ok(Source { json, buffers })
    }

    /// Un élément d'un tableau du modèle, par son numéro.
    fn element(&self, table: &str, number: usize) -> Result<&Value, String> {
        list(&self.json, table).get(number).ok_or_else(|| format!("{table} {number} n'existe pas"))
    }

    /// Tous les triangles de la scène, chaque objet posé à sa place.
    fn triangles(&self) -> Result<(Corners, Vec<String>), String> {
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
                self.surface(primitive, &place, &mut corners)?;
            }
        }
        Ok((corners, notes))
    }

    /// Une surface du modèle, ajoutée aux triangles.
    fn surface(&self, primitive: &Value, place: &Mat4, corners: &mut Corners) -> Result<(), String> {
        if optional(primitive, "mode")?.unwrap_or(4) != 4 {
            return Err("ce modèle a des points, des lignes ou des bandes : l'outil ne lit que des triangles séparés".into());
        }
        let attributes = &primitive["attributes"];
        let positions = self.accessor(optional(attributes, "POSITION")?.ok_or("une surface sans sommets")?, "VEC3")?;
        let normals = optional(attributes, "NORMAL")?.map(|n| self.accessor(n, "VEC3")).transpose()?;
        if normals.as_ref().is_some_and(|n| n.count != positions.count) {
            return Err("une surface n'a pas autant de côtés que de sommets".into());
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
            let mut three = [([0.0; 3], None); 3];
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
                *slot = (p, normal.map(|n| mix(nx, ny, nz, n).map(|c| c * turn)));
            }
            // Un miroir retourne les triangles : on les remet à l'endroit.
            if mirrored {
                three.swap(1, 2);
            }
            let flat = cross(sub(three[1].0, three[0].0), sub(three[2].0, three[0].0));
            // Sans côté écrit, ou avec un côté vide, la surface est à facettes (glTF 2.0, § 3.7.2.1).
            corners.extend(three.map(|(p, n)| (p, normalize(n.filter(|n| n.iter().all(|c| c.is_finite()) && dot(*n, *n) > 1e-12).unwrap_or(flat)))));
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
            ("SCALAR", 5121) => 1,
            ("SCALAR", 5123) => 2,
            ("SCALAR", 5125) => 4,
            _ => return Err(wrong("ce type de nombres n'est pas attendu ici")),
        };
        if accessor["type"].as_str() != Some(shape) {
            return Err(wrong("sa forme n'est pas celle attendue"));
        }
        let view = self.element("bufferViews", optional(accessor, "bufferView")?.ok_or_else(|| wrong("pas de données"))?)?;
        let buffer = self.buffers.get(size(view, "buffer")?).ok_or_else(|| wrong("son bloc de données n'existe pas"))?;
        let outside = || wrong("elle sort de ses données");
        let start = optional(view, "byteOffset")?.unwrap_or(0);
        let end = start.checked_add(size(view, "byteLength")?).ok_or_else(outside)?;
        let bytes = buffer.get(start..end).and_then(|view| view.get(optional(accessor, "byteOffset").ok()?.unwrap_or(0)..)).ok_or_else(outside)?;
        let stride = optional(view, "byteStride")?.unwrap_or(width);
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
fn build(corners: &Corners, rights: &str) -> Result<Model, String> {
    let (mut low, mut high) = ([f32::MAX; 3], [f32::MIN; 3]);
    for (p, _) in corners {
        for axis in 0..3 {
            low[axis] = low[axis].min(p[axis]);
            high[axis] = high[axis].max(p[axis]);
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
    let mut known: HashMap<Packed, u32> = HashMap::new();
    let mut vertices: Vec<Packed> = Vec::new();
    let mut finest = Vec::with_capacity(corners.len());
    for triangle in corners.chunks_exact(3) {
        let packed = [0, 1, 2].map(|i| frame.pack(triangle[i].0, triangle[i].1));
        let same = |a: usize, b: usize| packed[a][..3] == packed[b][..3];
        if same(0, 1) || same(1, 2) || same(2, 0) {
            continue;
        }
        finest.extend(packed.map(|v| *known.entry(v).or_insert_with(|| {
            vertices.push(v);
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
    let sides: Vec<Vec3> = vertices.iter().map(|v| crate::holo3d::direction(v[3], v[4])).collect();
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
        let simpler = meshopt::simplify_with_attributes_and_locks(&shapes[0].0, &adapter, bytemuck::cast_slice(&sides), &[WEIGHT; 3], 12, &unlocked, target, side * WORST, SimplifyOptions::ErrorAbsolute | SimplifyOptions::Prune, Some(&mut error));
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
    let mut levels = Vec::new();
    for (mut indices, error) in shapes.into_iter().rev() {
        for index in &mut indices {
            let old = *index as usize;
            if order[old] == u32::MAX {
                order[old] = sorted.len() as u32;
                sorted.push(vertices[old]);
            }
            *index = order[old];
        }
        levels.push(Level { indices, vertices: sorted.len(), error });
    }
    levels.reverse();
    Ok(Model { rights: rights.into(), frame, vertices: sorted, levels })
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
        prepare(&folder.file("objet.gltf", description.to_string().as_bytes()), None)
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
        let (description, data) = gltf(&sphere(0.5, 96, 64, [0.0; 3]));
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
        let (mut description, data) = gltf(&cube(1.0, [0.0; 3]));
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
        let (mut description, data) = gltf(&cube(1.0, [0.0; 3]));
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
        assert_eq!(prepare(&folder.file("objet.glb", &glb), None).unwrap().0, wanted);
        for end in [4, 11, 19, 40, glb.len() - 1] {
            assert!(prepare(&folder.file("coupe.glb", &glb[..end]), None).is_err(), "coupé à {end}");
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
        let (good, data) = gltf(&cube(1.0, [0.0; 3]));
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
        assert!(prepare(&folder.file("a.gltf", "[".repeat(100_000).as_bytes()), None).unwrap_err().contains("pas du glTF"));
    }

    #[test]
    fn the_command_writes_a_file_the_engine_reads() {
        let folder = Folder::new("command");
        let (mut description, data) = gltf(&sphere(0.5, 32, 16, [0.0; 3]));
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
        assert!(command(&[file.clone(), file]).unwrap_err().contains(".holo3d"), "jamais par-dessus le modèle");
        assert!(command(&[]).unwrap_err().contains("usage"));
    }
}
