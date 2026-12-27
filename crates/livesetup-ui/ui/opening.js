// Ouverture de LiveSetup. Chargée juste après son conteneur, avant tout le reste de la page : elle
// démarre à la première image, pendant que l'application se charge derrière, et s'efface dès que
// celle-ci est prête. Le logo et le nom rejoignent alors leur place dans l'en-tête.
//
//   Opening.greet(haut, nom)  message sous le nom (« Ravi de te revoir », pseudo)
//   Opening.leave({ logo })   fin : le logo vole jusqu'à `logo` (par défaut, celui de l'en-tête)
//   Opening.replay()          rejoue l'ouverture (juste après la connexion Twitch)
//   Opening.drop()            retire l'ouverture sans animation
'use strict';

window.Opening = (() => {
  const el = document.getElementById('opening');
  const CALM = matchMedia('(prefers-reduced-motion: reduce)').matches;
  const OUT = 'cubic-bezier(.16, 1, .3, 1)', FLY = 'cubic-bezier(.62, .02, .12, 1)';
  const q = (s) => el.querySelector(s);
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));
  const safe = (s) => String(s).replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);

  // ── Le logo se construit : la tuile, le « L », l'anneau qui s'enroule, le triangle. L'image finale
  // (logo.webp) vient par-dessus : ce qui reste à l'écran est toujours le vrai logo, au pixel près.
  const PARTS = ['fond', 'l', 'anneau', 'lecture', 'logo'].map((n) => { const i = new Image(); i.src = `logo/${n}.webp`; return i; });
  // Milieu de l'anneau, de la pointe cyan à la pointe violette (repère de l'image : 1144 × 1144).
  const ORBIT = 'M238 573C170 640 118 700 126 762S200 862 300 860 480 830 598 795 820 705 898 635 992 510 988 435 930 330 850 318 640 330 520 388';
  const part = (n) => `<img class="lg-${n}" src="logo/${n}.webp" alt="" draggable="false">`;
  const HTML = `<canvas class="op-sky"></canvas><i class="op-line"></i><div class="op-mid">
    <div class="op-logo"><i class="op-halo"></i><div class="lg">${part('fond')}${part('l')}
      <svg viewBox="0 0 1144 1144"><defs><radialGradient id="lg-spark"><stop offset="0" stop-color="#fff"/><stop offset=".3" stop-color="#D9F6FF" stop-opacity=".9"/><stop offset="1" stop-color="#6BD8FF" stop-opacity="0"/></radialGradient>
        <mask id="lg-mask" maskUnits="userSpaceOnUse" x="0" y="0" width="1144" height="1144"><path class="lg-trace" pathLength="1" d="${ORBIT}"/></mask></defs>
        <image href="logo/anneau.webp" width="1144" height="1144" mask="url(#lg-mask)"/><circle class="lg-spark" r="105" fill="url(#lg-spark)" style="offset-path:path('${ORBIT}')"/></svg>
      ${part('lecture')}${part('logo')}<i class="lg-shine"></i></div></div>
    <p class="op-word">${[...'LiveSetup'].map((c, i) => `<span><i style="--i:${i}">${c}</i></span>`).join('')}</p>
    <p class="op-hi"></p></div>`;

  // ── Le ciel : aurore, onde de choc quand le logo se referme, poussière. Un seul triangle, calculé par
  // la carte graphique. Sans WebGL, le dégradé de .op reste seul.
  const FRAG = `precision highp float;uniform vec2 r;uniform float t,k,d;
float h(vec2 p){p=fract(p*vec2(127.1,311.7));p+=dot(p,p+34.5);return fract(p.x*p.y);}
float n(vec2 p){vec2 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);return mix(mix(h(i),h(i+vec2(1,0)),f.x),mix(h(i+vec2(0,1)),h(i+1.),f.x),f.y);}
float m(vec2 p){return n(p)*.58+n(p*2.1+7.3)*.28+n(p*4.3+2.1)*.14;}
void main(){vec2 p=(gl_FragCoord.xy-.5*r)/r.y,c=vec2(0.,.085);float q=length(p-c),a=smoothstep(0.,1.1,t);
float w=k<0.?0.:exp(-pow((q-k*1.15)*8.,2.))*exp(-k*2.2);p+=normalize(p-c+1e-4)*w*.09;
float f=m(p*1.5+vec2(t*.10,-t*.06)),g=m(p*2.1+f*1.7+vec2(-t*.09,t*.05));
float b=smoothstep(.34,.86,g)*exp(-abs(p.y+.12*sin(p.x*2.+t*.35))*1.7),z=smoothstep(-.75,.75,p.x+.5*(f-.5));
vec3 v=vec3(.52,.36,1.),y=vec3(.10,.78,.95),u=mix(v,y,z);
float s=exp(-q*3.1)*(k<0.?.30*a:.30+.55*exp(-k*2.6));
vec2 l=p*26.;l.y-=t*.5;vec2 e=floor(l);float o=h(e+3.),x=smoothstep(.07,0.,length(fract(l)-.2-.6*vec2(h(e),h(e+9.))))*step(.86,o)*(.45+.55*sin(t*3.+o*40.));
vec3 N=vec3(.027,.027,.051)+u*(b*.50*a+s*.42+w*.85)+x*u*.5*a,D=vec3(.953,.953,.98)-(1.-u)*(b*.30*a+s*.22+w*.5);
gl_FragColor=vec4(mix(N,D,d)*(1.-.28*(1.-d)*q)+(h(gl_FragCoord.xy+t)-.5)/255.,1.);}`;

  function sky(canvas) {
    const gl = canvas.getContext('webgl', { alpha: false, antialias: false, depth: false, powerPreference: 'high-performance' });
    if (!gl) return null;
    const prog = gl.createProgram();
    for (const [type, src] of [[gl.VERTEX_SHADER, 'attribute vec2 p;void main(){gl_Position=vec4(p,0.,1.);}'], [gl.FRAGMENT_SHADER, FRAG]]) {
      const s = gl.createShader(type);
      gl.shaderSource(s, src);
      gl.compileShader(s);
      gl.attachShader(prog, s);
    }
    gl.linkProgram(prog);
    if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) return null;
    gl.useProgram(prog);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    const u = Object.fromEntries(['r', 't', 'k', 'd'].map((n) => [n, gl.getUniformLocation(prog, n)]));
    // Image floue par nature : la moitié de la définition suffit. PC trop juste : encore moitié moins.
    let scale = .5, raf = 0, t0 = 0, last = 0, slow = 0, hit = -1;
    const fit = () => {
      canvas.width = Math.max(1, innerWidth * scale | 0);
      canvas.height = Math.max(1, innerHeight * scale | 0);
      gl.viewport(0, 0, canvas.width, canvas.height);
    };
    const draw = (now) => {
      raf = requestAnimationFrame(draw);
      t0 ||= now;
      if (last && now - last > 24 && ++slow === 8 && scale > .25) { scale = .25; fit(); }
      last = now;
      gl.uniform2f(u.r, canvas.width, canvas.height);
      gl.uniform1f(u.t, (now - t0) / 1000);
      gl.uniform1f(u.k, hit < 0 ? -1 : (now - hit) / 1000);
      gl.uniform1f(u.d, document.documentElement.dataset.theme === 'day' ? 1 : 0);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    };
    fit();
    addEventListener('resize', fit);
    raf = requestAnimationFrame(draw);
    return {
      hit: () => { hit = performance.now(); },
      stop: () => { cancelAnimationFrame(raf); removeEventListener('resize', fit); gl.getExtension('WEBGL_lose_context')?.loseContext(); },
    };
  }

  let sun = null, shown = null, skip = null, skipped = null, on = false;

  function key(e) {
    if (e.repeat) return;
    if (e.type === 'keydown') e.preventDefault(); // Entrée ne doit pas aussi cliquer dans l'application
    skip();
  }

  // `shown` : le nom est à l'écran. Un clic ou une touche passe directement à la suite.
  function play() {
    on = true;
    skipped = new Promise((r) => { skip = r; });
    el.innerHTML = HTML;
    el.className = 'op';
    el.hidden = false;
    addEventListener('keydown', key, true);
    el.addEventListener('pointerdown', key);
    // Images prêtes avant le premier mouvement ; au pire 300 ms, elles ne bloquent jamais l'ouverture.
    shown = Promise.race([Promise.allSettled(PARTS.map((i) => i.decode())), wait(300)]).then(async () => {
      if (!on) return;
      if (!CALM) sun = sky(q('.op-sky'));
      el.classList.add('go');
      if (CALM) return;
      await wait(960); // l'anneau se referme : l'onde part, le nom apparaît
      sun?.hit();
      await wait(740);
    });
    return shown;
  }

  function greet(top, name) {
    if (on) q('.op-hi').innerHTML = `${safe(top)}${name ? ` <b>${safe(name)}</b>` : ''}`;
    if (on) el.classList.add('hi');
  }

  function drop() {
    on = false;
    sun?.stop();
    sun = null;
    removeEventListener('keydown', key, true);
    el.removeEventListener('pointerdown', key);
    el.hidden = true;
    el.innerHTML = '';
  }

  // Déplace `from` jusqu'à occuper la place de `to`, puis lui laisse l'écran.
  function fly(from, to, ms, delay = 0) {
    const a = from.getBoundingClientRect(), b = to.getBoundingClientRect();
    if (!a.width || !b.width) return null;
    const was = to.style.opacity;
    to.style.opacity = 0;
    from.style.transformOrigin = '0 0';
    const s = b.height / a.height;
    const anim = from.animate([{ transform: 'none' }, { transform: `translate(${b.left - a.left}px, ${b.top - a.top}px) scale(${s})` }], { duration: ms, delay, easing: FLY, fill: 'both' });
    return anim.finished.catch(() => {}).then(() => { to.style.opacity = was; from.style.visibility = 'hidden'; });
  }

  async function leave({ logo, read = 0 } = {}) {
    if (!on) return;
    await Promise.race([shown.then(() => wait(CALM ? 0 : read)), skipped]);
    if (!on) return;
    const home = !logo, target = logo || document.querySelector('.brand .logo');
    document.body.classList.remove('booting');
    if (CALM || document.visibilityState !== 'visible') return drop();
    el.classList.add('bye'); // ne capte plus aucun clic : l'application est utilisable tout de suite
    removeEventListener('keydown', key, true);
    const flights = [fly(q('.op-logo'), target, 760), home && fly(q('.op-word'), document.querySelector('.brand-txt b'), 760, 30)];
    // L'application se met en place, du haut vers le bas, pendant que le ciel s'éteint.
    const view = document.querySelector('.view.on');
    const rows = home ? ['.pills', '.stepper'].map((s) => document.querySelector(s)).concat(view ? [...view.children].filter((x) => x.offsetHeight) : [], document.querySelector('.foot')) : [...logo.parentElement.children].filter((x) => x !== logo);
    rows.slice(0, 9).forEach((x, i) => x.animate([{ opacity: 0, transform: 'translateY(26px) scale(.985)' }, { opacity: 1, transform: 'none' }], { duration: 720, delay: 150 + i * 45, easing: OUT, fill: 'backwards' }));
    if (!home) q('.op-word').animate([{ opacity: 1 }, { opacity: 0, transform: 'scale(.94)' }], { duration: 260, fill: 'forwards', easing: 'ease-out' });
    q('.op-hi').animate([{ opacity: 1 }, { opacity: 0, transform: 'translateY(-10px)' }], { duration: 220, fill: 'forwards', easing: 'ease-out' });
    q('.op-sky').animate([{ opacity: 1 }, { opacity: 0 }], { duration: 560, delay: 60, fill: 'forwards', easing: 'ease-in-out' });
    el.animate([{ backgroundColor: getComputedStyle(el).backgroundColor }, { backgroundColor: 'transparent' }], { duration: 480, delay: 60, fill: 'forwards', easing: 'ease-in-out' });
    await Promise.race([Promise.all(flights), wait(1400)]);
    drop();
  }

  if (!window.__LS_QUIET) play(); else document.body.classList.remove('booting');
  return { greet, leave, drop, replay: play, get on() { return on; } };
})();
