// Un objet 3D dans la page : le télécharger, l'habiller de ses images, puis suivre le garde des
// paliers (`src/detail.rs`), qui règle la qualité selon l'appareil (PLAN-3D, étapes 5 à 9). Et le bloc
// `Model` (ADR-123) : `watch` pose l'objet à la place de sa photo quand il approche de l'écran.

// Ce que contient le fichier léger d'un objet (`holo prepare` en écrit un à côté du complet).
const LIGHT = { images: 512, triangles: 2000 };

async function download(address, signal) {
  const answer = await fetch(address, { signal });
  if (!answer.ok) throw new Error(`l'objet ne se télécharge pas (${answer.status})`);
  return new Uint8Array(await answer.arrayBuffer());
}

// `engine` : le moteur, démarré ; `address` : le fichier complet ; `light` : le même objet, pour un
// appareil modeste ; `signal` : tout s'arrête quand l'objet s'en va.
// Pour essayer : `tier` (high, normal, light) fixe le palier, `level` le niveau de détail, `images` le
// format des images (none : sans elles). Dès que l'un est donné, le garde ne règle plus rien.
export async function show(canvas, { engine, address, light, tier, level, images, signal }) {
  const free = tier === undefined && level === undefined && images === undefined;
  // Sans WebGPU, l'appareil commence au palier léger : son fichier d'abord, le complet s'il suit bien.
  const modest = free ? window.__holoWithoutWebGPU || !(await navigator.gpu?.requestAdapter().catch(() => null)) : tier === "light" && level === undefined;
  let partial = Boolean(light) && modest;
  const bytes = await download(partial ? light : address, signal);
  signal?.throwIfAborted();
  let wanted = await engine.start_model(canvas, bytes, tier, level, images);
  const place = (...ready) => {
    signal?.throwIfAborted();
    return engine.place_images(...ready);
  };
  const dress = async (skip) => {
    if (wanted && images !== "none") await (await import("/basis/images.js")).dress({ ...wanted, skip }, place);
  };
  if (!free) return dress(wanted?.skip);
  let latest = null;
  let busy = true;
  const follow = async () => {
    while (latest && !signal?.aborted) {
      const settings = latest;
      latest = null;
      try {
        if (partial && (settings.images > LIGHT.images || settings.triangles > LIGHT.triangles)) {
          const bytes = await download(address, signal);
          signal?.throwIfAborted();
          const whole = engine.place_model(bytes);
          partial = false;
          wanted = whole;
        }
        const skip = engine.await_images();
        if (skip !== undefined) await dress(skip);
      } catch (e) {
        if (!signal?.aborted) console.warn(`L'objet garde sa qualité : ${e?.message ?? e}`);
      }
    }
    busy = false;
  };
  engine.on_settings((settings) => {
    latest = settings;
    if (!busy) { busy = true; follow(); }
  });
  await dress(wanted?.skip);
  follow();
}

// Combien d'objets tournent à la fois : chacun a son moteur et sa place sur la carte graphique. Les
// autres gardent leur photo, jusqu'à ce que l'un des premiers sorte de l'écran.
const LIVE_MAX = 4;
const live = new Map(); // le bloc → ce qui le fait tourner
const near = new Set(); // les blocs à l'écran, ou tout près
const failed = new WeakSet(); // sans carte graphique, ou sans fichier : la photo reste
const resting = []; // les moteurs démarrés qui attendent un objet
let engines = 0;

const nextFrame = () => new Promise((resolve) => requestAnimationFrame(resolve));

// Un moteur par objet : le navigateur en fait un nouveau pour chaque adresse, d'un seul fichier.
async function freshEngine() {
  const engine = await import(`/pkg/holo_engine.js?model=${++engines}`);
  await engine.default();
  return engine;
}

const seen = new IntersectionObserver((entries) => {
  for (const { target, isIntersecting } of entries) near[isIntersecting ? "add" : "delete"](target);
  settle();
}, { rootMargin: "200px" });
const sized = new ResizeObserver((entries) => {
  // Une page cachée (derrière un monde) n'a plus de taille : rien à redessiner.
  for (const { target, contentRect } of entries) if (contentRect.width) live.get(target)?.engine?.wake();
});

// Suit les `Model` de cette partie de la page. Rappelée quand la page est refaite.
export function watch(inside) {
  for (const box of inside.querySelectorAll(".holo-Model[data-model]")) seen.observe(box);
  settle();
}

function settle() {
  for (const box of near) if (!box.isConnected) { near.delete(box); seen.unobserve(box); }
  for (const box of live.keys()) if (!box.isConnected) release(box);
  for (const box of near) {
    if (live.has(box) || failed.has(box)) continue;
    if (live.size >= LIVE_MAX) {
      const away = [...live.keys()].find((other) => !near.has(other));
      if (!away) return;
      release(away);
    }
    start(box);
  }
}

