//! Une pièce meublée dans la page (ADR-126) : `Room(label: "…", width: 5m, depth: 4m, children: [ Model(…) ])`.
//!
//! La page arrive avec la photo de chaque objet de la pièce : c'est ce que garde un navigateur sans
//! JavaScript ou sans carte graphique, et ce que lit un lecteur d'écran. Quand la pièce approche de
//! l'écran, `web/room.js` la bâtit et la meuble, à la place des photos. Où se pose chaque objet se calcule
//! là-bas (`scene.rs`, `Room::settle`) : cela dépend de sa forme.
//!
//! Avec un `Visitor` parmi ses enfants (ADR-127), on y entre et on y marche : `visitor.rs` et `web/visitor.js`.

use crate::flat::escape;
use crate::holo::{Block, Error, Value};

pub const PARAMS: &[&str] = &["name", "label", "width", "depth", "height", "floor", "walls", "children"];
/// Ce qui pose un `Model` dans une pièce.
pub const PLACE: &[&str] = &["at", "turn", "on"];
pub const VISITOR: &[&str] = &["at", "avatar", "view"];

/// Chaque avatar se télécharge avec la pièce.
const AVATARS_MAX: usize = 6;

const THINGS_MAX: usize = 40;
/// En mètres : les côtés permis, ceux que `web.rs` accepte aussi.
const SIDES: std::ops::RangeInclusive<f64> = 1.0..=50.0;
const HEIGHT: f64 = 2.5;
const WALLS: &str = "#ddd6cb";
const FLOOR: &str = "#9a7b58";

/// Un objet posé : son fichier sans la fin, son nom pour qui ne le voit pas, et sa place.
struct Thing {
    stem: String,
    label: String,
    at: [f64; 2],
    up: Option<f64>,
    turn: f64,
    on: Option<usize>,
}

/// Une longueur en mètres : `1.5m`, `40cm`, ou `0`.
fn metres(value: &Value) -> Option<f64> {
    match value {
        Value::Integer(0) => Some(0.0),
        Value::Number { value, unit: Some(unit), .. } if unit == "m" => Some(*value),
        Value::Number { value, unit: Some(unit), .. } if unit == "cm" => Some(*value / 100.0),
        _ => None,
    }
}

