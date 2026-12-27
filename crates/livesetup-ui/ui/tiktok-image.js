/* LiveSetup — fenêtre « Image pour TikTok » (voir tiktok_image.rs) : affiche la caméra virtuelle d'OBS.
   N'ouvre jamais une autre caméra : sans elle, attend et réessaie. */
(function () {
  'use strict';
  const v = document.getElementById('v'), wait = document.getElementById('wait');
  const pause = (ms) => new Promise((r) => { setTimeout(r, ms); });
  const media = navigator.mediaDevices;
  async function show() {
    const cam = (await media.enumerateDevices()).find((d) => d.kind === 'videoinput' && /^OBS Virtual Camera/i.test(d.label));
    if (!cam) throw new Error('caméra virtuelle absente');
    const s = await media.getUserMedia({ audio: false, video: { deviceId: { exact: cam.deviceId }, width: { ideal: 1080 }, height: { ideal: 1920 }, frameRate: { ideal: 60 } } });
    v.srcObject = s;
    await v.play();
    wait.hidden = true;
    await new Promise((r) => { s.getVideoTracks()[0].onended = r; });
  }
  (async () => {
    for (;;) {
      try { await show(); } catch { /* OBS pas encore prêt */ }
      wait.hidden = false;
      await pause(1500);
    }
  })();
})();
