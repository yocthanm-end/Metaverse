// Un objet 3D dans la page (PLAN-3D, étapes 5 à 9) : le télécharger, l'habiller de ses images, puis
// suivre le garde des paliers (`src/detail.rs`), qui règle la qualité selon l'appareil.
import { start_model, place_model, place_images, await_images, on_settings } from "/pkg/holo_engine.js";

// Ce que contient le fichier léger d'un objet (`holo prepare --pixels 512 --triangles 2000`).
const LIGHT = { images: 512, triangles: 2000 };

async function download(address) {
  const answer = await fetch(address);
  if (!answer.ok) throw new Error(`l'objet ne se télécharge pas (${answer.status})`);
  return new Uint8Array(await answer.arrayBuffer());
}

// `address` : le fichier complet ; `light` : le même objet, pour un appareil modeste.
// Pour essayer : `tier` (high, normal, light) fixe le palier, `level` le niveau de détail, `images` le
// format des images (none : sans elles). Dès que l'un est donné, le garde ne règle plus rien.
export async function show(canvas, { address, light, tier, level, images }) {
  const free = tier === undefined && level === undefined && images === undefined;
  // Sans WebGPU, l'appareil commence au palier léger : son fichier d'abord, le complet s'il suit bien.
  const modest = free ? window.__holoWithoutWebGPU || !(await navigator.gpu?.requestAdapter().catch(() => null)) : tier === "light" && level === undefined;
  let partial = Boolean(light) && modest;
  let wanted = await start_model(canvas, await download(partial ? light : address), tier, level, images);
  const dress = async (skip) => {
    if (wanted && images !== "none") await (await import("/basis/images.js")).dress({ ...wanted, skip }, place_images);
  };
  if (free) {
    let latest = null;
    let busy = true;
    const follow = async () => {
      while (latest) {
        const settings = latest;
        latest = null;
        try {
          if (partial && (settings.images > LIGHT.images || settings.triangles > LIGHT.triangles)) {
            const whole = place_model(await download(address));
            partial = false;
            wanted = whole;
          }
          const skip = await_images();
          if (skip !== undefined) await dress(skip);
        } catch (e) {
          console.warn(`L'objet garde sa qualité : ${e?.message ?? e}`);
        }
      }
      busy = false;
    };
    on_settings((settings) => {
      latest = settings;
      if (!busy) { busy = true; follow(); }
    });
    await dress(wanted?.skip);
    await follow();
  } else await dress(wanted?.skip);
}
