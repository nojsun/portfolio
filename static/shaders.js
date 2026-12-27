// The shaders of the 3D models (static/viewer.js): what surfaces are made of,
// glass that mirrors a sky, and the last step from light to screen colours.
// Everything is computed from positions, so there are no textures to download.

const common = /* glsl */`
varying vec3 vPlace;   // position in the piece, in metres
varying float vFinish; // see Finish in src/model.rs

float hash(vec3 p) {
  p = fract(p * vec3(0.1031, 0.1030, 0.0973));
  p += dot(p, p.yxz + 33.33);
  return fract((p.x + p.y) * p.z);
}
float noise(vec3 p) {
  vec3 i = floor(p), f = fract(p);
  f = f * f * (3.0 - 2.0 * f);
  vec2 e = vec2(0.0, 1.0);
  return mix(
    mix(mix(hash(i), hash(i + e.yxx), f.x), mix(hash(i + e.xyx), hash(i + e.yyx), f.x), f.y),
    mix(mix(hash(i + e.xxy), hash(i + e.yxy), f.x), mix(hash(i + e.xyy), hash(i + e.yyy), f.x), f.y), f.z);
}
`;

const finishes = /* glsl */`
float pixel; // size of a pixel on the surface, in metres

// How much of a detail of this size to draw: none once it is finer than a pixel.
float seen(float size) { return 1.0 - smoothstep(0.25, 0.9, pixel / size); }

// 1 in the joints of a grid, 0 elsewhere.
float joints(vec2 p, float width) {
  vec2 d = abs(fract(p) - 0.5);
  float w = width + pixel;
  return (1.0 - smoothstep(0.0, w, 0.5 - max(d.x, d.y))) * seen(width * 3.0);
}

// How the finish changes the colour (x), the height of the surface in metres
// (y) and how rough it is (z).
vec3 finish(int kind, vec3 p) {
  if (kind == 1) { // rammed earth: uneven layers with grit and small stones
    float y = p.y + 0.03 * noise(p * vec3(1.3, 0.0, 1.3));
    float layer = noise(vec3(0.0, y * 9.0, 0.0)) - 0.5;
    float fine = (noise(p * vec3(4.0, 55.0, 4.0)) - 0.5) * seen(0.02);
    float grit = (noise(p * 90.0) - 0.5) * seen(0.011);
    float worn = noise(p * 2.3) - 0.5;
    return vec3(1.0 + 0.26 * layer + 0.2 * fine + 0.22 * grit + 0.12 * worn, 0.004 * fine + 0.0025 * grit, 0.95);
  }
  if (kind == 2) { // stone, concrete and brick
    float grain = (noise(p * 70.0) - 0.5) * seen(0.014);
    return vec3(1.0 + 0.07 * (noise(p * 3.0) - 0.5) + 0.16 * grain, 0.0015 * grain, 0.85);
  }
  if (kind == 3) return vec3(0.72 + 0.6 * mix(0.5, noise(p * 26.0), seen(0.04)), 0.0, 0.8);
  if (kind == 4) return vec3(1.0 + 0.08 * (noise(p * 5.0) - 0.5), 0.0, 0.5);
  if (kind == 5) { // cloth
    float weave = (noise(p * 160.0) - 0.5) * seen(0.007);
    return vec3(1.0 + 0.1 * (noise(p * 7.0) - 0.5) + 0.2 * weave, 0.0006 * weave, 1.0);
  }
  if (kind == 6) { // floor boards along x, 14 cm wide
    float row = floor(p.z / 0.14);
    float x = p.x + 1.7 * hash(vec3(row, 3.0, 1.0));
    float board = hash(vec3(row, floor(x / 1.8), 7.0));
    float grain = noise(vec3(x * 2.5, row, p.z * 60.0)) - 0.5;
    float gap = max(joints(vec2(0.5, p.z / 0.14), 0.03), joints(vec2(x / 1.8, 0.5), 0.0025));
    return vec3((0.86 + 0.28 * board + 0.2 * grain * seen(0.016)) * (1.0 - 0.5 * gap), 0.0, 0.55);
  }
  if (kind == 7 || kind == 8) { // tiles of 30 cm, paving slabs of 60 cm
    float side = kind == 7 ? 0.3 : 0.6;
    vec2 q = p.xz / side;
    float tone = hash(vec3(floor(q), 5.0)) - 0.5;
    float grain = (noise(p * 45.0) - 0.5) * seen(0.022);
    float rough = kind == 7 ? 0.0 : 1.0;
    return vec3((1.0 + (0.05 + 0.12 * rough) * tone + 0.14 * rough * grain) * (1.0 - 0.3 * joints(q, 0.014)), 0.0, 0.5 + 0.4 * rough);
  }
  if (kind >= 9) { // timber, with its grain along x, y or z
    vec3 q = kind == 9 ? p : kind == 10 ? p.yxz : p.zyx;
    float rings = noise(q * vec3(0.9, 14.0, 14.0));
    float grain = (noise(q * vec3(3.0, 95.0, 95.0)) - 0.5) * seen(0.011);
    return vec3(1.0 + 0.3 * (rings - 0.5) + 0.26 * grain, 0.0008 * grain, 0.72);
  }
  float trowel = noise(p * 6.0) - 0.5; // plaster
  return vec3(1.0 + 0.035 * trowel, 0.0, 0.92);
}
`;

