// LiveSetup — « 3D Studio » : rendu Three.js temps réel (PBR + environnement studio PMREM local).
//
// Écrans plein cadre (Starting Soon, Pause, Fin) et fond vertical : anneaux sculptés en métal calés sur
// // le plateau HTML [data-stage], ombre de contact au sol,
// emblème facetté irisé, éclairage rim deux tons, micro-parallaxe de caméra, bokeh dont la taille
// suit la distance au plan de netteté (profondeur de champ simulée), entrée 3D propre à chaque écran.
// Cadre webcam : biseau extrudé en caméra orthographique, au pixel près de la source, centre
// réellement transparent (alpha prémultiplié), reflet qui fait le tour du cadre.
//
// Géométrie : celle exportée par scripts/blender/studio_assets.py (studio-assets.js, .glb en base64)
// si présente, sinon générée ici à l'identique (procédural déterministe). Couleurs : marque
// LiveSetup, mises à jour à chaud par LiveSetupOverlay.setTheme().
import * as THREE from 'three';
import { RoomEnvironment } from './three-room-environment.js';

const FPS = { starting_soon: 60, brb: 60, ending: 60, backdrop: 30, webcam_frame: 30 };
// Vignettes de l'application (?thumb) : rendu réduit (≈ 0,4 px par px CSS, 24 i/s, sans
// anticrénelage) — 3 cartes + l'aperçu ne saturent ni le GPU ni la limite de contextes WebGL de
// WebView2. OBS n'utilise jamais ce paramètre : son rendu reste en pleine définition.
const THUMB = new URLSearchParams(location.search).has('thumb');
const THUMB_FPS = 24;

// Contexte WebGL perdu (GPU saturé par un jeu, pilote réinitialisé, trop de contextes) : bascule
// sur le décor CSS équivalent au lieu d'un écran noir. Fermeture de la page : contexte libéré
// tout de suite (sans attendre le ramasse-miettes), pour que l'aperçu suivant en dispose.
function guard(renderer, canvas) {
  canvas.addEventListener('webglcontextlost', (e) => {
    e.preventDefault();
    renderer.setAnimationLoop(null);
    document.body.classList.remove('gl-on');
    document.body.classList.add('no-webgl');
    console.warn('[LiveSetup] 3D Studio : contexte WebGL perdu, décor CSS');
  });
  addEventListener('pagehide', () => { renderer.setAnimationLoop(null); renderer.dispose(); renderer.forceContextLoss(); });
}
// Pause demandée par l'application (vignette non survolée, onglet masqué) : la dernière image reste.
const idle = (api) => api.paused === true || document.visibilityState === 'hidden';

