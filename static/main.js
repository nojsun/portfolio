// The 3D stage loads only where a page has one.
const canvas = document.querySelector(".stage");
if (canvas) {
  import("./painter.js").then((m) => m.stage(canvas)).catch((e) => {
    console.error(e);
    const fail = document.querySelector(".fail");
    canvas.hidden = true;
    if (fail) fail.hidden = false;
  });
}

// A video starts in its own place, without a visit to YouTube.
for (const a of document.querySelectorAll(".video")) a.addEventListener("click", (e) => {
  if (e.ctrlKey || e.metaKey || e.shiftKey) return;
  e.preventDefault();
  const box = document.createElement("div"), frame = document.createElement("iframe");
  box.className = "video";
  frame.src = `https://www.youtube-nocookie.com/embed/${a.dataset.video}?autoplay=1&rel=0`;
  frame.title = a.dataset.title; frame.allow = "autoplay; encrypted-media; picture-in-picture; fullscreen";
  frame.referrerPolicy = "strict-origin-when-cross-origin";
  box.append(frame); a.replaceWith(box); frame.focus();
});

// A technical sheet grows to its full size around the point that was tapped.
for (const s of document.querySelectorAll(".wide .sheet")) s.addEventListener("click", (e) => {
  const r = s.getBoundingClientRect(), box = s.parentElement, x = e.detail ? (e.clientX - r.left) / r.width : 0, y = e.detail ? (e.clientY - r.top) / r.height : 0;
  s.setAttribute("aria-pressed", s.getAttribute("aria-pressed") !== "true");
  const n = s.getBoundingClientRect();
  box.scrollLeft = x * n.width - box.clientWidth / 2;
  if (e.detail) scrollBy({ top: n.top + y * n.height - e.clientY, behavior: "instant" });
});

// The works are hard to copy. A page cannot forbid screenshots, but it can
// blur its pictures when a screenshot tool takes over or its keys are pressed.
// Phones tell a page nothing, so there only saving a picture is stopped.
{
  const veil = (on) => document.documentElement.classList.toggle("veiled", on);
  let lift = 0;
  const cover = (time) => { veil(true); clearTimeout(lift); lift = setTimeout(() => veil(!document.hasFocus()), time); };
  addEventListener("blur", () => {
    veil(true); clearTimeout(lift);
    setTimeout(() => { if (document.activeElement?.tagName === "IFRAME") veil(false); }); // the video took the keyboard
  });
  addEventListener("focus", () => { clearTimeout(lift); lift = setTimeout(() => veil(false), 250); });
  addEventListener("keydown", (e) => { if (e.key === "PrintScreen" || e.metaKey && e.shiftKey) cover(6000); });
  addEventListener("keyup", (e) => {
    if (e.key !== "PrintScreen") return; // it is only told once the picture is taken
    cover(2000); navigator.clipboard?.writeText("").catch(() => {});
  });
  for (const n of ["contextmenu", "dragstart"]) addEventListener(n, (e) => { if (e.target.closest?.("img, svg, canvas, .sheet")) e.preventDefault(); });
}

// The mouse is a wet brush: it leaves a pale trail that spreads and dries.
if (matchMedia("(hover: hover) and (pointer: fine)").matches && !matchMedia("(prefers-reduced-motion: reduce)").matches) {
  const c = document.createElement("canvas"), g = c.getContext("2d"), LIFE = 1500, SCALE = .5;
  c.className = "trail"; c.setAttribute("aria-hidden", "true");
  document.body.append(c);
  const css = getComputedStyle(document.documentElement);
  const inks = ["--wash", "--water", "--red"].map((k) => css.getPropertyValue(k).trim());
  // One soft, uneven blot per colour, made once.
  const blots = inks.map((ink) => {
    const b = document.createElement("canvas"), x = b.getContext("2d");
    b.width = b.height = 128; x.fillStyle = ink; x.filter = "blur(5px)";
    for (let n = 0; n < 9; n++) {
      x.globalAlpha = .13; x.beginPath();
      for (let a = 0; a <= 40; a++) {
        const t = a / 40 * Math.PI * 2, r = 52 + 5 * Math.sin(t * 3 + n * 2) + 4 * Math.sin(t * 5 - n) - n * .8;
        x.lineTo(64 + r * Math.cos(t), 64 + r * Math.sin(t));
      }
      x.fill();
    }
    return b;
  });
  let drops = [], last = null, travelled = 0, running = false;
  const fit = () => { c.width = innerWidth * SCALE; c.height = innerHeight * SCALE; };
  fit(); addEventListener("resize", fit);
  const tick = (now) => {
    g.clearRect(0, 0, c.width, c.height);
    drops = drops.filter((d) => now - d.t < LIFE);
    for (const d of drops) {
      const k = Math.max(0, (now - d.t) / LIFE), r = d.r * (.55 + .6 * Math.sqrt(k)) * SCALE;
      g.globalAlpha = .3 * (1 - k) ** 1.5;
      g.setTransform(Math.cos(d.a), Math.sin(d.a), -Math.sin(d.a), Math.cos(d.a), d.x * SCALE, d.y * SCALE);
      g.drawImage(blots[d.ink], -r, -r, 2 * r, 2 * r);
    }
    g.setTransform(1, 0, 0, 1, 0, 0);
    running = drops.length > 0;
    if (running) requestAnimationFrame(tick);
  };
  addEventListener("pointermove", (e) => {
    if (e.pointerType === "touch") return;
    const at = [e.clientX, e.clientY], far = last ? Math.hypot(at[0] - last[0], at[1] - last[1]) : 99;
    if (far < 14) return;
    last = at; travelled += Math.min(far, 200);
    // The colour changes slowly along the stroke; a fast one is thinner.
    drops.push({ x: at[0], y: at[1], t: performance.now(), a: travelled * .7, r: Math.max(16, 46 - far * .2), ink: [0, 1, 0, 2][Math.floor(travelled / 700) % 4] });
    if (drops.length > 90) drops.shift();
    if (!running) { running = true; requestAnimationFrame(tick); }
  }, { passive: true });
}
