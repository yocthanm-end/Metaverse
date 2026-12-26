// Les images d'un objet 3D (PLAN-3D, étape 7), dans un fil à part : la page reste fluide. Il n'est
// chargé que pour un objet qui a des images, et s'arrête dès qu'elles sont prêtes.
// Le décodeur est celui de Basis Universal, tel quel (basis_transcoder, Binomial, Apache 2.0).
importScripts("/basis/basis_transcoder.js");

// Pour chaque sorte de carte graphique : le format sans, puis avec une quatrième couleur ; ce que
// pèse un carré de 4 × 4 points.
const FORMATS = { etc2: [0, 1, 8, 16], bc: [6, 6, 16, 16], astc: [10, 10, 16, 16], rgba: [13, 13, 64, 64] };

// `kinds` : les images KTX2 par sorte (couleur, relief, surface) ; `skip` : les plus grandes tailles
// à laisser de côté. Rend par sorte toutes ses images, de la plus grande taille à la plus petite.
onmessage = async ({ data: { format, kinds, side, skip } }) => {
  try {
    const basis = await BASIS();
    basis.initializeBasis();
    const started = performance.now();
    const [plain, alpha, plainBlock, alphaBlock] = FORMATS[format];
    const ready = kinds.map((images, kind) => {
      const parts = images.map((bytes) => {
        const file = new basis.KTX2File(bytes);
        try {
          const levels = Math.log2(side) + 1;
          const relief = kind === 1;
          if (!file.isValid() || !file.isETC1S() || file.getWidth() !== side || file.getHeight() !== side || file.getLevels() !== levels || Boolean(file.getHasAlpha()) !== relief || !file.startTranscoding()) throw new Error("une image de l'objet est abîmée");
          const out = [];
          for (let level = skip; level < levels; level++) {
            const now = side >> level;
            const blocks = Math.ceil(now / 4) ** 2;
            const size = format === "rgba" ? now * now * 4 : blocks * (relief ? alphaBlock : plainBlock);
            const to = relief ? alpha : plain;
            if (file.getImageTranscodedSizeInBytes(level, 0, 0, to) !== size) throw new Error("une image de l'objet n'a pas la taille attendue");
            const target = new Uint8Array(size);
            if (!file.transcodeImage(target, level, 0, 0, to, 0, -1, -1)) throw new Error("une image de l'objet ne se décode pas");
            out.push(target);
          }
          return out;
        } finally {
          file.close();
          file.delete();
        }
      }).flat();
      const whole = new Uint8Array(parts.reduce((sum, part) => sum + part.length, 0));
      parts.reduce((at, part) => (whole.set(part, at), at + part.length), 0);
      return whole;
    });
    postMessage({ ready, ms: Math.round(performance.now() - started) }, ready.map((one) => one.buffer));
  } catch (e) {
    postMessage({ error: String(e?.message ?? e) });
  }
};
