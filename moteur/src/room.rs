//! Une pièce meublée dans la page (ADR-126) : `Room(label: "…", width: 5m, depth: 4m, children: [ Model(…) ])`.
//!
//! La page arrive avec la photo de chaque objet de la pièce : c'est ce que garde un navigateur sans
//! JavaScript ou sans carte graphique, et ce que lit un lecteur d'écran. Quand la pièce approche de
//! l'écran, `web/room.js` la bâtit et la meuble, à la place des photos. Où se pose chaque objet se calcule
//! là-bas (`scene.rs`, `Room::settle`) : cela dépend de sa forme.

use crate::flat::escape;
use crate::holo::{Block, Error, Value};

pub const PARAMS: &[&str] = &["name", "label", "width", "depth", "height", "floor", "walls", "children"];
/// Ce qui pose un `Model` dans une pièce.
pub const PLACE: &[&str] = &["at", "turn", "on"];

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
    let things = things(block, [width, depth])?;
    let text = |stem: &str| crate::json_text(&format!("{base}{stem}"));
    let number = |n: Option<f64>| n.map_or("null".into(), |n| format!("{}", (n * 1e4).round() / 1e4));
    let list: Vec<String> = things.iter().map(|t| format!("[{},{},{},{},{},{}]", text(&t.stem), number(Some(t.at[0])), number(Some(t.at[1])), number(t.up), number(Some(t.turn)), t.on.map_or("null".into(), |on| on.to_string()))).collect();
    let room = format!("{{\"size\":[{width},{depth},{height}],\"walls\":\"{walls}\",\"floor\":\"{floor}\",\"tiles\":{},\"things\":[{}]}}", tiles.map_or("null".into(), text), list.join(","));
    let photos: String = things.iter().map(|t| format!("<li><img src=\"{}{}.jpg\" alt=\"{}\" loading=\"lazy\" decoding=\"async\"></li>", escape(base), escape(&t.stem), escape(&t.label))).collect();
    let across = (things.len() as f64).sqrt().ceil();
    Ok(format!(
        "<div class=\"{classes}\"{name} data-room=\"{}\"{}><ul class=\"holo-room-things\" role=\"list\" style=\"--holo-across:{across}\">{photos}</ul><p class=\"holo-model-how\" hidden>{}</p></div>",
        escape(&room),
        crate::model::words(label, french),
        crate::model::how(french),
    ))
}

/// Les objets de la pièce, ceux qui en portent d'autres d'abord.
fn things(block: &Block, [width, depth]: [f64; 2]) -> Result<Vec<Thing>, Error> {
    let models: Vec<&Block> = match block.argument("children").map(|a| (&a.value, a.pos)) {
        Some((Value::List(list), pos)) if !list.is_empty() => list.iter().map(|value| match value {
            Value::Block(model) if model.name == "Model" => Ok(model),
            Value::Block(other) => Err(Error { message: format!("« Room » ne contient que des « Model » : « {} » va dans la page, à côté de la pièce", other.name), pos: other.pos }),
            _ => Err(Error { message: "« Room » ne contient que des « Model » : un texte va dans la page, à côté de la pièce".into(), pos }),
        }).collect::<Result<_, _>>()?,
        _ => return Err(Error { message: "« Room » attend ses objets : children: [ Model(source: \"canape.holo3d\", label: \"Un canapé\", at: [0m, -1m]) ]".into(), pos: block.pos }),
    };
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
        let (at, up) = match model.argument("at") {
            None => ([0.0; 2], None),
            Some(a) => {
                let numbers: Option<Vec<f64>> = match &a.value { Value::List(list) => list.iter().map(metres).collect(), _ => None };
                let numbers = numbers.filter(|n| n.len() == 2 || n.len() == 3).ok_or_else(|| Error { message: "« Model(at: …) » attend deux longueurs, vers la droite puis vers nous, depuis le milieu de la pièce : at: [1m, -1.5m] ; une troisième dit la hauteur : at: [1m, -2m, 1.4m]".into(), pos: a.pos })?;
                for (value, (side, word)) in numbers.iter().zip([(width, "largeur"), (depth, "profondeur")]) {
                    if value.abs() > side / 2.0 {
                        return Err(Error { message: format!("« at: » sort de la pièce : elle a {side}m de {word}, donc de -{0}m à {0}m depuis son milieu", side / 2.0), pos: a.pos });
                    }
                }
                if numbers.get(2).is_some_and(|up| !(0.0..=50.0).contains(up)) {
                    return Err(Error { message: "« Model(at: …) » : la troisième longueur est une hauteur, de 0m à 50m".into(), pos: a.pos });
                }
                ([numbers[0], numbers[1]], numbers.get(2).copied())
            }
        };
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
        ] {
            let said = refused(&room);
            assert!(said.contains(why), "{room} : {said}");
        }
    }
}
