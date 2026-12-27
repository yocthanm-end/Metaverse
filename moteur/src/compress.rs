//! Une image devient un fichier KTX2 (PLAN-3D, étape 7), sur le PC seulement : l'encodeur de Basis
//! Universal (ETC1S), qui prépare aussi toutes les tailles plus petites. Le même fichier devient, chez
//! le visiteur, le format que sa carte graphique garde compressé en mémoire.
//!
//! L'encodeur rend un fichier `.basis`. Ses morceaux sont rangés ici dans un KTX2, le format ouvert de
//! Khronos, sans les recalculer (KTX 2.0, § 3 et annexe « BasisLZ Global Data »).

use basis_universal::{encoder_init, BasisTextureFormat, ColorSpace, Compressor, CompressorParams};

/// Ce que l'image contient : l'encodeur ne garde pas les mêmes détails.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// Trois octets par point, en sRGB.
    Color,
    /// Quatre octets par point : la pente vers la droite, trois fois, puis la pente vers le haut. Deux
    /// images dans une : mesuré sur la chaise, deux fois moins d'erreur qu'avec les trois couleurs.
    Relief,
    /// Trois octets par point : creux à l'ombre, rugosité, métal.
    Surface,
}

/// La finesse, de 1 à 255. Au-delà, le poids monte plus vite que la fidélité (mesuré sur la chaise).
const QUALITY: u32 = 128;

/// Une image carrée, de `side` points de côté (une puissance de deux).
pub fn ktx2(points: &[u8], side: u32, kind: Kind) -> Result<Vec<u8>, String> {
    let channels: u8 = if kind == Kind::Relief { 4 } else { 3 };
    if !side.is_power_of_two() || points.len() as u64 != u64::from(side) * u64::from(side) * u64::from(channels) {
        return Err("une image n'est pas carrée, ou n'a pas tous ses points".into());
    }
    encoder_init();
    let space = if kind == Kind::Color { ColorSpace::Srgb } else { ColorSpace::Linear };
    let mut settings = CompressorParams::new();
    settings.set_basis_format(BasisTextureFormat::ETC1S);
    settings.set_etc1s_quality_level(QUALITY);
    settings.set_color_space(space);
    settings.set_generate_mipmaps(true);
    settings.set_mip_color_space(space);
    settings.set_print_status_to_stdout(false);
    if kind == Kind::Relief {
        settings.tune_for_normal_maps();
    }
    settings.source_image_mut(0).init(points, side, side, channels);
    // Un seul fil : le même modèle donne toujours le même fichier.
    let mut encoder = Compressor::new(1);
    // SAFETY : les réglages viennent d'être écrits ci-dessus, l'image a la taille annoncée, et
    // `encoder_init` est passé.
    let done = unsafe { encoder.init(&settings) && encoder.process().is_ok() };
    if !done {
        return Err("une image ne se compresse pas".into());
    }
    wrap(encoder.basis_file(), side, kind).ok_or_else(|| "l'encodeur a rendu un fichier inattendu : défaut de l'outil".into())
}