pub fn html(block: &Block, classes: &str, name: &str, base: &str, french: bool) -> Result<String, Error> {
    let refused = |message: String| Error { message, pos: block.pos };
    if block.arguments.iter().any(|a| a.name.is_none()) {
        return Err(refused("chaque paramètre de « Room » est nommé : Room(label: \"Mon salon\", width: 5m, depth: 4m, children: [ … ])".into()));
    }
    let label = crate::model::label_of(block).map_err(refused)?;
    let side = |name: &str, standard: Option<f64>| match block.argument(name) {
        None => standard.ok_or_else(|| refused(format!("« Room » attend « {name} » : elle se mesure en mètres, comme width: 5m, depth: 4m"))),
        Some(a) => metres(&a.value).filter(|side| SIDES.contains(side)).ok_or_else(|| Error { message: format!("« Room({name}: …) » se mesure en mètres, de 1m à 50m, comme {name}: 4m"), pos: a.pos }),
    };
    let (width, depth, height) = (side("width", None)?, side("depth", None)?, side("height", Some(HEIGHT))?);
    // Une couleur pleine : un mur ne laisse pas voir à travers lui.
    let plain = |value: &str| crate::styles::is_color(value) && value.len() != 9 && value != "transparent";
    let walls = match block.argument("walls") {
        None => WALLS,
        Some(a) => match &a.value {
            Value::Text(color) if plain(color) => color,
            _ => return Err(Error { message: "« Room(walls: …) » attend une couleur entre guillemets, comme walls: \"#d8cfc2\"".into(), pos: a.pos }),
        },
    };
    let (floor, tiles) = match block.argument("floor") {
        None => (FLOOR, None),
        Some(a) => match &a.value {
            Value::Text(color) if plain(color) => (color.as_str(), None),
            Value::Text(file) if crate::model::is_prepared(file) => (FLOOR, Some(file.trim_end_matches(".holo3d"))),
            _ => return Err(Error { message: "« Room(floor: …) » attend un sol préparé par « holo prepare », comme floor: \"parquet.holo3d\", ou une couleur, comme floor: \"#9a7b58\"".into(), pos: a.pos }),
        },
    };
    let (models, visitor) = children(block)?;
    let things = things(block, &models, [width, depth])?;
    let text = |stem: &str| crate::json_text(&format!("{base}{stem}"));
    let number = |n: Option<f64>| n.map_or("null".into(), |n| format!("{}", (n * 1e4).round() / 1e4));
    let list: Vec<String> = things.iter().map(|t| format!("[{},{},{},{},{},{}]", text(&t.stem), number(Some(t.at[0])), number(Some(t.at[1])), number(t.up), number(Some(t.turn)), t.on.map_or("null".into(), |on| on.to_string()))).collect();
    let (guest, words, how) = match visitor.map(|visitor| guest(visitor, [width, depth])).transpose()? {
        None => (String::new(), String::new(), crate::model::how(french)),
        Some(Guest { at, avatars, views }) => {
            let avatars: Vec<String> = avatars.into_iter().map(|avatar| avatar.map_or("null".into(), text)).collect();
            (format!(",\"visitor\":{{\"at\":[{},{}],\"avatars\":[{}],\"views\":[\"{}\"]}}", number(Some(at[0])), number(Some(at[1])), avatars.join(","), views.join("\",\"")), format!(" data-visit=\"{}\"", escape(visit_words(french))), how_to_enter(french))
        }
    };
    let room = format!("{{\"size\":[{width},{depth},{height}],\"walls\":\"{walls}\",\"floor\":\"{floor}\",\"tiles\":{},\"things\":[{}]{guest}}}", tiles.map_or("null".into(), text), list.join(","));
    let photos: String = things.iter().map(|t| format!("<li><img src=\"{}{}.jpg\" alt=\"{}\" loading=\"lazy\" decoding=\"async\"></li>", escape(base), escape(&t.stem), escape(&t.label))).collect();
    let across = (things.len() as f64).sqrt().ceil();
    Ok(format!(
        "<div class=\"{classes}\"{name} data-room=\"{}\"{}{words}><ul class=\"holo-room-things\" role=\"list\" style=\"--holo-across:{across}\">{photos}</ul><p class=\"holo-model-how\" hidden>{}</p></div>",
        escape(&room),
        crate::model::words(label, french),
        how,
    ))
}

/// Sous une pièce où l'on entre.
fn how_to_enter(french: bool) -> &'static str {
    if french {
        "Touche la pièce pour y entrer, glisse pour la tourner. Au clavier : Entrée, les flèches, + et −."
    } else {
        "Tap the room to walk in, drag to turn it. On a keyboard: Enter, the arrows, + and −."
    }
}

/// Ce que `web/visitor.js` dit au visiteur : le bouton qui ouvre, le mode d'emploi au doigt puis à la souris et
/// au clavier, ses deux ronds et leurs flèches (haut, droite, bas, gauche), ses deux vues, ses avatars, et ce qu'entend celui qui ne voit pas la pièce.
fn visit_words(french: bool) -> &'static str {
    if french {
        r#"{"enter":"Entrer dans la pièce","touch":"Le rond de gauche te fait marcher. Celui de droite tourne la vue.","keys":"Le rond de gauche te fait marcher, celui de droite tourne la vue. Au clavier : ↑ ↓, et ← →.","walk":["Marcher","Avancer","Aller à droite","Reculer","Aller à gauche"],"look":["Regarder","Regarder en haut","Regarder à droite","Regarder en bas","Regarder à gauche"],"zoom":["Se rapprocher","S'éloigner"],"behind":"Me voir de dos","eyes":"Voir par mes yeux","avatar":"Changer d'avatar","worn":"Avatar {} sur {}","point":"Un point lumineux","go":"Aller vers","there":"Te voilà devant : {}"}"#
    } else {
        r#"{"enter":"Walk into the room","touch":"The left pad makes you walk. The right one turns the view.","keys":"The left pad makes you walk, the right one turns the view. On a keyboard: ↑ ↓, and ← →.","walk":["Walk","Go forward","Go right","Go back","Go left"],"look":["Look","Look up","Look right","Look down","Look left"],"zoom":["Come closer","Move away"],"behind":"See me from behind","eyes":"See through my eyes","avatar":"Change avatar","worn":"Avatar {} of {}","point":"A point of light","go":"Go to","there":"You are in front of: {}"}"#
    }
}

