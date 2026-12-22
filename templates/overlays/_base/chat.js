/* LiveSetup — chat Twitch en overlay. Lecture seule, anonyme (twitch.js).
   Sécurité : tout le texte passe par textContent (aucune injection HTML possible) ; seules les
   images d'emotes du CDN Twitch sont chargées, avec un identifiant validé.
   Modération respectée : messages supprimés / utilisateurs bannis retirés de l'écran.
   ?demo : messages fictifs (aperçu dans LiveSetup) · ?channel=xxx : autre chaîne. */
(function () {
  'use strict';
  var TW = window.LiveSetupTwitch;
  var box = document.querySelector('[data-chat]');
  var MAX = 12;
  var BOTS = ['nightbot', 'streamelements', 'streamlabs', 'moobot', 'fossabot', 'wizebot', 'soundalerts', 'sery_bot'];
  var PALETTE = ['#FF6B6B', '#FFB86B', '#FFE66B', '#7BFF8E', '#6BFFF2', '#6BB8FF', '#A98BFF', '#FF8BE8'];
  var BADGES = {
    broadcaster: { cls: 'b-host', title: 'Streamer', svg: '<svg viewBox="0 0 24 24"><path d="M4 7h11a2 2 0 0 1 2 2v1.5l4-2.5v8l-4-2.5V15a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V9a2 2 0 0 1 2-2z"/></svg>' },
    moderator: { cls: 'b-mod', title: 'Modérateur', svg: '<svg viewBox="0 0 24 24"><path d="M12 2l8 3v6c0 5-3.4 9.4-8 11-4.6-1.6-8-6-8-11V5z"/></svg>' },
    vip: { cls: 'b-vip', title: 'VIP', svg: '<svg viewBox="0 0 24 24"><path d="M12 3l9 7-9 11-9-11z"/></svg>' },
    subscriber: { cls: 'b-sub', title: 'Abonné', svg: '<svg viewBox="0 0 24 24"><path d="M12 21s-8-5.2-8-11a4.5 4.5 0 0 1 8-2.8A4.5 4.5 0 0 1 20 10c0 5.8-8 11-8 11z"/></svg>' },
    founder: { cls: 'b-sub', title: 'Fondateur', svg: '<svg viewBox="0 0 24 24"><path d="M12 21s-8-5.2-8-11a4.5 4.5 0 0 1 8-2.8A4.5 4.5 0 0 1 20 10c0 5.8-8 11-8 11z"/></svg>' },
  };
  if (!box) return;

  function hashColor(s) {
    var h = 0;
    for (var i = 0; i < s.length; i++) h = (h * 31 + s.charCodeAt(i)) | 0;
    return PALETTE[Math.abs(h) % PALETTE.length];
  }

  // Couleur de pseudo lisible sur fond sombre : les couleurs trop foncées sont éclaircies.
  function readable(c, name) {
    if (!/^#[0-9a-f]{6}$/i.test(c || '')) return hashColor(name);
    var r = parseInt(c.substr(1, 2), 16), g = parseInt(c.substr(3, 2), 16), b = parseInt(c.substr(5, 2), 16);
    var l = (0.299 * r + 0.587 * g + 0.114 * b) / 255;
    if (l >= 0.45) return c;
    var k = (0.45 - l) / (1 - l) + 0.25;
    var mix = function (v) { return Math.round(v + (255 - v) * Math.min(k, 0.85)); };
    return 'rgb(' + mix(r) + ',' + mix(g) + ',' + mix(b) + ')';
  }

  // Texte + emotes Twitch (tag « emotes » : positions en caractères Unicode).
  function body(text, emotes) {
    var frag = document.createDocumentFragment();
    var chars = Array.from(text), marks = [], pos = 0;
    (emotes || '').split('/').forEach(function (e) {
      var p = e.split(':');
      if (!p[1] || !/^[\w-]+$/.test(p[0])) return;
      p[1].split(',').forEach(function (r) {
        var ab = r.split('-');
        marks.push([+ab[0], +ab[1], p[0]]);
      });
    });
    marks.sort(function (a, b) { return a[0] - b[0]; });
    marks.forEach(function (mk) {
      if (mk[0] < pos || mk[1] >= chars.length || mk[1] < mk[0]) return;
      if (mk[0] > pos) frag.appendChild(document.createTextNode(chars.slice(pos, mk[0]).join('')));
      var img = document.createElement('img');
      img.className = 'emote';
      img.alt = chars.slice(mk[0], mk[1] + 1).join('');
      img.src = 'https://static-cdn.jtvnw.net/emoticons/v2/' + mk[2] + '/default/dark/2.0';
      frag.appendChild(img);
      pos = mk[1] + 1;
    });
    if (pos < chars.length) frag.appendChild(document.createTextNode(chars.slice(pos).join('')));
    return frag;
  }

  function add(tags, text) {
    var login = (tags.login || '').toLowerCase();
    if (BOTS.indexOf(login) >= 0 || /^!/.test(text)) return; // commandes et bots : masqués
    var action = /^\u0001ACTION (.*)\u0001$/.exec(text);
    if (action) text = action[1];
    var name = tags['display-name'] || tags.login || '?';

    var el = document.createElement('div');
    el.className = 'msg' + (action ? ' me' : '') + (tags['first-msg'] === '1' ? ' first' : '') +
      (tags['msg-id'] === 'highlighted-message' ? ' hl' : '');
    if (tags.id) el.setAttribute('data-id', tags.id);
    el.setAttribute('data-user', tags['user-id'] || login);

    var meta = document.createElement('span');
    meta.className = 'meta';
    (tags.badges || '').split(',').forEach(function (b) {
      var d = BADGES[b.split('/')[0]];
      if (!d) return;
      var s = document.createElement('span');
      s.className = 'badge ' + d.cls;
      s.title = d.title;
      s.innerHTML = d.svg; // constante de ce fichier, jamais une donnée reçue
      meta.appendChild(s);
    });
    var n = document.createElement('span');
    n.className = 'name';
    n.textContent = name;
    n.style.color = readable(tags.color, login || name);
    meta.appendChild(n);
    el.appendChild(meta);

    var t = document.createElement('span');
    t.className = 'text';
    t.appendChild(body(text, tags.emotes));
    if (action) t.style.color = n.style.color;
    el.appendChild(t);

    box.appendChild(el);
    while (box.children.length > MAX) box.removeChild(box.firstChild);
  }

  function remove(sel) {
    Array.prototype.slice.call(box.querySelectorAll(sel)).forEach(function (e) { e.remove(); });
  }

  // Une ligne d'information, pour qu'un chat vide ne ressemble jamais à une panne muette.
  function note(text, ms) {
    remove('.chat-note');
    var el = document.createElement('div');
    el.className = 'chat-note';
    el.textContent = text;
    box.appendChild(el);
    if (ms) setTimeout(function () { el.remove(); }, ms);
  }

  function onMessage(m) {
    if (m.command === 'PRIVMSG' && m.trailing != null) add(m.tags, m.trailing);
    else if (m.command === 'CLEARMSG' && /^[\w-]+$/.test(m.tags['target-msg-id'] || '')) remove('[data-id="' + m.tags['target-msg-id'] + '"]');
    else if (m.command === 'CLEARCHAT') {
      var uid = m.tags['target-user-id'];
      if (uid && /^\d+$/.test(uid)) remove('[data-user="' + uid + '"]');
      else if (!m.trailing) box.textContent = '';
    }
  }

  if (TW.demo()) {
    var people = [
      ['Kaelyn', '#FF7AB6', 'subscriber/12', 'GG le clutch de fou 🔥🔥'],
      ['NoxFR', '', 'moderator/1', 'Bienvenue à tous, soyez cool dans le chat !'],
      ['pixel_tom', '#1E90FF', '', 'premier live que je vois, trop propre l\u2019overlay'],
      ['Lunaa', '#9ACD32', 'vip/1,subscriber/3', 'on veut la revanche !!'],
      ['Marco', '', 'subscriber/1', 'c\u2019est quoi ta sensi ?'],
      ['Yuna_', '#FF4500', '', '\u0001ACTION fait une danse de la victoire\u0001'],
      ['TheRealSam', '#8A2BE2', 'subscriber/24', 'trop fort ce stream, je reste jusqu\u2019au bout'],
    ];
    var i = 0;
    var tick = function () {
      var p = people[i++ % people.length];
      add({ 'display-name': p[0], login: p[0].toLowerCase(), color: p[1], badges: p[2], id: 'demo' + i, 'first-msg': i === 3 ? '1' : '0' }, p[3]);
    };
    for (var k = 0; k < 5; k++) tick();
    setInterval(tick, 2200);
    return;
  }

  var channel = TW.channel();
  if (!channel) return note('Chat : indique ta chaîne Twitch dans LiveSetup', 30000);
  TW.connect(channel, onMessage, function (s) {
    if (s === 'ok') note('Chat connecté · twitch.tv/' + channel, 10000);
    else if (s === 'unknown') note('Chaîne introuvable : twitch.tv/' + channel, 30000);
    else note('Chat : connexion à Twitch impossible, nouvel essai…', 30000);
  });
})();
