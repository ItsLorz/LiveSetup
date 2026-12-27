// Espace Utilisateur : profil local, compte Twitch lié (twitch.js), thème Jour / Nuit, réinitialisation. Ouvert par l'avatar de
// l'en-tête. Contrats des commandes : docs/commands.d.ts ($, S, esc, toast… viennent de app.js).
'use strict';

window.Space = (() => {
  let P = { display_name: '', theme: 'night', avatar: null, avatar_bytes: 0 };
  let panel = null;

  const pseudo = () => { const p = (S.cfg?.branding.pseudo || '').trim(); return p === 'MonPseudo' ? '' : p; };
  const name = () => P.display_name || pseudo();
  // Espaces insécables : « et » ne se retrouvent jamais seuls en bout de ligne.
  const nb = (s) => s.replace(/« /g, '«\u00A0').replace(/ »/g, '\u00A0»');
  const kb = (n) => (n >= 1e9 ? `${(n / 1e9).toFixed(1).replace('.', ',')} Go` : n >= 1e6 ? `${Math.round(n / 1e6)} Mo` : `${Math.max(1, Math.round(n / 1e3))} Ko`);

  // ── Avatar ──────────────────────────────────────────────────────────────
  // Première lettre de deux mots (« Jo Doe », « jo_doe »), sinon les deux premières lettres.
  function initials(n) {
    const words = n.split(/[\s_\-.]+/).map((w) => [...w].filter((c) => /[\p{L}\p{N}]/u.test(c))).filter((w) => w.length);
    return (words.length > 1 ? words[0][0] + words[1][0] : (words[0] || []).slice(0, 2).join('')).toUpperCase();
  }
  const PERSON = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 4a4 4 0 1 1 0 8 4 4 0 0 1 0-8zm0 10c4.4 0 8 2.2 8 5v1H4v-1c0-2.8 3.6-5 8-5z"/></svg>';
  const face = () => (P.avatar ? `<img src="${esc(P.avatar)}" alt="">` : `<span>${esc(initials(name())) || PERSON}</span>`);

  function paint() {
    const b = $('#btn-space');
    b.innerHTML = face();
    b.title = name() ? `${name()} : profil, thème, réinitialisation` : 'Profil, thème, réinitialisation';
    // Image illisible malgré les contrôles : initiales plutôt qu'une icône cassée.
    $$('#btn-space img, .sp-face img').forEach((i) => { i.onerror = () => { P.avatar = null; paint(); }; });
    if (panel) {
      $('.sp-face', panel).innerHTML = face();
      $('.sp-id b', panel).textContent = name() || 'Sans nom';
      $('#sp-del', panel).hidden = !P.avatar;
      $('#sp-follow-txt', panel).textContent = pseudo() ? nb(`Suit ton pseudo « ${pseudo()} » s'il change.`) : 'Suivra ton pseudo dès que tu en auras mis un à l\'étape 2.';
      $('#sp-photo-info', panel).textContent = P.avatar ? `256 × 256, ${kb(P.avatar_bytes)}. Position et autres infos cachées retirées.` : 'PNG, JPG ou WEBP. Recadrée et allégée automatiquement.';
    }
  }

  // Type et dimensions lus dans les octets (ni l'extension ni le type annoncé ne sont fiables), avant
  // de décoder : une petite image peut annoncer des milliards de pixels.
  function sniff(b) {
    const v = new DataView(b.buffer, b.byteOffset, b.byteLength);
    const tag = (at, s) => [...s].every((c, i) => b[at + i] === c.charCodeAt(0));
    if (b.length > 24 && b[0] === 0x89 && tag(1, 'PNG\r\n\x1a\n')) return { w: v.getUint32(16), h: v.getUint32(20) };
    if (b.length > 30 && tag(0, 'RIFF') && tag(8, 'WEBP')) {
      if (tag(12, 'VP8 ')) return { w: v.getUint16(26, true) & 0x3FFF, h: v.getUint16(28, true) & 0x3FFF };
      if (tag(12, 'VP8L')) { const n = v.getUint32(21, true); return { w: (n & 0x3FFF) + 1, h: ((n >>> 14) & 0x3FFF) + 1 }; }
      if (tag(12, 'VP8X')) return { w: 1 + (v.getUint32(24, true) & 0xFFFFFF), h: 1 + (v.getUint32(26, true) >>> 8) };
      return null;
    }
    if (b.length > 4 && b[0] === 0xFF && b[1] === 0xD8) {
      for (let i = 2; i + 9 < b.length;) {
        if (b[i] !== 0xFF) return null;
        const m = b[i + 1];
        if (m === 0xFF) { i += 1; continue; }
        if (m >= 0xC0 && m <= 0xCF && ![0xC4, 0xC8, 0xCC].includes(m)) return { w: v.getUint16(i + 7), h: v.getUint16(i + 5) };
        i += 2 + v.getUint16(i + 2);
      }
    }
    return null;
  }

  // Carré centré, 256 px au plus, WebP : l'image d'origine n'est ni gardée ni envoyée à Rust.
  async function shrink(file) {
    if (file.size > 20e6) throw 'Cette image dépasse 20 Mo : choisis-en une plus légère.';
    const size = sniff(new Uint8Array(await file.arrayBuffer()));
    if (!size) throw 'Ce fichier n\'est pas une image PNG, JPG ou WEBP.';
    if (!size.w || !size.h || size.w * size.h > 60e6) throw 'Cette image est trop grande (60 millions de pixels au maximum).';
    let bmp;
    try { bmp = await createImageBitmap(file); } // applique l'orientation de la photo
    catch { throw 'Cette image est abîmée : elle ne s\'ouvre pas.'; }
    const side = Math.min(bmp.width, bmp.height), out = Math.min(256, side);
    let c = new OffscreenCanvas(out, out);
    // Grande photo : réduite par moitiés, sinon les détails scintillent.
    let src = bmp, sx = (bmp.width - side) / 2, sy = (bmp.height - side) / 2, s = side;
    while (s > out * 2) {
      const half = Math.ceil(s / 2), t = new OffscreenCanvas(half, half);
      t.getContext('2d').drawImage(src, sx, sy, s, s, 0, 0, half, half);
      [src, sx, sy, s] = [t, 0, 0, half];
    }
    const g = c.getContext('2d');
    g.imageSmoothingQuality = 'high';
    g.drawImage(src, sx, sy, s, s, 0, 0, out, out);
    bmp.close();
    for (const quality of [0.84, 0.72, 0.58, 0.4]) {
      const blob = await c.convertToBlob({ type: 'image/webp', quality });
      if (blob.type !== 'image/webp') throw 'La conversion de l\'image a échoué.';
      if (blob.size <= 24e3 || quality === 0.4) return [...new Uint8Array(await blob.arrayBuffer())];
    }
  }

  async function change(cmd, args, done) {
    try { P = { ...P, ...(await invoke(cmd, args)) }; paint(); if (done) toast(done, 'good'); return true; }
    catch (e) { toast(String(e), 'bad'); return false; }
  }

  // ── Compte Twitch ───────────────────────────────────────────────────────
  const TW = '<svg viewBox="0 0 24 24" aria-hidden="true"><path fill-rule="evenodd" d="M5.36 1.5H22v13l-5 5h-4l-3 3H7v-3H2V6.14zM6 3.5v12h3v3l3-3h5l3-3v-9zM11 6.5h2v5h-2zM16 6.5h2v5h-2z"/></svg>';
  function paintTwitch() {
    const el = panel && $('#sp-tw', panel), t = Twitch.state;
    if (!el) return;
    $('.sp-local', panel).innerHTML = `<i class="dot ok"></i>${Twitch.linked() ? 'Lié à Twitch, gardé sur ce PC' : 'Hors ligne, sur ce PC uniquement'}`;
    $('#sp-tw-sec', panel).hidden = !t || !t.available;
    if (!t) return;
    const btn = (act, label, cls = '') => `<button type="button" class="${cls.includes('link') ? cls : 'btn small ' + cls}" data-tw="${act}">${label}</button>`;
    if (Twitch.code) {
      el.innerHTML = `<p>Une page Twitch s'est ouverte dans ton navigateur. Vérifie qu'elle affiche le code <b class="ac-code">${esc(Twitch.code)}</b>, puis clique sur « Autoriser ».</p>
        <div class="row">${btn('reopen', 'Rouvrir la page Twitch')}${btn('stop', 'Annuler', 'ghost')}</div>`;
    } else if (!t.login) {
      el.innerHTML = `<p>Lie ton compte : ton <b>vrai nombre de followers</b> s'affiche sur ton stream et suit chaque nouveau follow. Ton chat et tes alertes se règlent sur ta chaîne.</p>
        <div class="row">${btn('connect', 'Lier mon compte Twitch', 'primary')}</div>
        <p class="mini">Tu acceptes sur le site de Twitch. LiveSetup voit seulement la liste de tes followers, jamais ton mot de passe.</p>`;
    } else if (t.expired) {
      el.innerHTML = `<p>Twitch demande de reconnecter <b>twitch.tv/${esc(t.login)}</b>. En attendant, ton nombre de followers ne bouge plus.</p>
        <div class="row">${btn('connect', 'Reconnecter', 'primary')}${btn('unlink', 'Délier', 'link')}</div>`;
    } else {
      const n = t.followers;
      el.innerHTML = `<div class="tw-card">${TW}<span><b>twitch.tv/${esc(t.login)}</b><small>${t.watching ? 'Followers suivis en direct' : 'Followers suivis dès que tu ouvres OBS'}</small></span>
          ${n == null ? '' : `<span class="tw-count">${n.toLocaleString('fr-FR')}<small>follower${n > 1 ? 's' : ''}</small></span>`}</div>
        <label class="switch"><input type="checkbox" id="sp-boot" ${S.status?.autostart ? 'checked' : ''}><i></i><span><b>Même si j'ouvre OBS sans LiveSetup</b><small>LiveSetup démarre avec Windows, près de l'horloge : followers, alertes et raccourcis marchent toujours.</small></span></label>
        <div class="row">${btn('photo', 'Prendre ma photo Twitch')}${btn('unlink', 'Délier mon compte', 'link')}</div>`;
      $('#sp-boot', el).onchange = async (e) => {
        try {
          const on = await invoke('set_autostart', { enabled: e.target.checked });
          if (S.status) S.status.autostart = on;
          toast(on ? 'LiveSetup démarrera avec Windows.' : 'LiveSetup ne démarre plus avec Windows.', 'good');
        } catch (err) { toast(String(err), 'bad'); }
        paintTwitch();
      };
    }
  }
  Twitch.watch(paintTwitch);

  // ── Panneau ─────────────────────────────────────────────────────────────
  const SUN = '<svg class="sun" viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="5"/><path d="M12 1.5v3M12 19.5v3M1.5 12h3M19.5 12h3M4.6 4.6l2.1 2.1M17.3 17.3l2.1 2.1M4.6 19.4l2.1-2.1M17.3 6.7l2.1-2.1"/></svg>';
  const MOON = '<svg class="moon" viewBox="0 0 24 24" aria-hidden="true"><path d="M20.5 14.2A8.5 8.5 0 0 1 9.8 3.5a8.5 8.5 0 1 0 10.7 10.7z"/></svg>';

  function render(body) {
    panel = body;
    const follow = !P.display_name;
    body.innerHTML = `
      <section class="sp-me">
        <button type="button" class="sp-face" id="sp-pick" aria-label="Changer la photo"></button>
        <div class="sp-id"><b></b><span class="sp-local"><i class="dot ok"></i>Hors ligne, sur ce PC uniquement</span></div>
        <div class="row">
          <button type="button" class="btn small" id="sp-pick2">Changer la photo</button>
          <button type="button" class="btn small ghost" id="sp-del">Retirer</button>
        </div>
        <p class="mini" id="sp-photo-info"></p>
        <input type="file" id="sp-file" accept="image/png,image/jpeg,image/webp" hidden>
      </section>
      <section class="sp-sec" id="sp-tw-sec" hidden>
        <h4>Compte Twitch</h4>
        <div class="sp-tw" id="sp-tw"></div>
      </section>
      <section class="sp-sec">
        <h4>Nom affiché</h4>
        <label class="switch"><input type="checkbox" id="sp-follow" ${follow ? 'checked' : ''}><i></i><span><b>Le même que sur mon stream</b><small id="sp-follow-txt"></small></span></label>
        <input id="sp-name" maxlength="40" spellcheck="false" autocomplete="off" aria-label="Nom affiché dans LiveSetup" placeholder="Ton nom" value="${esc(P.display_name)}" ${follow ? 'hidden' : ''}>
      </section>
      <section class="sp-sec sp-theme">
        <span><h4>Mode Jour</h4><small>La nuit est le thème d'origine.</small></span>
        <button type="button" class="th" id="sp-th" role="switch" aria-label="Mode Jour" aria-checked="${Theme.get() === 'day'}"><i>${SUN}${MOON}</i></button>
      </section>
      <section class="sp-sec sp-reset">
        <h4>Réinitialisation</h4>
        <label class="sp-ck"><input type="checkbox" id="rs-obs"><span><b>Réinitialiser OBS</b><small>Retire les profils et les scènes créés par LiveSetup. Les tiens restent.</small></span></label>
        <label class="sp-ck"><input type="checkbox" id="rs-app"><span><b>Réinitialiser LiveSetup</b><small>Efface tes réglages, ton profil, tes clés enregistrées, l'historique et le cache.</small></span></label>
        <label class="sp-ck all"><input type="checkbox" id="rs-all"><span><b>Les deux</b><small>Remise à zéro complète.</small></span></label>
        <button type="button" class="btn danger" id="rs-go" disabled>Voir ce qui sera effacé</button>
      </section>`;
    paint();
    paintTwitch();
    Twitch.sync();
    $('#sp-tw', body).onclick = (e) => {
      const b = e.target.closest('[data-tw]');
      if (!b) return;
      if (b.dataset.tw === 'connect') b.disabled = true; // demande déjà en route
      ({ connect: Twitch.connect, reopen: Twitch.reopen, stop: Twitch.stop, unlink: Twitch.unlink, photo: Twitch.usePhoto })[b.dataset.tw]();
    };

    const file = $('#sp-file', body);
    const pick = () => file.click();
    $('#sp-pick', body).onclick = $('#sp-pick2', body).onclick = pick;
    file.onchange = async () => {
      const f = file.files[0];
      file.value = ''; // le même fichier peut être choisi deux fois de suite
      if (!f) return;
      body.classList.add('sp-busy');
      try { await change('profile_set_avatar', { webp: await shrink(f) }, 'Photo enregistrée.'); }
      catch (e) { toast(typeof e === 'string' ? e : 'Cette image n\'a pas pu être lue.', 'bad'); }
      finally { body.classList.remove('sp-busy'); }
    };
    $('#sp-del', body).onclick = () => change('profile_remove_avatar', {}, 'Photo retirée.');

    const input = $('#sp-name', body), sw = $('#sp-follow', body);

    sw.onchange = () => {
      input.hidden = sw.checked;
      if (sw.checked) change('profile_set_name', { name: '' });
      else { input.value = P.display_name || pseudo(); input.focus(); input.select(); }
    };
    const saveName = () => {
      const v = input.value.trim();
      if (!sw.checked && v && v !== P.display_name) change('profile_set_name', { name: v }, 'Nom enregistré.');
    };
    input.onchange = saveName;
    input.onkeydown = (e) => { if (e.key === 'Enter') input.blur(); };

    $('#sp-th', body).onclick = async (e) => {
      const b = e.currentTarget, next = Theme.get() === 'day' ? 'night' : 'day';
      b.setAttribute('aria-checked', next === 'day');
      await Theme.set(next, b);
      try { await invoke('theme_set', { theme: Theme.get() }); }
      catch (err) { toast('Thème appliqué, mais pas enregistré : ' + err, 'bad'); }
    };

    const obs = $('#rs-obs', body), app = $('#rs-app', body), all = $('#rs-all', body), go = $('#rs-go', body);
    const upd = () => { all.checked = obs.checked && app.checked; go.disabled = !obs.checked && !app.checked; };
    obs.onchange = app.onchange = upd;
    all.onchange = () => { obs.checked = app.checked = all.checked; upd(); };
    go.onclick = () => ask({ obs: obs.checked, livesetup: app.checked }, go);
  }

  function open() {
    openDrawer('Mon espace', render);
    drawerClose = () => { document.activeElement?.blur(); panel = null; }; // un nom en cours de saisie est enregistré
  }

  // ── Réinitialisation ────────────────────────────────────────────────────
  const box = () => $('#reset');
  const TITLE = (s) => (s.obs && s.livesetup ? 'Tout remettre à zéro ?' : s.obs ? 'Réinitialiser OBS ?' : 'Réinitialiser LiveSetup ?');
  const ACTION = (s) => (s.obs && s.livesetup ? 'Tout effacer' : s.obs ? 'Réinitialiser OBS' : 'Effacer LiveSetup');
  const li = (a) => a.map((x) => `<li>${nb(esc(x))}</li>`).join('');
  let locked = false; // pendant l'effacement : ni Échap ni clic ne ferment la fenêtre
  let disarm = null;

  function shut() {
    if (locked) return;
    clearTimeout(disarm);
    box().hidden = true;
    $('#reset-card').innerHTML = '';
  }

  async function ask(scope, from) {
    from.disabled = true;
    let p;
    try { p = await invoke('reset_preview', { scope }); }
    catch (e) { toast(String(e), 'bad'); return; }
    finally { from.disabled = false; }
    const o = p.obs;
    const gone = [];
    if (o) {
      const n = o.profiles.length + o.collections.length;
      gone.push(`<h4>Dans OBS</h4>${n ? `<ul>
        ${o.profiles.length ? `<li><b>${o.profiles.length} profil${o.profiles.length > 1 ? 's' : ''}</b> : ${esc(o.profiles.join(', '))}</li>` : ''}
        ${o.collections.length ? `<li><b>${o.collections.length} collection${o.collections.length > 1 ? 's' : ''} de scènes</b> : ${esc(o.collections.join(', '))}</li>` : ''}
        <li>Leurs overlays et réglages de scènes automatiques</li></ul>` : '<p>Aucun profil ni collection créés par LiveSetup. Seuls des fichiers préparés pour OBS sont retirés.</p>'}`);
    }
    if (p.livesetup.length) {
      gone.push(`<h4>Dans LiveSetup</h4><ul class="sizes">${p.livesetup.map((i) => `<li><span>${esc(i.label)}</span><small>${i.label.startsWith('Historique') ? `${i.count} sauvegarde${i.count > 1 ? 's' : ''}, ` : ''}${kb(i.bytes)}</small></li>`).join('')}</ul>`);
    } else if (scope.livesetup) gone.push('<h4>Dans LiveSetup</h4><p>Déjà vide : il n\'y a rien à effacer.</p>');
    const next = o && (o.next_profile || o.next_collection)
      ? `<p class="rs-next">OBS s'ouvrira ensuite sur ${nb([o.next_profile && `le profil « ${esc(o.next_profile)} »`, o.next_collection && `la collection « ${esc(o.next_collection)} »`].filter(Boolean).join(' et '))}.</p>` : '';
    $('#reset-card').innerHTML = `
      <h3 id="reset-title">${TITLE(scope)}</h3>
      <div class="rs-scroll">
        <div class="rs-list gone">${gone.join('')}</div>
        ${p.warnings.length ? `<ul class="rs-warn">${li(p.warnings)}</ul>` : ''}
        <div class="rs-list kept"><h4>Ce qui ne bouge pas</h4><ul>${li(p.kept)}</ul></div>
        ${next}
        <p class="rs-back ${p.reversible ? 'ok' : 'ko'}">${p.reversible ? 'Une sauvegarde est prise avant : tu pourras tout récupérer depuis l\'Historique.' : 'C\'est définitif : rien ne pourra être récupéré.'}</p>
        ${S.status?.obs_running ? '<p class="mini">OBS est ouvert : LiveSetup va le fermer proprement (jamais pendant un live).</p>' : ''}
      </div>
      ${p.phrase ? `<label class="rs-type"><span>Tape <b>${esc(p.phrase)}</b> pour confirmer</span><input id="rs-word" autocomplete="off" spellcheck="false" autocapitalize="characters"></label>` : ''}
      <div class="row"><button type="button" class="btn ghost" id="rs-no">Annuler</button><button type="button" class="btn danger solid" id="rs-yes" ${p.phrase ? 'disabled' : ''}>${ACTION(scope)}</button></div>`;
    box().hidden = false;
    const yes = $('#rs-yes'), word = $('#rs-word');
    $('#rs-no').onclick = shut;
    if (word) {
      word.focus();
      word.oninput = () => { yes.disabled = word.value.trim() !== p.phrase; };
      word.onkeydown = (e) => { if (e.key === 'Enter' && !yes.disabled) yes.click(); };
      yes.onclick = () => run(p, word.value.trim());
    } else {
      $('#rs-no').focus();
      // Deux pressions séparées : un double clic machinal ne suffit pas.
      yes.onclick = () => {
        yes.disabled = true;
        yes.textContent = 'Appuie encore pour confirmer';
        setTimeout(() => { yes.disabled = false; yes.onclick = () => run(p, 'double-clic'); }, 700);
        disarm = setTimeout(() => { if (yes.isConnected && !locked) shut(); }, 8000);
      };
    }
  }

  const STEPS = { obs: 'Fermeture d\'OBS', programs: 'Arrêt du relais et des scènes automatiques', 'clean-obs': 'Retrait des profils et des scènes', 'clean-app': 'Effacement des données de LiveSetup', cache: 'Effacement du cache' };

  async function run(p, confirm) {
    clearTimeout(disarm);
    locked = true;
    S.busy = true; // arrête l'interrogation d'OBS toutes les 6 s
    const list = Object.keys(STEPS).filter((k) => (k !== 'clean-obs' || p.scope.obs) && (!['clean-app', 'cache'].includes(k) || p.scope.livesetup));
    $('#reset-card').innerHTML = `<h3 id="reset-title">Réinitialisation en cours</h3><p>Ne ferme pas LiveSetup.</p>
      <ol class="steps">${list.map((k) => `<li data-k="${k}"><i class="st"></i><span>${STEPS[k]}</span></li>`).join('')}</ol>`;
    const mark = (k) => {
      const at = list.indexOf(k);
      $$('#reset-card .steps li').forEach((el, i) => { el.className = i < at ? 'ok' : i === at ? 'cur' : ''; });
    };
    const off = await T.event.listen('reset-progress', (e) => mark(e.payload)).catch(() => null);
    let r, err;
    try { r = await invoke('reset_run', { scope: p.scope, planId: p.plan_id, confirm }); } catch (e) { err = String(e); }
    if (off) off();
    locked = false;
    S.busy = false;
    if (err) {
      $('#reset-card').innerHTML = `<h3 id="reset-title">Réinitialisation non faite</h3><p>${esc(err)}</p><div class="row"><button type="button" class="btn primary" id="rs-ok">Compris</button></div>`;
      $('#rs-ok').onclick = () => { shut(); refreshStatus(); };
      $('#rs-ok').focus();
      return;
    }
    done(r);
  }

  function done(r) {
    const left = r.locked.length ? `<ul class="rs-warn"><li>Encore utilisé par un autre programme, donc pas effacé : ${esc(r.locked.join(', '))}. Ferme ce programme et recommence.</li></ul>` : '';
    const notes = r.notes.length ? `<ul class="rs-warn">${li(r.notes)}</ul>` : '';
    if (r.restart) {
      S.busy = true;
      locked = true;
      closeDrawer();
      $('#reset-card').innerHTML = `<h3 id="reset-title">${r.scope.obs ? 'OBS et LiveSetup sont remis à zéro' : 'LiveSetup est remis à zéro'}</h3>${left}${notes}
        <p>LiveSetup redémarre comme au premier jour.</p><div class="row"><button type="button" class="btn primary" id="rs-ok">Redémarrer</button></div>`;
      const b = $('#rs-ok');
      const go = async () => {
        clearTimeout(timer);
        b.disabled = true;
        try { await invoke('reset_restart'); }
        catch (e) { toast('Ferme LiveSetup, puis rouvre-le : ' + e, 'bad'); b.disabled = false; }
      };
      b.onclick = go;
      b.focus();
      const timer = left || notes ? 0 : setTimeout(go, 2500);
      return;
    }
    $('#reset-card').innerHTML = `<h3 id="reset-title">OBS est remis à zéro</h3>${left}${notes}
      <p>${r.removed ? 'Les profils et les scènes de LiveSetup ne sont plus dans OBS.' : 'Les fichiers préparés pour OBS ont été retirés.'} Pour les récupérer : Historique, puis «\u00A0Restaurer\u00A0». Pour repartir de zéro : l'étape 4 les recrée.</p>
      <div class="row"><button type="button" class="btn primary" id="rs-ok">Terminé</button></div>`;
    $('#rs-ok').onclick = async () => { shut(); closeDrawer(); await refreshStatus(); };
    $('#rs-ok').focus();
    refreshStatus();
  }

  async function load() {
    try { P = await invoke('profile_get'); } catch (e) { console.error(e); }
    if (S.cfg) paint();
  }

  $('#btn-space').addEventListener('click', open);
  addEventListener('keydown', (e) => {
    if (e.key !== 'Escape' || box().hidden) return;
    e.stopImmediatePropagation(); // Échap ferme la confirmation, pas le panneau derrière
    shut();
  }, true);

  return {
    load, paint, open, name, custom: () => P.display_name, hasPhoto: () => !!P.avatar,
    /** Photo venue d'ailleurs que du disque (compte Twitch) : mêmes contrôles, même recadrage. */
    usePhoto: async (blob, done) => change('profile_set_avatar', { webp: await shrink(blob) }, done),
  };
})();