/// Le visiteur, tel que l'auteur l'attend : où il arrive, les avatars qu'il peut porter (rien : comme il est),
/// et d'où il voit ; les premiers en arrivant.
struct Guest<'a> {
    at: [f64; 2],
    avatars: Vec<Option<&'a str>>,
    views: Vec<&'static str>,
}

fn guest(block: &Block, sides: [f64; 2]) -> Result<Guest<'_>, Error> {
    if block.arguments.iter().any(|a| a.name.is_none()) {
        return Err(Error { message: "chaque paramètre de « Visitor » est nommé : Visitor(at: [0m, 1m])".into(), pos: block.pos });
    }
    let (at, up) = place(block, sides)?;
    let at_pos = block.argument("at").map_or(block.pos, |a| a.pos);
    if block.argument("at").is_none() || up.is_some() {
        return Err(Error { message: "« Visitor » attend « at », l'endroit du sol où il arrive, vers la droite puis vers nous, depuis le milieu de la pièce : at: [0m, 1m]".into(), pos: at_pos });
    }
    // Une valeur seule, ou plusieurs entre crochets.
    let several = |value: &'_ Value| -> Vec<Value> { match value { Value::List(list) => list.clone(), one => vec![one.clone()] } };
    let avatars = match block.argument("avatar") {
        None => vec![None],
        Some(a) => {
            let refused = |message: String| Error { message, pos: a.pos };
            let list: Vec<&Value> = match &a.value { Value::List(list) => list.iter().collect(), one => vec![one] };
            let mut avatars = Vec::new();
            for value in list {
                let avatar = match value {
                    Value::Name(own) if own == "own" => None,
                    Value::Text(file) if crate::model::is_prepared(file) => Some(file.trim_end_matches(".holo3d")),
                    _ => return Err(refused("« Visitor(avatar: …) » attend un objet préparé par « holo prepare », comme avatar: \"enqueteur.holo3d\", ou own : chacun vient comme il est ; une liste laisse choisir : avatar: [own, \"enqueteur.holo3d\"]".into())),
                };
                if avatars.contains(&avatar) {
                    return Err(refused("« Visitor(avatar: […]) » : chaque avatar s'écrit une fois".into()));
                }
                avatars.push(avatar);
            }
            if avatars.is_empty() || avatars.len() > AVATARS_MAX {
                return Err(refused(format!("« Visitor(avatar: […]) » laisse choisir entre {AVATARS_MAX} avatars au plus : chacun se télécharge avec la pièce")));
            }
            avatars
        }
    };
    let views = match block.argument("view") {
        None => vec!["behind"],
        Some(a) => {
            let views: Option<Vec<&'static str>> = several(&a.value).iter().map(|value| match value { Value::Name(view) => ["behind", "eyes"].into_iter().find(|known| known == view), _ => None }).collect();
            views.filter(|views| matches!(views[..], [_]) || matches!(views[..], [one, other] if one != other)).ok_or_else(|| Error { message: "« Visitor(view: …) » dit d'où l'on voit la pièce : behind, derrière le visiteur, ou eyes, par ses yeux ; les deux entre crochets, et un bouton passe de l'une à l'autre : view: [behind, eyes]".into(), pos: a.pos })?
        }
    };
    Ok(Guest { at, avatars, views })
}

