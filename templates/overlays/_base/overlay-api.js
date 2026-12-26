/* LiveSetup — contrat commun des overlays (v1), chargé par toutes les pages avant les autres
   scripts. Tous les thèmes l'utilisent : la page ne dépend jamais d'un thème particulier.

     window.LiveSetupOverlay = {
       version, element, format,          // élément (starting_soon…), 'horizontal' | 'vertical'
       state, theme,                      // état courant, marque courante
       config                             // { pseudo, theme{primary,secondary,background},
                                          //   socials[{platform,handle}], countdownDuration (s), aspect '16:9'|'9:16' }
       setState(state)                    // 'starting'|'live'|'pause'|'ending'|'webcam' ou { scene, live, phase }
                                          //   → <body data-state> + événement 'state'
       setTheme(cfg)                      // { accent|primary, accent2|secondary, bg|background, text, pseudo }
       configure(cfg)                     // même forme que config (thème, pseudo, compte à rebours)
       setCountdown(sec)                  // relance le compte à rebours (Starting Soon) → 'countdown'
       triggerAlert(payload)              // { kind: follow|sub|gift|tip|raid|bits, kicker, name, detail, msg, test } → 'alert'
       setGoal(g)                         // barre d'objectif : { followers } (total Twitch), { tiktok } (total TikTok)
                                          //   ou { title, now, max } → 'goal'
       setSafeZones(enabled)              // repères de cadrage (titre/action 16:9, interface TikTok 9:16)
       on(event, fn) / off(event, fn)
       loop(fn(dt, t)) → stop()           // boucle rAF partagée : dt borné à 50 ms, arrêtée page
                                          //   masquée ou aperçu en pause ; motion.reduced respecté par les packs
     }

   Branchements (tous locaux, aucun réseau) :
   1. OBS (obs-browser) : événement natif `obsSceneChanged` → setState({ scene }).
   2. obs-websocket v5 : requête `CallVendorRequest` { vendorName: "obs-browser",
      requestType: "emit_event", requestData: { event_name: "livesetup",
      event_data: { method: "triggerAlert", args: [ { … } ] } } } → événement `livesetup` ici.
      VERIFY(OBS) : nom du vendor et format de event_data (obs-browser 2.x).
   3. Aperçu LiveSetup (iframe) : postMessage({ livesetup: { method, args } }) du parent.
   4. Bus local du daemon (Dual-Preview) : ws://127.0.0.1:4466/overlay, lecture seule, uniquement
      dans OBS (window.obsstudio). Joint aussi la 2e instance « OBS Vertical », que
      obs-websocket ne peut pas atteindre. Reconnexion 5 s → 60 s, aucun coût hors message.
   Un appel peut arriver par deux chemins (2 et 4) : `id` sert à ignorer le doublon.
   Appelables de l'extérieur : setState, setTheme, configure, setCountdown, triggerAlert,
   setGoal, setSafeZones, setPaused (rien d'autre). */
