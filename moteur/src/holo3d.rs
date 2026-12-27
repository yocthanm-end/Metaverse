//! Le fichier `.holo3d`, version 1 (ADR-049, § 2) : un objet 3D préparé à l'avance par
//! `holo prepare`. Des données, jamais du code. Du calcul seul : il se vérifie sur le PC, et la
//! même lecture servira dans le navigateur.
//!
//! Tout est en petit-boutiste, rangé ainsi, sans rien entre les morceaux :
//! - l'en-tête : `HOLO3D\r\n`, la version, le poids total, le nombre de sections ;
//! - la table : pour chaque section, son nom (4 lettres), 1 si elle est obligatoire, son début, son poids ;
//! - les sections, dans l'ordre de la table, chacune complétée par des zéros jusqu'à un multiple de 4.
//!
//! Une section inconnue est sautée si elle est facultative, refusée si elle est obligatoire : un
//! ancien moteur lit un fichier récent quand il le peut, et ne devine jamais.
//!
//! - `RGHT` (facultative à la lecture ; `holo prepare` l'écrit toujours) : l'auteur et la licence.
//! - `GEOM` (obligatoire) : le coin et le côté du cube qui contient l'objet, en mètres ; les
//!   sommets ; les niveaux de détail, du plus fin au plus simple.
//!
//! - `MATL` (facultative : sans elle, l'objet est gris) : les matières, cinq nombres chacune (couleur
//!   en linéaire, rugosité, métal) ; puis, s'il y en a plusieurs, celle de chaque sommet, sur un octet.
//!
//! - `IMGS` (facultative : sans elle, les matières unies) : les images posées sur l'objet, toutes
//!   carrées et de même côté. Trois sortes : la couleur ; le relief ; la surface (creux à l'ombre,
//!   rugosité, métal). Le côté, le nombre d'images par sorte, le coin et la taille du carré où se
//!   trouvent les sommets ; pour chaque matière, son image de chaque sorte ; le poids de chaque
//!   image ; la place de chaque sommet ; puis les images, des fichiers KTX2 (Basis Universal ETC1S).
//!
//! - `FINE` (facultative) : le côté des images d'un second fichier, à côté de celui-ci
//!   (`chaise.fine.holo3d`) : le même objet, plus net, que la page ne télécharge que de près.
//!
//! **Les niveaux partagent leurs sommets**, ceux du plus simple rangés les premiers : un appareil
//! modeste n'envoie à sa carte graphique que le début de la liste.

use crate::detail::Shape;
use crate::solid::{Material, Mesh, Paint, Vec3, Vertex, NO_IMAGE};

const MAGIC: &[u8; 8] = b"HOLO3D\r\n";
pub const VERSION: u32 = 1;
/// Les bornes, vérifiées avant de réserver la moindre place. Elles laissent vingt fois la chaise
/// (12 000 triangles) et tiennent dans une quinzaine de mégaoctets une fois lues.
pub const MAX_VERTICES: usize = 1 << 18;
pub const MAX_TRIANGLES: usize = 1 << 18;
pub const MAX_LEVELS: usize = 8;
pub const MAX_RIGHTS: usize = 2000;
pub const MAX_MATERIALS: usize = 256;
/// Les images : la couleur, le relief, la surface.
pub const KINDS: usize = 3;
pub const MAX_IMAGES: usize = 64;
pub const MAX_IMAGE_SIDE: u32 = 4096;
/// Les points de toutes les images : huit de 2 048 de côté. Une fois sur la carte graphique, au plus
/// 45 Mo dans un format compressé, 180 Mo sans.
pub const MAX_TEXELS: u64 = 1 << 25;
/// Un objet, pas un pays : dix kilomètres au plus, et pas plus loin que cela de son origine.
pub const MAX_METRES: f32 = 10_000.0;
/// Une image se répète au plus mille fois de chaque côté : au-delà, les 65 535 pas ne la placent plus.
pub const MAX_REPEATS: f32 = 1000.0;
const MAX_SECTIONS: usize = 16;
const HEADER: usize = 20;
const ENTRY: usize = 16;
const GEOMETRY_HEADER: usize = 28;
const LEVEL: usize = 12;
const VERTEX: usize = 10;
const MATERIAL: usize = 20;
const IMAGES_HEADER: usize = 32;
const KTX2: &[u8; 12] = b"\xABKTX 20\xBB\r\n\x1A\n";

/// La matière d'un objet qui n'en dit pas : un gris moyen, mat.
const GREY: Material = Material { color: [0.4; 3], roughness: 0.8, metal: 0.0 };

/// Un sommet rangé sur 10 octets : sa place dans le cube de l'objet (65 535 pas par côté), et son
/// côté, projeté sur un octaèdre.
pub type Packed = [u16; 5];

