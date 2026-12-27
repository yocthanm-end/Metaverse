// Donne ses images à un objet 3D (PLAN-3D, étape 7). `wanted` vient de `start_model`, `place` est
// `place_images`. Si le décodeur manque ou échoue, l'objet garde sa couleur unie.
export async function dress(wanted, place) {
  const started = performance.now();
  const worker = new Worker("/basis/worker.js");
  try {
    const { ready, ms } = await new Promise((resolve, reject) => {
      worker.onmessage = ({ data }) => (data.error ? reject(new Error(data.error)) : resolve(data));
      worker.onerror = (e) => reject(new Error(e.message || "le décodeur d'images ne se charge pas"));
      worker.postMessage(wanted);
    });
    const bytes = place(...ready);
    // Ce que l'on mesure (PLAN-3D, étape 7) : le format, la mémoire, le temps de décodage, le temps en tout.
    window.__holoImages = { format: wanted.format, side: wanted.side >> wanted.skip, bytes, decode_ms: ms, total_ms: Math.round(performance.now() - started) };
  } catch (e) {
    window.__holoImages = { error: String(e?.message ?? e) };
    console.warn(`Les images de l'objet ne s'affichent pas : ${e?.message ?? e}`);
  } finally {
    worker.terminate();
  }
}
