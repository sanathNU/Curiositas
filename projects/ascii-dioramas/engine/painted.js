// A painted 2D scene as a diorama source: one full-screen fragment shader draws the picture each
// frame (colour and surface class, like a tagged 3D material would), and the shared engine turns it
// into glyphs, tilt-shift and all. No meshes, lights or camera.
import * as THREE from 'three';
import { GLSL_NOISE } from './noise.js';

/**
 * Build a `source` for runDiorama from a GLSL `body` that sets `vec3 c` (sRGB colour, may go
 * above 1 for glow) and `float cls` (surface class). The body sees:
 *   vUv      0..1 across the screen, y up
 *   uA       screen aspect (width / height), so a scene can compose in `x = (vUv.x-.5)*uA`
 *   uT       time in seconds
 *   uPan     a small pan offset: a slow drift plus the viewer's drag; multiply it by a layer's
 *            nearness to get 2D parallax
 *   h21, vn, fbm   the engine's GLSL noise
 * `prelude` adds helper functions above main().
 */
export function paintedSource({ body, prelude = '', drift = .03 }) {
  const uniforms = { uT: { value: 0 }, uA: { value: 1 }, uPan: { value: new THREE.Vector2() } };
  const mat = new THREE.ShaderMaterial({
    uniforms, depthTest: false, depthWrite: false,
    vertexShader: 'varying vec2 vUv; void main(){ vUv = uv; gl_Position = vec4(position.xy,0.,1.); }',
    fragmentShader: /* glsl */`
uniform float uT, uA; uniform vec2 uPan;
varying vec2 vUv;
${GLSL_NOISE}
${prelude}
void main(){
  vec3 c = vec3(0.); float cls = 0.;
  ${body}
  gl_FragColor = vec4(pow(max(c,0.),vec3(2.2)), cls/16.); // the render target is linear
}`,
  });
  const quad = new THREE.Mesh(new THREE.PlaneGeometry(2, 2), mat); quad.frustumCulled = false;
  const scene = new THREE.Scene(); scene.add(quad);
  return {
    scene, camera: new THREE.Camera(),
    resize(aspect) { uniforms.uA.value = aspect; },
    /** Time, plus a pan from a slow drift and the viewer's drag (orbit yaw / elevation, ±80° and 14–86°). */
    update(t, dt, state) {
      uniforms.uT.value = t;
      const o = state?.orbit ?? { yaw: 0, el: 0 };
      uniforms.uPan.value.set(drift * Math.sin(t * .05) - o.yaw / 80 * .12, o.el / 80 * .06);
    },
  };
}