/// Le cube qui contient l'objet : son coin bas et son côté, en mètres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub corner: Vec3,
    pub side: f32,
}

impl Frame {
    pub fn pack(&self, position: Vec3, normal: Vec3) -> Packed {
        let step = |axis: usize| ((position[axis] - self.corner[axis]) / self.side * 65535.0).round().clamp(0.0, 65535.0) as u16;
        let [u, v] = octahedron(normal).map(|c| (c.clamp(-1.0, 1.0) * 32767.0).round() as i16 as u16);
        [step(0), step(1), step(2), u, v]
    }
    pub fn place(&self, packed: &Packed) -> Vec3 {
        [0, 1, 2].map(|axis| self.corner[axis] + f32::from(packed[axis]) / 65535.0 * self.side)
    }
}

/// Une direction sur deux nombres : la sphère dépliée en carré.
fn octahedron(n: Vec3) -> [f32; 2] {
    let sum = n[0].abs() + n[1].abs() + n[2].abs();
    let (x, y) = (n[0] / sum, n[1] / sum);
    if n[2] >= 0.0 { [x, y] } else { [(1.0 - y.abs()) * 1f32.copysign(x), (1.0 - x.abs()) * 1f32.copysign(y)] }
}

pub(crate) fn direction(u: u16, v: u16) -> Vec3 {
    let [x, y] = [u, v].map(|c| (f32::from(c as i16) / 32767.0).max(-1.0));
    let z = 1.0 - x.abs() - y.abs();
    let fold = (-z).max(0.0);
    crate::solid::normalize([x - fold.copysign(x), y - fold.copysign(y), z])
}

/// Un niveau de détail : ses triangles, les sommets dont il a besoin (les premiers de la liste), et
/// son écart estimé avec
/// l'objet complet, en mètres : une estimation, qu'un point isolé peut dépasser.
#[derive(Debug, Clone, PartialEq)]
pub struct Level {
    pub indices: Vec<u32>,
    pub vertices: usize,
    pub error: f32,
}

/// Les images posées sur l'objet (section `IMGS`).
#[derive(Debug, Clone, PartialEq)]
pub struct Images {
    /// Le côté de chaque image, en points : une puissance de deux.
    pub side: u32,
    /// Les images de chaque sorte, chacune un fichier KTX2.
    pub files: [Vec<Vec<u8>>; KINDS],
    /// Le carré qui contient la place de tous les sommets : son coin, sa taille.
    pub corner: [f32; 2],
    pub size: [f32; 2],
    /// Les images de chaque matière, ou `NO_IMAGE`.
    pub worn: Vec<[u8; KINDS]>,
    /// La place de chaque sommet dans ce carré, en 65 535 pas par côté.
    pub places: Vec<[u16; 2]>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Model {
    pub rights: String,
    pub frame: Frame,
    pub vertices: Vec<Packed>,
    pub materials: Vec<Material>,
    /// La matière de chaque sommet, par son numéro ; vide quand il n'y en a qu'une.
    pub matter: Vec<u8>,
    pub images: Option<Images>,
    /// Le côté des images du fichier plus net rangé à côté, s'il y en a un.
    pub fine: Option<u32>,
    /// Du plus fin au plus simple.
    pub levels: Vec<Level>,
}

impl Model {
    /// Tous les niveaux dans une seule surface, leurs triangles à la suite, du plus fin au plus simple.
    pub fn shapes(&self) -> (Mesh, Vec<Shape>) {
        let shape = |level: &Level| Shape { triangles: level.indices.len() / 3, error: level.error };
        // Le niveau le plus fin a besoin de tous les sommets.
        let mut whole = self.mesh(0).unwrap_or_default();
        whole.indices.extend(self.levels.iter().skip(1).flat_map(|level| &level.indices));
        (whole, self.levels.iter().map(shape).collect())
    }

    /// Le même objet, sans les niveaux de plus de `triangles` triangles : le plus simple reste
    /// toujours. Les sommets et les places dont plus personne ne se sert s'en vont avec eux.
    pub fn lighter(mut self, triangles: usize) -> Model {
        let first = self.levels.iter().position(|level| level.indices.len() / 3 <= triangles).unwrap_or(self.levels.len().saturating_sub(1));
        self.levels.drain(..first);
        let vertices = self.levels.first().map_or(0, |level| level.vertices);
        self.vertices.truncate(vertices);
        self.matter.truncate(vertices);
        if let Some(images) = &mut self.images {
            images.places.truncate(vertices);
        }
        self
    }

