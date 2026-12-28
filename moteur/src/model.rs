//! Un objet en trois dimensions dans la page (ADR-123) : `Model(source: "chaise.holo3d", label: "…")`.
//!
//! La page arrive avec la photo de l'objet : c'est ce que garde un navigateur sans JavaScript ou sans
//! carte graphique. Quand l'objet approche de l'écran, `web/model.js` le télécharge et le pose à la
//! place de sa photo ; le visiteur le tourne et s'en approche. À côté du fichier, `holo prepare` a
//! écrit les autres : la photo (`chaise.jpg`), le même objet en léger (`chaise.light.holo3d`) et, si le
//! modèle a des images assez fines, en plus net pour qui s'en approche (`chaise.fine.holo3d`).

use crate::flat::{escape, path_on};
use crate::holo::{Block, Error, Value};
use crate::solid::Sides;

/// La description, au plus : une phrase, lue d'un trait.
const LABEL_MAX: usize = 200;

pub fn html(block: &Block, classes: &str, name: &str, base: &str, french: bool) -> Result<String, Error> {
    let refused = |message: String| Error { message, pos: block.pos };
    if block.arguments.iter().any(|a| a.name.is_none()) {
        return Err(refused("chaque paramètre de « Model » est nommé : Model(source: \"chaise.holo3d\", label: \"Une chaise en bois\")".into()));
    }
    if let Some(place) = block.arguments.iter().find(|a| a.name.as_deref().is_some_and(|name| crate::room::PLACE.contains(&name))) {
        return Err(Error { message: format!("« {}: » pose un objet dans une pièce : mets ce « Model » dans Room(width: 5m, depth: 4m, children: [ … ])", place.name.as_deref().unwrap_or_default()), pos: place.pos });
    }
    let source = source_of(block).map_err(refused)?;
    let label = label_of(block).map_err(refused)?;
    let through = through(block).map_err(refused)?;
    let (base, words, how, label) = (escape(base), words(label, french), how(french), escape(label));
    let stem = escape(source.trim_end_matches(".holo3d"));
    // Sa matière se traverse (ADR-124) : par où, et ce que dit le panneau pendant la traversée.
    let through = through.map_or(String::new(), |sides| {
        let (inside, exit, beyond) = if french { ("Tu traverses la matière", "sortie : {}", "Te voilà de l'autre côté") } else { ("Going through the matter", "way out: {}", "You are on the other side") };
        format!(" data-through=\"{sides}\" data-inside=\"{inside}\" data-exit=\"{exit}\" data-beyond=\"{beyond}\"")
    });
    Ok(format!(
        "<div class=\"{classes}\"{name} data-model=\"{base}{stem}\"{words}{through}><img class=\"holo-model-photo\" src=\"{base}{stem}.jpg\" alt=\"{label}\" loading=\"lazy\" decoding=\"async\"><p class=\"holo-model-how\" hidden>{how}</p></div>"
    ))
}

/// Un fichier fait par `holo prepare`, rangé à côté de la page.
pub fn is_prepared(file: &str) -> bool {
    path_on(file) && !file.ends_with(".light.holo3d") && !file.ends_with(".fine.holo3d") && file.strip_suffix(".holo3d").is_some_and(|stem| !stem.is_empty() && !stem.ends_with('/'))
}

pub fn source_of(block: &Block) -> Result<&str, String> {
    match block.argument("source").map(|a| &a.value) {
        Some(Value::Text(file)) if is_prepared(file) => Ok(file),
        Some(Value::Text(file)) if [".glb", ".gltf", ".fbx", ".obj", ".stl", ".blend"].iter().any(|end| file.to_ascii_lowercase().ends_with(end)) => {
            Err(format!("« {file} » n'est pas encore prêt pour une page : prépare-le avec « holo prepare modele.glb chaise.holo3d », puis écris source: \"chaise.holo3d\" (un autre format s'enregistre d'abord en .glb, par exemple avec Blender)"))
        }
        _ => Err("« Model » attend « source » : un objet rangé à côté du fichier, fait par « holo prepare », comme source: \"chaise.holo3d\"".into()),
    }
}

