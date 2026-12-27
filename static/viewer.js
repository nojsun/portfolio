// Shows the 3D models that the Rust build writes to models/*.bin (the format is
// described in src/model.rs). Nothing loads until a model scrolls near the
// screen, and a frame is only drawn when something changes, so an idle page
// uses no GPU.

const still = matchMedia("(prefers-reduced-motion: reduce)").matches;

const nearby = new IntersectionObserver((entries) => {
  for (const { isIntersecting, target } of entries) {
    if (!isIntersecting) continue;
    nearby.unobserve(target);
    start(target).catch((e) => {
      console.error(e);
      if (target.querySelector("img")) return; // the poster is enough
      const p = document.createElement("p");
      p.textContent = target.dataset.error;
      target.replaceChildren(p);
    });
  }
}, { rootMargin: "200px" });
for (const box of document.querySelectorAll(".model")) nearby.observe(box);

// Reads a model file: { scale, meshes: [{ role, vertices, colours, indices }], instances }.
function parse(buffer) {
  const head = new DataView(buffer);
  if (head.getUint32(0, true) !== 0x314b414b) throw new Error("not a model file");
  const u32 = (at) => head.getUint32(at, true);
  const model = { scale: head.getFloat32(12, true), meshes: [], instances: [] };
  let at = 16;
  for (let i = u32(4); i > 0; i--) {
    const [nv, ni, role] = [u32(at), u32(at + 4), u32(at + 8)];
    at += 12;
    model.meshes.push({
      role,
      vertices: new Int16Array(buffer, at, nv * 4),
      colours: new Uint8Array(buffer, at + nv * 8, nv * 4),
      indices: new Uint16Array(buffer, at + nv * 12, ni),
      placed: [],
    });
    at += nv * 12 + ni * 2;
    at += at % 4;
  }
  for (let i = u32(8); i > 0; i--, at += 32) {
    const [mesh, x, y, z, turn, ax, ay, az] = new Float32Array(buffer, at, 8);
    model.meshes[mesh].placed.push({ x, y, z, turn, ax, ay, az });
  }
  return model;
}