// Générateur pseudo-aléatoire à graine fixe : même image à chaque chargement.
function rng(seed) {
  return () => {
    seed |= 0; seed = (seed + 0x6d2b79f5) | 0;
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}
const easeOutExpo = (x) => (x >= 1 ? 1 : 1 - Math.pow(2, -10 * x));
const easeInOut = (x) => (x < 0.5 ? 4 * x * x * x : 1 - Math.pow(-2 * x + 2, 3) / 2);
const clamp01 = (x) => Math.min(1, Math.max(0, x));
// Horloge (THREE.Timer, r188+) : temps écoulé en secondes depuis le chargement de la page.
function makeClock() {
  const timer = new THREE.Timer();
  return { getElapsedTime: () => (timer.update(), timer.getElapsed()) };
}
const color = (hex, fallback) => new THREE.Color(/^#[0-9a-f]{6}$/i.test(hex || '') ? hex : fallback);

function makeRenderer(canvas) {
  const r = new THREE.WebGLRenderer({ canvas, alpha: true, antialias: !THUMB, premultipliedAlpha: true, powerPreference: THUMB ? 'low-power' : 'high-performance' });
  r.setClearColor(0x000000, 0); // transparence réelle pour OBS
  r.setPixelRatio(THUMB ? 0.4 : Math.min(window.devicePixelRatio || 1, 2));
  guard(r, canvas);
  r.outputColorSpace = THREE.SRGBColorSpace;
  r.toneMapping = THREE.ACESFilmicToneMapping;
  r.toneMappingExposure = 1.05;
  return r;
}

function studioEnvironment(renderer) {
  const pmrem = new THREE.PMREMGenerator(renderer);
  const env = pmrem.fromScene(new RoomEnvironment(), 0.035).texture;
  pmrem.dispose();
  return env;
}

// ── Géométries procédurales (mêmes proportions que le script Blender) ─────────
function ringGeometry(outer, inner, depth, bevel) {
  const s = new THREE.Shape();
  s.absarc(0, 0, outer, 0, Math.PI * 2, false);
  const h = new THREE.Path();
  h.absarc(0, 0, inner, 0, Math.PI * 2, true);
  s.holes.push(h);
  const g = new THREE.ExtrudeGeometry(s, { depth, bevelEnabled: true, bevelThickness: bevel, bevelSize: bevel, bevelSegments: 5, curveSegments: 128 });
  g.center();
  return g;
}

function roundedRect(path, w, h, r) {
  const x = -w / 2, y = -h / 2;
  r = Math.min(r, w / 2, h / 2);
  path.moveTo(x + r, y);
  path.lineTo(x + w - r, y);
  path.quadraticCurveTo(x + w, y, x + w, y + r);
  path.lineTo(x + w, y + h - r);
  path.quadraticCurveTo(x + w, y + h, x + w - r, y + h);
  path.lineTo(x + r, y + h);
  path.quadraticCurveTo(x, y + h, x, y + h - r);
  path.lineTo(x, y + r);
  path.quadraticCurveTo(x, y, x + r, y);
  return path;
}

function frameGeometry(w, h, thick, radius) {
  const bevel = thick * 0.34;
  // Le biseau déborde de bevelSize : on rentre le contour pour rester dans la source.
  const s = roundedRect(new THREE.Shape(), w - 2 * bevel, h - 2 * bevel, radius);
  s.holes.push(roundedRect(new THREE.Path(), w - 2 * thick, h - 2 * thick, Math.max(1, radius - thick + bevel)));
  return new THREE.ExtrudeGeometry(s, { depth: thick * 0.5, bevelEnabled: true, bevelThickness: bevel, bevelSize: bevel, bevelSegments: 5, curveSegments: 24 });
}

// ── Assets Blender optionnels (studio-assets.js : { glb: base64 }) ────────────
async function loadBlenderMeshes() {
  try {
    const assets = (await import('./studio-assets.js')).default;
    if (!assets || !assets.glb) return null;
    const bin = Uint8Array.from(atob(assets.glb), (c) => c.charCodeAt(0)).buffer;
    const { GLTFLoader } = await import('./three-gltf-loader.js');
    const gltf = await new Promise((ok, ko) => new GLTFLoader().parse(bin, '', ok, ko));
    const byName = {};
    gltf.scene.traverse((o) => { if (o.isMesh) byName[o.name] = o.geometry; });
    return byName;
  } catch (e) {
    console.warn('[LiveSetup] assets Blender ignorés : ' + e);
    return null;
  }
}

// ── Matériaux de marque ───────────────────────────────────────────────────
function brandMaterials(theme) {
  const m = {
    chrome: new THREE.MeshPhysicalMaterial({ color: 0x1b1e27, metalness: 1, roughness: 0.26, clearcoat: 1, clearcoatRoughness: 0.12, envMapIntensity: 1.25 }),
    anodized: new THREE.MeshPhysicalMaterial({ metalness: 0.75, roughness: 0.32, clearcoat: 0.8, clearcoatRoughness: 0.2, envMapIntensity: 1.1 }),
    gem: new THREE.MeshPhysicalMaterial({ metalness: 0.9, roughness: 0.14, clearcoat: 1, clearcoatRoughness: 0.05, iridescence: 1, iridescenceIOR: 1.8, flatShading: true, envMapIntensity: 1.8 }),
    core: new THREE.MeshBasicMaterial({ toneMapped: false }),
    line: new THREE.MeshBasicMaterial({ toneMapped: false, transparent: true, opacity: 0.55, blending: THREE.AdditiveBlending, depthWrite: false }),
  };
  m.apply = (t) => {
    const a = color(t.accent, '#4F7CFF'), b = color(t.accent2, '#FF9F43');
    m.anodized.color.copy(a);
    m.gem.color.copy(a).lerp(new THREE.Color('#ffffff'), 0.25);
    m.core.color.copy(b).multiplyScalar(1.6);
    m.line.color.copy(b).multiplyScalar(1.3);
    m.accent = a;
    m.accent2 = b;
  };
  m.apply(theme);
  return m;
}

// ── Bokeh : points doux, taille et flou selon l'écart au plan de netteté ──────
function bokeh(count, seed, spread) {
  const r = rng(seed);
  const pos = new Float32Array(count * 3), mix = new Float32Array(count), phase = new Float32Array(count);
  for (let i = 0; i < count; i++) {
    pos[i * 3] = (r() - 0.5) * spread.x;
    pos[i * 3 + 1] = (r() - 0.5) * spread.y;
    pos[i * 3 + 2] = -6 + r() * 11;
    mix[i] = r();
    phase[i] = r() * 6.283;
  }
  const g = new THREE.BufferGeometry();
  g.setAttribute('position', new THREE.BufferAttribute(pos, 3));
  g.setAttribute('aMix', new THREE.BufferAttribute(mix, 1));
  g.setAttribute('aPhase', new THREE.BufferAttribute(phase, 1));
  const mat = new THREE.ShaderMaterial({
    transparent: true, depthWrite: false, blending: THREE.AdditiveBlending,
    uniforms: { uTime: { value: 0 }, uFocus: { value: 9 }, uScale: { value: 1 }, uA: { value: new THREE.Color() }, uB: { value: new THREE.Color() }, uFade: { value: 0 } },
    vertexShader: `
      attribute float aMix; attribute float aPhase;
      uniform float uTime, uFocus, uScale;
      varying float vMix; varying float vBlur; varying float vTw;
      void main() {
        vec3 p = position;
        p.y += sin(uTime * 0.25 + aPhase) * 0.25;
        p.x += cos(uTime * 0.18 + aPhase) * 0.18;
        vec4 mv = modelViewMatrix * vec4(p, 1.0);
        float dist = -mv.z;
        vBlur = clamp(abs(dist - uFocus) / 6.0, 0.0, 1.0);   // 0 = net, 1 = très flou
        vMix = aMix; vTw = 0.6 + 0.4 * sin(uTime * 1.3 + aPhase * 3.0);
        gl_PointSize = uScale * (3.0 + 42.0 * vBlur * vBlur) * (8.0 / dist);
        gl_Position = projectionMatrix * mv;
      }`,
    fragmentShader: `
      uniform vec3 uA, uB; uniform float uFade;
      varying float vMix; varying float vBlur; varying float vTw;
      void main() {
        float d = length(gl_PointCoord - 0.5) * 2.0;
        float edge = mix(0.15, 0.9, vBlur);
        float a = 1.0 - smoothstep(1.0 - edge, 1.0, d);
        a *= mix(0.9, 0.16, vBlur) * vTw * uFade;
        vec3 c = mix(uA, uB, vMix) * 1.4 + 0.12;
        gl_FragColor = vec4(c * a, a);   // prémultiplié
      }`,
  });
  mat.premultipliedAlpha = true;
  return new THREE.Points(g, mat);
}

// ═══ Écrans plein cadre + fond vertical ═══════════════════════════════════════
async function startStage(api, canvas) {
  const el = api.element;
  const renderer = makeRenderer(canvas);
  const scene = new THREE.Scene();
  scene.environment = studioEnvironment(renderer);
  const camera = new THREE.PerspectiveCamera(35, 1, 0.1, 100);
  camera.position.set(0, 0, 9);

  const mats = brandMaterials(api.theme);
  const blender = await loadBlenderMeshes();
  const geo = (name, make) => (blender && blender[name]) || make();

  // Éclairage studio : key blanc, deux rims colorés derrière, fill froid.
  const key = new THREE.DirectionalLight(0xffffff, 1.4);
  key.position.set(-3, 4, 6);
  const rimA = new THREE.DirectionalLight(mats.accent, 3.2);
  rimA.position.set(-5, 2, -4);
  const rimB = new THREE.DirectionalLight(mats.accent2, 3.2);
  rimB.position.set(5, -1.5, -4);
  scene.add(key, rimA, rimB, new THREE.HemisphereLight(0x8899bb, 0x080808, 0.35));

  // Emblème : 3 anneaux + gemme + cœur lumineux + fine orbite.
  const rig = new THREE.Group();
  const ringA = new THREE.Mesh(geo('LS_Ring_A', () => ringGeometry(2.2, 1.94, 0.16, 0.05)), mats.chrome);
  const ringB = new THREE.Mesh(geo('LS_Ring_B', () => ringGeometry(1.72, 1.56, 0.12, 0.04)), mats.anodized);
  const ringC = new THREE.Mesh(geo('LS_Ring_C', () => new THREE.TorusGeometry(2.62, 0.007, 8, 256)), mats.line);
  const gem = new THREE.Mesh(geo('LS_Emblem', () => new THREE.IcosahedronGeometry(0.78, 0)), mats.gem);
  const core = new THREE.Mesh(new THREE.IcosahedronGeometry(0.22, 2), mats.core);
  const gimbalA = new THREE.Group(), gimbalB = new THREE.Group();
  gimbalA.add(ringA);
  gimbalB.add(ringB);
  rig.add(gimbalA, gimbalB, ringC, gem, core);
  scene.add(rig);

  const dust = bokeh(el === 'backdrop' ? 90 : 140, 1337, { x: 22, y: 14 });
  dust.material.uniforms.uA.value.copy(mats.accent);
  dust.material.uniforms.uB.value.copy(mats.accent2);
  scene.add(dust);

  // Ombre de contact : ellipse douce sous l'emblème (le plateau a un sol, l'objet y est posé).
  const shadow = new THREE.Mesh(new THREE.PlaneGeometry(1, 1), new THREE.ShaderMaterial({
    transparent: true, depthWrite: false,
    uniforms: { uFade: { value: 0 } },
    vertexShader: 'varying vec2 vUv; void main() { vUv = uv; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }',
    fragmentShader: `
      uniform float uFade; varying vec2 vUv;
      void main() {
        float d = length((vUv - 0.5) * 2.0);
        float a = (1.0 - smoothstep(0.0, 1.0, d)) * 0.55 * uFade;
        gl_FragColor = vec4(0.0, 0.0, 0.0, a);
      }`,
  }));
  scene.add(shadow);

  // Placement : l'emblème se cale sur le plateau HTML [data-stage] (colonnes 7-12 en 16:9,
  // haut de l'écran en 9:16). Sans plateau : fond vertical, petit emblème en bas à droite.
  const stage = document.querySelector('[data-stage]');
  let w = 0, h = 0;
  const layout = () => {
    w = innerWidth; h = innerHeight;
    renderer.setSize(w, h, false);
    camera.aspect = w / h;
    camera.updateProjectionMatrix();
    const halfH = camera.position.z * Math.tan(THREE.MathUtils.degToRad(camera.fov / 2));
    const halfW = halfH * camera.aspect;
    // fond vertical : à droite du chat (x 3-65 %, y 76,5-93 %), sous le bandeau (y < 75,6 %)
    let fx = 0.83, fy = 0.87, radius = 0.17 * halfW;
    if (stage) {
      const r = stage.getBoundingClientRect();
      fx = (r.left + r.width / 2) / w;
      fy = (r.top + r.height * 0.46) / h;
      // rayon de l'orbite (2,62 u) = 44 % du plus petit côté du plateau, converti en unités monde
      radius = (Math.min(r.width, r.height * 0.92) * 0.44 / h) * 2 * halfH;
    }
    rig.position.set((fx - 0.5) * 2 * halfW, (0.5 - fy) * 2 * halfH, 0);
    rig.userData.scale = radius / 2.62;
    rig.userData.base = rig.position.clone();
    shadow.position.set(rig.position.x, rig.position.y - radius * 1.12, -0.6);
    shadow.scale.set(radius * 1.9, radius * 0.32, 1);
    shadow.visible = !!stage;
    dust.material.uniforms.uScale.value = h / 1080 * Math.min(renderer.getPixelRatio(), 2);
  };
  layout();
  // Le plateau HTML dépend des polices (titre ajusté) : recalage après chargement et redimensionnement.
  if (document.fonts) document.fonts.ready.then(() => setTimeout(layout, 50));
  addEventListener('resize', () => setTimeout(layout, 150));
  const still = () => !!(api.motion && api.motion.reduced);

  api.on('theme', (t) => {
    mats.apply(t);
    rimA.color.copy(mats.accent);
    rimB.color.copy(mats.accent2);
    dust.material.uniforms.uA.value.copy(mats.accent);
    dust.material.uniforms.uB.value.copy(mats.accent2);
  });

  // Sortie 3D quand OBS quitte la scène (obsSceneChanged / obs-websocket).
  let outroAt = -1;
  api.on('state', ({ state, prev }) => { if (prev.scene && state.scene !== prev.scene) outroAt = clock.getElapsedTime(); });

  const clock = makeClock();
  const fps = THUMB ? THUMB_FPS : FPS[el] || 60;
  let last = -1;
  renderer.setAnimationLoop(() => {
    if (idle(api) && last >= 0) return;
    const real = clock.getElapsedTime();
    if (last >= 0 && real - last < 1 / fps - 0.002) return;
    last = real;
    // « Réduire les animations » : pas d'entrée en profondeur, rotation 4× plus lente, caméra fixe.
    const calm = still();
    const t = calm ? real * 0.25 : real;

    const intro = calm ? 1 : easeOutExpo(clamp01(t / 2.2));
    const outro = outroAt < 0 ? 0 : easeInOut(clamp01((t - outroAt) / 0.8));
    const done = document.body.classList.contains('is-done') ? 1 : 0;
    const s = rig.userData.scale * (0.55 + 0.45 * intro) * (1 - outro);
    rig.scale.setScalar(Math.max(0.0001, s));
    rig.position.z = -7 * (1 - intro) - 4 * outro;

    // Chorégraphie propre à chaque écran.
    if (el === 'brb') {
      gimbalA.rotation.set(Math.PI / 2 + Math.sin(t * 0.3) * 0.15, t * 0.22, 0);
      gimbalB.rotation.set(Math.sin(t * 0.25) * 0.3, Math.PI / 2 + t * 0.3, 0);
      gem.scale.setScalar(1 + Math.sin(t * 1.6) * 0.06);
    } else if (el === 'ending') {
      const drift = clamp01(t / 12);
      gimbalA.rotation.set(0.9 + drift * 0.5, t * 0.1, t * 0.05);
      gimbalB.rotation.set(-0.6 - drift * 0.5, t * -0.14, 0);
      ringC.scale.setScalar(1 + drift * 0.25);
    } else {
      gimbalA.rotation.set(0.35 + Math.sin(t * 0.4) * 0.25 + (1 - intro) * 2.5, t * 0.35, 0);
      gimbalB.rotation.set(-0.5 + Math.cos(t * 0.33) * 0.3 - (1 - intro) * 2.5, t * -0.5, 0.2);
    }
    ringC.rotation.set(1.25 + Math.sin(t * 0.2) * 0.08, 0, t * 0.08);
    gem.rotation.set(t * 0.4, t * (0.6 + done * 2.5) + (1 - intro) * 6, 0);
    gem.position.y = Math.sin(t * 0.9) * 0.08;
    core.scale.setScalar(1 + Math.sin(t * 2.4) * 0.12 + done * 0.6);

    // Micro-parallaxe : orbite de Lissajous lente, la caméra vise toujours l'emblème.
    camera.position.x = calm ? 0 : Math.sin(t * 0.21) * 0.35;
    camera.position.y = calm ? 0 : Math.cos(t * 0.17) * 0.22;
    camera.lookAt(rig.position.x * 0.15, rig.position.y * 0.15, 0);

    shadow.material.uniforms.uFade.value = intro * (1 - outro) * (0.85 + 0.15 * Math.cos(t * 0.9));
    dust.material.uniforms.uTime.value = t;
    dust.material.uniforms.uFocus.value = camera.position.distanceTo(rig.position);
    dust.material.uniforms.uFade.value = (calm ? 1 : clamp01(t / 1.5)) * (1 - outro);
    renderer.render(scene, camera);
  });
}

// ═══ Cadre webcam : biseau métal au pixel près ═══════════════════════════════
async function startFrame(api, canvas) {
  const renderer = makeRenderer(canvas);
  const scene = new THREE.Scene();
  scene.environment = studioEnvironment(renderer);
  const camera = new THREE.OrthographicCamera(-1, 1, 1, -1, -1000, 1000);
  camera.position.z = 500;
  const mats = brandMaterials(api.theme);
  const blender = await loadBlenderMeshes();
  // Au-dessus de la webcam (fond transparent) : mélange normal, alpha exact, pas d'additif.
  mats.line.blending = THREE.NormalBlending;
  mats.line.opacity = 1;

  const key = new THREE.DirectionalLight(0xffffff, 1.6);
  key.position.set(-1, 1.4, 2);
  const sweep = new THREE.PointLight(mats.accent2, 4, 0, 0); // reflet qui fait le tour du cadre
  scene.add(key, sweep, new THREE.AmbientLight(0xffffff, 0.15));

  let frame = null, inner = null, w = 0, h = 0, thick = 0;
  const build = () => {
    w = innerWidth; h = innerHeight;
    renderer.setSize(w, h, false);
    Object.assign(camera, { left: -w / 2, right: w / 2, top: h / 2, bottom: -h / 2 });
    camera.updateProjectionMatrix();
    thick = Math.max(6, Math.round(Math.min(w, h) * 0.045));
    const radius = Math.min(w, h) * 0.075;
    if (frame) {
      scene.remove(frame, inner);
      if (frame.userData.base === 1) frame.geometry.dispose();
      inner.geometry.dispose();
    }
    // Biseau Blender (16 × 9 unités) si la source est en 16:9, sinon biseau procédural.
    const fromBlender = blender && blender.LS_Frame_16x9 && Math.abs(w / h - 16 / 9) < 0.02;
    frame = new THREE.Mesh(fromBlender ? blender.LS_Frame_16x9 : frameGeometry(w, h, thick, radius), mats.chrome);
    frame.userData.base = fromBlender ? w / 16 : 1;
    // Liseré lumineux à l'intérieur du biseau.
    const line = Math.max(1.5, thick * 0.12);
    const s = roundedRect(new THREE.Shape(), w - 2 * thick + line * 2, h - 2 * thick + line * 2, Math.max(1, radius - thick + line));
    s.holes.push(roundedRect(new THREE.Path(), w - 2 * thick, h - 2 * thick, Math.max(1, radius - thick)));
    inner = new THREE.Mesh(new THREE.ShapeGeometry(s, 24), mats.line);
    inner.position.z = thick;
    scene.add(frame, inner);
    sweep.distance = 0;
  };
  build();
  addEventListener('resize', build);
  api.on('theme', (t) => { mats.apply(t); sweep.color.copy(mats.accent2); });

  const clock = makeClock();
  let last = -1;
  renderer.setAnimationLoop(() => {
    if (idle(api) && last >= 0) return;
    const t = clock.getElapsedTime();
    if (last >= 0 && t - last < 1 / (THUMB ? THUMB_FPS : FPS.webcam_frame) - 0.002) return;
    last = t;
    // La lumière suit le périmètre (paramétrage elliptique) à quelques épaisseurs au-dessus.
    const a = t * 0.6;
    sweep.position.set(Math.cos(a) * w * 0.5, Math.sin(a) * h * 0.5, thick * 3);
    sweep.intensity = 3 + Math.sin(t * 1.7) * 0.6;
    const intro = easeOutExpo(clamp01(t / 1.2));
    frame.scale.setScalar(frame.userData.base * (0.96 + 0.04 * intro));
    inner.material.opacity = intro;
    renderer.render(scene, camera);
  });
}

export async function start(api) {
  const canvas = document.createElement('canvas');
  canvas.className = 'gl';
  canvas.setAttribute('aria-hidden', 'true');
  if (api.element === 'webcam_frame') {
    const cam = document.querySelector('.cam') || document.body;
    cam.insertBefore(canvas, cam.firstChild);
    await startFrame(api, canvas);
  } else {
    const fx = document.querySelector('.fx');
    (fx ? fx.parentNode : document.body).insertBefore(canvas, fx ? fx.nextSibling : document.body.firstChild);
    await startStage(api, canvas);
  }
  document.body.classList.add('gl-on');
}
