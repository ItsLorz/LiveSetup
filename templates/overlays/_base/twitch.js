/* LiveSetup — client IRC Twitch minimal, en LECTURE SEULE et ANONYME (aucun compte, aucun jeton).
   Utilisé par chat.js et alerts.js. Une seule connexion WebSocket par source, reconnexion
   progressive (1 s → 60 s). Rien n'est envoyé hormis la poignée de main IRC, les PONG, et un PING
   après 90 s de silence : sans réponse, la connexion est morte (Wi-Fi coupé, PC sorti de veille)
   et on la rouvre — le navigateur, lui, ne le signalerait pas avant très longtemps.
   VERIFY(Twitch) : connexion anonyme « justinfan » et contenu des tags USERNOTICE, à confirmer
   en conditions réelles (voir docs/OBS_FORMAT_NOTES.md). */
(function () {
  'use strict';
  var TW = (window.LiveSetupTwitch = {});

  function unescapeTag(v) {
    return v.replace(/\\(.?)/g, function (_, c) {
      return c === 's' ? ' ' : c === ':' ? ';' : c === 'r' ? '\r' : c === 'n' ? '\n' : c;
    });
  }

  /** Découpe une ligne IRC (avec tags IRCv3) en { tags, prefix, command, params, trailing }. */
  TW.parse = function (line) {
    var m = { tags: {}, prefix: '', command: '', params: [], trailing: null };
    if (line.charAt(0) === '@') {
      var sp = line.indexOf(' ');
      line.slice(1, sp).split(';').forEach(function (kv) {
        var e = kv.indexOf('=');
        m.tags[e < 0 ? kv : kv.slice(0, e)] = e < 0 ? '' : unescapeTag(kv.slice(e + 1));
      });
      line = line.slice(sp + 1);
    }
    if (line.charAt(0) === ':') {
      var sp2 = line.indexOf(' ');
      m.prefix = line.slice(1, sp2);
      line = line.slice(sp2 + 1);
    }
    var t = line.indexOf(' :');
    if (t >= 0) {
      m.trailing = line.slice(t + 2);
      line = line.slice(0, t);
    }
    var parts = line.split(' ').filter(Boolean);
    m.command = parts.shift() || '';
    m.params = parts;
    if (!m.tags.login && m.prefix.indexOf('!') > 0) m.tags.login = m.prefix.slice(0, m.prefix.indexOf('!'));
    return m;
  };

  /** Chaîne Twitch : paramètre ?channel=…, sinon attribut data-twitch du <body>. */
  TW.channel = function () {
    var q = new URLSearchParams(location.search).get('channel');
    var c = (q || document.body.getAttribute('data-twitch') || '').toLowerCase().replace(/^#/, '');
    return /^[a-z0-9_]{2,25}$/.test(c) ? c : '';
  };

  TW.demo = function () {
    return new URLSearchParams(location.search).has('demo');
  };

  /** onStatus (facultatif) : « ok » à la connexion, « unknown » si la chaîne n'existe pas (Twitch
   *  n'envoie alors aucun ROOMSTATE), « offline » après 3 échecs de suite. */
  TW.connect = function (channel, onMessage, onStatus) {
    var delay = 1000, fails = 0, state = '';
    function status(s) {
      if (s === state) return;
      state = s;
      if (onStatus) onStatus(s);
    }
    function open() {
      var ws, done = false, watch = 0, stable = 0, joined = 0, seen = Date.now();
      function retry() {
        if (done) return;
        done = true;
        clearInterval(watch);
        clearTimeout(stable);
        clearTimeout(joined);
        if (++fails >= 3) status('offline');
        if (ws) ws.onopen = ws.onmessage = ws.onclose = ws.onerror = null;
        setTimeout(open, delay);
        delay = Math.min(delay * 2, 60000);
      }
      try {
        ws = new WebSocket('wss://irc-ws.chat.twitch.tv:443');
      } catch (e) {
        return retry();
      }
      ws.onopen = function () {
        seen = Date.now();
        // Délai remis à zéro seulement si la connexion tient : une ouverture suivie d'une coupure
        // immédiate ne doit pas faire réessayer chaque seconde.
        stable = setTimeout(function () { delay = 1000; }, 30000);
        ws.send('CAP REQ :twitch.tv/tags twitch.tv/commands');
        ws.send('PASS SCHMOOPIIE');
        ws.send('NICK justinfan' + (10000 + Math.floor(Math.random() * 89999)));
        ws.send('JOIN #' + channel);
        joined = setTimeout(function () { status('unknown'); }, 10000);
      };
      watch = setInterval(function () {
        var idle = Date.now() - seen;
        if (idle > 150000) {
          try { ws.close(); } catch (e) { /* déjà fermé */ }
          retry();
        } else if (idle > 90000 && ws.readyState === 1) ws.send('PING :livesetup');
      }, 30000);
      ws.onmessage = function (ev) {
        seen = Date.now();
        String(ev.data).split('\r\n').forEach(function (line) {
          if (!line) return;
          var m = TW.parse(line);
          if (m.command === 'PING') ws.send('PONG :' + (m.trailing || 'tmi.twitch.tv'));
          else if (m.command === 'PONG') return;
          else if (m.command === 'RECONNECT') ws.close();
          else {
            if (m.command === 'ROOMSTATE') {
              clearTimeout(joined);
              fails = 0;
              status('ok');
            }
            onMessage(m);
          }
        });
      };
      ws.onclose = retry;
      ws.onerror = function () {
        try { ws.close(); } catch (e) { /* déjà fermé */ }
        retry();
      };
    }
    open();
  };
})();