/// Ce que montre un `Model` ou une `Room`, pour qui ne le voit pas.
pub fn label_of(block: &Block) -> Result<&str, String> {
    let kind = &block.name;
    let label = match block.argument("label").map(|a| &a.value) {
        Some(Value::Text(label)) if !label.trim().is_empty() => label,
        _ if kind == "Room" => return Err("« Room » attend « label » : ce qu'est la pièce, pour qui ne la voit pas, comme label: \"Mon salon\"".into()),
        _ => return Err("« Model » attend « label » : ce qu'est l'objet, pour qui ne le voit pas, comme label: \"Une chaise à bascule en bois\"".into()),
    };
    if label.chars().count() > LABEL_MAX || label.contains('\n') {
        return Err(format!("« {kind}(label: …) » est un texte d'une ligne, de {LABEL_MAX} caractères au plus"));
    }
    if label.contains('{') {
        return Err(format!("« {kind}(label: …) » est un texte fixe : il ne montre pas de valeur « {{…}} »"));
    }
    Ok(label)
}

/// Ce que `web/model.js` dit au visiteur : le nom de l'objet, ses boutons, et la matière vue de près.
pub fn words(label: &str, french: bool) -> String {
    let (open, close, matter, point) = if french { ("Agrandir", "Fermer", "Dans la matière", "un point : {} mm") } else { ("Enlarge", "Close", "Inside the matter", "one point: {} mm") };
    format!(" data-label=\"{}\" data-open=\"{open}\" data-close=\"{close}\" data-matter=\"{matter}\" data-point=\"{point}\"", escape(label))
}

/// Le mode d'emploi, montré jusqu'au premier geste.
pub fn how(french: bool) -> &'static str {
    if french {
        "Touche pour agrandir, glisse pour tourner, pince pour t'approcher. Au clavier : Entrée, les flèches, + et −."
    } else {
        "Tap to enlarge, drag to turn, pinch to get closer. On a keyboard: Enter, the arrows, + and −."
    }
}

/// `through: all`, ou les côtés par où l'on entre dans la matière : `through: top`, `through: [left, right]`.
fn through(block: &Block) -> Result<Option<String>, String> {
    let Some(argument) = block.argument("through") else { return Ok(None) };
    let words: Option<Vec<&str>> = match &argument.value {
        Value::Name(word) if word == "all" => Some(vec!["all"]),
        Value::Name(side) => Some(vec![side]),
        Value::List(sides) => sides.iter().map(|side| match side { Value::Name(side) => Some(side.as_str()), _ => None }).collect(),
        _ => None,
    };
    let words = words.filter(|words| !words.is_empty() && (words[..] == ["all"] || words.iter().enumerate().all(|(i, word)| Sides::NAMES.contains(word) && !words[..i].contains(word))));
    words.map(|words| Some(words.join(" "))).ok_or_else(|| "« Model(through: …) » dit par où l'on peut traverser l'objet : all, de partout, ou des côtés de l'objet vu de face, chacun une fois, parmi top, bottom, left, right, front et back, comme through: [top, bottom]. Sans « through », sa matière reste pleine".into())
}

#[cfg(test)]
mod tests {
    fn refused(model: &str) -> String {
        crate::check_page(&format!("Page(children: [ {model} ])")).unwrap_err().to_string()
    }

