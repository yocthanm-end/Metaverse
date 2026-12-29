// Une pièce meublée (`Room`, ADR-126) : la bâtir, poser chaque objet à sa place, puis l'habiller de ses
// images, et suivre le garde des paliers. `web/model.js` s'occupe du reste, comme pour un objet seul. Rend, si
// la pièce se visite (`Visitor`, ADR-127), ce que `web/visitor.js` doit savoir d'elle.
import { download, isModest } from "/model.js";

// Une couleur de la page, quelle que soit sa forme, en #RRGGBB.
function hex(color) {
  const pen = document.createElement("canvas").getContext("2d");
  pen.fillStyle = color;
  pen.fillRect(0, 0, 1, 1);
  return `#${[...pen.getImageData(0, 0, 1, 1).data].slice(0, 3).map((c) => c.toString(16).padStart(2, "0")).join("")}`;
}

// `room` : ce que `src/room.rs` a écrit dans la page. Un objet : son fichier, sa place (vers la droite, vers
// nous, sa hauteur), de combien il tourne, et le rang de celui qui le porte, toujours avant lui dans la liste.
export async function showRoom(canvas, { engine, room, tier, signal }) {
  const modest = tier ? tier === "light" : await isModest();
  // Le même objet posé deux fois ne se télécharge qu'une.
  const files = new Map();
  const file = (stem) => {
    if (!files.has(stem)) files.set(stem, download(`${stem}${modest ? ".light" : ""}.holo3d`, signal));
    files.get(stem).catch(() => { /* celui qui l'attend le dira */ });
    return files.get(stem);
  };
  const { size: [width, depth, height], walls, floor, tiles, things, visitor } = room;
  const tiling = tiles ? file(tiles) : undefined;
  for (const [stem] of things) file(stem);
  for (const stem of visitor?.avatars ?? []) if (stem) file(stem);
  if (visitor) import("/visitor.js").catch(() => { /* on le dira en entrant */ });
  const { dress } = await import("/basis/images.js");
  // Trois décodeurs à la fois : l'un ne fait pas attendre les autres, et l'appareil garde de quoi vivre.
  const decoders = [0, 1, 2].map(() => Promise.resolve());
  const clothes = [];
  let turn = 0;
  const wear = ({ images, place }, skip = images.skip) => {
    const mine = turn++ % decoders.length;
    decoders[mine] = decoders[mine].then(() => signal?.aborted || dress({ ...images, skip }, (...ready) => { signal?.throwIfAborted(); return place(...ready); }));
  };
  const add = (images, place, again) => {
    if (!images) return;
    clothes.push({ images, place, again });
    wear(clothes.at(-1));
  };
  add(await engine.start_room(canvas, width, depth, height, hex(walls), hex(floor), await tiling, tier), engine.place_images, engine.await_images);
  const pieces = new Map();
  const piece = async (stem) => {
    if (!pieces.has(stem)) {
      const bytes = await file(stem);
      signal?.throwIfAborted();
      const { piece, images } = engine.add_piece(bytes);
      pieces.set(stem, piece);
      files.delete(stem);
      add(images, (...ready) => engine.dress_piece(piece, ...ready), () => engine.await_piece(piece));
    }
    return pieces.get(stem);
  };
  const placed = [];
  for (const [stem, right, front, up, degrees, on] of things) {
    placed.push(engine.put_piece(await piece(stem), right, front, up ?? undefined, degrees, on === null ? undefined : placed[on]));
  }
  // Un avatar est un objet comme un autre, que le visiteur porte ; `null` : il vient comme il est.
  const avatars = [];
  if (visitor) {
    engine.place_visitor(...visitor.at);
    for (const stem of visitor.avatars) avatars.push(stem ? engine.add_avatar(await piece(stem)) : undefined);
    engine.choose_avatar(avatars[0]);
  }
  engine.room_furnished();
  // Le garde change de palier : les images de chaque objet changent de taille avec lui.
  let [stale, busy] = [false, true];
  const follow = async () => {
    while (stale && !signal?.aborted) {
      stale = false;
      for (const one of clothes) {
        const skip = one.again();
        if (skip !== undefined) wear(one, skip);
      }
      await Promise.all(decoders);
    }
    busy = false;
  };
  engine.on_settings(() => {
    stale = true;
    if (!busy) { busy = true; follow(); }
  });
  await Promise.all(decoders);
  follow();
  return visitor && { places: placed, avatars, views: visitor.views, avatar: 0, view: 0 };
}