/// Du `.basis` au KTX2. Les places viennent de `basis_file_header` et `basis_slice_desc`.
fn wrap(basis: &[u8], side: u32, kind: Kind) -> Option<Vec<u8>> {
    let whole = |at: usize, width: usize| Some(basis.get(at..at + width)?.iter().rev().fold(0usize, |value, byte| value << 8 | usize::from(*byte)));
    let piece = |at: usize, length: usize| basis.get(at..at.checked_add(length)?);
    let endpoints = piece(whole(41, 4)?, whole(45, 3)?)?;
    let selectors = piece(whole(50, 4)?, whole(54, 3)?)?;
    let tables = piece(whole(57, 4)?, whole(61, 4)?)?;
    let slices = whole(65, 4)?;
    let levels = side.ilog2() as usize + 1;
    let each = if kind == Kind::Relief { 2 } else { 1 };
    if whole(0, 2)? != 0x4273 || whole(14, 3)? != levels * each {
        return None;
    }

    // Chaque taille : la suite de ses morceaux, et où ils commencent.
    let mut contents = Vec::new();
    let mut global = Vec::new();
    for count in [whole(39, 2)?, whole(48, 2)?] {
        global.extend((count as u16).to_le_bytes());
    }
    for part in [endpoints, selectors, tables, &[]] {
        global.extend((part.len() as u32).to_le_bytes());
    }
    for level in 0..levels {
        let mut content = Vec::new();
        let mut about = [0u32; 5];
        for part in 0..each {
            let slice = slices + (level * each + part) * 23;
            if whole(slice + 3, 1)? != level {
                return None;
            }
            let data = piece(whole(slice + 13, 4)?, whole(slice + 17, 4)?)?;
            (about[1 + 2 * part], about[2 + 2 * part]) = (content.len() as u32, data.len() as u32);
            content.extend(data);
        }
        global.extend(about.iter().flat_map(|n| n.to_le_bytes()));
        contents.push(content);
    }
    for part in [endpoints, selectors, tables] {
        global.extend(part);
    }

    let description = description(kind);
    let described = 80 + levels * 24;
    let global_start = (described + description.len()).next_multiple_of(8);
    let mut out = b"\xABKTX 20\xBB\r\n\x1A\n".to_vec();
    // Format laissé au décodeur, octets, largeur, hauteur, ni profondeur ni couches, une face, tailles, BasisLZ.
    for value in [0, 1, side, side, 0, 0, 1, levels as u32, 1, described as u32, description.len() as u32, 0, 0] {
        out.extend(value.to_le_bytes());
    }
    out.extend((global_start as u64).to_le_bytes());
    out.extend((global.len() as u64).to_le_bytes());
    // Les tailles sont annoncées de la plus grande à la plus petite, et rangées dans l'autre sens.
    let mut end = global_start + global.len() + contents.iter().map(Vec::len).sum::<usize>();
    for content in &contents {
        end -= content.len();
        for value in [end as u64, content.len() as u64, 0] {
            out.extend(value.to_le_bytes());
        }
    }
    out.extend(description);
    out.resize(global_start, 0);
    out.extend(global);
    out.extend(contents.iter().rev().flatten());
    Some(out)
}

/// Ce que les couleurs veulent dire (« Data Format Descriptor ») : ETC1S, une ou deux couches.
fn description(kind: Kind) -> Vec<u8> {
    // Une couche par nombre : 0 pour la couleur entière, 3 pour le rouge seul, 4 pour le vert seul.
    let layers: &[u8] = if kind == Kind::Relief { &[3, 4] } else { &[0] };
    let block = 24 + 16 * layers.len() as u8;
    let transfer = if kind == Kind::Color { 2 } else { 1 };
    let mut out = vec![block + 4, 0, 0, 0, 0, 0, 0, 0, 2, 0, block, 0, 163, 1, transfer, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    for (i, layer) in layers.iter().enumerate() {
        out.extend([64 * i as u8, 0, 63, *layer, 0, 0, 0, 0, 0, 0, 0, 0, 255, 255, 255, 255]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_image_becomes_the_same_ktx2_every_time() {
        let points = |channels: u32| (0..32 * 32 * channels).map(|i| (i * 7 % 251) as u8).collect::<Vec<u8>>();
        for (kind, channels) in [(Kind::Color, 3), (Kind::Relief, 4), (Kind::Surface, 3)] {
            let file = ktx2(&points(channels), 32, kind).unwrap();
            assert_eq!(file, ktx2(&points(channels), 32, kind).unwrap());
            let long = |at: usize| u64::from_le_bytes(file[at..at + 8].try_into().unwrap()) as usize;
            // Six tailles, de 32 à 1, rangées bout à bout de la plus petite à la plus grande, jusqu'à la fin.
            let mut end = file.len();
            for level in 0..6 {
                let (start, length) = (long(80 + level * 24), long(88 + level * 24));
                assert_eq!(start + length, end, "{kind:?}, taille {level}");
                end = start;
            }
            assert_eq!(long(64) + long(72), end, "{kind:?} : ce qui est commun à toutes les tailles vient juste avant");
        }
        assert!(ktx2(&points(3), 32, Kind::Relief).is_err());
        assert!(ktx2(&[0; 27], 3, Kind::Color).is_err());
    }
}
