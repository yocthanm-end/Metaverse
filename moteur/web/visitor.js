// Marcher dans une pièce (`Visitor`, ADR-127) : ses gestes, au doigt, à la souris et au clavier, et ses boutons.
// Les pas, le chemin et la caméra sont dans `src/visitor.rs`. `web/model.js` l'ouvre quand la pièce est en grand.

const RING = 46; // de combien de pixels le pouce s'écarte, au plus vite
const SLID = 8; // en dessous, le doigt n'a pas glissé : c'est un toucher
const TURN = 1.9; // au clavier, en radians par seconde

const STYLE = `
.holo-visit-tools{position:absolute;right:8px;top:calc(max(8px,env(safe-area-inset-top)) + 52px);display:grid;gap:8px}
.holo-visit-tools>.holo-model-button{position:static}
.holo-visit-ring{position:absolute;width:${RING * 2}px;height:${RING * 2}px;margin:-${RING}px 0 0 -${RING}px;box-sizing:border-box;border:2px solid rgba(255,255,255,.75);border-radius:50%;background:rgba(0,0,0,.28);pointer-events:none}
.holo-visit-ring>span{position:absolute;left:50%;top:50%;width:44px;height:44px;margin:-22px 0 0 -22px;border-radius:50%;background:rgba(255,255,255,.85)}
.holo-model-big>.holo-model-how{bottom:max(12px,env(safe-area-inset-bottom))}
.holo-visit-go{position:absolute;left:8px;top:max(8px,env(safe-area-inset-top));max-height:calc(100% - 24px);max-width:min(320px,calc(100% - 76px));overflow:auto;margin:0;padding:10px 12px;border-radius:12px;background:rgba(0,0,0,.8);color:#fff;font-size:15px;line-height:1.35}
.holo-visit-go:not(:focus-within){clip-path:inset(50%);width:1px;height:1px;padding:0;overflow:hidden;white-space:nowrap}
.holo-visit-go p{margin:0 0 6px}.holo-visit-go ul{margin:0;padding:0;list-style:none}
.holo-visit-go button{display:block;width:100%;min-height:44px;padding:6px 10px;border:0;border-radius:8px;background:none;color:inherit;font:inherit;text-align:left;cursor:pointer}
.holo-visit-go button:focus-visible{outline:3px solid #fff;outline-offset:-3px}
.holo-visit-said{position:absolute;width:1px;height:1px;margin:0;overflow:hidden;clip-path:inset(50%);white-space:nowrap}`;
let dressed = false;

const calm = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
const make = (tag, className, text) => Object.assign(document.createElement(tag), { className, textContent: text ?? "" });