    /// Un niveau, prêt à dessiner.
    pub fn mesh(&self, level: usize) -> Option<Mesh> {
        let level = self.levels.get(level)?;
        let matter = |i: usize| self.matter.get(i).map_or(0, |m| usize::from(*m));
        let paint = |i: usize| {
            self.images.as_ref().map_or(Paint::NONE, |images| {
                let [color, relief, surface] = images.worn[matter(i)];
                Paint { at: [0, 1].map(|axis| images.corner[axis] + f32::from(images.places[i][axis]) / 65535.0 * images.size[axis]), images: [color, relief, surface, NO_IMAGE] }
            })
        };
        let vertices = self.vertices[..level.vertices].iter().enumerate().map(|(i, v)| Vertex { position: self.frame.place(v), normal: direction(v[3], v[4]), material: self.materials[matter(i)], paint: paint(i) }).collect();
        Some(Mesh { vertices, indices: level.indices.clone() })
    }

    pub fn write(&self) -> Vec<u8> {
        let mut geometry = Vec::new();
        for number in self.frame.corner.into_iter().chain([self.frame.side]) {
            geometry.extend(number.to_le_bytes());
        }
        let width = index_width(self.vertices.len());
        for number in [self.vertices.len(), width, self.levels.len()] {
            geometry.extend((number as u32).to_le_bytes());
        }
        for level in &self.levels {
            geometry.extend((level.vertices as u32).to_le_bytes());
            geometry.extend((level.indices.len() as u32).to_le_bytes());
            geometry.extend(level.error.to_le_bytes());
        }
        geometry.extend(self.vertices.iter().flatten().flat_map(|n| n.to_le_bytes()));
        for index in self.levels.iter().flat_map(|level| &level.indices) {
            geometry.extend(&index.to_le_bytes()[..width]);
        }
        let mut matter = (self.materials.len() as u32).to_le_bytes().to_vec();
        for m in &self.materials {
            matter.extend(m.color.into_iter().chain([m.roughness, m.metal]).flat_map(f32::to_le_bytes));
        }
        matter.extend(&self.matter);
        let mut sections = vec![(*b"RGHT", false, self.rights.as_bytes()), (*b"GEOM", true, &geometry), (*b"MATL", false, &matter)];
        let images = self.images.as_ref().map(Images::write);
        if let Some(images) = &images {
            sections.push((*b"IMGS", false, images));
        }
        let fine = self.fine.map(u32::to_le_bytes);
        if let Some(fine) = &fine {
            sections.push((*b"FINE", false, fine));
        }
        assemble(&sections)
    }

    /// Lit un fichier venu de n'importe où : tout est vérifié, les tailles avant d'allouer.
    pub fn read(bytes: &[u8]) -> Result<Model, String> {
        if bytes.get(..8) != Some(MAGIC) {
            return Err("ce n'est pas un fichier .holo3d".into());
        }
        let short = || "fichier .holo3d coupé".to_string();
        let version = number(bytes, 8).ok_or_else(short)?;
        if version != VERSION {
            return Err(format!("ce fichier .holo3d est à la version {version} ; ce moteur lit la version {VERSION}"));
        }
        let (total, count) = (number(bytes, 12).ok_or_else(short)?, number(bytes, 16).ok_or_else(short)? as usize);
        if total as usize != bytes.len() {
            return Err(format!("le fichier .holo3d annonce {total} octets et en a {}", bytes.len()));
        }
        if count > MAX_SECTIONS {
            return Err(format!("{count} sections : {MAX_SECTIONS} au plus"));
        }
        let (mut rights, mut geometry, mut matter, mut images, mut fine) = (None, None, None, None, None);
        let mut next = HEADER + count * ENTRY;
        for entry in (0..count).map(|i| HEADER + i * ENTRY) {
            let name = bytes.get(entry..entry + 4).ok_or_else(short)?;
            let shown = String::from_utf8_lossy(name).escape_debug().to_string();
            let [required, start, length] = [4, 8, 12].map(|at| number(bytes, entry + at));
            let (required, start, length) = (required.ok_or_else(short)?, start.ok_or_else(short)? as usize, length.ok_or_else(short)? as usize);
            // Les sections se suivent exactement : ni chevauchement, ni octets cachés entre elles.
            let end = start.checked_add(length).filter(|_| start == next).ok_or_else(|| format!("la section « {shown} » n'est pas à sa place"))?;
            let content = bytes.get(start..end).ok_or_else(short)?;
            next = end.next_multiple_of(4);
            let slot = match name {
                b"RGHT" => &mut rights,
                b"GEOM" => &mut geometry,
                b"MATL" => &mut matter,
                b"IMGS" => &mut images,
                b"FINE" => &mut fine,
                _ if required != 0 => return Err(format!("la section « {shown} » est obligatoire, et ce moteur ne la connaît pas : il faut un moteur plus récent")),
                _ => continue,
            };
            if slot.replace(content).is_some() {
                return Err(format!("la section « {shown} » est écrite deux fois"));
            }
        }
        if next != bytes.len() {
            return Err("des octets de trop à la fin du fichier .holo3d".into());
        }
        let rights = rights.unwrap_or_default();
        if rights.len() > MAX_RIGHTS {
            return Err(format!("les droits : {MAX_RIGHTS} octets au plus"));
        }
        let rights = std::str::from_utf8(rights).map_err(|_| "les droits ne sont pas du texte".to_string())?.to_string();
        let mut model = read_geometry(geometry.ok_or("pas de géométrie dans ce fichier .holo3d")?, rights)?;
        if let Some(matter) = matter {
            (model.materials, model.matter) = read_materials(matter, model.vertices.len())?;
        }
        model.images = images.map(|bytes| Images::read(bytes, model.vertices.len(), model.materials.len())).transpose()?;
        model.fine = fine.map(|bytes| {
            let least = model.images.as_ref().map_or(MAX_IMAGE_SIDE, |images| images.side);
            number(bytes, 0).filter(|side| bytes.len() == 4 && side.is_power_of_two() && *side > least && *side <= MAX_IMAGE_SIDE).ok_or("le fichier plus net n'a pas de sens")
        }).transpose()?;
        Ok(model)
    }
}

impl Images {
    fn write(&self) -> Vec<u8> {
        let mut out = self.side.to_le_bytes().to_vec();
        for files in &self.files {
            out.extend((files.len() as u32).to_le_bytes());
        }
        out.extend(self.corner.iter().chain(&self.size).flat_map(|n| n.to_le_bytes()));
        out.extend(self.worn.iter().flatten());
        let files = || self.files.iter().flatten();
        out.extend(files().flat_map(|file| (file.len() as u32).to_le_bytes()));
        out.extend(self.places.iter().flatten().flat_map(|n| n.to_le_bytes()));
        out.extend(files().flatten());
        out
    }