async function start(box) {
  const [T, data] = await Promise.all([
    import("./vendor/three.js"),
    fetch(box.dataset.src).then((r) => {
      if (!r.ok) throw new Error(`${r.status} ${box.dataset.src}`);
      return r.arrayBuffer();
    }),
  ]);
  const model = parse(data);
  const hero = "hero" in box.dataset;
  const plan = "top" in box.dataset;
  const top = Number(box.dataset.top), storey = Number(box.dataset.storey);

  const renderer = new T.WebGLRenderer({ antialias: true, alpha: true, powerPreference: "low-power" });
  renderer.setPixelRatio(Math.min(devicePixelRatio, 2));
  renderer.localClippingEnabled = plan;
  renderer.shadowMap.enabled = true;
  renderer.shadowMap.type = T.PCFShadowMap;
  renderer.shadowMap.autoUpdate = false;

  const scene = new T.Scene();
  scene.add(new T.HemisphereLight("#ffffff", "#c9b8a2", 2.1));
  const sun = new T.DirectionalLight("#fff1de", 2.4);
  sun.castShadow = true;
  sun.shadow.mapSize.set(2048, 2048);
  sun.shadow.normalBias = 0.04;
  sun.shadow.bias = -0.0005;
  scene.add(sun, sun.target);

  // ── Materials: cut surfaces are the insides of the walls, painted flat ──
  const cutPlane = new T.Plane(new T.Vector3(0, -1, 0), 1e6);
  const clip = plan ? { clippingPlanes: [cutPlane], clipShadows: true } : {};
  const body = new T.MeshLambertMaterial({ vertexColors: true, flatShading: true, ...clip });
  const glass = new T.MeshLambertMaterial({ vertexColors: true, flatShading: true, transparent: true, opacity: plan ? 0.35 : 0.72, depthWrite: false, ...clip });
  // Pushed back a little, so the insides never show through the joints between walls.
  const inner = { side: T.BackSide, polygonOffset: true, polygonOffsetFactor: 2, polygonOffsetUnits: 8, ...clip };
  const poche = [new T.MeshBasicMaterial({ color: "#f2703a", ...inner }), null, new T.MeshBasicMaterial({ color: "#ffa46f", ...inner })];
  const GLASS = 1;

  const pieces = [];
  for (const m of model.meshes) {
    const g = new T.BufferGeometry();
    const xyz = new T.InterleavedBuffer(m.vertices, 4);
    g.setAttribute("position", new T.InterleavedBufferAttribute(xyz, 3, 0));
    g.setAttribute("color", new T.BufferAttribute(m.colours, 4, true));
    g.setIndex(new T.BufferAttribute(m.indices, 1));
    const mesh = new T.InstancedMesh(g, m.role === GLASS ? glass : body, m.placed.length);
    mesh.castShadow = mesh.receiveShadow = m.role !== GLASS;
    mesh.frustumCulled = false;
    scene.add(mesh);
    pieces.push({ mesh, placed: m.placed });
    if (plan && poche[m.role]) {
      const inside = new T.InstancedMesh(g, poche[m.role], m.placed.length);
      inside.instanceMatrix = mesh.instanceMatrix;
      inside.frustumCulled = false;
      scene.add(inside);
    }
  }

  // ── Pulling apart and cutting, both from 0 to 1 ─────────────────────────
  const up = new T.Vector3(0, 1, 0), size = new T.Vector3().setScalar(model.scale);
  const matrix = new T.Matrix4(), turn = new T.Quaternion(), at = new T.Vector3();
  let apart = 0, cut = 0;
  const camera = new T.PerspectiveCamera(28, 1, 0.1, 500);

  function pose() {
    for (const { mesh, placed } of pieces) {
      placed.forEach((p, i) => {
        at.set(p.x + p.ax * apart, p.y + p.ay * apart, p.z + p.az * apart);
        mesh.setMatrixAt(i, matrix.compose(at, turn.setFromAxisAngle(up, p.turn), size));
      });
      mesh.instanceMatrix.needsUpdate = true;
    }
    if (plan) {
      // The cut runs down from the top of the highest wall to just above the
      // lowest floor; at 0 nothing is cut.
      const highest = top + lift * apart + storey;
      cutPlane.constant = cut === 0 ? 1e6 : highest - cut * (highest - 0.25);
    }
    camera.zoom = 1 / (1 + (plan ? 0.25 : 0.5) * apart);
    camera.updateProjectionMatrix();
    renderer.shadowMap.needsUpdate = true;
    draw();
  }

  let queued = 0;
  function draw() {
    if (!queued) queued = requestAnimationFrame(() => { queued = 0; renderer.render(scene, camera); });
  }

  const lift = plan ? Math.max(...model.meshes.flatMap((m) => m.placed.map((p) => p.ay))) : 0;

  // ── Framing ─────────────────────────────────────────────────────────────
  pose();
  const bounds = new T.Box3();
  for (const { mesh } of pieces) {
    mesh.computeBoundingBox();
    bounds.union(mesh.boundingBox);
  }
  const middle = bounds.getCenter(new T.Vector3());
  const extent = bounds.getSize(new T.Vector3());
  const radius = extent.length() / 2;

  const ground = new T.Mesh(new T.PlaneGeometry(radius * 8, radius * 8).rotateX(-Math.PI / 2), new T.ShadowMaterial({ opacity: 0.18 }));
  ground.position.y = bounds.min.y - 0.01;
  ground.receiveShadow = true;
  scene.add(ground);

  sun.target.position.copy(middle);
  sun.position.copy(middle).add(new T.Vector3(-0.75, 1.5, 0.85).setLength(radius * 3));
  const reach = radius * 1.35;
  Object.assign(sun.shadow.camera, { left: -reach, right: reach, top: reach, bottom: -reach, near: radius * 0.5, far: radius * 6 });

  const controls = new T.OrbitControls(camera, renderer.domElement);
  controls.enablePan = false;
  controls.maxPolarAngle = 1.5;
  controls.target.copy(middle);
  const view = plan ? new T.Vector3(-0.45, 1.05, 0.9) : new T.Vector3(-0.55, 0.42, 1);
  view.normalize();

  // Far enough back for every corner of the model to fit, in any shape of box.
  function frame() {
    const side = new T.Vector3().crossVectors(up, view).normalize();
    const over = new T.Vector3().crossVectors(view, side);
    const tall = Math.tan((camera.fov * Math.PI) / 360), wide = tall * camera.aspect;
    let distance = 0;
    for (let i = 0; i < 8; i++) {
      at.set(i & 1 ? extent.x : -extent.x, i & 2 ? extent.y : -extent.y, i & 4 ? extent.z : -extent.z).divideScalar(2);
      distance = Math.max(distance, at.dot(view) + Math.max(Math.abs(at.dot(side)) / wide, Math.abs(at.dot(over)) / tall));
    }
    distance *= 1.02;
    camera.position.copy(middle).addScaledVector(view, distance);
    camera.near = distance / 50;
    camera.far = distance * 6;
    controls.minDistance = distance * 0.35;
    controls.maxDistance = distance * 1.6;
    camera.updateProjectionMatrix();
    controls.update();
  }

  let moved = false;
  function resize() {
    const { clientWidth: w, clientHeight: h } = box;
    if (!w || !h) return;
    renderer.setSize(w, h, false);
    camera.aspect = w / h;
    camera.updateProjectionMatrix();
    if (!moved) frame();
    // Setting the size clears the canvas: draw now, not in the next frame.
    renderer.render(scene, camera);
  }

  // ── Input ───────────────────────────────────────────────────────────────
  const canvas = renderer.domElement;
  canvas.tabIndex = 0;
  canvas.setAttribute("role", "img");
  canvas.setAttribute("aria-label", box.dataset.label);
  // One finger turns the model sideways and still scrolls the page; the wheel
  // zooms only with Ctrl or ⌘, as on maps.
  canvas.style.touchAction = "pan-y";
  canvas.addEventListener("wheel", (e) => { if (!e.ctrlKey && !e.metaKey) e.stopImmediatePropagation(); }, { capture: true });
  controls.addEventListener("start", () => { moved = true; });
  controls.addEventListener("change", draw);
  canvas.addEventListener("keydown", (e) => {
    const [a, b] = { ArrowLeft: [-0.12, 0], ArrowRight: [0.12, 0], ArrowUp: [0, -0.1], ArrowDown: [0, 0.1] }[e.key] ?? [];
    if (a === undefined) return;
    e.preventDefault();
    moved = true;
    at.copy(camera.position).sub(middle);
    const flat = Math.hypot(at.x, at.z), r = at.length();
    const azimuth = Math.atan2(at.x, at.z) + a;
    const polar = Math.min(1.5, Math.max(0.05, Math.atan2(flat, at.y) + b));
    at.set(Math.sin(polar) * Math.sin(azimuth), Math.cos(polar), Math.sin(polar) * Math.cos(azimuth)).multiplyScalar(r);
    camera.position.copy(middle).add(at);
    controls.update();
    draw();
  });

  const sliders = {};
  for (const input of box.parentElement.querySelectorAll(".model-bar input")) {
    sliders[input.name] = input;
    input.closest("label").hidden = false;
    input.addEventListener("input", () => {
      const v = input.value / 100;
      if (input.name === "cut") cut = 1 - v; // the slider is the height left standing
      else apart = v;
      pose();
    });
  }

  // A plan opens the way plans are drawn: cut at 1.2 m, floors lifted apart.
  if (plan) {
    apart = lift > 0 ? 0.6 : 0;
    cut = (storey - 1.2) / (top + lift * apart + storey - 0.25);
    if (sliders.apart) sliders.apart.value = apart * 100;
    if (sliders.cut) sliders.cut.value = (1 - cut) * 100;
    if (lift > 0) {
      extent.y += lift * apart;
      middle.y += (lift * apart) / 2;
      controls.target.copy(middle);
    }
  }
  pose();
  resize();
  box.replaceChildren(canvas);
  new ResizeObserver(resize).observe(box);

  // The model on the index page puts itself together once.
  if (hero && !still) {
    const t0 = performance.now(), length = 1800;
    const step = (now) => {
      const t = Math.min(1, Math.max(0, (now - t0) / length));
      apart = (1 - t) ** 3;
      pose();
      if (t < 1) requestAnimationFrame(step);
    };
    step(t0);
  }
}