// `visit` : ce que `web/room.js` sait de la pièce, et ce que le visiteur a choisi la dernière fois.
export function enter({ box, big, stage, engine, visit, button }) {
  if (!dressed) {
    const sheet = new CSSStyleSheet();
    sheet.replaceSync(STYLE);
    document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
    dressed = true;
  }
  const words = JSON.parse(box.dataset.visit);
  const { places, avatars, views } = visit;
  const over = new AbortController();
  const { signal } = over;
  const look = () => engine.enter_room(views[visit.view] === "eyes", calm());
  look();

  // Le mode d'emploi, jusqu'au premier pas.
  const touch = matchMedia("(pointer: coarse)").matches;
  const how = make("p", "holo-model-how", touch ? words.touch : words.keys);
  const said = make("p", "holo-visit-said");
  said.setAttribute("role", "status");
  const say = (text) => { said.textContent = text; };
  const known = () => { how.hidden = true; };

  // Un bouton par choix que l'auteur laisse.
  const tools = make("div", "holo-visit-tools");
  if (views.length > 1) {
    const other = () => views[1 - visit.view];
    const change = () => {
      visit.view = 1 - visit.view;
      look();
      const next = seen();
      now.replaceWith(next);
      now = next;
      now.focus({ preventScroll: true });
    };
    const seen = () => button(other(), words[other()], change);
    let now = seen();
    tools.append(now);
  }
  if (avatars.length > 1) {
    tools.append(button("avatar", words.avatar, () => {
      visit.avatar = (visit.avatar + 1) % avatars.length;
      const worn = avatars[visit.avatar];
      engine.choose_avatar(worn);
      say([words.worn.replace("{}", visit.avatar + 1).replace("{}", avatars.length), worn === undefined && words.point].filter(Boolean).join(" : "));
    }));
  }

  // Aller vers un meuble sans le voir ni le toucher : au clavier, ou avec un lecteur d'écran.
  const go = make("nav", "holo-visit-go");
  const title = make("p", "", words.go);
  title.id = `holo-visit-${Math.random().toString(36).slice(2, 8)}`;
  go.setAttribute("aria-labelledby", title.id);
  const list = document.createElement("ul");
  let trip = 0;
  [...box.querySelectorAll(".holo-room-things img")].forEach(({ alt }, i) => {
    const one = make("button", "", alt);
    one.type = "button";
    one.addEventListener("click", () => {
      known();
      say("");
      engine.walk_to_piece(places[i]);
      const mine = ++trip;
      const wait = () => {
        if (signal.aborted || mine !== trip) return;
        if (engine.is_walking()) requestAnimationFrame(wait);
        else say(words.there.replace("{}", alt));
      };
      requestAnimationFrame(wait);
    });
    const line = document.createElement("li");
    line.append(one);
    list.append(line);
  });
  go.append(title, list);
  big.append(how, tools, go, said);

  // Le pouce : un anneau naît sous lui, et dit où l'on va et à quelle vitesse.
  const ring = make("div", "holo-visit-ring");
  ring.append(document.createElement("span"));
  const pull = (finger, x, y) => {
    const [across, down] = [x - finger.x0, y - finger.y0];
    const far = Math.hypot(across, down);
    const most = Math.min(1, RING / Math.max(far, 1));
    ring.style.left = `${finger.x0}px`;
    ring.style.top = `${finger.y0}px`;
    ring.firstChild.style.transform = `translate(${across * most}px, ${down * most}px)`;
    if (!ring.isConnected) big.append(ring);
    engine.walk_push((across * most) / RING, (-down * most) / RING);
  };
  const fingers = new Map();
  const listen = (target, name, act, options) => target.addEventListener(name, act, { signal, ...options });
  listen(stage, "pointerdown", (event) => {
    if (event.button) return;
    const { pointerId, clientX: x, clientY: y } = event;
    // Un doigt posé à gauche fait marcher dès qu'il glisse ; les autres, et la souris, tournent la tête.
    const walks = event.pointerType === "touch" && x < innerWidth * 0.4 && ![...fingers.values()].some((finger) => finger.walks);
    fingers.set(pointerId, { x, y, x0: x, y0: y, walks, slid: false });
  });
  listen(stage, "pointermove", (event) => {
    const finger = fingers.get(event.pointerId);
    if (!finger) return;
    const { clientX: x, clientY: y } = event;
    if (!finger.slid && Math.hypot(x - finger.x0, y - finger.y0) <= SLID) return;
    finger.slid = true;
    known();
    const looking = [...fingers.values()].filter((other) => !other.walks);
    if (finger.walks) {
      trip++; // il n'ira pas jusqu'au meuble demandé
      pull(finger, x, y);
    } else if (looking.length > 1) {
      // Deux doigts qui s'écartent : on se rapproche de soi.
      const other = looking.find((one) => one !== finger);
      const apart = (a, b) => Math.max(1, Math.hypot(a - other.x, b - other.y));
      engine.walk_closer(apart(x, y) / apart(finger.x, finger.y));
    } else engine.walk_look(((x - finger.x) * Math.PI) / innerHeight, ((y - finger.y) * Math.PI) / innerHeight);
    [finger.x, finger.y] = [x, y];
  });
  const lift = (event) => {
    const finger = fingers.get(event.pointerId);
    if (!finger) return;
    fingers.delete(event.pointerId);
    if (finger.walks && finger.slid) {
      ring.remove();
      engine.walk_push(0, 0);
    } else if (event.type === "pointerup" && !finger.slid && !fingers.size) {
      known();
      trip++;
      engine.walk_to(event.clientX, event.clientY);
    }
  };
  for (const name of ["pointerup", "pointercancel"]) listen(stage, name, lift);
  listen(stage, "wheel", (event) => {
    event.preventDefault();
    engine.walk_closer(2 ** (-(event.ctrlKey && Math.abs(event.deltaY) < 50 ? event.deltaY * 6 : event.deltaY) * 0.0018));
  }, { passive: false });

  // Le clavier. Les lettres se lisent à leur place sur le clavier : la même main partout, ZQSD ou WASD.
  const held = new Set();
  const KEYS = {
    ArrowUp: [0, 1], ArrowDown: [0, -1], KeyW: [0, 1], KeyS: [0, -1], KeyA: [-1, 0], KeyD: [1, 0],
    ArrowLeft: "turn", ArrowRight: "turn", PageUp: "turn", PageDown: "turn",
  };
  let turning = 0;
  const steer = () => {
    const moves = [...held].map((code) => KEYS[code]).filter(Array.isArray);
    engine.walk_push(Math.sign(moves.reduce((sum, [right]) => sum + right, 0)), Math.sign(moves.reduce((sum, [, ahead]) => sum + ahead, 0)));
    const way = (less, more) => (held.has(more) ? 1 : 0) - (held.has(less) ? 1 : 0);
    if (!turning && (way("ArrowLeft", "ArrowRight") || way("PageUp", "PageDown"))) {
      let last = performance.now();
      const turn = (now) => {
        const [right, down] = [way("ArrowLeft", "ArrowRight"), way("PageUp", "PageDown")];
        const part = (Math.min(100, Math.max(0, now - last)) / 1000) * TURN;
        last = now;
        turning = signal.aborted || !(right || down) ? 0 : requestAnimationFrame(turn);
        if (turning) engine.walk_look(right * part, down * part * 0.6);
      };
      turning = requestAnimationFrame(turn);
    }
  };
  listen(big, "keydown", (event) => {
    if (event.ctrlKey || event.altKey || event.metaKey) return;
    const closer = { "+": 1.15, "=": 1.15, "-": 1 / 1.15 }[event.key];
    if (!closer && !(event.code in KEYS)) return;
    event.preventDefault();
    event.stopPropagation(); // sinon, `web/model.js` tournerait la pièce
    known();
    if (closer) return engine.walk_closer(closer);
    if (event.repeat) return;
    if (Array.isArray(KEYS[event.code])) trip++;
    held.add(event.code);
    steer();
  }, { capture: true });
  const release = () => { held.clear(); steer(); };
  listen(window, "keyup", (event) => { if (held.delete(event.code)) steer(); });
  listen(window, "blur", release);
  stage.firstChild.focus({ preventScroll: true });

  return {
    end() {
      if (signal.aborted) return;
      over.abort();
      ring.remove();
      engine.walk_push(0, 0);
      for (const made of [how, tools, go, said]) made.remove();
    },
  };
}
