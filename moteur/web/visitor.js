// Marcher dans une pièce (`Visitor`, ADR-127) : ses commandes, au doigt, à la souris et au clavier. Chacune a son
// bouton : à gauche « Marcher », qui ne bouge que lui ; à droite « Regarder », qui ne bouge que la vue. Un geste
// dans la pièce ne fait jamais marcher.
// Les pas, le chemin et la caméra sont dans `src/visitor.rs`. `web/model.js` l'ouvre quand la pièce est en grand.

const PAD = 132; // un rond, en pixels
const FULL = 44; // à cette distance de son milieu, on va au plus vite
const STILL = 8; // et en dessous de celle-ci, on ne bouge pas
const SHORT = 250; // une touche brève fait un petit pas, en millisecondes
const TURN = 1.9; // en radians par seconde

const STYLE = `
.holo-visit-tools{position:absolute;right:8px;top:calc(max(8px,env(safe-area-inset-top)) + 52px);display:grid;gap:8px}
.holo-visit-tools>.holo-model-button{position:static}
.holo-visit-hand{position:absolute;bottom:max(8px,env(safe-area-inset-bottom));display:grid;justify-items:center;gap:6px;user-select:none;-webkit-user-select:none;-webkit-touch-callout:none}
.holo-visit-hand.walk{left:max(10px,env(safe-area-inset-left))}.holo-visit-hand.look{right:max(10px,env(safe-area-inset-right))}
.holo-visit-hand>p{margin:0;padding:2px 10px;border-radius:10px;background:rgba(0,0,0,.7);color:#fff;font-size:14px;line-height:1.35}
.holo-visit-zoom{display:flex;gap:16px}.holo-visit-zoom[hidden]{display:none}.holo-visit-zoom>.holo-model-button{position:static}
.holo-visit-pad{position:relative;width:${PAD}px;height:${PAD}px;box-sizing:border-box;border:2px solid rgba(255,255,255,.75);border-radius:50%;background:rgba(0,0,0,.45);touch-action:none;cursor:pointer}
.holo-visit-pad>.holo-model-button{inset:auto;left:50%;top:50%;margin:-22px;background:none;rotate:var(--way);translate:var(--to)}.holo-visit-pad>.holo-model-button>svg{width:30px;height:30px}
.holo-visit-pad>span{position:absolute;left:50%;top:50%;width:44px;height:44px;margin:-22px;border-radius:50%;display:grid;place-items:center;background:rgba(255,255,255,.9);color:#111;pointer-events:none}
.holo-model-big>.holo-model-how{bottom:calc(max(8px,env(safe-area-inset-bottom)) + ${PAD + 88}px);box-sizing:border-box;max-width:calc(100% - 128px)}
@media (max-height:460px){.holo-visit-tools{top:max(8px,env(safe-area-inset-top));right:60px;display:flex}.holo-visit-zoom{position:absolute;right:calc(100% + 12px);bottom:0;flex-direction:column;gap:8px}.holo-model-big>.holo-model-how{bottom:12px;max-width:calc(100% - 440px)}}
.holo-visit-go{position:absolute;box-sizing:border-box;left:8px;top:max(8px,env(safe-area-inset-top));max-height:calc(100% - 24px);max-width:min(320px,calc(100% - 76px));overflow:auto;margin:0;padding:10px 12px;border-radius:12px;background:rgba(0,0,0,.8);color:#fff;font-size:15px;line-height:1.35}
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
  let trip = 0; // un voyage vers un meuble ; un pas de lui-même l'annule

  // Un bouton par choix que l'auteur laisse.
  const tools = make("div", "holo-visit-tools");
  if (views.length > 1) {
    const other = () => views[1 - visit.view];
    const change = () => {
      visit.view = 1 - visit.view;
      look();
      zoom.hidden = views[visit.view] === "eyes";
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

  // Aller vers un meuble, par son nom : aussi pour qui ne voit pas la pièce.
  const go = make("nav", "holo-visit-go");
  go.hidden = true;
  const goTo = button("go", words.go, () => show(go.hidden));
  const show = (open) => {
    go.hidden = !open;
    goTo.setAttribute("aria-expanded", open);
    (open ? go.querySelector("button") : goTo)?.focus({ preventScroll: true });
  };
  goTo.setAttribute("aria-expanded", false);
  const title = make("p", "", words.go);
  title.id = `holo-visit-${Math.random().toString(36).slice(2, 8)}`;
  go.setAttribute("aria-labelledby", title.id);
  const list = document.createElement("ul");
  [...box.querySelectorAll(".holo-room-things img")].forEach(({ alt }, i) => {
    const one = make("button", "", alt);
    one.type = "button";
    one.addEventListener("click", () => {
      known();
      say("");
      show(false);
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
  if (list.firstChild) tools.append(goTo);

  // Un rond : quatre flèches, et au milieu ce qu'il commande, qui suit le doigt. Plus on s'écarte, plus on va
  // vite. `push(droite, haut)` reçoit de -1 à 1, et 0, 0 à la fin. Une flèche seule marche aussi au clavier et
  // avec un lecteur d'écran.
  const stops = [];
  const pad = (kind, [name, ...ways], push) => {
    const hand = make("div", `holo-visit-hand ${kind}`);
    const round = make("div", "holo-visit-pad");
    round.setAttribute("role", "group");
    round.setAttribute("aria-label", name);
    const knob = document.createElement("span");
    knob.append(button(kind, name, () => {}).firstChild);
    let finger = null;
    let since = 0;
    let end = 0;
    const move = (right, up) => {
      clearTimeout(end);
      known();
      push(right, up);
    };
    const stop = (after) => {
      clearTimeout(end);
      end = setTimeout(() => push(0, 0), after);
    };
    ways.forEach((way, i) => {
      const [right, up] = [[0, 1], [1, 0], [0, -1], [-1, 0]][i];
      const arrow = button("arrow", way, () => { move(right, up); stop(SHORT); });
      arrow.style.setProperty("--way", `${i * 90}deg`);
      arrow.style.setProperty("--to", `${right * FULL}px ${-up * FULL}px`);
      round.append(arrow);
    });
    round.append(knob);
    const pull = ({ clientX, clientY }) => {
      const { left, top } = round.getBoundingClientRect();
      const [across, down] = [clientX - left - PAD / 2, clientY - top - PAD / 2];
      const far = Math.hypot(across, down);
      const part = far <= STILL ? 0 : Math.min(1, far / FULL) / far;
      knob.style.translate = `${across * part * 22}px ${down * part * 22}px`;
      move(across * part, -down * part);
    };
    listen(round, "pointerdown", (event) => {
      if (event.button || finger !== null) return;
      finger = event.pointerId;
      since = event.timeStamp;
      round.setPointerCapture(finger);
      pull(event);
    });
    listen(round, "pointermove", (event) => { if (event.pointerId === finger) pull(event); });
    for (const name of ["pointerup", "pointercancel", "lostpointercapture"]) {
      listen(round, name, (event) => {
        if (event.pointerId !== finger) return;
        finger = null;
        knob.style.translate = "";
        stop(Math.max(0, SHORT - (event.timeStamp - since)));
      });
    }
    // Un appui long n'ouvre pas de menu.
    listen(round, "contextmenu", (event) => event.preventDefault());
    stops.push(() => clearTimeout(end));
    hand.append(round, make("p", "", name));
    hand.lastChild.setAttribute("aria-hidden", true);
    return hand;
  };
  const listen = (target, name, act, options) => target.addEventListener(name, act, { signal, ...options });
  const walks = pad("walk", words.walk, (right, ahead) => {
    if (right || ahead) trip++; // il n'ira pas jusqu'au meuble demandé
    walking = [right, ahead];
    steer();
  });
  const looks = pad("look", words.look, (right, up) => {
    looking = [right * Math.abs(right), -up * Math.abs(up)];
    steer();
  });
  const zoom = make("div", "holo-visit-zoom");
  zoom.hidden = views[visit.view] === "eyes";
  for (const [icon, name, factor] of [["farther", words.zoom[1], 1 / 1.25], ["closer", words.zoom[0], 1.25]]) {
    zoom.append(button(icon, name, () => { known(); engine.walk_closer(factor); }));
  }
  looks.prepend(zoom);
  big.append(how, tools, go, walks, looks, said);

  // Dans la pièce, un doigt ou la souris tourne la vue ; deux doigts, ou la molette, la rapprochent.
  const fingers = new Map();
  listen(stage, "pointerdown", ({ button: which, pointerId, clientX: x, clientY: y }) => {
    if (!which) fingers.set(pointerId, { x, y });
  });
  listen(stage, "pointermove", ({ pointerId, clientX: x, clientY: y }) => {
    const finger = fingers.get(pointerId);
    if (!finger) return;
    known();
    if (fingers.size > 1) {
      const other = [...fingers.values()].find((one) => one !== finger);
      const apart = (a, b) => Math.max(1, Math.hypot(a - other.x, b - other.y));
      engine.walk_closer(apart(x, y) / apart(finger.x, finger.y));
    } else engine.walk_look(((x - finger.x) * Math.PI) / innerHeight, ((y - finger.y) * Math.PI) / innerHeight);
    [finger.x, finger.y] = [x, y];
  });
  for (const name of ["pointerup", "pointercancel"]) listen(stage, name, ({ pointerId }) => fingers.delete(pointerId));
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
  // Ce que demandent les ronds, puis ce qu'y ajoutent les touches tenues.
  let walking = [0, 0];
  let looking = [0, 0];
  let turning = 0;
  const within = (value) => Math.max(-1, Math.min(1, value));
  const steer = () => {
    const moves = [...held].map((code) => KEYS[code]).filter(Array.isArray);
    engine.walk_push(...[0, 1].map((axis) => within(moves.reduce((sum, move) => sum + move[axis], walking[axis]))));
    const way = (less, more, asked) => within((held.has(more) ? 1 : 0) - (held.has(less) ? 1 : 0) + asked);
    const ways = () => [way("ArrowLeft", "ArrowRight", looking[0]), way("PageUp", "PageDown", looking[1])];
    if (!turning && ways().some(Boolean)) {
      let last = performance.now();
      const turn = (now) => {
        const [right, down] = ways();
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
      for (const stop of stops) stop();
      engine.walk_push(0, 0);
      for (const made of [how, tools, go, walks, looks, said]) made.remove();
    },
  };
}
