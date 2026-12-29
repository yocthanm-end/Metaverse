// Un objet 3D dans la page : le télécharger, l'habiller de ses images, puis suivre le garde des
// paliers (`src/detail.rs`), qui règle la qualité selon l'appareil (PLAN-3D, étapes 5 à 9). Et le bloc
// `Model` (ADR-123) : `watch` pose l'objet à la place de sa photo quand il approche de l'écran. Une pièce
// meublée (`Room`, ADR-126) suit le même chemin ; `web/room.js` la bâtit.

// Ce que contient le fichier léger d'un objet (`holo prepare` en écrit un à côté du complet).
const LIGHT = { images: 512, triangles: 2000 };

export async function download(address, signal) {
  const answer = await fetch(address, { signal });
  if (!answer.ok) throw new Error(`l'objet ne se télécharge pas (${answer.status})`);
  return new Uint8Array(await answer.arrayBuffer());
}

// Sans WebGPU, l'appareil commence au palier léger.
export async function isModest() {
  return Boolean(window.__holoWithoutWebGPU) || !(await navigator.gpu?.requestAdapter().catch(() => null));
}

// `engine` : le moteur, démarré ; `address` : le fichier complet ; `light` : le même objet, pour un
// appareil modeste ; `fine` : le même encore, plus net, téléchargé seulement quand on s'en approche et que
// le fichier complet l'annonce ; `signal` : tout s'arrête quand l'objet s'en va.
// `through` : les côtés par où l'on peut traverser sa matière (ADR-124).
// Pour essayer : `tier` (high, normal, light) fixe le palier, `level` le niveau de détail, `images` le
// format des images (none : sans elles). Dès que l'un est donné, le garde ne règle plus rien.
export async function show(canvas, { engine, address, light, fine, tier, level, images, through, signal }) {
  const free = tier === undefined && level === undefined && images === undefined;
  // Le fichier léger d'abord ; le complet si l'appareil suit bien.
  const modest = free ? await isModest() : tier === "light" && level === undefined;
  let partial = Boolean(light) && modest;
  const bytes = await download(partial ? light : address, signal);
  signal?.throwIfAborted();
  let wanted = await engine.start_model(canvas, bytes, tier, level, images, through);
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
        const change = async (file) => {
          const bytes = await download(file, signal);
          signal?.throwIfAborted();
          wanted = engine.place_model(bytes);
        };
        if (partial && (settings.images > LIGHT.images || settings.triangles > LIGHT.triangles)) {
          await change(address);
          partial = false;
        } else if (settings.close && fine) {
          const file = fine;
          fine = null; // une seule fois, même s'il ne vient pas
          await change(file);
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
// autres gardent leur photo, jusqu'à ce que l'un des premiers sorte de l'écran. Une pièce compte pour trois.
const LIVE_MAX = 4;
const BLOCKS = ".holo-Model,.holo-Room";
const weight = (box) => (box.dataset.room ? 3 : 1);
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
  for (const { target, contentRect } of entries) if (contentRect.width) live.get(target.closest(BLOCKS))?.engine?.wake();
});

// Suit les `Model` et les `Room` de cette partie de la page. Rappelée quand la page est refaite.
export function watch(inside) {
  for (const box of inside.querySelectorAll(BLOCKS)) seen.observe(box);
  settle();
}

