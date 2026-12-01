// Teapot: the Utah teapot, modelled by Martin Newell in 1975 from a real Melitta teapot and the
// "hello world" of 3D graphics ever since (public domain; three.js ships its Bézier patches). Blue
// glazed porcelain on a slow turntable, steam curling from the spout.
import * as THREE from 'three';
import { TeapotGeometry } from 'three/examples/jsm/geometries/TeapotGeometry.js';
import { runObject, shadeGLSL, tag, g, seeded, drifters, fract } from '../../engine/index.js';

const CLS = { pot: 1, table: 2, steam: 3 };
const rnd = seeded(11);
const TAU = Math.PI * 2;

const rules = /* glsl */`
  if(cls<1.5){        // porcelain: the shading ramp, edges on the silhouette and the lid seam
    ${shadeGLSL(1.45)}
    if(mag>.3 && L>.08) gl = edgeG;
  } else if(cls<2.5){ // the plinth: sparse, so the pot stands out
    gl = L<.06?${g(' ')}:L<.16?${g('.')}:L<.3?${g(':')}:${g('=')};
  } else {            // steam
    gl = L<.5?${g('~')}:${g('s')};
  }`;

runObject({
  title: 'Teapot',
  camera: { target: [0, 2, 0], radius: 28, elevation: 22 },
  glyphs: { rules, bgByClass: { [CLS.table]: .25 } },
  async build(scene) {
    const geo = new TeapotGeometry(2.1, 14);
    geo.computeBoundingBox();
    const bottom = geo.boundingBox.min.y;
    const pot = new THREE.Mesh(geo, tag(new THREE.MeshStandardMaterial({ color: '#5d92dc', roughness: .2 }), CLS.pot));
    pot.position.y = -bottom; pot.castShadow = pot.receiveShadow = true;
    const turntable = new THREE.Group(); turntable.add(pot); scene.add(turntable);

    // a round walnut plinth, small enough that the pot stands in the dark room
    const table = new THREE.Mesh(new THREE.CylinderGeometry(4.6, 4.8, .5, 96).translate(0, -.25, 0),
      tag(new THREE.MeshStandardMaterial({ color: '#7a5236', roughness: .6 }), CLS.table));
    table.receiveShadow = true; scene.add(table);
    const rim = new THREE.DirectionalLight('#9fc4ff', 1.4); rim.position.set(-12, 8, -12); scene.add(rim);

    // the spout tip: the vertex furthest out along +x, near the top of the spout
    const p = geo.attributes.position, tip = new THREE.Vector3();
    for (let i = 0, best = -Infinity; i < p.count; i++) {
      const s = p.getX(i) + p.getY(i) * .4;
      if (s > best) { best = s; tip.set(p.getX(i), p.getY(i) - bottom, p.getZ(i)); }
    }
    const tipWorld = new THREE.Vector3();
    const steam = drifters(scene, {
      count: 140, cls: CLS.steam, rnd, color: [.5, .54, .62], geometry: new THREE.SphereGeometry(.13, 8, 6),
      place(s, t, d) {
        // k: 0 at the spout, 1 gone (rises about 3.5 units in 4.5 s); each puff wanders on its own
        // curl and spreads as it rises, so the plume widens and thins like real steam
        const k = fract(s[0] + t * .22), a = s[1] * TAU + t * (.6 + s[2]);
        d.position.copy(tipWorld).add(new THREE.Vector3(
          (Math.sin(a) * (.15 + k * 1.1) + k * .6) * (.6 + s[3] * .8), k * 3.5 + s[2] * .3, Math.cos(a * 1.3) * (.15 + k * .9)));
        d.scale.setScalar((.35 + k * 1.3) * (1 - Math.pow(k, 4)) * (.6 + s[3] * .7));
      },
    });
    return (t) => {
      turntable.rotation.y = TAU * t / 24; // two full turns per 48 s loop
      turntable.updateMatrixWorld();
      tipWorld.copy(tip).applyMatrix4(turntable.matrixWorld);
      steam(t);
    };
  },
}).catch(e => console.error(e));