/// Les objets de la pièce, et celui qui la visite.
fn children(block: &Block) -> Result<(Vec<&Block>, Option<&Block>), Error> {
    let awaited = || Error { message: "« Room » attend ses objets : children: [ Model(source: \"canape.holo3d\", label: \"Un canapé\", at: [0m, -1m]) ]".into(), pos: block.pos };
    let Some((Value::List(list), pos)) = block.argument("children").map(|a| (&a.value, a.pos)) else { return Err(awaited()) };
    let (mut models, mut visitor) = (Vec::new(), None);
    for value in list {
        match value {
            Value::Block(model) if model.name == "Model" => models.push(model),
            Value::Block(other) if other.name == "Visitor" => {
                if visitor.replace(other).is_some() {
                    return Err(Error { message: "un seul « Visitor » par pièce : c'est la personne devant l'écran, et chacune a le sien".into(), pos: other.pos });
                }
            }
            Value::Block(other) => return Err(Error { message: format!("« Room » ne contient que des « Model » et un « Visitor » : « {} » va dans la page, à côté de la pièce", other.name), pos: other.pos }),
            _ => return Err(Error { message: "« Room » ne contient que des « Model » et un « Visitor » : un texte va dans la page, à côté de la pièce".into(), pos }),
        }
    }
    if models.is_empty() { Err(awaited()) } else { Ok((models, visitor)) }
}

/// Où se pose un `Model` ou un `Visitor` (`at:`) : vers la droite, vers nous, et la hauteur si elle est dite.
fn place(block: &Block, [width, depth]: [f64; 2]) -> Result<([f64; 2], Option<f64>), Error> {
    let kind = &block.name;
    let Some(a) = block.argument("at") else { return Ok(([0.0; 2], None)) };
    let numbers: Option<Vec<f64>> = match &a.value { Value::List(list) => list.iter().map(metres).collect(), _ => None };
    let numbers = numbers.filter(|n| n.len() == 2 || n.len() == 3).ok_or_else(|| Error { message: format!("« {kind}(at: …) » attend deux longueurs, vers la droite puis vers nous, depuis le milieu de la pièce : at: [1m, -1.5m]{}", if kind == "Model" { " ; une troisième dit la hauteur : at: [1m, -2m, 1.4m]" } else { "" }), pos: a.pos })?;
    for (value, (side, word)) in numbers.iter().zip([(width, "largeur"), (depth, "profondeur")]) {
        if value.abs() > side / 2.0 {
            return Err(Error { message: format!("« at: » sort de la pièce : elle a {side}m de {word}, donc de -{0}m à {0}m depuis son milieu", side / 2.0), pos: a.pos });
        }
    }
    if numbers.get(2).is_some_and(|up| !(0.0..=50.0).contains(up)) {
        return Err(Error { message: format!("« {kind}(at: …) » : la troisième longueur est une hauteur, de 0m à 50m"), pos: a.pos });
    }
    Ok(([numbers[0], numbers[1]], numbers.get(2).copied()))
}

