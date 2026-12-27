// Une pièce meublée, à l'essai (PLAN-3D, « Après la chaise ») : ses murs et son sol, puis chaque meuble à
// sa place, d'abord dans sa couleur unie, puis habillé de ses images.
import { download } from "/model.js";

// Les places d'un meuble : son pied, en mètres depuis le milieu du sol (à droite, en haut, vers nous), et de
// combien de degrés il tourne vers la gauche. Le même meuble posé deux fois ne se télécharge qu'une.
const FURNITURE = [
  ["147-canape", [0.35, 0, -1.19, 0]],
  ["147-table", [0.35, 0, -0.2, 90]],
  ["145-chaise", [1.5, 0, 0.6, -122]],
  ["147-etagere", [-1.88, 0, -0.75, 90]],
  ["147-plante", [1.8, 0, -1.3, 0]],
  ["147-tableau", [0.35, 1.55, -1.7, 0]],
  ["147-vase", [0.75, 0.39, -0.3, 0], [-1.9, 2.063, -1.1, 0]],
  ["147-succulente", [0, 0.39, -0.1, 40], [-1.86, 1.282, -0.45, 200]],
];

export async function showRoom(canvas, { engine, tier, folder = "/exemples/lecons/", signal }) {
  const modest = tier ? tier === "light" : window.__holoWithoutWebGPU || !(await navigator.gpu?.requestAdapter().catch(() => null));
  // La plante n'a qu'un fichier : ses feuilles ne se simplifient pas davantage.
  const file = (name) => download(`${folder}${name}${modest && name !== "147-plante" ? ".light" : ""}.holo3d`, signal);
  const furniture = FURNITURE.map(([name, ...places]) => ({ bytes: file(name), places }));
  // Trois décodeurs à la fois : l'un ne fait pas attendre les autres, et l'appareil garde de quoi vivre.
  const { dress } = await import("/basis/images.js");
  const clothes = [];
  const decoder = async () => { for (let job; (job = clothes.shift()) && !signal?.aborted; ) await dress(...job); };
  clothes.push([await engine.start_room(canvas, 4.4, 3.4, 2.6, "#d8cfc2", await file("147-parquet"), tier), engine.place_images]);
  for (const { bytes, places } of furniture) {
    const { piece, images } = engine.add_piece(await bytes, places.flat());
    if (images) clothes.push([images, (...ready) => engine.dress_piece(piece, ...ready)]);
  }
  await Promise.all([decoder(), decoder(), decoder()]);
}