async function start(box) {
  const end = new AbortController();
  const held = { end, engine: null, stage: null };
  live.set(box, held);
  try {
    const engine = resting.pop() ?? (await freshEngine());
    held.engine = engine;
    end.signal.throwIfAborted();
    held.stage = viewOf(box, engine);
    const stem = box.dataset.model;
    const options = { engine, address: `${stem}.holo3d`, signal: end.signal };
    await show(held.stage.firstChild, { ...options, light: `${stem}.light.holo3d` });
    // La première image de l'objet habillé est dessinée : elle prend la place de la photo.
    await nextFrame();
    await nextFrame();
    end.signal.throwIfAborted();
    box.dataset.shown = "";
    sized.observe(box);
    const how = box.querySelector(".holo-model-how");
    if (how && !box.dataset.known) how.hidden = false;
  } catch (e) {
    if (!end.signal.aborted) {
      // Pas de carte graphique, un fichier absent ou abîmé : la photo reste, et la page marche.
      console.warn(`${box.dataset.model}.holo3d reste une photo : ${e?.message ?? e}`);
      failed.add(box);
      release(box);
    }
  } finally {
    held.settled = true;
    if (end.signal.aborted) recycle(held);
  }
}

// L'objet laisse la place à sa photo.
function release(box) {
  const held = live.get(box);
  if (!held) return;
  live.delete(box);
  sized.unobserve(box);
  held.end.abort();
  delete box.dataset.shown;
  const how = box.querySelector(".holo-model-how");
  if (how) how.hidden = true;
  held.stage?.remove();
  if (held.settled) recycle(held);
}

// Le moteur rend la carte graphique ; il servira à un autre objet.
async function recycle(held) {
  const { engine, stage } = held;
  if (!engine || held.recycled) return;
  held.recycled = true;
  engine.stop();
  stage?.firstChild.getContext("webgl2")?.getExtension("WEBGL_lose_context")?.loseContext();
  await nextFrame();
  await nextFrame();
  resting.push(engine);
}

// La zone où l'objet se dessine, et ses gestes. Un doigt qui va de haut en bas fait défiler la page ;
// de côté, il tourne l'objet. La molette fait défiler la page, sauf avec Ctrl (ou un pincement).
//
// Les gestes s'attachent à un cadre autour d'elle : sans WebGPU, le moteur la remplace par une neuve.
function viewOf(box, engine) {
  const stage = document.createElement("div");
  stage.className = "holo-model-stage";
  const canvas = document.createElement("canvas");
  canvas.className = "holo-model-view";
  canvas.tabIndex = 0;
  canvas.setAttribute("role", "img");
  canvas.setAttribute("aria-label", box.dataset.label);
  const how = box.querySelector(".holo-model-how");
  if (how) {
    how.id ||= `holo-model-${engines}-${Math.random().toString(36).slice(2, 8)}`;
    canvas.setAttribute("aria-describedby", how.id);
  }
  // Le visiteur sait tourner l'objet : le mode d'emploi s'efface.
  const known = () => {
    box.dataset.known = "";
    if (how) how.hidden = true;
  };
  // Un doigt qui part vers le haut ou le bas est pour la page : sans attendre son sens, l'objet
  // pencherait un peu chaque fois qu'on défile dessus.
  const fingers = new Map();
  stage.addEventListener("pointerdown", (event) => {
    if (event.pointerType !== "touch") return;
    fingers.set(event.pointerId, { x: event.clientX, y: event.clientY, turns: false });
    if (fingers.size > 1) for (const finger of fingers.values()) finger.turns = true;
  }, true);
  stage.addEventListener("pointermove", (event) => {
    const finger = fingers.get(event.pointerId);
    if (!finger || finger.turns) return;
    const [across, down] = [Math.abs(event.clientX - finger.x), Math.abs(event.clientY - finger.y)];
    if (across > 6 && across > down) finger.turns = true;
    else event.stopPropagation();
  }, true);
  for (const name of ["pointerup", "pointercancel"]) stage.addEventListener(name, (event) => fingers.delete(event.pointerId), true);
  stage.addEventListener("pointerdown", (event) => {
    // Un glissement qui sort du cadre continue.
    try { event.target.setPointerCapture(event.pointerId); } catch { /* le doigt est déjà parti */ }
  });
  stage.addEventListener("pointermove", (event) => { if (event.buttons) known(); });
  for (const name of ["touchstart", "touchmove"]) {
    stage.addEventListener(name, (event) => {
      if (event.targetTouches.length < 2) return;
      event.preventDefault(); // deux doigts sur l'objet : ni zoom ni défilement de la page
      event.stopPropagation();
    }, { passive: false });
  }
  stage.addEventListener("wheel", (event) => { if (!event.ctrlKey) event.stopPropagation(); }, true);
  stage.addEventListener("wheel", (event) => { known(); event.stopPropagation(); });
  stage.addEventListener("keydown", (event) => {
    if (event.ctrlKey || event.altKey || event.metaKey) return;
    const step = 0.15;
    const act = {
      ArrowLeft: () => engine.turn_solid(-step, 0), ArrowRight: () => engine.turn_solid(step, 0),
      ArrowUp: () => engine.turn_solid(0, -step), ArrowDown: () => engine.turn_solid(0, step),
      "+": () => engine.approach_solid(1.15), "=": () => engine.approach_solid(1.15), "-": () => engine.approach_solid(1 / 1.15),
    }[event.key];
    if (!act || !box.hasAttribute("data-shown")) return;
    event.preventDefault();
    event.stopPropagation();
    known();
    act();
  });
  // La carte graphique a lâché l'objet : la photo revient.
  stage.addEventListener("webglcontextlost", () => { if (live.get(box)?.stage === stage) { failed.add(box); release(box); } }, true);
  stage.append(canvas);
  box.insertBefore(stage, how);
  return stage;
}