function settle() {
  for (const box of near) if (!box.isConnected) { near.delete(box); seen.unobserve(box); }
  for (const box of live.keys()) if (!box.isConnected) release(box);
  for (const box of near) {
    if (live.has(box) || failed.has(box)) continue;
    while ([...live.keys()].reduce((sum, other) => sum + weight(other), weight(box)) > LIVE_MAX) {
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
    held.stage = viewOf(box, engine, end.signal);
    const { model: stem, room, through } = box.dataset;
    const options = { engine, signal: end.signal };
    if (room) held.visit = await (await import("/room.js")).showRoom(held.stage.firstChild, { ...options, room: JSON.parse(room) });
    else await show(held.stage.firstChild, { ...options, through, address: `${stem}.holo3d`, light: `${stem}.light.holo3d`, fine: `${stem}.fine.holo3d` });
    // La première image de l'objet habillé est dessinée : elle prend la place de la photo.
    await nextFrame();
    await nextFrame();
    end.signal.throwIfAborted();
    box.dataset.shown = "";
    sized.observe(held.stage);
    const how = box.querySelector(".holo-model-how");
    if (how && !box.dataset.known) how.hidden = false;
  } catch (e) {
    if (!end.signal.aborted) {
      // Pas de carte graphique, un fichier absent ou abîmé : la photo reste, et la page marche.
      console.warn(`« ${box.dataset.label} » reste une photo : ${e?.message ?? e}`);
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
  if (held.stage) sized.unobserve(held.stage);
  held.end.abort();
  delete box.dataset.shown;
  const how = box.querySelector(".holo-model-how");
  if (how) how.hidden = true;
  held.stage?.remove();
  held.big?.remove();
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

const ICONS = {
  open: "M4 10V4h6M14 4h6v6M20 14v6h-6M10 20H4v-6", close: "M5 5l14 14M19 5L5 19",
  eyes: "M2 12s4-7 10-7 10 7 10 7-4 7-10 7S2 12 2 12zM12 9.2a2.8 2.8 0 1 0 .01 0z", behind: "M12 3.5a3.5 3.5 0 1 0 .01 0zM5 21c0-5 3-8 7-8s7 3 7 8",
  avatar: "M9 3L3 6l2 5 3-1v11h8V10l3 1 2-5-6-3c0 4-6 4-6 0z",
  go: "M12 21s7-6.2 7-11.5a7 7 0 0 0-14 0C5 14.8 12 21 12 21zM12 7.2a2.4 2.4 0 1 0 .01 0z",
  walk: "M13 2.6a1.7 1.7 0 1 0 .01 0zM12.5 8.5l-1.5 6 3 3 1 4.5M11 14.5l-1.5 4L7 22M12.5 8.5l-4 2-1 3.5M12.5 8.5l2 3 3 1", look: "M3 7h11v10H3zM14 11l7-4v10l-7-4z",
  arrow: "M7 14l5-5 5 5", closer: "M12 5v14M5 12h14", farther: "M5 12h14",
};
function button(icon, label, act) {
  const made = document.createElement("button");
  made.type = "button";
  made.className = "holo-model-button";
  made.setAttribute("aria-label", label);
  made.innerHTML = `<svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="${ICONS[icon]}"/></svg>`;
  made.addEventListener("click", (event) => { event.stopPropagation(); act(); });
  return made;
}

// Le visiteur ne veut pas voir les choses bouger.
const calm = () => matchMedia("(prefers-reduced-motion: reduce)").matches;

// Du cadre de la page à l'écran entier, ou l'inverse : l'objet grandit depuis l'endroit touché.
function fly(box, big, stage, back) {
  if (calm()) return { done: Promise.resolve(), land() {} };
  const from = box.getBoundingClientRect();
  const { clientWidth: width, clientHeight: height } = big;
  const timing = { duration: 260, easing: "cubic-bezier(.2,.8,.2,1)", direction: back ? "reverse" : "normal", fill: "both" };
  const scale = Math.min(from.width, from.height) / Math.min(width, height);
  const flights = [
    big.animate({ clipPath: [`inset(${from.top}px ${width - from.right}px ${height - from.bottom}px ${from.left}px round 12px)`, "inset(0px 0px 0px 0px round 0px)"] }, timing),
    stage.animate({ transform: [`translate(${from.left + (from.width - width) / 2}px, ${from.top + (from.height - height) / 2}px) scale(${scale})`, "none"] }, timing),
  ];
  return { done: Promise.allSettled(flights.map((flight) => flight.finished)), land: () => flights.forEach((flight) => flight.cancel()) };
}

// En grand : l'objet remplit l'écran, et tous les gestes sont pour lui. « ✕ », Échap ou le retour du
// téléphone le remettent à sa place dans la page, vu en entier.
function enlarge(box) {
  const held = live.get(box);
  if (!held?.stage || held.big || !box.hasAttribute("data-shown")) return;
  const { stage, engine, visit } = held;
  // Dessous, dans la page, la photo reprend sa place : on la voit autour de l'objet qui grandit.
  const big = document.createElement("dialog");
  held.big = big;
  big.className = "holo-model-big";
  big.setAttribute("aria-label", box.dataset.label);
  let leaving = false;
  let walk = null;
  const back = () => {
    if (held.big !== big) return;
    held.big = null;
    walk?.end();
    const here = live.get(box) === held;
    if (here) box.insertBefore(stage, box.querySelector(".holo-model-how"));
    big.remove(); // tant que l'écran entier est là, rien d'autre ne peut recevoir le clavier
    if (!here) return;
    stage.firstChild.focus({ preventScroll: true });
    engine.rest_solid(calm());
  };
  const leave = async () => {
    if (leaving) return;
    leaving = true;
    walk?.end();
    engine.rest_solid(calm());
    const flight = fly(box, big, stage, true);
    await flight.done;
    back();
    flight.land();
  };
  big.addEventListener("cancel", (event) => {
    if (!event.cancelable) return;
    event.preventDefault();
    leave();
  });
  big.addEventListener("close", back);
  big.append(stage, button("close", box.dataset.close, leave));
  box.append(big);
  big.showModal();
  engine.wake();
  // Une pièce qui se visite : en grand, on y marche (`Visitor`, ADR-127).
  if (visit) {
    import("/visitor.js").then(({ enter }) => { if (held.big === big && !leaving) walk = enter({ box, big, stage, engine, visit, button }); })
      .catch((e) => console.warn(`On ne peut pas marcher dans « ${box.dataset.label} » : ${e?.message ?? e}`));
  }
  const flight = fly(box, big, stage, false);
  flight.done.then(flight.land);
}

// La zone où l'objet se dessine, et ses gestes. Dans la page, un doigt qui va de haut en bas fait
// défiler ; de côté, il tourne l'objet. La molette fait défiler la page, sauf avec Ctrl (ou un pincement).
//
// Les gestes s'attachent à un cadre autour d'elle : sans WebGPU, le moteur la remplace par une neuve.
function viewOf(box, engine, signal) {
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
  const big = () => Boolean(live.get(box)?.big);
  if (!box.querySelector(":scope > .holo-model-button")) box.append(button("open", box.dataset.visit ? JSON.parse(box.dataset.visit).enter : box.dataset.open, () => enlarge(box)));
  // Un toucher (ou un clic) sans glisser l'ouvre en grand.
  let pressed = null;
  // Le cadre bleu montre où est le clavier : après un doigt ou la souris, il n'a rien à dire.
  stage.addEventListener("pointerdown", () => { stage.dataset.touched = ""; }, true);
  addEventListener("keydown", () => delete stage.dataset.touched, { capture: true, signal });
  stage.addEventListener("pointerdown", (event) => { pressed = event.isPrimary ? { x: event.clientX, y: event.clientY, slid: false } : { slid: true }; }, true);
  stage.addEventListener("pointermove", (event) => { if (pressed && event.isPrimary && Math.hypot(event.clientX - pressed.x, event.clientY - pressed.y) > 8) pressed.slid = true; }, true);
  stage.addEventListener("click", () => {
    if (pressed?.slid || big()) return;
    known();
    enlarge(box);
  });
  // Dans la page, un doigt qui part vers le haut ou le bas est pour elle : sans attendre son sens,
  // l'objet pencherait un peu chaque fois qu'on défile dessus.
  const fingers = new Map();
  stage.addEventListener("pointerdown", (event) => {
    if (event.pointerType !== "touch") return;
    fingers.set(event.pointerId, { x: event.clientX, y: event.clientY, turns: big() });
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
  stage.addEventListener("wheel", (event) => { if (!event.ctrlKey && !big()) event.stopPropagation(); }, true);
  stage.addEventListener("wheel", (event) => { known(); event.stopPropagation(); });
  stage.addEventListener("keydown", (event) => {
    if (event.ctrlKey || event.altKey || event.metaKey) return;
    const step = 0.15;
    const act = {
      Enter: () => enlarge(box),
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
  // Assez près pour voir la matière en points : un petit panneau dit qu'on y est, et ce que mesure un
  // point. Si elle se traverse, il dit aussi à combien on en sort, puis qu'on est de l'autre côté.
  const matter = document.createElement("p");
  matter.className = "holo-model-matter";
  matter.setAttribute("role", "status");
  const size = document.createElement("span");
  size.ariaHidden = "true"; // elle change sans cesse : le lecteur d'écran n'annonce que l'entrée
  const said = document.createTextNode("");
  engine.on_matter((where, metres) => {
    if (!where) return matter.replaceChildren();
    const { matter: close, point, inside, exit, beyond } = box.dataset;
    const written = (value, digits, options) => value.toLocaleString(box.closest("[lang]")?.lang || undefined, { maximumSignificantDigits: digits, ...options });
    const [scale, unit] = metres < 0.1 ? [1000, "millimeter"] : metres < 1 ? [100, "centimeter"] : [1, "meter"];
    // Sur un écran étroit, la ligne se coupe après le « · », jamais au milieu de la mesure.
    const whole = (measure) => `\u00a0· ${measure.replaceAll(" ", "\u00a0")}`;
    size.textContent = {
      close: () => whole(point.replace("{}", written(metres * 1000, 1))),
      inside: () => whole(exit.replace("{}", written(metres * scale, 2, { style: "unit", unit }))),
      beyond: () => "",
    }[where]();
    const words = { close, inside, beyond }[where];
    if (said.data !== words) said.data = words;
    if (!matter.firstChild) matter.append(said, size);
  });
  stage.append(canvas, matter);
  box.insertBefore(stage, how);
  return stage;
}