/// Les objets de la pièce, ceux qui en portent d'autres d'abord.
fn things(block: &Block, models: &[&Block], sides: [f64; 2]) -> Result<Vec<Thing>, Error> {
    if models.len() > THINGS_MAX {
        return Err(Error { message: format!("« Room » contient {THINGS_MAX} objets au plus, pour qu'un téléphone puisse la dessiner ; celle-ci en a {}", models.len()), pos: block.pos });
    }
    let mut placed = Vec::new();
    for (i, model) in models.iter().enumerate() {
        let refused = |message: String| Error { message, pos: model.pos };
        if let Some(a) = model.arguments.iter().find(|a| a.name.as_deref().is_none_or(|name| !["name", "source", "label"].contains(&name) && !PLACE.contains(&name))) {
            return Err(Error { message: format!("dans une « Room », un « Model » prend name, source, label, at, turn et on ; pas « {} »", a.name.as_deref().unwrap_or("un texte sans nom")), pos: a.pos });
        }
        let named = |name: &str| models.iter().position(|m| crate::rules::name_of(m) == Some(name));
        let on = match model.argument("on") {
            None => None,
            Some(a) => {
                let Value::Name(name) = &a.value else { return Err(Error { message: "« Model(on: …) » attend le nom d'un autre objet de la pièce, sans guillemets, comme on: Table".into(), pos: a.pos }) };
                Some(named(name).filter(|on| *on != i).ok_or_else(|| Error { message: format!("« on: {name} » : aucun autre objet de cette pièce ne s'appelle ainsi ; donne-lui son nom, comme Model(name: {name}, …)"), pos: a.pos })?)
            }
        };
        if crate::rules::name_of(model).is_some_and(|name| named(name) != Some(i)) {
            return Err(refused(format!("deux objets de cette pièce s'appellent « {} » : « on: » ne saurait pas lequel choisir", crate::rules::name_of(model).unwrap_or_default())));
        }
        let (at, up) = place(model, sides)?;
        let turn = match model.argument("turn").map(|a| (&a.value, a.pos)) {
            None => 0.0,
            Some((Value::Number { value, unit: Some(unit), .. }, _)) if unit == "deg" && value.abs() <= 360.0 => *value,
            Some((_, pos)) => return Err(Error { message: "« Model(turn: …) » attend un angle de -360deg à 360deg, dans le sens des aiguilles d'une montre vu d'en haut, comme turn: 90deg".into(), pos }),
        };
        let stem = crate::model::source_of(model).map_err(refused)?.trim_end_matches(".holo3d").to_string();
        placed.push(Thing { stem, label: crate::model::label_of(model).map_err(refused)?.to_string(), at, up, turn, on });
    }
    // Celui qui porte arrive avant ce qu'il porte ; sinon, l'ordre de l'auteur.
    let mut order: Vec<usize> = Vec::new();
    while order.len() < placed.len() {
        let ready = |i: &usize| !order.contains(i) && placed[*i].on.is_none_or(|on| order.contains(&on));
        match (0..placed.len()).find(ready) {
            Some(i) => order.push(i),
            None => return Err(Error { message: "« on: » tourne en rond : deux objets ne peuvent pas être posés l'un sur l'autre".into(), pos: block.pos }),
        }
    }
    let mut things: Vec<Option<Thing>> = placed.into_iter().map(Some).collect();
    Ok(order.iter().filter_map(|i| things[*i].take()).map(|thing| Thing { on: thing.on.and_then(|on| order.iter().position(|i| *i == on)), ..thing }).collect())
}

#[cfg(test)]
mod tests {
    fn refused(room: &str) -> String {
        crate::check_page(&format!("Page(children: [ {room} ])")).unwrap_err().to_string()
    }
    fn page(room: &str) -> String {
        crate::flat_view(&format!("Page(children: [ {room} ])"), "/maison/").unwrap().replace("&quot;", "\"")
    }

    #[test]
    fn a_room_arrives_as_the_photos_of_its_things() {
        let html = page("Room(name: Home, label: \"Mon <salon>\", width: 5m, depth: 400cm, height: 2.6m, floor: \"sols/parquet.holo3d\", walls: \"#d8cfc2\", children: [ \
            Model(source: \"vase.holo3d\", label: \"Un vase\", on: Table, at: [30cm, 0m]), \
            Model(source: \"canape.holo3d\", label: \"Un canapé\", at: [0.35m, -2m], turn: 180deg), \
            Model(name: Table, source: \"table.holo3d\", label: \"Une table\"), \
            Model(source: \"tableau.holo3d\", label: \"Un tableau\", at: [-1m, -2m, 1.4m], turn: -90deg), \
            Model(source: \"vase.holo3d\", label: \"Un autre vase\", at: [1m, 1m]) ])");
        assert!(html.contains("<div class=\"holo-Room\" data-name=\"Home\" data-room=\"{\"size\":[5,4,2.6],\"walls\":\"#d8cfc2\",\"floor\":\"#9a7b58\",\"tiles\":\"/maison/sols/parquet\",\"things\":["), "{html}");
        // La table arrive avant le vase qu'elle porte ; sinon, l'ordre de l'auteur.
        assert!(html.contains("\"things\":[[\"/maison/canape\",0.35,-2,null,180,null],[\"/maison/table\",0,0,null,0,null],[\"/maison/vase\",0.3,0,null,0,1],[\"/maison/tableau\",-1,-2,1.4,-90,null],[\"/maison/vase\",1,1,null,0,null]]}\" data-label=\"Mon &lt;salon&gt;\" data-open=\"Agrandir\""), "{html}");
        assert!(html.contains("<ul class=\"holo-room-things\" role=\"list\" style=\"--holo-across:3\"><li><img src=\"/maison/canape.jpg\" alt=\"Un canapé\" loading=\"lazy\" decoding=\"async\"></li>"), "{html}");
        assert_eq!(html.matches("<li><img").count(), 5);
        assert!(!html.contains("<canvas") && !html.contains("data-live"), "sans JavaScript, seulement les photos");
        // La forme la plus courte.
        let html = page("Room(label: \"Une pièce\", width: 3m, depth: 3m, children: [ Model(source: \"a.holo3d\", label: \"A\") ])");
        assert!(html.contains("{\"size\":[3,3,2.5],\"walls\":\"#ddd6cb\",\"floor\":\"#9a7b58\",\"tiles\":null,\"things\":[[\"/maison/a\",0,0,null,0,null]]}"), "{html}");
        assert!(page("Room(label: \"x\", width: 3m, depth: 3m, floor: \"white\", children: [ Model(source: \"a.holo3d\", label: \"A\") ])").contains("\"floor\":\"white\""));
    }

