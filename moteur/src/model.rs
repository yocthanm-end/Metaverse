//! Un objet en trois dimensions dans la page (ADR-123) : `Model(source: "chaise.holo3d", label: "…")`.
//!
//! La page arrive avec la photo de l'objet : c'est ce que garde un navigateur sans JavaScript ou sans
//! carte graphique. Quand l'objet approche de l'écran, `web/model.js` le télécharge et le pose à la
//! place de sa photo ; le visiteur le tourne et s'en approche. À côté du fichier, `holo prepare` a
//! écrit les autres : la photo (`chaise.jpg`), le même objet en léger (`chaise.light.holo3d`) et, si le
//! modèle a des images assez fines, en plus net pour qui s'en approche (`chaise.fine.holo3d`).

use crate::flat::{escape, path_on};
use crate::holo::{Block, Error, Value};

/// La description, au plus : une phrase, lue d'un trait.
const LABEL_MAX: usize = 200;

pub fn html(block: &Block, classes: &str, name: &str, base: &str, french: bool) -> Result<String, Error> {
    let refused = |message: String| Error { message, pos: block.pos };
    if block.arguments.iter().any(|a| a.name.is_none()) {
        return Err(refused("chaque paramètre de « Model » est nommé : Model(source: \"chaise.holo3d\", label: \"Une chaise en bois\")".into()));
    }
    let source = match block.argument("source").map(|a| &a.value) {
        Some(Value::Text(file)) if path_on(file) && !file.ends_with(".light.holo3d") && !file.ends_with(".fine.holo3d") && file.strip_suffix(".holo3d").is_some_and(|stem| !stem.is_empty() && !stem.ends_with('/')) => file,
        Some(Value::Text(file)) if [".glb", ".gltf", ".fbx", ".obj", ".stl", ".blend"].iter().any(|end| file.to_ascii_lowercase().ends_with(end)) => {
            return Err(refused(format!("« {file} » n'est pas encore prêt pour une page : prépare-le avec « holo prepare modele.glb chaise.holo3d », puis écris source: \"chaise.holo3d\" (un autre format s'enregistre d'abord en .glb, par exemple avec Blender)")))
        }
        _ => return Err(refused("« Model » attend « source » : un objet rangé à côté du fichier, fait par « holo prepare », comme source: \"chaise.holo3d\"".into())),
    };
    let label = match block.argument("label").map(|a| &a.value) {
        Some(Value::Text(label)) if !label.trim().is_empty() => label,
        _ => return Err(refused("« Model » attend « label » : ce qu'est l'objet, pour qui ne le voit pas, comme label: \"Une chaise à bascule en bois\"".into())),
    };
    if label.chars().count() > LABEL_MAX || label.contains('\n') {
        return Err(refused(format!("« Model(label: …) » est un texte d'une ligne, de {LABEL_MAX} caractères au plus")));
    }
    if label.contains('{') {
        return Err(refused("« Model(label: …) » est un texte fixe : il ne montre pas de valeur « {…} »".into()));
    }
    let (how, open, close, matter, point) = if french {
        ("Touche pour agrandir, glisse pour tourner, pince pour t'approcher. Au clavier : Entrée, les flèches, + et −.", "Agrandir", "Fermer", "Dans la matière", "un point : {} mm")
    } else {
        ("Tap to enlarge, drag to turn, pinch to get closer. On a keyboard: Enter, the arrows, + and −.", "Enlarge", "Close", "Inside the matter", "one point: {} mm")
    };
    let (base, label) = (escape(base), escape(label));
    let stem = escape(source.trim_end_matches(".holo3d"));
    Ok(format!(
        "<div class=\"{classes}\"{name} data-model=\"{base}{stem}\" data-label=\"{label}\" data-open=\"{open}\" data-close=\"{close}\" data-matter=\"{matter}\" data-point=\"{point}\"><img class=\"holo-model-photo\" src=\"{base}{stem}.jpg\" alt=\"{label}\" loading=\"lazy\" decoding=\"async\"><p class=\"holo-model-how\" hidden>{how}</p></div>"
    ))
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
            ("Model(source: \"chaise.holo3d\", label: \"x\", turn: true)", "turn"),
        ] {
            let said = refused(model);
            assert!(said.contains(why), "{model} : {said}");
        }
        assert!(refused(&format!("Model(source: \"a.holo3d\", label: \"{}\")", "x".repeat(201))).contains("200 caractères"));
    }
}
