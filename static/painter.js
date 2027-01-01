// Shows a model from `src/model.rs` as a watercolour.
//
// Each picture takes three steps: the lit model, its edges (from normals and
// depth), and a last pass that lays both on paper as pigment and ink. The
// paper's grain and stains are made once per size. Nothing is drawn while
// nothing changes.
import * as T from "./vendor/three.js";

// By `Paint` in src/model.rs: a palette colour, how much white it takes, and
// how dark it is.
const PAINTS = [
  ["wash", .82], ["wash", .12], ["red", .04], ["water", 0], ["water", 0, .72], ["wash", .72],
  ["wash", .5], ["ink", .8], ["water", .35], ["wash", .94],
  ["red", .34, .62], ["red", .3], ["ink", .22], ["water", 0, .8],
  ["wash", .9], ["ink", .74],
];

const SCREEN = `void main() { gl_Position = vec4(position.xy, 0., 1.); }`;
const NOISE = `
float hash(vec2 p) { vec3 q = fract(vec3(p.xyx) * .1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
float noise(vec2 p) { vec2 i = floor(p), f = fract(p); f = f * f * (3. - 2. * f); return mix(mix(hash(i), hash(i + vec2(1, 0)), f.x), mix(hash(i + vec2(0, 1)), hash(i + 1.), f.x), f.y); }
float fbm(vec2 p) { float s = 0., a = .5; for (int i = 0; i < 5; i++) { s += a * noise(p); p = mat2(1.6, 1.2, -1.2, 1.6) * p; a *= .5; } return s; }`;

// p is the place on the paper in CSS pixels. Everything is packed into 0–1.
const PAPER = `uniform float dpr, which; ${NOISE}
void main() {
  vec2 p = gl_FragCoord.xy / dpr;
  if (which < .5) gl_FragColor = vec4(fbm(p * .55) * .65 + noise(p * .9) * .35, fbm(p * .0065 + 7.), fbm(p * .02), fbm(p * .012 + 3.));
  else if (which < 1.5) gl_FragColor = vec4(mix(noise(p * .035), noise(p * .16), .25), mix(noise(p * .035 + 40.), noise(p * .16 + 9.), .25), fbm(p * .008 + 20.), noise(p * .05 + 30.));
  else gl_FragColor = vec4(noise(p * .02 + 70.), noise(p * .02 + 90.), noise(p * .09), 1.);
}`;