(function () {
  'use strict';
  var listeners = {};
  var HEX = /^#[0-9a-f]{6}$/i;

  function emit(ev, data) {
    (listeners[ev] || []).slice().forEach(function (fn) {
      try { fn(data); } catch (e) { console.error('[LiveSetup] ' + ev + ' : ' + e); }
    });
  }
  function rgb(hex) {
    return [1, 3, 5].map(function (i) { return parseInt(hex.substr(i, 2), 16); }).join(', ');
  }
  function cssVar(name) {
    return getComputedStyle(document.documentElement).getPropertyValue(name).trim();
  }

  var PHASES = ['starting', 'live', 'pause', 'ending', 'webcam'];
  var ELEMENT_PHASE = { starting_soon: 'starting', brb: 'pause', ending: 'ending', webcam_frame: 'webcam' };
  // Nom de scène OBS → phase (scènes créées par LiveSetup ; un nom libre reste « live »).
  function phaseOfScene(name) {
    var n = String(name || '').toLowerCase();
    if (/start|bient[oô]t|commence/.test(n)) return 'starting';
    if (/pause|brb|reviens/.test(n)) return 'pause';
    if (/\bfin\b|ending|end\b|merci/.test(n)) return 'ending';
    if (/webcam|discussion|chatting|irl/.test(n)) return 'webcam';
    return 'live';
  }
  var countdownSec = (function () {
    var d = document.querySelector('[data-countdown]');
    return d ? Math.round((parseFloat(d.getAttribute('data-countdown')) || 0) * 60) : 0;
  })();
  var element = document.body.getAttribute('data-element') || '';
  var reduce = window.matchMedia ? matchMedia('(prefers-reduced-motion: reduce)') : { matches: false };

  var api = {
    version: 2,
    element: element,
    get format() { return innerHeight > innerWidth ? 'vertical' : 'horizontal'; },
    state: { scene: '', live: true, phase: ELEMENT_PHASE[element] || 'live' },
    theme: {
      accent: cssVar('--accent'), accent2: cssVar('--accent-2'), bg: cssVar('--bg'), text: cssVar('--text'),
      pseudo: ((document.querySelector('.brand, .ib-name, .cam-name') || {}).textContent || '').trim(),
    },
    motion: { reduced: !!reduce.matches },
    get config() {
      return {
        pseudo: api.theme.pseudo,
        theme: { primary: api.theme.accent, secondary: api.theme.accent2, background: api.theme.bg },
        socials: Array.prototype.map.call(document.querySelectorAll('.social[data-network]'), function (e) {
          return { platform: e.getAttribute('data-network'), handle: e.getAttribute('data-handle') || '' };
        }).filter(function (s, i, all) {
          return all.findIndex(function (o) { return o.platform === s.platform && o.handle === s.handle; }) === i;
        }),
        countdownDuration: countdownSec,
        aspect: api.format === 'vertical' ? '9:16' : '16:9',
      };
    },
    on: function (ev, fn) { (listeners[ev] = listeners[ev] || []).push(fn); return api; },
    off: function (ev, fn) { listeners[ev] = (listeners[ev] || []).filter(function (f) { return f !== fn; }); return api; },

    setState: function (s) {
      if (typeof s === 'string') s = { phase: s };
      if (!s || typeof s !== 'object') return;
      var prev = api.state, next = Object.assign({}, prev, s);
      if (typeof s.scene === 'string' && !s.phase) next.phase = phaseOfScene(s.scene);
      if (PHASES.indexOf(next.phase) < 0) next.phase = prev.phase;
      api.state = next;
      document.body.setAttribute('data-scene', String(next.scene || ''));
      document.body.setAttribute('data-state', next.phase);
      emit('state', { state: next, prev: prev });
    },

    configure: function (cfg) {
      if (!cfg || typeof cfg !== 'object') return;
      var t = cfg.theme || {};
      api.setTheme({ primary: t.primary, secondary: t.secondary, background: t.background, pseudo: cfg.pseudo });
      if (cfg.countdownDuration != null) api.setCountdown(cfg.countdownDuration);
    },

    // Zones sûres : seulement sur les sources plein cadre (écrans, fond vertical) ; une petite source
    // (webcam, bandeau, chat) ne couvre qu'une partie du canvas, les zones y seraient fausses.
    setSafeZones: function (on) {
      if (!document.body.classList.contains('scr')) return;
      var el = document.querySelector('.ls-safezones');
      if (on === true && !el) {
        document.body.insertAdjacentHTML('beforeend', '<div class="ls-safezones" aria-hidden="true">'
          + '<i class="act"></i><i class="ttl"></i><i class="ui top">Interface TikTok</i>'
          + '<i class="ui right">Boutons</i><i class="ui bottom">Commentaires · saisie</i></div>');
      } else if (on !== true && el) {
        el.remove();
      }
      emit('safezones', on === true);
    },

    // Boucle d'animation partagée (une seule requestAnimationFrame pour toute la page).
    loop: function (fn) {
      loops.push(fn);
      wake();
      return function () { loops = loops.filter(function (f) { return f !== fn; }); };
    },

    setTheme: function (cfg) {
      if (!cfg || typeof cfg !== 'object') return;
      var root = document.documentElement.style;
      [['accent', '--accent', '--accent-rgb', 'primary'], ['accent2', '--accent-2', '--accent2-rgb', 'secondary'], ['bg', '--bg', '--bg-rgb', 'background'], ['text', '--text', null, '']].forEach(function (k) {
        var v = cfg[k[0]] || (k[3] && cfg[k[3]]);
        if (!HEX.test(v || '')) return;
        api.theme[k[0]] = v;
        root.setProperty(k[1], v);
        if (k[2]) root.setProperty(k[2], rgb(v));
      });
      if (typeof cfg.pseudo === 'string' && cfg.pseudo.length <= 40) {
        api.theme.pseudo = cfg.pseudo;
        document.querySelectorAll('.brand, .ib-name, .cam-name, .signature, .bd-mark').forEach(function (e) { e.textContent = cfg.pseudo; });
      }
      emit('theme', api.theme);
    },

    setCountdown: function (sec) {
      sec = Math.max(0, Math.min(7200, Math.round(+sec || 0)));
      countdownSec = sec;
      emit('countdown', sec);
    },

    // Total de followers : gardé par le navigateur d'OBS, pour les pages ouvertes plus tard (goal.js).
    setGoal: function (g) {
      if (!g || typeof g !== 'object') return;
      var n = function (v) { v = Math.round(+v); return isFinite(v) && v >= 0 && v <= 1e9 ? v : null; };
      if (n(g.followers) !== null && g.followers !== null) {
        try { localStorage.setItem('livesetup.followers', String(n(g.followers))); } catch (e) { /* aperçu */ }
      }
      emit('goal', {
        title: typeof g.title === 'string' ? g.title.slice(0, 40) : '',
        tiktok: g.tiktok == null ? null : n(g.tiktok),
        now: g.now == null ? null : n(g.now), max: g.max == null ? null : n(g.max),
      });
    },

    // Aperçu de l'application : met en pause les animations coûteuses (vignette non survolée).
    setPaused: function (p) {
      api.paused = p === true;
      document.documentElement.classList.toggle('ls-paused', api.paused);
      emit('paused', api.paused);
      wake();
    },

    triggerAlert: function (p) {
      if (!p || typeof p !== 'object') return;
      var s = function (v, n) { return String(v == null ? '' : v).slice(0, n); };
      emit('alert', {
        kind: ['follow', 'sub', 'gift', 'tip', 'raid', 'bits'].indexOf(p.kind) >= 0 ? p.kind : 'sub',
        kicker: s(p.kicker || 'Alerte', 40), name: s(p.name || '?', 40), detail: s(p.detail, 80), msg: s(p.msg, 160),
        // Alerte de test (boutons de LiveSetup) : affichée, mais jamais retenue comme vraie alerte.
        test: p.test === true,
      });
    },
  };

  // ── Boucle rAF : dt borné (onglet en arrière-plan, gel de CEF), arrêt hors écran ──
  var loops = [], raf = 0, last = 0, t0 = 0;
  function running() { return loops.length && !document.hidden && !api.paused; }
  function frame(now) {
    raf = 0;
    if (!running()) return;
    var dt = Math.min(0.05, Math.max(0, (now - last) / 1000));
    last = now;
    loops.slice().forEach(function (fn) {
      try { fn(dt, (now - t0) / 1000); } catch (e) { console.error('[LiveSetup] loop : ' + e); }
    });
    raf = requestAnimationFrame(frame);
  }
  function wake() {
    if (raf || !running()) return;
    last = performance.now();
    if (!t0) t0 = last;
    raf = requestAnimationFrame(frame);
  }
  document.addEventListener('visibilitychange', wake);
  if (reduce.addEventListener) {
    reduce.addEventListener('change', function (e) { api.motion.reduced = e.matches; emit('motion', api.motion); });
  }
  document.body.setAttribute('data-state', api.state.phase);
  if (/[?&]safe\b/.test(location.search)) api.setSafeZones(true);

  var CALLABLE = ['setState', 'setTheme', 'configure', 'setCountdown', 'triggerAlert', 'setGoal', 'setSafeZones', 'setPaused'];
  var seen = [];
  function call(msg) {
    if (!msg || CALLABLE.indexOf(msg.method) < 0) return;
    if (typeof msg.id === 'string' && msg.id) {
      if (seen.indexOf(msg.id) >= 0) return;
      seen.push(msg.id);
      if (seen.length > 32) seen.shift();
    }
    // obs-websocket → obs-browser : les tableaux de valeurs simples ([true], [300]) ne survivent pas à
    // la conversion obs_data ; LiveSetup les envoie aussi en texte JSON (argsJson), lu en priorité.
    var args = msg.args;
    if (typeof msg.argsJson === 'string') {
      try { args = JSON.parse(msg.argsJson); } catch (err) { return; }
    }
    api[msg.method].apply(null, Array.isArray(args) ? args : [args]);
  }

  // 1. Événements natifs d'obs-browser.
  window.addEventListener('obsSceneChanged', function (e) {
    var d = e.detail || {};
    api.setState({ scene: d.name || '' });
  });
  window.addEventListener('obsStreamingStarted', function () { api.setState({ live: true }); });
  window.addEventListener('obsStreamingStopped', function () { api.setState({ live: false }); });
  // 2. obs-websocket v5 → obs-browser emit_event.
  window.addEventListener('livesetup', function (e) {
    var d = e.detail;
    if (typeof d === 'string') { try { d = JSON.parse(d); } catch (err) { return; } }
    call(d);
  });
  // 3. Aperçu de l'application.
  window.addEventListener('message', function (e) {
    if (e.source === window.parent && e.data && e.data.livesetup) call(e.data.livesetup);
  });

  // 4. Bus local (OBS uniquement ; l'aperçu de l'application reçoit tout par postMessage).
  if (window.obsstudio && typeof WebSocket === 'function') {
    var delay = 5000;
    (function connect() {
      var ws;
      try { ws = new WebSocket('ws://127.0.0.1:4466/overlay'); } catch (err) { return; }
      ws.onopen = function () { delay = 5000; };
      ws.onmessage = function (e) {
        if (typeof e.data !== 'string' || e.data.length > 8192) return;
        try { call(JSON.parse(e.data)); } catch (err) { /* message invalide ignoré */ }
      };
      ws.onclose = function () {
        setTimeout(connect, delay);
        delay = Math.min(60000, delay * 2);
      };
    })();
  }

  window.LiveSetupOverlay = api;
})();
