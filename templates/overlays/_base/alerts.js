/* LiveSetup — alertes Twitch en overlay, sans compte ni service tiers : abonnements,
   réabonnements, abonnements offerts, raids et bits, lus sur l'IRC Twitch (twitch.js).
   Un don (« tip ») n'existe pas côté Twitch : il n'arrive que par triggerAlert (test, outil externe).
   Les follows ne transitent pas par l'IRC : le programme de fond de LiveSetup les envoie ici
   (triggerAlert) une fois Twitch connecté ; sinon, widget StreamElements / Streamlabs.
   File d'attente : une alerte à la fois (7 s), petit carillon WebAudio (volume réglable dans OBS).
   ?demo : alertes fictives · ?mute : sans son · ?channel=xxx : autre chaîne. */
(function () {
  'use strict';
  var TW = window.LiveSetupTwitch;
  var card = document.querySelector('[data-alert]');
  if (!card) return;
  var q = new URLSearchParams(location.search);
  // data-mute : page 9:16 affichée en même temps que la 16:9, qui sonne déjà.
  var muted = q.has('mute') || q.has('demo') || document.body.hasAttribute('data-mute');
  var SHOW_MS = 7000, GAP_MS = 700;
  var ICONS = {
    follow: '<svg viewBox="0 0 24 24"><path d="M12 21s-8.5-5.4-8.5-11.6A4.9 4.9 0 0 1 12 6.2a4.9 4.9 0 0 1 8.5 3.2C20.5 15.6 12 21 12 21z"/></svg>',
    sub: '<svg viewBox="0 0 24 24"><path d="M12 2.5l2.9 6.1 6.6.8-4.9 4.6 1.3 6.6L12 17.3l-5.9 3.3 1.3-6.6L2.5 9.4l6.6-.8z"/></svg>',
    gift: '<svg viewBox="0 0 24 24"><path d="M20 7h-2.2A3 3 0 0 0 12 4a3 3 0 0 0-5.8 3H4a1 1 0 0 0-1 1v3h18V8a1 1 0 0 0-1-1zM9 7a1 1 0 1 1 1-1v1zm5 0V6a1 1 0 1 1 1 1zM4 13v7a1 1 0 0 0 1 1h6v-8zm9 8h6a1 1 0 0 0 1-1v-7h-7z"/></svg>',
    tip: '<svg viewBox="0 0 24 24"><path d="M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20zm3.6 14.2-1 1.5a5.6 5.6 0 0 1-7.4-3.9H5.8v-1.6h1.1v-.9H5.8V9.7h1.5a5.5 5.5 0 0 1 7.2-3.4l-.8 1.7a3.5 3.5 0 0 0-4.3 1.7h3.7v1.6H8.9v.9h4v1.6H9.4a3.6 3.6 0 0 0 6.2 2.4z"/></svg>',
    raid: '<svg viewBox="0 0 24 24"><path d="M3 21l3.5-9.5L3 3l18 9zM8.2 12.8L6.6 17.2 16.4 12 6.6 6.8l1.6 4.4H13v1.6z"/></svg>',
    bits: '<svg viewBox="0 0 24 24"><path d="M12 2l8 6.5-3 12.5H7L4 8.5zm0 3.2L6.4 9.7 8.6 19h6.8l2.2-9.3z"/></svg>',
  };
  var PLANS = { Prime: 'avec Prime', '1000': 'Tier 1', '2000': 'Tier 2', '3000': 'Tier 3' };
  var queue = [], busy = false, giftSuppress = {};
  var $ = function (sel) { return card.querySelector(sel); };

  function chime(kind) {
    if (muted) return;
    try {
      var AC = window.AudioContext || window.webkitAudioContext;
      var ctx = chime.ctx || (chime.ctx = new AC());
      // Le navigateur d'OBS peut suspendre le son d'une page jamais cliquée : on le réveille.
      if (ctx.state === 'suspended' && ctx.resume) ctx.resume();
      var notes = kind === 'follow' ? [587.3, 880] : kind === 'raid' ? [392, 523.3, 659.3, 784] : kind === 'bits' || kind === 'tip' ? [659.3, 880, 1174.7] : [523.3, 659.3, 784, 1046.5];
      notes.forEach(function (f, i) {
        var o = ctx.createOscillator(), g = ctx.createGain(), t = ctx.currentTime + i * 0.11;
        o.type = 'triangle';
        o.frequency.value = f;
        g.gain.setValueAtTime(0.0001, t);
        g.gain.exponentialRampToValueAtTime(0.22, t + 0.02);
        g.gain.exponentialRampToValueAtTime(0.0001, t + 0.55);
        o.connect(g).connect(ctx.destination);
        o.start(t);
        o.stop(t + 0.6);
      });
    } catch (e) { /* pas d'audio : l'alerte visuelle suffit */ }
  }

  // Prévient le look (effets d'entrée et de sortie, ex. relax-deluxe/alert-fx.js).
  function phase(name) { card.dispatchEvent(new CustomEvent('ls-alert', { detail: name })); }

  // Objectif « subs » : compteur lu par goal.js. Clé propre au dossier et à l'objectif : la page
  // d'alertes du format vertical compte de son côté, jamais deux fois le même abonnement.
  var goalKey = document.body.getAttribute('data-goal-key');
  if (goalKey) goalKey += location.pathname.replace(/[^/]*$/, '');
  function countSubs(n) {
    if (!goalKey) return;
    try { localStorage.setItem(goalKey, String((parseInt(localStorage.getItem(goalKey), 10) || 0) + n)); } catch (e) { /* pas de stockage */ }
  }

  function next() {
    if (busy || !queue.length) return;
    busy = true;
    var a = queue.shift();
    card.className = 'al k-' + a.kind;
    card.setAttribute('data-test', a.test ? '1' : '');
    $('.al-icon').innerHTML = ICONS[a.kind] || ICONS.sub; // constante de ce fichier
    $('.al-kicker').textContent = a.kicker;
    $('.al-name').textContent = a.name;
    $('.al-detail').textContent = a.detail || '';
    $('.al-msg').textContent = a.msg || '';
    $('.al-msg').hidden = !a.msg;
    card.hidden = false;
    void card.offsetWidth; // relance l'animation d'entrée
    card.classList.add('show');
    phase('show');
    chime(a.kind);
    setTimeout(function () {
      card.classList.remove('show');
      card.classList.add('hide');
      phase('hide');
      setTimeout(function () {
        card.hidden = true;
        busy = false;
        next();
      }, GAP_MS);
    }, SHOW_MS);
  }

  function push(a) {
    if (queue.length < 30) queue.push(a);
    next();
  }

  function who(tags) {
    var login = (tags.login || '').toLowerCase();
    return login === 'ananonymousgifter' ? 'Anonyme' : tags['display-name'] || tags.login || '?';
  }

  function onMessage(m) {
    var t = m.tags;
    if (m.command === 'PRIVMSG' && /^\d+$/.test(t.bits || '')) {
      var msg = (m.trailing || '').replace(/(^|\s)[a-z]+\d+(?=\s|$)/gi, ' ').trim();
      push({ kind: 'bits', kicker: 'Bits', name: who(t), detail: t.bits + ' bits envoyés', msg: msg });
      return;
    }
    if (m.command !== 'USERNOTICE') return;
    var login = (t.login || '').toLowerCase();
    var plan = PLANS[t['msg-param-sub-plan']] || '';
    switch (t['msg-id']) {
      case 'sub':
        countSubs(1);
        push({ kind: 'sub', kicker: 'Nouveau sub', name: who(t), detail: plan ? 'Sub ' + plan : 'Merci pour le soutien !', msg: m.trailing });
        break;
      case 'resub':
        var months = parseInt(t['msg-param-cumulative-months'], 10) || 0;
        push({ kind: 'sub', kicker: 'Resub', name: who(t), detail: months ? months + ' mois de sub' : 'Merci pour la fidélité !', msg: m.trailing });
        break;
      case 'submysterygift':
        var n = parseInt(t['msg-param-mass-gift-count'], 10) || 1;
        // Les abonnements du lot arrivent dans les secondes qui suivent. Au-delà d'une minute, un
        // reste (message perdu) ne doit plus masquer un vrai cadeau.
        var g = giftSuppress[login];
        countSubs(n);
        giftSuppress[login] = { n: (g && Date.now() < g.until ? g.n : 0) + n, until: Date.now() + 60000 };
        push({ kind: 'gift', kicker: n > 1 ? 'Subs offerts' : 'Sub offert', name: who(t), detail: n + ' sub' + (n > 1 ? 's' : '') + ' offert' + (n > 1 ? 's' : '') + ' à la commu !' });
        break;
      case 'subgift':
        var lot = giftSuppress[login];
        if (lot && lot.n > 0 && Date.now() < lot.until) { lot.n--; break; } // déjà annoncé en lot
        delete giftSuppress[login];
        countSubs(1);
        push({ kind: 'gift', kicker: 'Sub offert', name: who(t), detail: 'à ' + (t['msg-param-recipient-display-name'] || 'un viewer') });
        break;
      case 'giftpaidupgrade':
      case 'anongiftpaidupgrade':
      case 'primepaidupgrade':
        push({ kind: 'sub', kicker: 'Sub prolongé', name: who(t), detail: 'Merci pour le soutien !' });
        break;
      case 'raid':
        var v = parseInt(t['msg-param-viewerCount'], 10) || 0;
        push({ kind: 'raid', kicker: 'Raid en approche', name: t['msg-param-displayName'] || who(t), detail: v + ' raider' + (v > 1 ? 's' : '') + ' débarquent !' });
        break;
    }
  }

  // Contrat LiveSetupOverlay : triggerAlert(payload) (obs-websocket, aperçu, tests).
  if (window.LiveSetupOverlay) window.LiveSetupOverlay.on('alert', push);

  if (TW.demo()) {
    var demo = [
      { kind: 'sub', kicker: 'Nouveau sub', name: 'Kaelyn', detail: 'Sub Tier 1' },
      { kind: 'raid', kicker: 'Raid en approche', name: 'StreamerAmi', detail: '128 raiders débarquent !' },
      { kind: 'gift', kicker: 'Subs offerts', name: 'NoxFR', detail: '5 subs offerts à la commu !' },
      { kind: 'bits', kicker: 'Bits', name: 'pixel_tom', detail: '500 bits envoyés', msg: 'Allez on lâche rien !' },
    ];
    var i = 0;
    SHOW_MS = 3800;
    var loop = function () { push(demo[i++ % demo.length]); };
    loop();
    setInterval(loop, SHOW_MS + GAP_MS + 300);
    return;
  }

  var channel = TW.channel();
  if (channel) TW.connect(channel, onMessage);
})();