const PRINT = `
uniform sampler2D lit, edges, paperA, paperB, paperC, brush;
uniform vec2 size; uniform vec3 disc, red, wash, water, ink, paper; uniform float dpr, wet, floorY;

// How much pigment lies at a distance inside a painted edge: the rim is
// darker because pigment gathers where a wash dries.
float stain(float inside, float soft) { return smoothstep(0., soft, inside) * (1. + .55 * exp(-max(inside, 0.) / 5.)); }

float line(vec2 at, float w) {
  vec4 c = texture2D(edges, at / size); float e = 0.;
  for (int i = 0; i < 4; i++) {
    vec2 d = i == 0 ? vec2(w, 0) : i == 1 ? vec2(0, w) : i == 2 ? vec2(w) : vec2(w, -w);
    vec4 a = texture2D(edges, (at + d * .5) / size), b = texture2D(edges, (at - d * .5) / size);
    float bend = (1. - dot(a.xyz, b.xyz)) * step(3., a.w + b.w); // empty paper has no edges
    float jump = abs(a.w + b.w - 2. * c.w) / max(c.w, 1.);
    e = max(e, max(smoothstep(.25, .7, bend), smoothstep(.006, .016, jump)));
  }
  return e;
}
void main() {
  vec2 px = gl_FragCoord.xy, p = px / dpr, uv = px / size;
  vec4 A = texture2D(paperA, uv), B = texture2D(paperB, uv), C = texture2D(paperC, uv);
  float grain = A.x, flow = A.y, cloud = A.z, bleed = (A.w - .47) * 46. + (C.z - .5) * 5.;
  vec2 shake = (B.xy - .5) * 6.4;
  vec3 light = vec3(1.);

  // Where the paper is wet: everywhere as it is painted, or under the brush.
  float touch = texture2D(brush, uv + shake * 2. / (size / dpr)).r;
  float dry = 1. - wet, all = smoothstep(dry * 1.25 - .22, dry * 1.25, B.z * .9 + .12);
  float reveal = max(all, smoothstep(.12, .5, touch + (A.w - .5) * .5) * step(.01, touch));

  // Behind: the red sun, and a loose wash on the ground.
  float sunIn = disc.z - length(p - disc.xy) + bleed * .55;
  float body = stain(sunIn, 2.5) * (.66 + .55 * flow + .22 * (grain - .5)) * mix(.72, 1.08, smoothstep(-1., 1., (disc.y - p.y) / disc.z));
  light *= mix(vec3(1.), red, clamp(body * reveal, 0., 1.35));
  float reach = size.x / dpr * .5;
  float spread = min(floorY - p.y + bleed * 1.6, reach * .8 - abs(p.x - disc.x) + bleed * 4.);
  spread = min(spread, p.y - floorY + reach * .34 + bleed * 3.);
  light *= mix(vec3(1.), water, clamp(stain(spread, 26.) * (.25 + .7 * cloud) * .75 * reveal, 0., 1.));

  // The building: opaque like gouache against the sun, thin like a wash inside.
  vec2 at = px + shake * dpr;
  vec4 c = vec4(0.);
  for (int i = 0; i < 6; i++) { float a = float(i) * 1.047; c += texture2D(lit, (at + vec2(cos(a), sin(a)) * 1.5 * dpr) / size); }
  c /= 6.;
  if (c.a > .01) {
    vec3 tone = clamp(c.rgb / c.a, 0., 1.);
    float rim = 0.;
    for (int i = 0; i < 6; i++) { float a = float(i) * 1.047 + .5; vec4 b = texture2D(lit, (at + vec2(cos(a), sin(a)) * 5. * dpr) / size); rim += dot(max(b.rgb - c.rgb, 0.), vec3(.4)); }
    float load = .74 + .62 * (flow * .5 + cloud * .5) + .3 * (grain - .5) + .5 * min(rim / 6., .5);
    light = mix(light, pow(max(tone, .02), vec3(load * reveal)), smoothstep(.35, .65, c.a));
  }
  vec3 colour = paper * light;
  colour = mix(colour, paper * light * light, .16 * (grain - .35) * (1. - dot(light, vec3(.333)))); // pigment settles in the tooth
  colour *= 1. - .035 * (grain - .5);

  // Ink, drawn a little beside the paint, thinner where the pen was fast.
  float pen = line(px + (C.xy - .5) * 3. * dpr, 1.25 * dpr) * mix(.45, .95, B.w);
  gl_FragColor = vec4(mix(colour, ink, pen * .85), 1.);
}`;

/** The palette, from the page's CSS variables. */
export function palette() {
  const css = getComputedStyle(document.documentElement);
  return Object.fromEntries(["red", "wash", "water", "ink", "paper"].map((k) => {
    const h = css.getPropertyValue("--" + k).trim();
    return [k, [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16) / 255)];
  }));
}