    #[test]
    fn a_room_refuses_with_its_reason() {
        let with = |settings: &str, things: &str| format!("Room(label: \"x\", width: 5m, depth: 4m{settings}, children: [ {things} ])");
        let model = |place: &str| format!("Model(source: \"a.holo3d\", label: \"A\"{place})");
        for (room, why) in [
            ("Room(width: 5m, depth: 4m, children: [ Model(source: \"a.holo3d\", label: \"A\") ])".to_string(), "« Room » attend « label »"),
            ("Room(label: \"x\", depth: 4m, children: [ Model(source: \"a.holo3d\", label: \"A\") ])".into(), "attend « width »"),
            ("Room(label: \"x\", width: 500px, depth: 4m, children: [ Model(source: \"a.holo3d\", label: \"A\") ])".into(), "se mesure en mètres"),
            ("Room(label: \"x\", width: 5m, depth: 60m, children: [ Model(source: \"a.holo3d\", label: \"A\") ])".into(), "de 1m à 50m"),
            ("Room(label: \"x\", width: 5m, depth: 4m)".into(), "attend ses objets"),
            (with("", ""), "attend ses objets"),
            (with(", walls: \"#12345678\"", &model("")), "« Room(walls: …) » attend une couleur"),
            (with(", floor: \"parquet.jpg\"", &model("")), "préparé par « holo prepare »"),
            (with(", light: 3", &model("")), "« light »"),
            (with("", "P(\"Bonjour\")"), "« P » va dans la page"),
            (with("", "\"Bonjour\""), "un texte va dans la page"),
            (with("", &model(", through: all")), "pas « through »"),
            (with("", &model(", at: [1m]")), "deux longueurs"),
            (with("", &model(", at: [10px, 20px]")), "deux longueurs"),
            (with("", &model(", at: [2.6m, 0m]")), "elle a 5m de largeur, donc de -2.5m à 2.5m"),
            (with("", &model(", at: [0m, -3m]")), "elle a 4m de profondeur"),
            (with("", &model(", at: [0m, 0m, -1m]")), "est une hauteur"),
            (with("", &model(", turn: 2")), "attend un angle"),
            (with("", &model(", on: \"Table\"")), "sans guillemets"),
            (with("", &model(", on: Table")), "ne s'appelle ainsi"),
            (with("", &model(", name: Table, on: Table")), "aucun autre objet"),
            (with("", &format!("{}, {}", model(", name: A, on: B"), model(", name: B, on: A"))), "tourne en rond"),
            (with("", &format!("{}, {}", model(", name: A"), model(", name: A"))), "« A »"),
            (with("", "Model(source: \"a.glb\", label: \"A\")"), "holo prepare"),
            (with("", "Model(source: \"a.holo3d\")"), "« Model » attend « label »"),
            (with("", &vec![model(""); 41].join(", ")), "40 objets au plus"),
            (with("", "Visitor(at: [0m, 1m])"), "attend ses objets"),
            (with("", &format!("{}, Visitor(at: [0m, 1m]), Visitor(at: [1m, 1m])", model(""))), "un seul « Visitor » par pièce"),
            ("Visitor(at: [0m, 1m])".into(), "il se met dans une « Room »"),
        ] {
            let said = refused(&room);
            assert!(said.contains(why), "{room} : {said}");
        }
        for (visitor, why) in [
            ("", "attend « at »"),
            ("at: [0m, 1m, 1m]", "l'endroit du sol"),
            ("at: [1, 2]", "« Visitor(at: …) » attend deux longueurs"),
            ("at: [3m, 0m]", "elle a 5m de largeur"),
            ("at: [0m, 1m], turn: 90deg", "« turn »"),
            ("at: [0m, 1m], label: \"Moi\"", "« label »"),
            ("at: [0m, 1m], avatar: \"moi.glb\"", "holo prepare"),
            ("at: [0m, 1m], avatar: mine", "ou own"),
            ("at: [0m, 1m], avatar: [own, own]", "s'écrit une fois"),
            ("at: [0m, 1m], avatar: []", "6 avatars au plus"),
            ("at: [0m, 1m], avatar: [own, \"a.holo3d\", \"b.holo3d\", \"c.holo3d\", \"d.holo3d\", \"e.holo3d\", \"f.holo3d\"]", "6 avatars au plus"),
            ("at: [0m, 1m], view: top", "behind, derrière le visiteur"),
            ("at: [0m, 1m], view: [eyes, eyes]", "behind, derrière le visiteur"),
            ("at: [0m, 1m], view: []", "behind, derrière le visiteur"),
        ] {
            let said = refused(&with("", &format!("{}, Visitor({visitor})", model(""))));
            assert!(said.contains(why), "Visitor({visitor}) : {said}");
        }
    }