    #[test]
    fn a_model_arrives_as_its_photo() {
        let html = crate::flat_view("Page(children: [ Model(name: Chair, source: \"meubles/chaise.holo3d\", label: \"Une chaise d'été <en> bois\") ])", "/boutique/").unwrap();
        assert!(html.contains("<div class=\"holo-Model\" data-name=\"Chair\" data-model=\"/boutique/meubles/chaise\" data-label=\"Une chaise d'été &lt;en&gt; bois\" data-open=\"Agrandir\" data-close=\"Fermer\" data-matter=\"Dans la matière\" data-point=\"un point : {} mm\"><img class=\"holo-model-photo\" src=\"/boutique/meubles/chaise.jpg\" alt=\"Une chaise d'été &lt;en&gt; bois\" loading=\"lazy\" decoding=\"async\"><p class=\"holo-model-how\" hidden>Touche pour agrandir"), "{html}");
        assert!(!html.contains("<canvas") && !html.contains("data-live"), "sans JavaScript, seulement la photo ; sans moteur de page à attendre");
        assert!(crate::flat_view("Page(lang: \"en\", children: [ Model(source: \"a.holo3d\", label: \"A chair\") ])", "").unwrap().contains("Tap to enlarge"));
    }

    /// `through:` (ADR-124) : par où sa matière se traverse ; rien dans la page quand il n'y est pas.
    #[test]
    fn a_model_says_from_where_its_matter_can_be_crossed() {
        let page = |lang: &str, through: &str| crate::flat_view(&format!("Page({lang}children: [ Model(source: \"a.holo3d\", label: \"x\"{through}) ])"), "").unwrap();
        assert!(!page("", "").contains("data-through"));
        for (written, sides) in [("all", "all"), ("top", "top"), ("[top, bottom]", "top bottom"), ("[left, right, front, back]", "left right front back")] {
            let html = page("", &format!(", through: {written}"));
            assert!(html.contains(&format!("data-point=\"un point : {{}} mm\" data-through=\"{sides}\" data-inside=\"Tu traverses la matière\" data-exit=\"sortie : {{}}\" data-beyond=\"Te voilà de l'autre côté\"><img")), "{html}");
        }
        assert!(page("lang: \"en\", ", ", through: all").contains("data-inside=\"Going through the matter\""));
        for wrong in ["[]", "\"all\"", "true", "[all, top]", "[top, top]", "[top, under]", "sideways", "[\"top\"]", "2"] {
            let said = refused(&format!("Model(source: \"a.holo3d\", label: \"x\", through: {wrong})"));
            assert!(said.contains("through: [top, bottom]"), "{wrong} : {said}");
        }
    }

    #[test]
    fn a_model_refuses_with_its_reason() {
        for (model, why) in [
            ("Model(label: \"Une chaise\")", "attend « source »"),
            ("Model(source: \"chaise.holo3d\")", "attend « label »"),
            ("Model(source: \"chaise.holo3d\", label: \" \")", "attend « label »"),
            ("Model(source: \"chaise.holo3d\", label: \"Prix {n}\")", "texte fixe"),
            ("Model(source: \"chaise.glb\", label: \"x\")", "holo prepare"),
            ("Model(source: \"chaise.FBX\", label: \"x\")", "Blender"),
            ("Model(source: \"chaise.png\", label: \"x\")", "fait par « holo prepare »"),
            ("Model(source: \".holo3d\", label: \"x\")", "attend « source »"),
            ("Model(source: \"chaise.light.holo3d\", label: \"x\")", "attend « source »"),
            ("Model(source: \"chaise.fine.holo3d\", label: \"x\")", "attend « source »"),
            ("Model(source: \"../chaise.holo3d\", label: \"x\")", "attend « source »"),
            ("Model(source: \"https://x.fr/chaise.holo3d\", label: \"x\")", "attend « source »"),
            ("Model(\"chaise.holo3d\", label: \"x\")", "est nommé"),
            ("Model(source: \"chaise.holo3d\", label: \"x\", tilt: true)", "tilt"),
            ("Model(source: \"chaise.holo3d\", label: \"x\", turn: 90deg)", "pose un objet dans une pièce"),
            ("Model(source: \"chaise.holo3d\", label: \"x\", at: [0m, 0m])", "dans Room("),
        ] {
            let said = refused(model);
            assert!(said.contains(why), "{model} : {said}");
        }
        assert!(refused(&format!("Model(source: \"a.holo3d\", label: \"{}\")", "x".repeat(201))).contains("200 caractères"));
    }
}