// Models travel with bytes of one kind in a row and numbers as steps from the
// last one; `thread` in src/model.rs tells how. This puts them back.
function weave(packed) {
  const b = new Uint8Array(packed), head = new DataView(packed), o = new Uint8Array(b.length);
  if (head.getUint32(0) !== 0x41475542) throw new Error("not a model"); // "AGUB"
  const n = head.getUint32(4, true), count = head.getUint32(8, true), end = 16 + n * 12, wide = n > 65536 ? 4 : 2;
  o.set(b.subarray(0, 16));
  const shorts = new Int16Array(o.buffer, 16, n * 6);
  for (let k = 0; k < 3; k++) for (let i = 0, v = 0, at = 16 + k * n * 2; i < n; i++) shorts[i * 6 + k] = v += b[at + i] | b[at + n + i] << 8;
  for (let k = 6; k < 12; k++) for (let i = 0; i < n; i++) o[16 + i * 12 + k] = b[16 + k * n + i];
  const index = new (wide === 4 ? Uint32Array : Uint16Array)(o.buffer, end, count);
  for (let i = 0, v = 0; i < count; i++) {
    for (let k = 0; k < wide; k++) v += b[end + k * count + i] << 8 * k;
    index[i] = v |= 0;
  }
  o.set(b.subarray(end + count * wide), end + count * wide);
  return o.buffer;
}

function geometry(packed, colours) {
  const buffer = weave(packed), head = new DataView(buffer);
  const vertices = head.getUint32(4, true), indices = head.getUint32(8, true), scale = head.getFloat32(12, true);
  const g = new T.BufferGeometry(), end = 16 + vertices * 12;
  const shorts = new T.InterleavedBuffer(new Int16Array(buffer, 16, vertices * 6), 6);
  const bytes = new T.InterleavedBuffer(new Int8Array(buffer, 16, vertices * 12), 12);
  g.setAttribute("position", new T.InterleavedBufferAttribute(shorts, 3, 0));
  g.setAttribute("normal", new T.InterleavedBufferAttribute(bytes, 3, 8, true));
  const wide = vertices > 65536 ? Uint32Array : Uint16Array;
  g.setIndex(new T.BufferAttribute(new wide(buffer, end, indices), 1));
  const own = new Uint8Array(buffer, end + indices * wide.BYTES_PER_ELEMENT); // the model's own colours, if any
  const raw = new Uint8Array(buffer, 16, vertices * 12), colour = new Uint8Array(vertices * 4);
  for (let i = 0; i < vertices; i++) {
    const [name, clean, dark = 1] = PAINTS[raw[i * 12 + 6]], far = raw[i * 12 + 7] >= 2;
    const white = far ? clean + (1 - clean) * .45 : clean; // the city stays behind the building
    for (let k = 0; k < 3; k++) if (own.length) colour[i * 4 + k] = 255 - (255 - own[i * 3 + k]) * .78; // thinned with water
     else { const v = colours[name][k]; colour[i * 4 + k] = (v + (1 - v) * white) * dark * 255; }
    colour[i * 4 + 3] = raw[i * 12 + 7]; // 1 on loose things, such as furniture
  }
  g.setAttribute("paint", new T.BufferAttribute(colour, 4));
  g.scale = scale;
  // Plants and the city around get geometries of their own, over the same corners: they are never cut, grass is never inked, and the streets and the buildings of the city can hide.
  const LEAF = 4, GRASS = 13, parts = [[], [], [], [], []];
  for (let i = 0; i < indices; i += 3) {
    const name = raw[g.index.array[i] * 12 + 6];
    parts[raw[g.index.array[i] * 12 + 7] >= 2 ? raw[g.index.array[i] * 12 + 7] + 1 : name === LEAF ? 1 : name === GRASS ? 2 : 0].push(...g.index.array.subarray(i, i + 3));
  }
  [g.house, g.trees, g.grass, g.streets, g.city] = parts.map((list) => {
    const part = new T.BufferGeometry();
    Object.assign(part.attributes, g.attributes);
    return part.setIndex(new T.BufferAttribute(new wide(list), 1));
  });
  return g;
}