/** Gives a MeshStandardMaterial the finishes stored in the model's vertices. */
export function surface(material) {
  material.onBeforeCompile = (shader) => {
    shader.vertexShader = shader.vertexShader
      .replace("#include <common>", `#include <common>\n${common}`)
      .replace("#include <begin_vertex>", /* glsl */`#include <begin_vertex>
        vFinish = (1.0 - color.a) * 255.0;
        vPlace = position;
        #ifdef USE_INSTANCING
          vPlace = position * length(instanceMatrix[0].xyz);
        #endif`);
    shader.fragmentShader = shader.fragmentShader
      .replace("#include <common>", `#include <common>\n${common}${finishes}`)
      .replace("#include <color_fragment>", /* glsl */`
        vec3 dx = dFdx(vPlace), dy = dFdy(vPlace);
        pixel = max(length(dx), length(dy));
        vec3 made = finish(int(vFinish + 0.5), vPlace);
        diffuseColor.rgb *= vColor.rgb * made.x;`)
      .replace("#include <roughnessmap_fragment>", "float roughnessFactor = made.z;")
      .replace("#include <normal_fragment_maps>", /* glsl */`{
        // Tilts the surface by the slope of the finish.
        vec3 px = dFdx(-vViewPosition), py = dFdy(-vViewPosition);
        vec3 r1 = cross(py, normal), r2 = cross(normal, px);
        float det = dot(px, r1);
        vec3 slope = sign(det) * (dFdx(made.y) * r1 + dFdy(made.y) * r2);
        normal = normalize(abs(det) * normal - slope);
      }`);
  };
  return material;
}

/** Glass: clear when looked through, a mirror of the sky at a slant. */
export function glazing(material) {
  material.onBeforeCompile = (shader) => {
    shader.fragmentShader = shader.fragmentShader.replace("#include <opaque_fragment>", /* glsl */`
      vec3 eye = normalize(vViewPosition);
      vec3 mirrored = inverseTransformDirection(reflect(-eye, normal), viewMatrix);
      float fresnel = 0.05 + 0.95 * pow(1.0 - saturate(dot(eye, normal)), 5.0);
      vec3 sky = mix(vec3(1.0, 0.93, 0.84), vec3(0.36, 0.55, 0.8), smoothstep(0.0, 0.7, mirrored.y));
      sky = mix(vec3(0.42, 0.37, 0.31), sky, smoothstep(-0.12, 0.04, mirrored.y));
      float clear = diffuseColor.a;
      diffuseColor.a = mix(clear, 1.0, fresnel);
      outgoingLight = (outgoingLight * clear * (1.0 - fresnel) + sky * fresnel) / diffuseColor.a;
      #include <opaque_fragment>`);
  };
  return material;
}

/**
 * The ground under a model `x` by `z` metres: it shows only shadows, which fade
 * out within `reach`, so they never end in a line at the edge of the picture.
 */
export function ground(material, x, z, reach) {
  const metres = (n) => n.toFixed(3);
  material.onBeforeCompile = (shader) => {
    shader.vertexShader = shader.vertexShader
      .replace("#include <common>", "#include <common>\nvarying vec2 vGround;")
      .replace("#include <begin_vertex>", "#include <begin_vertex>\nvGround = position.xz;");
    shader.fragmentShader = shader.fragmentShader
      .replace("#include <common>", "#include <common>\nvarying vec2 vGround;")
      .replace("#include <tonemapping_fragment>", /* glsl */`
        vec2 away = max(abs(vGround) - vec2(${metres(x / 2)}, ${metres(z / 2)}), 0.0);
        gl_FragColor.a *= 1.0 - smoothstep(0.0, ${metres(reach)}, length(away));`);
  };
  return material;
}

/** Copies a picture over the whole screen. */
export const copy = {
  vertexShader: /* glsl */`varying vec2 vUv; void main() { vUv = uv; gl_Position = vec4(position.xy, 0.0, 1.0); }`,
  fragmentShader: /* glsl */`uniform sampler2D picture; varying vec2 vUv; void main() { gl_FragColor = texture2D(picture, vUv); }`,
};

/** Turns light into screen colours. The model is see-through where it is empty. */
export const develop = {
  vertexShader: copy.vertexShader,
  fragmentShader: /* glsl */`
    uniform sampler2D picture;
    varying vec2 vUv;
    void main() {
      vec4 light = texture2D(picture, vUv);
      gl_FragColor = vec4(light.rgb / max(light.a, 1e-4), 1.0);
      #include <tonemapping_fragment>
      #include <colorspace_fragment>
      gl_FragColor = vec4(gl_FragColor.rgb, 1.0) * light.a;
    }`,
};
