// Donut: a glazed ring doughnut tumbling in the dark, after Andy Sloane's donut.c (2006), which spun
// a shaded torus in 80×22 characters of C. Same idea, a real renderer behind it: pink icing with a
// dripping edge, sprinkles, colour, and the donut.c ramp `.,-~:;=!*#$@` for the dough.
import * as THREE from 'three';
import { runObject, shadeGLSL, tag, g, seeded } from '../../engine/index.js';

const CLS = { dough: 1, icing: 2, sprinkle: 3 };
const rnd = seeded(7);
const R = 2.1, r = .95; // ring radius, tube radius
const TAU = Math.PI * 2;

// The icing covers the top of the tube down to a wavy edge with a few drips: in tube angle v it runs
// from -edge(u) to π + edge(u), where u goes round the ring (v = 0 is the outer equator, π/2 the top).
const edge = (u) => .3 + .12 * Math.sin(5 * u + 1) + .07 * Math.sin(13 * u) + .22 * Math.pow(Math.max(0, Math.sin(7 * u + 2)), 10);

/** A point on a torus of tube radius rr, and its outward normal (before the torus is laid flat). */
const torusAt = (u, v, rr) => [
  [(R + rr * Math.cos(v)) * Math.cos(u), (R + rr * Math.cos(v)) * Math.sin(u), rr * Math.sin(v)],
  [Math.cos(v) * Math.cos(u), Math.cos(v) * Math.sin(u), Math.sin(v)],
];

function icingGeometry(nu = 256, nv = 48) {
  const pos = [], nor = [], idx = [];
  for (let i = 0; i <= nu; i++) {
    const u = i / nu * TAU, e = edge(u);
    for (let j = 0; j <= nv; j++) {
      const [p, n] = torusAt(u, -e + (Math.PI + 2 * e) * j / nv, r * 1.045);
      pos.push(...p); nor.push(...n);
    }
  }
  for (let i = 0; i < nu; i++) for (let j = 0; j < nv; j++) {
    const a = i * (nv + 1) + j, b = a + nv + 1;
    idx.push(a, b, a + 1, b, b + 1, a + 1);
  }
  const geo = new THREE.BufferGeometry();
  geo.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
  geo.setAttribute('normal', new THREE.Float32BufferAttribute(nor, 3));
  geo.setIndex(idx);
  return geo.rotateX(-Math.PI / 2);
}

function sprinkles(count = 240) {
  const colors = ['#ffe14a', '#4ac6ff', '#7cd957', '#ffffff', '#ff6b3d', '#c08bff'].map(c => new THREE.Color(c));
  const mesh = new THREE.InstancedMesh(new THREE.CapsuleGeometry(.05, .2, 2, 6), tag(new THREE.MeshStandardMaterial({ roughness: .5 }), CLS.sprinkle), count);
  const d = new THREE.Object3D(), up = new THREE.Vector3(0, 1, 0), flat = new THREE.Matrix4().makeRotationX(-Math.PI / 2);
  for (let i = 0; i < count; i++) {
    const u = rnd() * TAU, v = .2 + rnd() * (Math.PI - .4);
    const [p, n] = torusAt(u, v, r * 1.07);
    const normal = new THREE.Vector3(...n).applyMatrix4(flat).normalize();
    const along = new THREE.Vector3(rnd() - .5, rnd() - .5, rnd() - .5).cross(normal).normalize(); // lies on the icing
    d.position.set(...p).applyMatrix4(flat);
    d.quaternion.setFromUnitVectors(up, along);
    d.updateMatrix(); mesh.setMatrixAt(i, d.matrix); mesh.setColorAt(i, colors[i % colors.length]);
  }
  mesh.castShadow = true;
  return mesh;
}

const rules = /* glsl */`
  if(cls<2.5){        // dough and icing: the donut.c ramp (colour tells them apart), edges where it turns sharply
    if(cls<1.5){ ${shadeGLSL(1.45)} } else { ${shadeGLSL(1.1)} }
    if(mag>.32 && L>.1) gl = edgeG;
  } else {            // sprinkles
    gl = L<.35?${g('+')}:${g('#')};
  }`;

runObject({
  title: 'Donut',
  duration: 12, // camera sweeps out and back in 24 s, so the whole scene loops every 24 s
  camera: { radius: 24, elevation: 20 },
  glyphs: { rules },
  async build(scene) {
    const donut = new THREE.Group();
    const dough = new THREE.Mesh(new THREE.TorusGeometry(R, r, 64, 160).rotateX(-Math.PI / 2),
      tag(new THREE.MeshStandardMaterial({ color: '#d39a5b', roughness: .85 }), CLS.dough));
    const icing = new THREE.Mesh(icingGeometry(), tag(new THREE.MeshStandardMaterial({ color: '#f06aa0', roughness: .32 }), CLS.icing));
    for (const m of [dough, icing]) { m.castShadow = m.receiveShadow = true; donut.add(m); }
    donut.add(sprinkles());
    scene.add(donut);
    const rim = new THREE.DirectionalLight('#8fb8ff', 1.6); rim.position.set(-12, 6, -14); scene.add(rim);
    // tumble on two axes like donut.c (a full roll and a full spin), slowly enough to read;
    // both periods divide the 24 s loop
    donut.rotation.order = 'YXZ';
    return (t) => donut.rotation.set(.6 + TAU * t / 12, TAU * t / 24, 0);
  },
}).catch(e => console.error(e));
