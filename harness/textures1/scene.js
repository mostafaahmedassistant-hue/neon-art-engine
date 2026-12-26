// Textures parity scene: the same geometry the port's src/textures.rs builds in
// Textures::load, made with the engine's own helpers (blockyStage, texturedMat, sign).
// Camera is the port's textures::scene() camera: pos (0,2.2,6.4), look (0,1.4,0), fov 40.
import * as THREE from 'three';
import { blockyStage, sign } from '../cute3d-engine/blocky.js';
import { texturedMat } from '../cute3d-engine/extras.js';

const stage = blockyStage();
const { renderer, scene, camera } = stage;

// blockyStage leaves the camera at its createStage default; the textures scene uses
// the blocky default camera (blocky_scene in main.rs line 1005).
camera.position.set(0, 2.2, 6.4);
camera.lookAt(0, 1.4, 0);
camera.fov = 40;
camera.updateProjectionMatrix();

// blocky.js sign() draws with 'Poppins' and falls back to sans-serif if the page
// has not loaded it; the engine ships the 800 latin woff2 for exactly this.
const poppins = new FontFace('Poppins',
  'url(../cute3d-engine/vendor/fonts/poppins-latin-800-normal.woff2)',
  { weight: '800', style: 'normal' });
await poppins.load();
document.fonts.add(poppins);
await document.fonts.load('800 200px Poppins');

// wood floor: PlaneGeometry(30,30), flat, repeat 4, receives the stone's shadow
const floor = new THREE.Mesh(new THREE.PlaneGeometry(30, 30), texturedMat('wood', 4));
floor.rotation.x = -Math.PI * 0.5;
floor.castShadow = false;
floor.receiveShadow = true;
scene.add(floor);

// stone wall: PlaneGeometry(2.6,2.6) at (0,1.3,0) tipped back 0.35 rad, casts
const stone = new THREE.Mesh(new THREE.PlaneGeometry(2.6, 2.6), texturedMat('stone', 1));
stone.position.set(0, 1.3, 0);
stone.rotation.x = -0.35;
stone.castShadow = true;
stone.receiveShadow = true;
scene.add(stone);

// sign: the engine's own canvas sign, unlit MeshBasicMaterial
const sgn = sign('WELCOME HOME', 2.4, 0.8);
sgn.position.set(0, 2.75, 0.35);
scene.add(sgn);

window.renderFrame = (t) => { renderer.render(scene, camera); };
window.renderFrame(0);
window.__ready = true;
