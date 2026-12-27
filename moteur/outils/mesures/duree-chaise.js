(() => {
  // Quinze minutes de chaise qui tourne sans arrêt, pour la batterie, la chaleur et les paliers (PLAN-3D, étape 10).
  // Chaque minute : une moitié la chaise entière, l'autre tout contre le bois, là où il devient des points (ADR-123).
  // Lancé par le câble sur /mondes/big-bang.holo?solid=chair ; le compte ne commence qu'une fois le câble débranché.
  // En rebranchant : node outils/measure-phone.mjs solid=chair "JSON.stringify(window.__duree, null, 1)"
  if (window.__duree?.running) return "déjà en cours";
  const minutes = window.__dureeMinutes || 15;
  const canvas = document.querySelector("canvas");
  if (!canvas) return "pas de zone de dessin sur cette page";
  const d = (window.__duree = { running: true, unplugged: null, wakeLock: null, hidden: 0, touches: 0, perMinute: [] });
  const note = document.body.appendChild(document.createElement("div"));
  note.style.cssText = "position:fixed;left:12px;right:12px;top:12px;z-index:99;padding:14px;border-radius:14px;background:#000c;color:#fff;font:18px/1.35 system-ui;text-align:center;pointer-events:none";
  addEventListener("visibilitychange", () => { if (document.hidden) d.hidden++; });
  addEventListener("pointerdown", (e) => { if (e.isTrusted) d.touches++; }, true);
  const nextFrame = () => new Promise(requestAnimationFrame);
  (async () => {
    const engine = await import("/pkg/holo_engine.js"); // le moteur de la page : lui seul sait ce qu'il a dessiné
    const battery = await navigator.getBattery().catch(() => null);
    const level = () => battery && Math.round(battery.level * 100);
    let wake = null;
    const stayAwake = async () => { try { wake = await navigator.wakeLock.request("screen"); } catch (e) { d.wakeLockError = String(e); } d.wakeLock = !!wake; };
    await stayAwake();
    addEventListener("visibilitychange", () => { if (!document.hidden && d.running) stayAwake(); });
    let [x, way] = [innerWidth * 0.2, 1];
    const finger = (type) => canvas.dispatchEvent(new PointerEvent(type, { pointerId: 7001, pointerType: "touch", isPrimary: true, buttons: type === "pointerup" ? 0 : 1, clientX: x, clientY: innerHeight / 2 + 30 * Math.sin(x / 50), bubbles: true, cancelable: true }));
    const turn = async () => {
      x += way * 2.4;
      if (x > innerWidth * 0.85 || x < innerWidth * 0.15) way = -way;
      finger("pointermove");
      return nextFrame();
    };
    // De près, on pousse vers le bois à chaque image : le calcul le plus lourd. Puis on recule.
    const near = async () => { engine.approach_solid(1.05); return turn(); };
    const back = async () => { if (window.__holo.gap_mm < 1200) engine.approach_solid(1 / 1.05); return turn(); };
    // Une série d'images jusqu'à cette heure : combien par seconde, combien en retard, la plus lente.
    const series = async (step, until) => {
      const [drawn, from] = [engine.frames_drawn(), performance.now()];
      let [frames, slow, worst, before] = [0, 0, 0, from];
      while (performance.now() < until) {
        const t = await step();
        if (frames++) { worst = Math.max(worst, t - before); if (t - before > 20) slow++; }
        before = t;
      }
      const seconds = (performance.now() - from) / 1000;
      return { fps: Math.round((engine.frames_drawn() - drawn) / seconds * 10) / 10, slow, worst_ms: Math.round(worst * 10) / 10 };
    };
    finger("pointerdown");
    // Les images fines ne viennent que de près, et par le câble : on va les chercher avant de le débrancher.
    note.textContent = "Préparation : ne débranche pas encore.";
    await series(near, performance.now() + 8000);
    d.ready = { gap_mm: window.__holo.gap_mm, point_mm: window.__holo.point_mm, images_side: window.__holo.images_side };
    await series(back, performance.now() + 4000);
    note.textContent = "Débranche le câble, puis ne touche plus à rien.";
    while (battery?.charging && !window.__dureeBranche) await turn();
    d.unplugged = new Date().toISOString();
    d.batteryStart = level();
    const t0 = performance.now();
    for (let m = 1; m <= minutes; m++) {
      note.textContent = `Test en cours : encore ${minutes - m + 1} min. Ne touche à rien.`;
      const end = t0 + m * 60000;
      const whole = await series(turn, end - 34000);
      const close = await series(near, end - 4000);
      const { gap_mm, point_mm } = window.__holo;
      const away = await series(back, end);
      const { tier, tier_step, tier_changes, density, triangles, images_side, memory_mb } = window.__holo;
      d.perMinute.push({ minute: m, whole, close: { ...close, gap_mm, point_mm }, away, tier, tier_step, tier_changes, density, triangles, images_side, memory_mb, battery: level() });
    }
    finger("pointerup");
    d.batteryEnd = level();
    d.end = new Date().toISOString();
    d.running = false;
    note.textContent = "Test fini. Tu peux rebrancher le câble.";
  })().catch((e) => { d.error = String(e); d.running = false; note.textContent = `Le test s'est arrêté : ${e}`; });
  return "lancé : " + minutes + " min, dès que le câble est débranché";
})()