    #[test]
    fn a_room_with_a_visitor_says_how_to_walk_in() {
        let visited = |visitor: &str| page(&format!("Room(label: \"Une pièce\", width: 3m, depth: 3m, children: [ Visitor({visitor}), Model(source: \"a.holo3d\", label: \"A\") ])"));
        let html = visited("at: [0m, 1m]");
        // Le visiteur n'est pas un objet de la pièce : ni photo, ni place parmi eux.
        assert!(html.contains("\"things\":[[\"/maison/a\",0,0,null,0,null]],\"visitor\":{\"at\":[0,1],\"avatars\":[null],\"views\":[\"behind\"]}}\" data-label"), "{html}");
        assert_eq!(html.matches("<li><img").count(), 1);
        assert!(html.contains("Touche la pièce pour y entrer") && html.contains("data-visit=\"{\"enter\":\"Entrer dans la pièce\""), "{html}");
        let html = visited("at: [-50cm, 1m], avatar: [\"gens/enqueteur.holo3d\", own], view: [eyes, behind]");
        assert!(html.contains("\"visitor\":{\"at\":[-0.5,1],\"avatars\":[\"/maison/gens/enqueteur\",null],\"views\":[\"eyes\",\"behind\"]}}"), "{html}");
        assert!(visited("at: [0, 0], avatar: own, view: eyes").contains("\"avatars\":[null],\"views\":[\"eyes\"]"));
        let english = crate::flat_view("Page(lang: \"en\", children: [ Room(label: \"x\", width: 3m, depth: 3m, children: [ Model(source: \"a.holo3d\", label: \"A\"), Visitor(at: [0m, 1m]) ]) ])", "").unwrap();
        assert!(english.contains("Tap the room to walk in") && english.contains("Walk into the room"));
        // Ses mots se lisent dans la page.
        for french in [true, false] {
            let words = serde_json::from_str::<serde_json::Value>(super::visit_words(french)).unwrap();
            assert_eq!(words.as_object().unwrap().len(), 13);
            // Un rond : son nom, puis ses quatre flèches.
            assert_eq!(["walk", "look", "zoom"].map(|name| words[name].as_array().unwrap().len()), [5, 5, 2]);
        }
    }
}