/** Draws the canvas's model and lets people turn it. */
export async function stage(canvas) {
  const hero = canvas.dataset.scene === "hero", thing = canvas.dataset.scene === "thing", city = canvas.dataset.scene === "city", slider = document.getElementById(canvas.dataset.cut);
  const response = await fetch(canvas.dataset.model);
  if (!response.ok) throw new Error(`model: ${response.status}`);
  const colours = palette(), shape = geometry(await new Response(response.body.pipeThrough(new DecompressionStream("gzip"))).arrayBuffer(), colours);
  shape.computeBoundingBox();
  const box = shape.boundingBox, top = box.max.y * shape.scale;
  const spread = Math.max(1, (box.max.x - box.min.x) * shape.scale / 31); // how much wider than the pavilion

  const renderer = new T.WebGLRenderer({ canvas, antialias: false, powerPreference: "low-power" });
  renderer.outputColorSpace = T.LinearSRGBColorSpace; // the last pass works in screen colours
  renderer.shadowMap.enabled = true;
  renderer.shadowMap.type = T.PCFShadowMap;
  renderer.shadowMap.autoUpdate = false;
  renderer.localClippingEnabled = true;

  // ── The model ────────────────────────────────────────────────────────────
  // Where it is cut, the inside of its faces shows: those are painted flat in
  // red like the walls of a plan, or in blush for loose things.
  const plane = new T.Plane(new T.Vector3(0, -1, 0), 1e4), clip = slider ? [plane] : [];
  const cutY = { value: 1e4 };
  const pigment = (s) => {
    s.uniforms.poche = { value: new T.Vector3(...colours.red) };
    s.uniforms.light = { value: new T.Vector3(...colours.wash) };
    s.vertexShader = "attribute vec4 paint; varying vec4 vPaint;\n" + s.vertexShader.replace("#include <begin_vertex>", "#include <begin_vertex>\nvPaint = vec4(paint.rgb / 255., paint.a);");
    s.fragmentShader = "uniform vec3 poche, light; varying vec4 vPaint;\n" + s.fragmentShader
      .replace("#include <color_fragment>", "diffuseColor.rgb = vPaint.rgb;")
      .replace("#include <opaque_fragment>", "if (!gl_FrontFacing) outgoingLight = vPaint.a > .5 ? light : poche;\n#include <opaque_fragment>");
  };
  const paint = (planes) => Object.assign(new T.MeshLambertMaterial({ side: T.DoubleSide, clippingPlanes: planes, clipShadows: true }), { onBeforeCompile: pigment });
  const outline = (planes) => new T.ShaderMaterial({
    side: T.DoubleSide, clipping: true, clippingPlanes: planes, uniforms: { cutY },
    vertexShader: `#include <clipping_planes_pars_vertex>
varying vec3 n; varying vec3 w; varying float z;
void main() { n = normalMatrix * normal; w = (modelMatrix * vec4(position, 1.)).xyz; vec4 mvPosition = modelViewMatrix * vec4(position, 1.); z = -mvPosition.z; gl_Position = projectionMatrix * mvPosition;
#include <clipping_planes_vertex>
}`,
    fragmentShader: `#include <clipping_planes_pars_fragment>
uniform float cutY; varying vec3 n; varying vec3 w; varying float z;
void main() {
#include <clipping_planes_fragment>
  // Inside a cut wall, answer as if its cut face were there.
  if (gl_FrontFacing) gl_FragColor = vec4(normalize(n), z);
  else gl_FragColor = vec4((viewMatrix * vec4(0., 1., 0., 0.)).xyz, z * (cutY - cameraPosition.y) / (w.y - cameraPosition.y));
}`,
  });
  const scene = new T.Scene();
  const parts = [[shape.house, clip], [shape.trees, []], [shape.grass, []], [shape.streets, []], [shape.city, []]].map(([g, planes]) => {
    const mesh = new T.Mesh(g, paint(planes));
    mesh.looks = [mesh.material, g === shape.grass ? null : outline(planes)];
    if (g === shape.grass) mesh.material.side = T.FrontSide; // its blades have two sides already
    mesh.scale.setScalar(shape.scale);
    mesh.castShadow = mesh.receiveShadow = true;
    mesh.frustumCulled = false;
    return mesh;
  });
  let view = 0, near = 1; // the building alone, with the streets or with the city, and how close
  const wear = (look) => { for (const m of parts) if (m.visible = !!m.looks[look] && !(view < 1 && m === parts[3]) && !(view < 2 && m === parts[4])) m.material = m.looks[look]; };
  scene.add(...parts, new T.HemisphereLight("#ffffff", "#e9e2ee", 2.1));
  const sun = new T.DirectionalLight("#fff6ea", 2.1);
  sun.position.set(-14, 20, 15);
  sun.castShadow = true;
  sun.shadow.mapSize.set(2048, 2048);
  sun.shadow.normalBias = .05;
  sun.shadow.radius = 3;
  Object.assign(sun.shadow.camera, city ? { left: -46, right: 46, top: 46, bottom: -46, near: -40, far: 90 } : { left: -20, right: 20, top: 20, bottom: -20, near: 1, far: 60 });
  scene.add(sun);

  // ── The paper ────────────────────────────────────────────────────────────
  const target = (options) => new T.WebGLRenderTarget(1, 1, options);
  const lit = target({ samples: 4, type: T.HalfFloatType }), edges = target({ type: T.HalfFloatType });
  const papers = [target({ depthBuffer: false }), target({ depthBuffer: false }), target({ depthBuffer: false })];
  // The brush leaves water on a small canvas of its own.
  const water = document.createElement("canvas"), w = water.getContext("2d");
  water.width = water.height = 1;
  let brush = new T.CanvasTexture(water);
  const u = {
    lit: { value: lit.texture }, edges: { value: edges.texture }, brush: { value: brush },
    paperA: { value: papers[0].texture }, paperB: { value: papers[1].texture }, paperC: { value: papers[2].texture },
    size: { value: new T.Vector2() }, dpr: { value: 1 }, wet: { value: 1 }, disc: { value: new T.Vector3() }, floorY: { value: 0 },
    ...Object.fromEntries(Object.entries(colours).map(([k, v]) => [k, { value: new T.Vector3(...v) }])),
  };
  const flat = { vertexShader: SCREEN, depthTest: false, depthWrite: false };
  const print = new T.ShaderMaterial({ ...flat, uniforms: u, fragmentShader: PRINT });
  const pulp = new T.ShaderMaterial({ ...flat, uniforms: { dpr: u.dpr, which: { value: 0 } }, fragmentShader: PAPER });
  const sheet = new T.Mesh(new T.PlaneGeometry(2, 2), print), page = new T.Scene();
  sheet.frustumCulled = false;
  page.add(sheet);

  // ── View ─────────────────────────────────────────────────────────────────
  const camera = new T.PerspectiveCamera(24, 1, 5, 900), v = new T.Vector3();
  const middle = new T.Vector3(0, hero ? top * .345 : top * .24, 0);
  let turn = hero ? -.5 : thing ? .55 : -.55, tilt = hero ? .2 : thing ? .3 : .42, queued = 0, W = 0, H = 0;
  function render() {
    queued = 0;
    const narrow = W < 760, wide = W / H;
    let far = hero ? (narrow ? Math.max(80, 62 / wide) : Math.max(62, 74 / Math.min(wide, 1.5))) : thing ? Math.max(33, 42 / wide) : Math.max(46, (narrow ? 94 : 80) / wide);
    if (!thing) far *= spread * (city ? (narrow ? .58 : .95) : 1);
    if (city) {
      // From the whole city to the building alone.
      far += (Math.max(47, 58 / wide) - far) * near;
      middle.y = top * (.1 + .32 * near);
    }
    camera.position.set(Math.sin(turn) * Math.cos(tilt), Math.sin(tilt), Math.cos(turn) * Math.cos(tilt)).multiplyScalar(far).add(middle);
    camera.lookAt(middle);
    // On the home page it stands to the right of the name, or under it on a phone.
    if (hero) camera.setViewOffset(W, H, narrow ? 0 : -W * .17, narrow ? -H * .13 : -H * .02, W, H);
    if (city) camera.setViewOffset(W, H, 0, H * (narrow ? .12 : .045), W, H); // clear of the controls
    camera.updateMatrixWorld();
    const size = Math.min(W, H * 1.2);
    v.set(0, hero ? 7.4 : 4, 0).project(camera);
    if (hero) u.disc.value.set((v.x * .5 + .5) * W + size * (narrow ? .06 : .1), (v.y * .5 + .5) * H + size * .04, size * (narrow ? .36 : .31) / spread);
    if (hero) u.disc.value.y = Math.min(u.disc.value.y, H - u.disc.value.z - 76); // clear of the menu
    else u.disc.value.set(W * .5 + size * .2, Math.min((v.y * .5 + .5) * H + size * .14, H - size * .24), size * .22);
    v.set(0, -.3, 0).project(camera);
    u.floorY.value = (v.y * .5 + .5) * H + 10;
    wear(0); renderer.setClearColor(0, 0); renderer.setRenderTarget(lit); renderer.render(scene, camera);
    wear(1); renderer.setClearColor(0, 1); renderer.setRenderTarget(edges); renderer.render(scene, camera);
    renderer.setRenderTarget(null); renderer.render(page, camera);
  }
  const draw = () => { queued ||= requestAnimationFrame(render); };
  function resize() {
    if (canvas.clientWidth === W && canvas.clientHeight === H) return;
    W = canvas.clientWidth; H = canvas.clientHeight;
    if (!W || !H) return;
    const dpr = Math.min(devicePixelRatio, 2);
    renderer.setPixelRatio(dpr); renderer.setSize(W, H, false);
    for (const t of [lit, edges, ...papers]) t.setSize(Math.round(W * dpr), Math.round(H * dpr));
    u.size.value.set(Math.round(W * dpr), Math.round(H * dpr)); u.dpr.value = dpr;
    sheet.material = pulp;
    papers.forEach((t, i) => { pulp.uniforms.which.value = i; renderer.setRenderTarget(t); renderer.render(page, camera); });
    sheet.material = print;
    water.width = Math.ceil(W / 4); water.height = Math.ceil(H / 4);
    w.fillStyle = "#000"; w.fillRect(0, 0, water.width, water.height);
    brush.dispose(); u.brush.value = brush = new T.CanvasTexture(water); // a texture cannot change size
    camera.aspect = W / H; camera.updateProjectionMatrix();
    render();
  }

  // ── Hands ────────────────────────────────────────────────────────────────
  const move = (a, b) => { turn += a; tilt = Math.min(1.35, Math.max(.05, tilt + b)); draw(); };
  let held = null, still = false;
  // The cover invites people to move the model. The invitation leaves once they do.
  const moved = () => canvas.parentElement.classList.add("moved");
  const nudge = () => { // a click alone turns it a little
    const t0 = performance.now();
    let gone = 0;
    const step = (now) => {
      const t = matchMedia("(prefers-reduced-motion: reduce)").matches ? 1 : Math.min(1, Math.max(0, now - t0) / 900), at = .8 * t * t * (3 - 2 * t);
      move(at - gone, 0); gone = at;
      if (t < 1 && !held) requestAnimationFrame(step);
    };
    requestAnimationFrame(step);
  };
  canvas.addEventListener("pointerdown", (e) => { held = [e.clientX, e.clientY]; still = true; canvas.setPointerCapture(e.pointerId); });
  canvas.addEventListener("pointermove", (e) => {
    if (!held || still && Math.hypot(e.clientX - held[0], e.clientY - held[1]) < 5) return;
    still = false; moved();
    move((held[0] - e.clientX) * .006, (e.clientY - held[1]) * .004); held = [e.clientX, e.clientY];
  });
  canvas.addEventListener("pointerup", () => { held = null; if (hero && still) { moved(); nudge(); } });
  canvas.addEventListener("pointercancel", () => { held = null; });
  canvas.addEventListener("keydown", (e) => {
    const d = { ArrowLeft: [-.12, 0], ArrowRight: [.12, 0], ArrowUp: [0, .06], ArrowDown: [0, -.06] }[e.key];
    if (d) { e.preventDefault(); moved(); move(...d); }
  });

  if (slider) {
    const cut = () => {
      const low = +canvas.dataset.low; // the height of a table
      plane.constant = cutY.value = +slider.value === 100 ? 1e4 : low + (top - low) * slider.value / 100;
      renderer.shadowMap.needsUpdate = true; draw();
    };
    slider.addEventListener("input", cut);
    cut();
  }
  const views = city ? [...canvas.closest(".model").querySelectorAll("[data-view]")] : [];
  for (const button of views) button.addEventListener("click", () => {
    const to = +button.dataset.view;
    view = to;
    for (const b of views) b.setAttribute("aria-pressed", b === button);
    const from = near, end = to ? 0 : 1, t0 = performance.now();
    const step = (now) => {
      if (view !== to) return; // another was pressed on the way
      const t = calm ? 1 : Math.min(1, Math.max(0, now - t0) / 1100);
      near = from + (end - from) * t * t * (3 - 2 * t); draw();
      if (t < 1) requestAnimationFrame(step);
    };
    renderer.shadowMap.needsUpdate = true;
    requestAnimationFrame(step);
  });
  renderer.shadowMap.needsUpdate = true;
  const calm = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const paintIn = (time) => {
    const from = u.wet.value, t0 = performance.now();
    const step = (now) => {
      const t = Math.min(1, Math.max(0, now - t0) / time);
      u.wet.value = from + (1 - from) * t * t * (3 - 2 * t); draw();
      if (t < 1) requestAnimationFrame(step);
    };
    requestAnimationFrame(step);
  };
  if (!calm) u.wet.value = 0;
  resize();
  canvas.parentElement.classList.add("ready");
  new ResizeObserver(resize).observe(canvas);
  if (calm) return;

  // With a mouse, the home page starts as an ink drawing and is painted where
  // the pointer goes. It finishes by itself once enough is painted, or if the
  // mouse stays away. Without one, it is painted on arrival.
  if (!hero || !matchMedia("(hover: hover) and (pointer: fine)").matches) { paintIn(2600); return; }
  let strokes = 0, last = null, done = false;
  const finish = () => { if (!done) { done = true; clearTimeout(rest); paintIn(3500); } };
  let rest = setTimeout(finish, 5000);
  canvas.parentElement.addEventListener("pointermove", (e) => {
    if (done || e.pointerType === "touch") return;
    const box = canvas.getBoundingClientRect(), at = [(e.clientX - box.left) / 4, (e.clientY - box.top) / 4];
    const from = last ?? at, far = Math.hypot(at[0] - from[0], at[1] - from[1]), r = Math.min(W, H) / 4 * .11;
    for (let d = 0; d <= far; d += r * .3) {
      const k = far ? d / far : 1, x = from[0] + (at[0] - from[0]) * k, y = from[1] + (at[1] - from[1]) * k;
      const f = w.createRadialGradient(x, y, 0, x, y, r);
      f.addColorStop(0, "rgba(255,255,255,.5)"); f.addColorStop(.6, "rgba(255,255,255,.25)"); f.addColorStop(1, "rgba(255,255,255,0)");
      w.fillStyle = f; w.fillRect(x - r, y - r, 2 * r, 2 * r);
    }
    last = at; strokes += far;
    brush.needsUpdate = true; draw();
    clearTimeout(rest);
    if (strokes > (W + H) / 4 * 5) finish(); else rest = setTimeout(finish, 5000);
  });
}