    /// Les images, sans les ouvrir : le décodeur les vérifiera, dans son coin. Ici, leurs tailles.
    fn read(bytes: &[u8], vertices: usize, materials: usize) -> Result<Images, String> {
        let field = |at: usize| number(bytes, at).ok_or("les images sont coupées");
        let side = field(0)?;
        let counts = [field(4)? as usize, field(8)? as usize, field(12)? as usize];
        // Chaque nombre d'abord, puis leur somme : elle ne peut plus déborder.
        let count = if counts.iter().all(|c| *c <= MAX_IMAGES) { counts.iter().sum() } else { usize::MAX };
        if !(1..=MAX_IMAGES).contains(&count) || !side.is_power_of_two() || !(4..=MAX_IMAGE_SIDE).contains(&side) || count as u64 * u64::from(side) * u64::from(side) > MAX_TEXELS {
            return Err(format!("les images dépassent les bornes ({MAX_IMAGES} au plus, {MAX_IMAGE_SIDE} points de côté)"));
        }
        let [x, y, width, height] = [f32::from_bits(field(16)?), f32::from_bits(field(20)?), f32::from_bits(field(24)?), f32::from_bits(field(28)?)];
        if ![x, y].iter().all(|n| n.abs() <= MAX_REPEATS) || ![width, height].iter().all(|n| (0.0..=2.0 * MAX_REPEATS).contains(n)) {
            return Err("la place des images n'a pas de sens".into());
        }
        let weights = IMAGES_HEADER + materials * KINDS;
        let places = weights + count * 4;
        let first = places + vertices * 4;
        let short = || "le poids des images n'est pas celui qu'elles annoncent".to_string();
        let mut rest = bytes.get(first..).ok_or_else(short)?;
        let worn: Vec<[u8; KINDS]> = bytes[IMAGES_HEADER..weights].chunks_exact(KINDS).map(|w| [w[0], w[1], w[2]]).collect();
        if worn.iter().flatten().zip(counts.iter().cycle()).any(|(image, count)| *image != NO_IMAGE && usize::from(*image) >= *count) {
            return Err("une matière nomme une image qui n'existe pas".into());
        }
        let mut files: [Vec<Vec<u8>>; KINDS] = Default::default();
        let mut next = weights;
        for (kind, count) in counts.into_iter().enumerate() {
            for _ in 0..count {
                let (file, others) = rest.split_at_checked(field(next)? as usize).ok_or_else(short)?;
                let one = |at: usize| number(file, at);
                if !file.starts_with(KTX2) || [one(20), one(24), one(40), one(44)] != [Some(side), Some(side), Some(side.ilog2() + 1), Some(1)] {
                    return Err("une image n'est pas du KTX2 à la taille annoncée".into());
                }
                files[kind].push(file.to_vec());
                (rest, next) = (others, next + 4);
            }
        }
        if !rest.is_empty() {
            return Err(short());
        }
        let places = bytes[places..first].chunks_exact(4).map(|p| [u16::from_le_bytes([p[0], p[1]]), u16::from_le_bytes([p[2], p[3]])]).collect();
        Ok(Images { side, files, corner: [x, y], size: [width, height], worn, places })
    }
}

/// Deux octets par numéro de sommet quand cela suffit.
fn index_width(vertices: usize) -> usize {
    if vertices <= 1 << 16 { 2 } else { 4 }
}

fn number(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

fn assemble(sections: &[([u8; 4], bool, &[u8])]) -> Vec<u8> {
    let mut table = Vec::new();
    let mut body = Vec::new();
    let first = HEADER + sections.len() * ENTRY;
    for (name, required, content) in sections {
        table.extend(name);
        for value in [u32::from(*required), (first + body.len()) as u32, content.len() as u32] {
            table.extend(value.to_le_bytes());
        }
        body.extend(*content);
        body.resize(body.len().next_multiple_of(4), 0);
    }
    let mut out = MAGIC.to_vec();
    for value in [VERSION, (first + body.len()) as u32, sections.len() as u32] {
        out.extend(value.to_le_bytes());
    }
    out.extend(table);
    out.extend(body);
    out
}

fn read_geometry(bytes: &[u8], rights: String) -> Result<Model, String> {
    let short = || "la géométrie est coupée".to_string();
    let field = |at: usize| number(bytes, at).ok_or_else(short);
    let metres = |at: usize| field(at).map(f32::from_bits);
    let frame = Frame { corner: [metres(0)?, metres(4)?, metres(8)?], side: metres(12)? };
    // Écrit ainsi, un nombre qui n'en est pas un (NaN) est refusé aussi.
    if !(frame.side > 0.0 && frame.side <= MAX_METRES && frame.corner.iter().all(|c| c.abs() <= MAX_METRES)) {
        return Err("la taille ou la place de l'objet n'a pas de sens".into());
    }
    let (count, width, level_count) = (field(16)? as usize, field(20)? as usize, field(24)? as usize);
    if !(3..=MAX_VERTICES).contains(&count) || !(1..=MAX_LEVELS).contains(&level_count) || width != index_width(count) {
        return Err(format!("{count} sommets, {level_count} niveaux : hors des bornes ({MAX_VERTICES} et {MAX_LEVELS} au plus)"));
    }
    // Les niveaux d'abord, sans rien réserver : le poids attendu se compare au poids réel.
    let mut shapes: Vec<(usize, usize, f32)> = Vec::new();
    for at in (0..level_count).map(|i| GEOMETRY_HEADER + i * LEVEL) {
        let (vertices, indices, error) = (field(at)? as usize, field(at + 4)? as usize, metres(at + 8)?);
        let (most_vertices, most_indices, least_error) = shapes.last().copied().unwrap_or((count, MAX_TRIANGLES * 3, 0.0));
        let fits = (3..=most_vertices).contains(&vertices) && (3..=most_indices).contains(&indices) && indices.is_multiple_of(3) && error >= least_error && error <= MAX_METRES;
        if !fits {
            return Err(format!("le niveau {} n'a pas de sens : {vertices} sommets, {indices} numéros, {error} m d'écart", shapes.len()));
        }
        shapes.push((vertices, indices, error));
    }
    let first_vertex = GEOMETRY_HEADER + level_count * LEVEL;
    let first_index = first_vertex + count * VERTEX;
    if bytes.len() != first_index + shapes.iter().map(|shape| shape.1).sum::<usize>() * width {
        return Err("le poids de la géométrie n'est pas celui qu'elle annonce".into());
    }
    let vertices = bytes[first_vertex..first_index].chunks_exact(VERTEX).map(|v| std::array::from_fn(|i| u16::from_le_bytes([v[2 * i], v[2 * i + 1]]))).collect();
    let mut rest = &bytes[first_index..];
    let mut levels = Vec::with_capacity(level_count);
    for (used, indices, error) in shapes {
        let (mine, others) = rest.split_at(indices * width);
        rest = others;
        let indices: Vec<u32> = mine.chunks_exact(width).map(|i| i.iter().rev().fold(0, |value, byte| value << 8 | u32::from(*byte))).collect();
        if indices.iter().any(|i| *i as usize >= used) {
            return Err(format!("le niveau {} nomme un sommet qu'il n'a pas", levels.len()));
        }
        levels.push(Level { indices, vertices: used, error });
    }
    Ok(Model { rights, frame, vertices, materials: vec![GREY], matter: Vec::new(), images: None, fine: None, levels })
}

fn read_materials(bytes: &[u8], vertices: usize) -> Result<(Vec<Material>, Vec<u8>), String> {
    let count = number(bytes, 0).ok_or("les matières sont coupées")? as usize;
    if !(1..=MAX_MATERIALS).contains(&count) {
        return Err(format!("{count} matières : de 1 à {MAX_MATERIALS}"));
    }
    let numbered = if count > 1 { vertices } else { 0 };
    if bytes.len() != 4 + count * MATERIAL + numbered {
        return Err("le poids des matières n'est pas celui qu'elles annoncent".into());
    }
    let (described, matter) = bytes[4..].split_at(count * MATERIAL);
    let mut materials = Vec::with_capacity(count);
    for one in described.chunks_exact(MATERIAL) {
        let [r, g, b, roughness, metal]: [f32; 5] = std::array::from_fn(|i| f32::from_le_bytes([one[4 * i], one[4 * i + 1], one[4 * i + 2], one[4 * i + 3]]));
        if ![r, g, b, roughness, metal].iter().all(|n| (0.0..=1.0).contains(n)) {
            return Err(format!("la matière {} n'a pas de sens", materials.len()));
        }
        materials.push(Material { color: [r, g, b], roughness, metal });
    }
    if matter.iter().any(|m| usize::from(*m) >= count) {
        return Err("un sommet nomme une matière qui n'existe pas".into());
    }
    Ok((materials, matter.to_vec()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solid::dot;

    fn small() -> Model {
        let frame = Frame { corner: [-1.0, 0.0, 2.0], side: 2.0 };
        let up = [0.0, 1.0, 0.0];
        let vertices = [[-1.0, 0.0, 2.0], [1.0, 0.0, 2.0], [0.0, 2.0, 2.0], [0.0, 0.0, 4.0]].map(|p| frame.pack(p, up)).to_vec();
        let wood = Material { color: [0.3, 0.15, 0.05], roughness: 0.6, metal: 0.0 };
        let iron = Material { color: [0.5; 3], roughness: 0.2, metal: 1.0 };
        Model { rights: "Essai, CC0 — é".into(), frame, vertices, materials: vec![wood, iron], matter: vec![0, 0, 1, 1], images: None, fine: None, levels: vec![Level { indices: vec![0, 1, 2, 1, 3, 2], vertices: 4, error: 0.0 }, Level { indices: vec![0, 1, 2], vertices: 3, error: 0.5 }] }
    }

    /// Le même, avec deux images de quatre points de côté : seul leur en-tête compte ici.
    fn dressed() -> Model {
        let mut file = KTX2.to_vec();
        for value in [0, 1, 4, 4, 0, 0, 1, 3, 1u32] {
            file.extend(value.to_le_bytes());
        }
        let images = Images { side: 4, files: [vec![file.clone(), file.clone()], vec![file], vec![]], corner: [-1.0, 0.0], size: [2.0, 1.0], worn: vec![[1, 0, NO_IMAGE], [0, NO_IMAGE, NO_IMAGE]], places: vec![[0, 0], [65535, 0], [0, 65535], [1, 2]] };
        Model { images: Some(images), ..small() }
    }

    #[test]
    fn images_are_read_back_and_checked_before_any_use() {
        let model = dressed();
        let bytes = model.write();
        assert_eq!(Model::read(&bytes).unwrap(), model);
        let mesh = model.mesh(0).unwrap();
        assert_eq!(mesh.vertices[1].paint, Paint { at: [1.0, 0.0], images: [1, 0, NO_IMAGE, NO_IMAGE] });
        assert_eq!(mesh.vertices[2].paint, Paint { at: [-1.0, 1.0], images: [0, NO_IMAGE, NO_IMAGE, NO_IMAGE] });
        let start = number(&bytes, HEADER + 3 * ENTRY + 8).unwrap() as usize;
        let first = IMAGES_HEADER + 2 * KINDS;
        for (at, value, why) in [
            (0, 5u32, "bornes"), (0, 8192, "bornes"), (4, u32::MAX, "bornes"), (4, 65, "bornes"), (4, 0, "n'existe pas"),
            (16, f32::NAN.to_bits(), "pas de sens"), (24, (-1.0f32).to_bits(), "pas de sens"), (28, 1e9f32.to_bits(), "pas de sens"),
            (IMAGES_HEADER, 9, "n'existe pas"), (first, u32::MAX, "le poids"), (first, 1, "KTX2"), (first + 12 + 16 + 20, 8, "KTX2"),
        ] {
            let mut hostile = bytes.clone();
            hostile[start + at..start + at + 4].copy_from_slice(&value.to_le_bytes());
            let refused = Model::read(&hostile).unwrap_err();
            assert!(refused.contains(why), "{at} : {refused} au lieu de « {why} »");
        }
    }

    #[test]
    fn a_finer_file_is_announced_only_when_it_is_finer() {
        let model = Model { fine: Some(8), ..dressed() };
        assert_eq!(Model::read(&model.write()).unwrap(), model);
        for (model, why) in [(dressed(), 4), (dressed(), 12), (dressed(), 8192), (small(), 2048)] {
            let hostile = Model { fine: Some(why), ..model }.write();
            assert!(Model::read(&hostile).unwrap_err().contains("plus net"), "{why}");
        }
    }

    /// Le début de la géométrie dans le fichier d'essai.
    fn geometry_start(bytes: &[u8]) -> usize {
        number(bytes, HEADER + ENTRY + 8).unwrap() as usize
    }

    #[test]
    fn what_is_written_is_read_back() {
        let model = small();
        let bytes = model.write();
        assert_eq!(Model::read(&bytes).unwrap(), model);
        assert_eq!(model.mesh(0).unwrap().triangles(), 2);
        let simple = model.mesh(1).unwrap();
        assert_eq!((simple.vertices.len(), simple.triangles()), (3, 1), "le niveau simple ne prend que ses sommets");
        assert!(model.mesh(2).is_none());
        assert_eq!((simple.vertices[0].material.metal, simple.vertices[2].material.metal), (0.0, 1.0));
        // Une seule matière : pas un octet par sommet.
        let plain = Model { materials: vec![model.materials[0]], matter: Vec::new(), ..small() };
        assert_eq!(plain.write().len(), bytes.len() - MATERIAL - 4);
        assert_eq!(Model::read(&plain.write()).unwrap(), plain);
        for (vertex, wanted) in simple.vertices.iter().zip([[-1.0, 0.0, 2.0], [1.0, 0.0, 2.0], [0.0, 2.0, 2.0]]) {
            assert!(vertex.position.iter().zip(wanted).all(|(a, b)| (a - b).abs() < 1e-4), "{:?}", vertex.position);
        }
    }

    #[test]
    fn a_direction_survives_on_four_bytes() {
        let ball = crate::solid::sphere(1.0, 48, 24, GREY);
        let frame = Frame { corner: [-1.0; 3], side: 2.0 };
        for v in &ball.vertices {
            let packed = frame.pack(v.position, v.normal);
            assert!(dot(direction(packed[3], packed[4]), v.normal) > 0.999_999, "{:?}", v.normal);
        }
    }

    #[test]
    fn a_cut_or_altered_file_never_breaks_the_reader() {
        let bytes = small().write();
        for end in 0..bytes.len() {
            assert!(Model::read(&bytes[..end]).is_err(), "coupé à {end}");
        }
        let mut longer = bytes.clone();
        longer.push(0);
        assert!(Model::read(&longer).is_err());
        // Chaque octet, changé de toutes les façons utiles : une erreur ou un objet sain, jamais une panique.
        for at in 0..bytes.len() {
            for value in [0, 1, 2, 0x7F, 0x80, 0xFF] {
                let mut altered = bytes.clone();
                altered[at] = value;
                if let Ok(model) = Model::read(&altered) {
                    for level in 0..model.levels.len() {
                        let mesh = model.mesh(level).unwrap();
                        assert!(mesh.indices.iter().all(|i| (*i as usize) < mesh.vertices.len()));
                        assert!(mesh.vertices.iter().all(|v| v.position.iter().chain(&v.normal).all(|n| n.is_finite())));
                    }
                }
            }
        }
    }

    #[test]
    fn huge_sizes_are_refused_before_any_allocation() {
        let bytes = small().write();
        let start = geometry_start(&bytes);
        // Le nombre de sommets, de niveaux, puis de numéros du premier niveau.
        for at in [start + 16, start + 24, start + GEOMETRY_HEADER + 4] {
            let mut hostile = bytes.clone();
            hostile[at..at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
            assert!(Model::read(&hostile).is_err());
        }
        for not_a_size in [f32::NAN, f32::INFINITY, 0.0, -1.0] {
            let mut hostile = bytes.clone();
            hostile[start + 12..start + 16].copy_from_slice(&not_a_size.to_le_bytes());
            assert!(Model::read(&hostile).unwrap_err().contains("n'a pas de sens"));
        }
        let mut stranger = bytes.clone();
        let last = start + number(&bytes, HEADER + ENTRY + 12).unwrap() as usize - 2;
        stranger[last..last + 2].copy_from_slice(&3u16.to_le_bytes());
        assert!(Model::read(&stranger).unwrap_err().contains("nomme un sommet"), "le niveau simple n'a que trois sommets");
    }

    #[test]
    fn the_chair_is_within_the_budgets() {
        // Les budgets d'ADR-049 : 300 Ko au palier léger, 1 500 à 2 000 triangles ; 5 000 à 7 000 au
        // palier normal ; environ 12 000 au palier haut.
        let bytes = include_bytes!("../mondes/chaise.holo3d");
        // Avec ses images, le budget normal (1 Mo). Le léger (300 Ko) demande de n'en télécharger qu'une
        // partie : les paliers, étape 9 de PLAN-3D.
        assert!(bytes.len() < 1024 * 1024);
        let chair = Model::read(bytes).unwrap();
        assert!(chair.rights.contains("Jorge Camacho") && chair.rights.contains("CC0"));
        let triangles: Vec<usize> = chair.levels.iter().map(|level| level.indices.len() / 3).collect();
        assert_eq!(triangles[0], 11_866);
        assert!((5_000..=7_000).contains(&triangles[1]) && triangles.iter().any(|t| (1_400..=2_000).contains(t)), "{triangles:?}");
        assert!((0.9..1.2).contains(&chair.frame.side), "une chaise fait un mètre : {}", chair.frame.side);
        // Le même objet pour un appareil modeste : le palier léger, sur la même forme et dans le même cube.
        let bytes = include_bytes!("../mondes/chaise.light.holo3d");
        assert!(bytes.len() < 300 * 1024);
        let light = Model::read(bytes).unwrap();
        // De près : les mêmes formes, des images deux fois plus nettes, dans un fichier qui ne se
        // télécharge qu'alors.
        let bytes = include_bytes!("../mondes/chaise.fine.holo3d");
        assert!(bytes.len() < 3 * 1024 * 1024);
        let fine = Model::read(bytes).unwrap();
        assert_eq!((chair.fine, fine.fine), (Some(2048), None));
        assert_eq!((&fine.levels, &fine.vertices, chair.images.as_ref().unwrap().side, fine.images.unwrap().side), (&chair.levels, &chair.vertices, 1024, 2048));
        let last = chair.levels.last().unwrap();
        assert_eq!((light.levels.len(), &light.levels[0], light.frame, &light.rights), (1, last, chair.frame, &chair.rights));
        assert_eq!(light.vertices, chair.vertices[..last.vertices]);
        assert_eq!(light.images.unwrap().side, 512);
        // Tous les niveaux dans une seule surface : chacun y retrouve ses triangles.
        let (whole, shapes) = chair.shapes();
        assert_eq!(whole.triangles(), shapes.iter().map(|s| s.triangles).sum::<usize>());
        assert!(whole.indices.ends_with(&last.indices));
    }

    #[test]
    fn an_unknown_section_is_skipped_or_refused_as_it_says() {
        let bytes = small().write();
        let geometry = &bytes[geometry_start(&bytes)..];
        let geometry = &geometry[..number(&bytes, HEADER + ENTRY + 12).unwrap() as usize];
        let known = Model::read(&assemble(&[(*b"WOOD", false, b"plus tard"), (*b"GEOM", true, geometry)])).unwrap();
        assert_eq!(known.levels, small().levels);
        assert_eq!(known.materials, [GREY], "sans matière écrite, un gris");
        // Les matières : trop, hors de leurs bornes, ou un sommet qui en nomme une absente.
        for (at, value, why) in [(0, [255; 4], "de 1 à"), (0, [1, 0, 0, 0], "le poids"), (16, 2f32.to_le_bytes(), "n'a pas de sens"), (16, f32::NAN.to_le_bytes(), "n'a pas de sens"), (44, [9; 4], "n'existe pas")] {
            let mut hostile = bytes.clone();
            let matter = number(&bytes, HEADER + 2 * ENTRY + 8).unwrap() as usize;
            hostile[matter + at..matter + at + 4].copy_from_slice(&value);
            assert!(Model::read(&hostile).unwrap_err().contains(why), "{why}");
        }
        assert!(Model::read(&assemble(&[(*b"WOOD", true, b"plus tard"), (*b"GEOM", true, geometry)])).unwrap_err().contains("« WOOD » est obligatoire"));
        assert!(Model::read(&assemble(&[(*b"GEOM", true, geometry), (*b"GEOM", true, geometry)])).unwrap_err().contains("deux fois"));
        assert!(Model::read(&assemble(&[])).unwrap_err().contains("pas de géométrie"));
        let mut newer = bytes.clone();
        newer[8] = 2;
        assert!(Model::read(&newer).unwrap_err().contains("version 2"));
    }
}
