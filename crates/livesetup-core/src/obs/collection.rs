//! Générateur de collection de scènes OBS (`basic/scenes/<fichier>.json`).
//!
//! Structure constatée sur OBS 33.0.3 (✅) :
//! ```text
//! { "name", "current_scene", "current_program_scene", "scene_order":[{name}],
//!   "sources":[ …sources, filtres imbriqués dans "filters", scènes (id "scene") ],
//!   "groups":[], "DesktopAudioDevice1":{…}, "AuxAudioDevice1":{…}, "transitions":[], … }
//! ```
//! Les scènes sont des sources d'id `scene` dont `settings.items` liste les éléments ;
//! chaque élément référence sa source par `source_uuid` (OBS 30+) **et** `name` (repli).
//!
//! Volontairement omis (OBS les crée/migre lui-même — VERIFY(OBS) en test réel) :
//! `pos_rel`/`scale_rel`/`bounds_rel`/`scale_ref`, `version`, `resolution`, `canvas_uuid`,
//! `canvases`, `quick_transitions`, `hotkeys` (les deux du canvas sont écrits par [`crate::obs::vertical`]
//! pour les scènes 9:16). `current_transition` n'est écrit que pour la transition
//! animée du look ([`crate::transition`]) ; sinon OBS garde son fondu.

use crate::camframe::{self, Window};
use crate::error::{Error, Result};
use crate::obs::{ids, vertical};
use crate::preset::{AudioInput, FilterSpec, ItemSpec, Preset, SceneSpec};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Identifiants matériels résolus localement (jamais stockés dans le preset).
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct ResolvedDevices {
    /// rôle audio → `device_id` WASAPI (ID d'endpoint `{0.0.1.00000000}.{guid}` ou `default`).
    pub audio: BTreeMap<String, String>,
    /// `video_device_id` dshow (format OBS `Nom:chemin` encodé — repris d'une collection existante).
    pub webcam: Option<String>,
    /// `monitor_id` (chemin d'interface `\\?\DISPLAY#…`) de l'écran principal.
    pub monitor: Option<String>,
}

pub struct CollectionCtx<'a> {
    pub name: String,
    pub canvas: (u32, u32),
    /// Version OBS encodée (`prev_ver`), cf. [`ids::obs_version_int`].
    pub obs_version: u64,
    /// élément d'overlay → fichier HTML généré.
    pub overlay_files: &'a BTreeMap<String, PathBuf>,
    /// élément d'overlay → URL d'un widget tiers (StreamElements, Streamlabs…) qui remplace le
    /// fichier local. Fournie par l'utilisateur, stockée chiffrée (DPAPI) côté LiveSetup.
    pub overlay_urls: &'a BTreeMap<String, String>,
    pub devices: &'a ResolvedDevices,
    /// Piste VOD Twitch sans musique : la source de rôle music sort de la piste 2.
    pub vod_safe: bool,
    /// Look effectif : forme de la fenêtre caméra ([`camframe`]) et cadence des overlays.
    pub theme: &'a str,
    /// Dossier où sont écrits les masques de caméra ([`cam_masks`]).
    pub mask_dir: &'a Path,
    /// Stinger WebM posé à côté des overlays, `None` = fondu d'OBS.
    pub transition: Option<&'a Path>,
}

/// Pistes audio OBS (mixers, bit 0 = piste 1 … bit 5 = piste 6).
/// 255 = valeur écrite par OBS lui-même (✅) ; seuls les 6 bits bas comptent.
pub const MIXERS_ALL: u32 = 255;
/// Toutes les pistes sauf la 2 (piste VOD Twitch) : entendue en direct, absente de la rediffusion.
pub const MIXERS_NO_VOD: u32 = MIXERS_ALL & !0b10;

fn mixers_for(ctx: &CollectionCtx, audio: Option<&AudioInput>) -> u32 {
    match audio {
        Some(a) if ctx.vod_safe && a.role == "music" => MIXERS_NO_VOD,
        Some(_) => MIXERS_ALL,
        None => 0,
    }
}

/// CSS injecté par défaut par obs-browser (✅ valeur par défaut du champ « CSS personnalisé »).
pub const OBS_BROWSER_CSS: &str = "body { background-color: rgba(0, 0, 0, 0); margin: 0px auto; overflow: hidden; }";

fn uuid() -> String {
    crate::util::uuid_v4()
}

fn toml_to_json(t: &toml::Table) -> Map<String, Value> {
    match serde_json::to_value(t) {
        Ok(Value::Object(m)) => m,
        _ => Map::new(),
    }
}

fn db_to_mul(db: f64) -> f64 {
    let m = 10f64.powf(db / 20.0);
    (m * 1e6).round() / 1e6
}

/// Objet source complet, avec les champs constatés dans une collection OBS 33 (✅).
fn source_obj(ctx: &CollectionCtx, name: &str, uuid: &str, kind: (&str, &str), settings: Map<String, Value>, filters: Vec<Value>, audio: Option<&AudioInput>) -> Value {
    let mut o = json!({
        "prev_ver": ctx.obs_version,
        "name": name,
        "uuid": uuid,
        "id": kind.0,
        "versioned_id": kind.1,
        "settings": Value::Object(settings),
        // ✅ 255 constaté dans les collections OBS ; seuls les 6 bits bas sont utilisés.
        "mixers": mixers_for(ctx, audio),
        "sync": 0,
        "flags": 0,
        "volume": audio.map(|a| db_to_mul(a.volume_db)).unwrap_or(1.0),
        "balance": 0.5,
        "enabled": true,
        "muted": audio.map(|a| a.muted).unwrap_or(false),
        "push-to-mute": false,
        "push-to-mute-delay": 0,
        "push-to-talk": false,
        "push-to-talk-delay": 0,
        "deinterlace_mode": 0,
        "deinterlace_field_order": 0,
        "monitoring_type": audio.and_then(|a| a.monitoring.as_deref()).and_then(ids::monitoring_type).unwrap_or(0),
        "private_settings": {}
    });
    if !filters.is_empty() {
        o["filters"] = Value::Array(filters);
    }
    o
}

fn filter_objs(ctx: &CollectionCtx, specs: &[FilterSpec]) -> Result<Vec<Value>> {
    let mut used = std::collections::HashSet::new();
    specs
        .iter()
        .map(|f| {
            let (id, vid) = match (&f.obs_id, ids::filter_kind(&f.kind)) {
                (Some(raw), _) => (raw.clone(), raw.clone()),
                (None, Some(k)) => (k.id.to_string(), k.versioned_id.to_string()),
                (None, None) => return Err(Error::Preset(format!("filtre inconnu {}", f.kind))),
            };
            // Les noms de filtres doivent être uniques par source.
            let mut name = f.name.clone().unwrap_or_else(|| f.kind.clone());
            let mut n = 2;
            while !used.insert(name.clone()) {
                name = format!("{} {n}", f.name.as_deref().unwrap_or(&f.kind));
                n += 1;
            }
            let mut o = source_obj(ctx, &name, &uuid(), (&id, &vid), toml_to_json(&f.settings), vec![], None);
            o["mixers"] = json!(0);
            Ok(o)
        })
        .collect()
}

/// Rectangle pixel (x, y, w, h) d'un élément dans le canvas.
fn item_rect(it: &ItemSpec, canvas: (u32, u32)) -> (f64, f64, f64, f64) {
    let (cw, ch) = (canvas.0 as f64, canvas.1 as f64);
    match it.rect {
        Some([x, y, w, h]) => ((x * cw).round(), (y * ch).round(), (w * cw).round(), (h * ch).round()),
        None => (0.0, 0.0, cw, ch),
    }
}

/// Caméra encadrée d'une scène : (position de l'élément caméra, rectangle du cadre en pixels). La
/// caméra est l'élément non-overlay qui partage le rectangle de la source `webcam_frame`.
fn framed_cam(preset: &Preset, sc: &SceneSpec, canvas: (u32, u32)) -> Option<(usize, (f64, f64, f64, f64))> {
    let src = |n: &str| preset.sources.iter().find(|s| s.name == n);
    let frame = sc.items.iter().find(|it| src(&it.source).is_some_and(|s| s.overlay.as_deref() == Some("webcam_frame")))?;
    let i = sc.items.iter().position(|it| it.rect.is_some() && it.rect == frame.rect && src(&it.source).is_some_and(|s| s.kind != "overlay"))?;
    Some((i, item_rect(&sc.items[i], canvas)))
}

fn cam_window(theme: &str, rect: (f64, f64, f64, f64)) -> Window {
    camframe::window(theme, rect.2 as u32, rect.3 as u32)
}

/// Masques à écrire dans `mask_dir` : un par forme de fenêtre caméra utilisée par la collection.
pub fn cam_masks(preset: &Preset, canvas: (u32, u32), theme: &str) -> Vec<(String, Vec<u8>)> {
    let mut out: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for sc in &preset.scenes {
        if let Some((_, rect)) = framed_cam(preset, sc, canvas) {
            let w = cam_window(theme, rect);
            out.entry(w.mask_name(theme)).or_insert_with(|| w.mask_png());
        }
    }
    out.into_iter().collect()
}

/// Marge de la caméra autour de la fenêtre, en pixels, retirée par le filtre de recadrage.
const CAM_BLEED: f64 = 4.0;

/// Groupe OBS à la taille exacte de la fenêtre du cadre : caméra recadrée dedans (remplit sans
/// déformer), puis filtres « Recadrage » (taille exacte) et « Masque d'image » (forme). Un groupe
/// est une scène interne (`custom_size`) : l'image masquée a toujours cette taille, quelle que soit
/// la caméra.
fn cam_group(ctx: &CollectionCtx, name: &str, id: &str, cam: &ItemSpec, cam_uuid: &str, win: &Window) -> Value {
    // OBS recadre au pixel entier de la caméra : agrandie, elle peut finir quelques pixels avant le
    // bord (constaté sur OBS 33.0.3). Elle est donc un peu plus grande que la fenêtre, et un filtre
    // de recadrage rend au groupe la taille exacte. Le groupe a la taille de son contenu : OBS le
    // redimensionne sinon tout seul au chargement (constaté aussi).
    let (w, h) = (win.w as f64 + 2.0 * CAM_BLEED, win.h as f64 + 2.0 * CAM_BLEED);
    let mut inner = item_obj(cam, cam_uuid, 1, ctx.canvas);
    inner["pos"] = json!({ "x": 0.0, "y": 0.0 });
    inner["bounds"] = json!({ "x": w, "y": h });
    inner["bounds_type"] = json!(ids::BOUNDS_SCALE_OUTER);
    inner["bounds_crop"] = json!(true);
    inner["visible"] = json!(true);
    let mask = crate::util::to_obs_path(&ctx.mask_dir.join(win.mask_name(ctx.theme)));
    // ✅ clés et valeurs vérifiées dans OBS 33.0.3 (mask_filter_v2).
    let settings = json!({ "type": "mask_alpha_filter.effect", "image_path": mask, "stretch": true, "opacity": 1.0 });
    let Value::Object(settings) = settings else { unreachable!() };
    // Marges retirées de chaque côté. ✅ crop_filter, mode relatif (OBS 33.0.3).
    let crop = json!({ "relative": true, "left": CAM_BLEED as i64, "top": CAM_BLEED as i64, "right": CAM_BLEED as i64, "bottom": CAM_BLEED as i64 });
    let Value::Object(crop) = crop else { unreachable!() };
    let filter = |name: &str, kind: &str, settings| {
        let k = ids::filter_kind(kind).expect("filtre connu");
        let mut f = source_obj(ctx, name, &uuid(), (k.id, k.versioned_id), settings, vec![], None);
        f["mixers"] = json!(0);
        f
    };
    // L'ordre compte : recadrage d'abord, le masque est étiré sur l'image déjà recadrée.
    let filters = vec![filter("Fenêtre du cadre", "crop", crop), filter("Masque du cadre", "mask", settings)];
    let settings = json!({ "id_counter": 1, "custom_size": true, "cx": w as i64, "cy": h as i64, "items": [inner] });
    let Value::Object(settings) = settings else { unreachable!() };
    source_obj(ctx, name, id, ("group", "group"), settings, filters, None)
}

fn item_obj(it: &ItemSpec, source_uuid: &str, id: i64, canvas: (u32, u32)) -> Value {
    let (x, y, w, h) = item_rect(it, canvas);
    let (bounds_type, crop) = match it.scale.as_deref() {
        Some("cover") => (ids::BOUNDS_SCALE_OUTER, true),
        Some("stretch") => (ids::BOUNDS_STRETCH, false),
        _ => (ids::BOUNDS_SCALE_INNER, false),
    };
    json!({
        "name": it.source,
        "source_uuid": source_uuid,
        "visible": it.visible,
        "locked": it.locked,
        "rot": 0.0,
        "pos": { "x": x, "y": y },
        "scale": { "x": 1.0, "y": 1.0 },
        "align": ids::ALIGN_TOP_LEFT,
        // Boîte englobante : la source est mise à l'échelle dans (w, h) quelle que soit
        // sa taille native (inconnue à la génération pour webcam/jeu).
        "bounds_type": bounds_type,
        "bounds_align": ids::ALIGN_CENTER,
        "bounds_crop": crop, // ✅ recadrage du débordement en SCALE_OUTER (OBS 30+)
        "bounds": { "x": w, "y": h },
        "crop_left": 0, "crop_top": 0, "crop_right": 0, "crop_bottom": 0,
        "id": id,
        "group_item_backup": false,
        "scale_filter": "disable",
        "blend_method": "default",
        "blend_type": "normal",
        "private_settings": {}
    })
}

pub fn build(preset: &Preset, ctx: &CollectionCtx) -> Result<Value> {
    let canvas = ctx.canvas;
    let mut uuids: BTreeMap<String, String> = BTreeMap::new();
    let mut sources: Vec<Value> = Vec::new();

    // Taille des sources navigateur = premier rectangle qui les utilise (rendu net, échelle 1).
    let mut first_rect: BTreeMap<&str, (f64, f64)> = BTreeMap::new();
    for sc in &preset.scenes {
        for it in &sc.items {
            let (_, _, w, h) = item_rect(it, canvas);
            first_rect.entry(it.source.as_str()).or_insert((w, h));
        }
    }

    // 1) Sources vidéo / overlays.
    for s in &preset.sources {
        let (sid, svid): (String, String) = match (&s.obs_id, ids::source_kind(&s.kind)) {
            (Some(raw), _) => (raw.clone(), raw.clone()),
            (None, Some(k)) => (k.id.into(), k.versioned_id.into()),
            (None, None) => return Err(Error::Preset(format!("type de source inconnu {}", s.kind))),
        };
        let mut settings = toml_to_json(&s.settings);
        match s.kind.as_str() {
            "overlay" => {
                let el = s.overlay.as_deref().unwrap_or_default();
                let file = ctx.overlay_files.get(el).ok_or_else(|| {
                    Error::Preset(format!("overlay « {el} » non généré pour la source « {} »", s.name))
                })?;
                let (w, h) = first_rect.get(s.name.as_str()).copied().unwrap_or((canvas.0 as f64, canvas.1 as f64));
                // VERIFY(OBS) : clés obs-browser.
                // Permissions de page (obs-browser `webpage_control_level`, 0 = aucun accès … 5 = tout) :
                // overlays LiveSetup → 1 « lecture du statut d'OBS » (obsstudio.getStatus, durée du
                // live) ; widget tiers → 0, une page distante n'a rien à lire d'OBS.
                // VERIFY(OBS) : clé et échelle (ControlLevel d'obs-browser, OBS 29+).
                match ctx.overlay_urls.get(el) {
                    Some(url) => {
                        settings.insert("is_local_file".into(), json!(false));
                        settings.insert("url".into(), json!(url));
                        settings.insert("webpage_control_level".into(), json!(0));
                    }
                    None => {
                        settings.insert("is_local_file".into(), json!(true));
                        settings.insert("local_file".into(), json!(crate::util::to_obs_path(file)));
                        settings.insert("webpage_control_level".into(), json!(1));
                    }
                }
                settings.insert("width".into(), json!(w as i64));
                settings.insert("height".into(), json!(h as i64));
                settings.insert("fps_custom".into(), json!(true));
                // 60 i/s pour des animations fluides ; une page immobile n'est pas redessinée.
                // Jamais plus que la cadence du stream : les images en trop seraient jetées.
                settings.insert("fps".into(), json!(60.min(preset.video.fps.max(30))));
                // CSS par défaut d'obs-browser (fond transparent) conservé : garantit l'alpha même si
                // une page oubliait de rendre son fond transparent. Rendu à l'échelle 1 (DPR 1) à la
                // taille exacte de l'emplacement : aucun rééchantillonnage, texte net.
                settings.insert("css".into(), json!(OBS_BROWSER_CSS));
                // Arrête le navigateur CEF quand la source n'est pas visible : ~0 CPU hors scène.
                // Chat, alertes et objectif sont sur plusieurs scènes : ils restent connectés (pas de
                // redémarrage au changement de scène, l'historique du chat est conservé).
                let persistent = matches!(el, "chat" | "alerts" | crate::overlay::GOAL);
                settings.insert("shutdown".into(), json!(!persistent));
                settings.insert("restart_when_active".into(), json!(!persistent));
                // Son des alertes : sortie audio Windows (capturée par « Audio Bureau »), comme
                // les widgets d'alertes habituels.
                settings.insert("reroute_audio".into(), json!(false));
            }
            "webcam" => {
                if let Some(id) = &ctx.devices.webcam {
                    settings.entry("video_device_id").or_insert(json!(id)); // ✅
                }
            }
            "display_capture" => {
                if let Some(id) = &ctx.devices.monitor {
                    settings.entry("monitor_id").or_insert(json!(id)); // ✅
                }
                settings.entry("method").or_insert(json!(ids::MONITOR_METHOD_WGC)); // ✅
                settings.entry("capture_cursor").or_insert(json!(true)); // ✅
            }
            _ => {}
        }
        let id = uuid();
        uuids.insert(s.name.clone(), id.clone());
        let filters = filter_objs(ctx, &s.filters)?;
        sources.push(source_obj(ctx, &s.name, &id, (&sid, &svid), settings, filters, None));
    }

    // 2) Audio : globaux (DesktopAudioDevice*/AuxAudioDevice*) + sources audio de scène.
    let mut globals: Vec<(String, Value)> = Vec::new();
    let (mut n_mic, mut n_desk) = (0, 0);
    let mut scene_audio: Vec<&AudioInput> = Vec::new();
    for a in &preset.audio.inputs {
        let dev = ctx.devices.audio.get(&a.role).cloned().unwrap_or_else(|| "default".into());
        let id = uuid();
        let filters = filter_objs(ctx, &a.filters)?;
        let (kind, settings) = match a.kind.as_str() {
            "global_mic" | "device_input" => (ids::source_kind("mic_input").unwrap(), json!({ "device_id": dev })),
            "global_desktop" | "device_output" => (ids::source_kind("desktop_output").unwrap(), json!({ "device_id": dev })),
            "app_capture" => (
                ids::source_kind("app_audio").unwrap(),
                // Chaîne fenêtre OBS « titre:classe:exe » ; titre/classe vides + priorité EXE :
                // OBS retient n'importe quelle fenêtre de l'exécutable. VERIFY(OBS)
                json!({ "window": format!("::{}", a.app.as_deref().unwrap_or_default()), "priority": ids::WINDOW_PRIORITY_EXE }),
            ),
            k => return Err(Error::Preset(format!("audio kind {k}"))),
        };
        let Value::Object(settings) = settings else { unreachable!() };
        let obj = source_obj(ctx, &a.name, &id, (kind.id, kind.versioned_id), settings, filters, Some(a));
        match a.kind.as_str() {
            "global_mic" => {
                n_mic += 1;
                globals.push((format!("AuxAudioDevice{n_mic}"), obj));
            }
            "global_desktop" => {
                n_desk += 1;
                globals.push((format!("DesktopAudioDevice{n_desk}"), obj));
            }
            _ => {
                uuids.insert(a.name.clone(), id);
                sources.push(obj);
                scene_audio.push(a);
            }
        }
    }

    // 3) Scènes. Les UUID de scènes sont attribués d'abord (imbrication possible).
    for sc in &preset.scenes {
        uuids.insert(sc.name.clone(), uuid());
    }
    let mut groups: Vec<Value> = Vec::new();
    for sc in &preset.scenes {
        let mut items = Vec::new();
        let mut next_id = 1i64;
        let cam = framed_cam(preset, sc, canvas);
        for (i, it) in sc.items.iter().enumerate() {
            let su = uuids.get(&it.source).ok_or_else(|| Error::Preset(format!("source « {} » introuvable", it.source)))?.clone();
            match cam {
                Some((c, rect)) if c == i => {
                    let win = cam_window(ctx.theme, rect);
                    let mut name = format!("Caméra · {}", sc.name);
                    while uuids.contains_key(&name) {
                        name.push_str(" (cadre)");
                    }
                    let gid = uuid();
                    uuids.insert(name.clone(), gid.clone());
                    groups.push(cam_group(ctx, &name, &gid, it, &su, &win));
                    let mut g = item_obj(it, &gid, next_id, canvas);
                    g["name"] = json!(name);
                    g["pos"] = json!({ "x": rect.0 + win.x as f64, "y": rect.1 + win.y as f64 });
                    g["bounds_type"] = json!(ids::BOUNDS_NONE);
                    g["bounds_align"] = json!(ids::ALIGN_CENTER);
                    g["bounds_crop"] = json!(false);
                    g["bounds"] = json!({ "x": 0.0, "y": 0.0 });
                    items.push(g);
                }
                _ => items.push(item_obj(it, &su, next_id, canvas)),
            }
            next_id += 1;
        }
        // Les sources audio non globales ne sont actives que si elles sont dans la scène
        // courante : on les ajoute à chaque scène (même source, plusieurs éléments).
        for a in &scene_audio {
            let it = ItemSpec { source: a.name.clone(), fit: Some("canvas".into()), rect: None, scale: None, visible: true, locked: true };
            items.push(item_obj(&it, &uuids[&a.name], next_id, canvas));
            next_id += 1;
        }
        let settings = json!({ "id_counter": next_id - 1, "custom_size": false, "items": items });
        let Value::Object(settings) = settings else { unreachable!() };
        sources.push(source_obj(ctx, &sc.name, &uuids[&sc.name], ("scene", "scene"), settings, vec![], None));
    }

    let first = &preset.scenes[0].name;
    let mut root = json!({
        "name": ctx.name,
        "current_scene": first,
        "current_program_scene": first,
        "scene_order": preset.scenes.iter().map(|s| json!({ "name": s.name })).collect::<Vec<_>>(),
        "sources": sources,
        "groups": groups,
        "transition_duration": 300,
        "transitions": [],
        "saved_projectors": [],
        "preview_locked": false,
        "scaling_enabled": false,
        "modules": {}
    });
    if let Some((f, kind)) = ctx.transition.zip(crate::transition::kind_of(ctx.theme)) {
        root["transitions"] = json!([crate::transition::obs_entry(f, kind)]);
        root["current_transition"] = json!(kind.name);
    }
    for (k, v) in globals {
        root[k] = v;
    }
    Ok(root)
}

/// UUID du canvas principal d'OBS (constaté identique sur toutes les collections OBS 31+ :
/// octets ASCII « libobs » suivis de zéros, VERIFY(OBS) sur d'autres versions).
pub const MAIN_CANVAS_UUID: &str = "6c69626f-6273-4c00-9d88-c5136d61696e";

/// Scène « réservoir » des overlays 9:16 publiés pour le dock Aitum Vertical (voir `dual.rs`).
const DOCK_SCENE: &str = crate::dual::DOCK_SCENE;

/// Recopie, depuis la collection qu'on va remplacer, ce qu'un plugin de canvas (Aitum Vertical)
/// y a enregistré : clé `canvases`, scènes d'un autre canvas que le principal, scène réservoir
/// des overlays 9:16, et les sources qu'elles référencent. Sans cela, relancer la configuration
/// effacerait la scène verticale que l'utilisateur a montée dans le dock.
///
/// Tout est recopié **tel qu'OBS l'a écrit** (format non documenté, jamais généré par LiveSetup).
/// Une source recopiée dont le nom existe déjà dans la nouvelle collection n'est pas dupliquée :
/// la référence de la scène recopiée est redirigée vers l'UUID de la nouvelle source.
/// Renvoie le nombre de scènes recopiées.
pub fn carry_foreign_canvases(old: &Value, new: &mut Value) -> usize {
    let Some(old_sources) = old["sources"].as_array() else { return 0 };
    vertical::adopt_canvas(old, new);
    let canvas = vertical::canvas_uuid(new).map(str::to_string);
    // Nos scènes 9:16 sont dans la nouvelle collection : le réservoir d'overlays et la scène vide que
    // le plugin crée au premier lancement ne servent plus.
    let useless = |s: &Value| {
        let items = s["settings"]["items"].as_array().map(Vec::as_slice).unwrap_or_default();
        let only_ours = items.iter().all(|i| i["name"].as_str().is_some_and(|n| n.starts_with(vertical::PREFIX)));
        canvas.is_some() && if s["name"] == DOCK_SCENE { only_ours } else { items.is_empty() }
    };
    let foreign = |s: &Value| {
        s["id"] == "scene"
            && !vertical::is_ours(s)
            && !useless(s)
            && (s["canvas_uuid"].as_str().is_some_and(|c| c != MAIN_CANVAS_UUID) || s["name"] == DOCK_SCENE)
    };
    let scenes: Vec<Value> = old_sources.iter().filter(|s| foreign(s)).cloned().collect();
    if scenes.is_empty() {
        return 0;
    }
    // Les groupes (dont « Caméra · … ») sont rangés à part, dans `groups`.
    let all = |v: &Value| -> Vec<Value> { ["sources", "groups"].iter().filter_map(|k| v[*k].as_array()).flatten().cloned().collect() };
    let new_by_name: BTreeMap<String, String> = all(new).iter().filter_map(|s| Some((s["name"].as_str()?.to_string(), s["uuid"].as_str()?.to_string()))).collect();
    let old_all = all(old);
    let old_by_uuid: BTreeMap<&str, &Value> = old_all.iter().filter_map(|s| Some((s["uuid"].as_str()?, s))).collect();
    let mut carried: Vec<Value> = Vec::new();
    let mut carried_uuids = std::collections::BTreeSet::new();
    let mut out_scenes = Vec::new();
    for mut sc in scenes {
        let name = sc["name"].as_str().unwrap_or_default().to_string();
        if new_by_name.contains_key(&name) {
            continue; // une scène générée porte ce nom : la nouvelle gagne
        }
        carry_items(&mut sc, &new_by_name, &old_by_uuid, &mut carried_uuids, &mut carried);
        if canvas.is_some() && sc["canvas_uuid"].as_str() == canvas.as_deref() {
            sc["settings"]["canvas_active"] = json!(false); // la nôtre s'affiche à l'ouverture
        }
        out_scenes.push(sc);
    }
    if out_scenes.is_empty() {
        return 0;
    }
    let n = out_scenes.len();
    if let Some(order) = new["scene_order"].as_array_mut() {
        for sc in out_scenes.iter().filter(|s| s["name"] == DOCK_SCENE) {
            order.push(json!({ "name": sc["name"] }));
        }
    }
    let (groups, sources): (Vec<Value>, Vec<Value>) = carried.into_iter().partition(|s| s["id"] == "group");
    if let Some(arr) = new["sources"].as_array_mut() {
        arr.extend(sources);
        arr.extend(out_scenes);
    }
    if let Some(arr) = new["groups"].as_array_mut() {
        arr.extend(groups);
    }
    if let Some(c) = old["canvases"].as_array() {
        let mut all = c.clone();
        let known = |u: &Value| c.iter().any(|o| o["info"]["uuid"] == u["info"]["uuid"]);
        all.extend(new["canvases"].as_array().into_iter().flatten().filter(|n| !known(n)).cloned());
        new["canvases"] = json!(all);
    }
    n
}

/// Éléments d'une scène (ou d'un groupe) recopiée : référence redirigée vers la nouvelle source du
/// même nom, sinon l'ancienne source est recopiée telle quelle (contenu des groupes compris).
fn carry_items(sc: &mut Value, new_by_name: &BTreeMap<String, String>, old: &BTreeMap<&str, &Value>, seen: &mut std::collections::BTreeSet<String>, carried: &mut Vec<Value>) {
    let Some(items) = sc["settings"]["items"].as_array_mut() else { return };
    for it in items.iter_mut() {
        let su = it["source_uuid"].as_str().unwrap_or_default().to_string();
        if let Some(nu) = it["name"].as_str().and_then(|n| new_by_name.get(n)) {
            it["source_uuid"] = json!(nu);
        } else if let Some(src) = old.get(su.as_str()) {
            if src["id"] != "scene" && seen.insert(su) {
                let mut src = (*src).clone();
                if src["id"] == "group" {
                    carry_items(&mut src, new_by_name, old, seen, carried);
                }
                carried.push(src);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preset;

    /// Relance avec nos scènes 9:16 : refaites, jamais doublées ; la scène montée à la main reste, la
    /// scène vide du plugin et le réservoir disparaissent. Retour à Twitch seul : les nôtres partent.
    #[test]
    fn our_vertical_scenes_are_replaced_and_the_users_are_kept() {
        let with_vertical = || {
            let mut m = build_fps();
            assert!(vertical::merge(&mut m, &build_fps(), (1080, 1920)) >= 4);
            m
        };
        let mut old = with_vertical();
        let canvas = vertical::canvas_uuid(&old).unwrap().to_string();
        let extra = |n: &str, items: Value, c: &str| json!({ "name": n, "uuid": n, "id": "scene", "canvas_uuid": c, "settings": { "canvas_active": true, "items": items } });
        let ours = json!([{ "name": "9:16 · Alertes", "source_uuid": "x" }]);
        old["sources"].as_array_mut().unwrap().extend([extra("Vertical Scene", json!([]), &canvas), extra("Ma scène", ours.clone(), &canvas), extra(DOCK_SCENE, ours, MAIN_CANVAS_UUID)]);
        let mut new = with_vertical();
        assert_eq!(carry_foreign_canvases(&old, &mut new), 1);
        let src = new["sources"].as_array().unwrap();
        let count = |n: &str| src.iter().filter(|s| s["name"] == n).count();
        assert_eq!((count("9:16 · Jeu"), count("Ma scène"), count("Vertical Scene"), count(DOCK_SCENE)), (1, 1, 0, 0));
        assert_eq!((vertical::canvas_uuid(&new), new["canvases"].as_array().unwrap().len()), (Some(canvas.as_str()), 1));
        assert_eq!(src.iter().filter(|s| s["settings"]["canvas_active"] == true).count(), 1);
        assert!(src.iter().filter(|s| vertical::is_ours(s)).all(|s| s["canvas_uuid"] == canvas.as_str()));
        let mut twitch_only = build_fps();
        assert_eq!(carry_foreign_canvases(&old, &mut twitch_only), 3, "la scène de l'utilisateur, sa scène vide et le réservoir restent");
        assert!(!twitch_only["sources"].as_array().unwrap().iter().any(vertical::is_ours));
    }

    #[test]
    fn foreign_canvas_scenes_survive_reinjection() {
        let mut new = build_fps();
        let old = json!({
            "canvases": [{ "info": { "name": "Aitum Vertical", "uuid": "98b4", "private": false, "flags": 14 } }],
            "scene_order": [{ "name": "Jeu" }, { "name": DOCK_SCENE }],
            "sources": [
                { "name": "Jeu", "uuid": "old-jeu", "id": "scene", "canvas_uuid": MAIN_CANVAS_UUID, "settings": { "items": [] } },
                { "name": "9:16 · Fond vertical", "uuid": "u-fond", "id": "browser_source", "settings": { "local_file": "C:/x.html" } },
                { "name": "9:16 · Alertes", "uuid": "u-al", "id": "browser_source", "settings": {} },
                { "name": DOCK_SCENE, "uuid": "u-res", "id": "scene", "canvas_uuid": MAIN_CANVAS_UUID, "settings": { "items": [
                    { "name": "9:16 · Fond vertical", "source_uuid": "u-fond" }, { "name": "9:16 · Alertes", "source_uuid": "u-al" } ] } },
                { "name": "Vertical Scene", "uuid": "u-vs", "id": "scene", "canvas_uuid": "98b4", "settings": { "items": [
                    { "name": "9:16 · Fond vertical", "source_uuid": "u-fond" }, { "name": "Webcam", "source_uuid": "old-cam" } ] } }
            ]
        });
        assert_eq!(carry_foreign_canvases(&old, &mut new), 2);
        let sources = new["sources"].as_array().unwrap();
        assert_eq!(new["canvases"][0]["info"]["name"], "Aitum Vertical");
        let vs = sources.iter().find(|s| s["name"] == "Vertical Scene").unwrap();
        assert_eq!(vs["canvas_uuid"], "98b4");
        // « Webcam » existe dans la nouvelle collection : référence redirigée, pas de doublon.
        let cam_uuid = sources.iter().find(|s| s["name"] == "Webcam" && s["id"] != "scene").unwrap()["uuid"].clone();
        assert_eq!(vs["settings"]["items"][1]["source_uuid"], cam_uuid);
        assert_eq!(sources.iter().filter(|s| s["name"] == "Webcam").count(), 1);
        // Sources 9:16 recopiées une seule fois, scène réservoir remise dans l'ordre des scènes.
        assert_eq!(sources.iter().filter(|s| s["name"] == "9:16 · Fond vertical").count(), 1);
        assert_eq!(sources.iter().filter(|s| s["name"] == "9:16 · Alertes").count(), 1);
        assert!(new["scene_order"].as_array().unwrap().iter().any(|o| o["name"] == DOCK_SCENE));
        assert!(!new["scene_order"].as_array().unwrap().iter().any(|o| o["name"] == "Vertical Scene"));
        // La scène générée « Jeu » n'est pas remplacée par l'ancienne.
        assert_eq!(sources.iter().filter(|s| s["name"] == "Jeu").count(), 1);
        // Collection sans plugin : rien ne change.
        let mut plain = build_fps();
        let before = plain.clone();
        assert_eq!(carry_foreign_canvases(&json!({ "sources": [] }), &mut plain), 0);
        assert_eq!(plain, before);
    }

    fn build_fps() -> Value {
        let p = preset::find("fps-competitif", None).unwrap();
        let files: BTreeMap<String, PathBuf> = crate::overlay::ELEMENTS
            .iter()
            .map(|e| (e.to_string(), PathBuf::from(format!(r"C:\LS\overlays\fps\{e}.html"))))
            .collect();
        let mut devices = ResolvedDevices::default();
        devices.audio.insert("mic".into(), "{0.0.1.00000000}.{mic}".into());
        let ctx = CollectionCtx { name: "LiveSetup - FPS".into(), canvas: (1920, 1080), obs_version: 553_648_131, overlay_files: &files, overlay_urls: &Default::default(), devices: &devices, vod_safe: false, theme: "black-white", mask_dir: Path::new(r"C:\LS\overlays\fps"), transition: None };
        build(&p, &ctx).unwrap()
    }

    /// Zéro débordement : dans chaque scène à cadre webcam, chaque look, chaque format, la caméra est
    /// dans un groupe de la taille exacte de la fenêtre, découpé par un masque écrit sur le disque.
    #[test]
    fn framed_camera_is_cropped_and_masked_in_every_scene() {
        use crate::layout::{adapt, Format};
        let files: BTreeMap<String, PathBuf> = crate::overlay::ELEMENTS.iter().map(|e| (e.to_string(), PathBuf::from(format!(r"C:\LS\{e}.html")))).collect();
        for base in preset::load_all(None).0 {
            for (f, canvas) in [(Format::Horizontal, (1920, 1080)), (Format::Horizontal, (2560, 1440)), (Format::Vertical, (1080, 1920))] {
                for th in crate::overlay::THEMES {
                    let p = adapt(&base, f, th.id);
                    let ctx = CollectionCtx { name: "T".into(), canvas, obs_version: 1, overlay_files: &files, overlay_urls: &Default::default(), devices: &ResolvedDevices::default(), vod_safe: false, theme: th.id, mask_dir: Path::new(r"C:\LS"), transition: None };
                    let c = build(&p, &ctx).unwrap();
                    let masks: Vec<String> = cam_masks(&p, canvas, th.id).into_iter().map(|(n, _)| n).collect();
                    let sources = c["sources"].as_array().unwrap();
                    let groups = c["groups"].as_array().unwrap();
                    let mut n = 0;
                    for sc in sources.iter().filter(|s| s["id"] == "scene") {
                        let items = sc["settings"]["items"].as_array().unwrap();
                        let is_frame = |i: &&Value| i["name"].as_str().is_some_and(|s| s.starts_with("Cadre"));
                        let Some(frame) = items.iter().find(is_frame) else { continue };
                        n += 1;
                        let g = items.iter().find(|i| i["name"].as_str().unwrap().starts_with("Caméra · ")).expect("caméra dans un groupe");
                        assert!(!items.iter().any(|i| i["name"] == "Webcam"), "la webcam nue n'est jamais sous le cadre");
                        let gs = groups.iter().find(|x| x["uuid"] == g["source_uuid"]).expect("groupe présent");
                        let (gw, gh) = (gs["settings"]["cx"].as_f64().unwrap(), gs["settings"]["cy"].as_f64().unwrap());
                        let crop = &gs["filters"][0];
                        assert_eq!((crop["id"].as_str(), crop["settings"]["relative"].as_bool()), (Some("crop_filter"), Some(true)));
                        for side in ["left", "top", "right", "bottom"] {
                            assert_eq!(crop["settings"][side].as_f64(), Some(CAM_BLEED));
                        }
                        let (cx, cy) = (gw - 2.0 * CAM_BLEED, gh - 2.0 * CAM_BLEED);
                        let inner = &gs["settings"]["items"][0];
                        assert_eq!((inner["bounds"]["x"].as_f64(), inner["bounds"]["y"].as_f64()), (Some(gw), Some(gh)));
                        assert_eq!((inner["pos"]["x"].as_f64(), inner["pos"]["y"].as_f64()), (Some(0.0), Some(0.0)));
                        assert_eq!(gs["settings"]["custom_size"], true);
                        assert_eq!((inner["bounds_type"].as_i64(), inner["bounds_crop"].as_bool()), (Some(ids::BOUNDS_SCALE_OUTER), Some(true)));
                        let at = |v: &Value, k: &str, a: &str| v[k][a].as_f64().unwrap();
                        assert!(at(g, "pos", "x") >= at(frame, "pos", "x") && at(g, "pos", "y") >= at(frame, "pos", "y"));
                        assert!(at(g, "pos", "x") + cx <= at(frame, "pos", "x") + at(frame, "bounds", "x"));
                        assert!(at(g, "pos", "y") + cy <= at(frame, "pos", "y") + at(frame, "bounds", "y"));
                        assert_eq!(gs["filters"][1]["versioned_id"], "mask_filter_v2");
                        let path = gs["filters"][1]["settings"]["image_path"].as_str().unwrap();
                        assert!(masks.iter().any(|m| path == format!("C:/LS/{m}")), "masque {path} écrit");
                    }
                    assert_eq!(groups.len(), n);
                    assert!(n >= 1, "{} : une scène caméra + écran au moins", p.meta.id);
                }
            }
        }
    }

    #[test]
    fn screen_capture_uses_wgc_and_no_game_capture_remains() {
        for p in preset::load_all(None).0 {
            assert!(p.sources.iter().all(|s| s.kind != "game_capture"), "{}", p.meta.id);
            assert_eq!(p.sources.iter().filter(|s| s.kind == "display_capture").count(), 1, "{}", p.meta.id);
        }
        let c = build_fps();
        let s = c["sources"].as_array().unwrap().iter().find(|s| s["id"] == "monitor_capture").unwrap();
        assert_eq!(s["settings"]["method"], 2);
        assert_eq!(s["settings"]["capture_cursor"], true);
    }

    #[test]
    fn groups_used_by_the_vertical_dock_follow() {
        let mut new = build_fps();
        let gid = new["groups"][0]["uuid"].clone();
        let old = json!({
            "sources": [
                { "name": "Logo", "uuid": "u-logo", "id": "image_source" },
                { "name": "Vertical Scene", "uuid": "u-vs", "id": "scene", "canvas_uuid": "98b4", "settings": { "items": [
                    { "name": "Caméra · Jeu", "source_uuid": "ancien" }, { "name": "Mon groupe", "source_uuid": "u-g" } ] } }
            ],
            "groups": [{ "name": "Mon groupe", "uuid": "u-g", "id": "group", "settings": { "items": [{ "name": "Logo", "source_uuid": "u-logo" }] } }]
        });
        assert_eq!(carry_foreign_canvases(&old, &mut new), 1);
        let vs = new["sources"].as_array().unwrap().iter().find(|s| s["name"] == "Vertical Scene").unwrap();
        assert_eq!(vs["settings"]["items"][0]["source_uuid"], gid);
        assert!(new["groups"].as_array().unwrap().iter().any(|g| g["uuid"] == "u-g"));
        assert!(new["sources"].as_array().unwrap().iter().any(|g| g["uuid"] == "u-logo"));
    }

    #[test]
    fn vod_safe_takes_music_out_of_track_2_only() {
        let p = preset::find("lets-play", None).unwrap();
        let files: BTreeMap<String, PathBuf> = crate::overlay::ELEMENTS
            .iter()
            .map(|e| (e.to_string(), PathBuf::from(format!(r"C:\LS\overlays\lp\{e}.html"))))
            .collect();
        let devices = ResolvedDevices::default();
        let mixers = |vod_safe: bool| -> BTreeMap<String, u64> {
            let ctx = CollectionCtx { name: "T".into(), canvas: (1920, 1080), obs_version: 553_648_131, overlay_files: &files, overlay_urls: &Default::default(), devices: &devices, vod_safe, theme: "relax-deluxe", mask_dir: Path::new("C:/LS"), transition: None };
            let v = build(&p, &ctx).unwrap();
            let mut m: BTreeMap<String, u64> = v["sources"].as_array().unwrap().iter().map(|s| (s["name"].as_str().unwrap().to_string(), s["mixers"].as_u64().unwrap())).collect();
            for (k, g) in v.as_object().unwrap() {
                if k.starts_with("AuxAudioDevice") || k.starts_with("DesktopAudioDevice") {
                    m.insert(g["name"].as_str().unwrap().to_string(), g["mixers"].as_u64().unwrap());
                }
            }
            m
        };
        let off = mixers(false);
        assert_eq!(off["Musique"], 255);
        let on = mixers(true);
        assert_eq!(on["Musique"], 253, "piste 1 (live) gardée, piste 2 (VOD) retirée");
        assert_eq!(on["Micro"], 255);
        assert_eq!(on["Audio Bureau"], 255);
    }

    #[test]
    fn every_item_points_to_an_existing_source() {
        let c = build_fps();
        let sources = c["sources"].as_array().unwrap();
        let by_uuid: BTreeMap<&str, &str> = sources.iter().chain(c["groups"].as_array().unwrap()).map(|s| (s["uuid"].as_str().unwrap(), s["name"].as_str().unwrap())).collect();
        let mut n_items = 0;
        for s in sources.iter().filter(|s| s["id"] == "scene") {
            for it in s["settings"]["items"].as_array().unwrap() {
                let name = by_uuid.get(it["source_uuid"].as_str().unwrap()).expect("uuid orphelin");
                assert_eq!(*name, it["name"].as_str().unwrap());
                n_items += 1;
            }
        }
        assert!(n_items > 5);
        // Toutes les scènes de scene_order existent.
        for o in c["scene_order"].as_array().unwrap() {
            assert!(sources.iter().any(|s| s["id"] == "scene" && s["name"] == o["name"]));
        }
    }

    #[test]
    fn globals_and_devices_are_set() {
        let c = build_fps();
        assert_eq!(c["AuxAudioDevice1"]["id"], "wasapi_input_capture");
        assert_eq!(c["AuxAudioDevice1"]["settings"]["device_id"], "{0.0.1.00000000}.{mic}");
        assert_eq!(c["AuxAudioDevice1"]["filters"].as_array().unwrap().len(), 4);
        assert_eq!(c["DesktopAudioDevice1"]["settings"]["device_id"], "default", "rôle non mappé → repli default");
        let vol = c["DesktopAudioDevice1"]["volume"].as_f64().unwrap();
        assert!((vol - 0.630957).abs() < 1e-5, "-4 dB ≈ 0.631, obtenu {vol}");
    }

    #[test]
    fn browser_sources_are_local_files() {
        let c = build_fps();
        let b = c["sources"].as_array().unwrap().iter().find(|s| s["name"] == "Écran Starting Soon").unwrap();
        assert_eq!(b["id"], "browser_source");
        assert_eq!(b["settings"]["is_local_file"], true);
        assert_eq!(b["settings"]["local_file"], "C:/LS/overlays/fps/starting_soon.html");
        assert_eq!(b["settings"]["width"], 1920);
        let frame = c["sources"].as_array().unwrap().iter().find(|s| s["name"] == "Cadre Webcam").unwrap();
        assert_eq!(frame["settings"]["width"], 355); // 0.185 × 1920
        // Animations fluides partout.
        assert_eq!(b["settings"]["fps"], 60);
        assert_eq!(b["settings"]["restart_when_active"], true);
        assert_eq!(frame["settings"]["fps"], 60);
        // Alpha garanti et permissions minimales.
        assert_eq!(b["settings"]["css"], OBS_BROWSER_CSS);
        assert_eq!(b["settings"]["webpage_control_level"], 1);
        for s in c["sources"].as_array().unwrap().iter().filter(|s| s["id"] == "browser_source") {
            assert_eq!(s["settings"]["reroute_audio"], false);
            assert!(s["settings"]["width"].as_i64().unwrap() > 0 && s["settings"]["height"].as_i64().unwrap() > 0);
        }
    }

    #[test]
    fn third_party_widget_gets_no_obs_access() {
        let p = crate::layout::adapt(&preset::find("fps-competitif", None).unwrap(), crate::layout::Format::Horizontal, "black-white");
        let files: BTreeMap<String, PathBuf> = crate::overlay::ELEMENTS.iter().map(|e| (e.to_string(), PathBuf::from(format!(r"C:\LS\{e}.html")))).collect();
        let urls: BTreeMap<String, String> = [("alerts".to_string(), "https://exemple.invalid/widget".to_string())].into();
        let ctx = CollectionCtx { name: "T".into(), canvas: (1920, 1080), obs_version: 553_648_131, overlay_files: &files, overlay_urls: &urls, devices: &ResolvedDevices::default(), vod_safe: false, theme: "black-white", mask_dir: Path::new("C:/LS"), transition: None };
        let c = build(&p, &ctx).unwrap();
        let al = c["sources"].as_array().unwrap().iter().find(|s| s["id"] == "browser_source" && s["settings"]["is_local_file"] == false).unwrap();
        assert_eq!(al["settings"]["webpage_control_level"], 0);
    }

    #[test]
    fn no_secret_ever_lands_in_collection() {
        let s = build_fps().to_string().to_lowercase();
        for bad in ["stream_key", "\"key\"", "password", "token"] {
            assert!(!s.contains(bad), "{bad}");
        }
    }

    #[test]
    fn animated_transition_becomes_the_current_one() {
        let p = preset::find("lets-play", None).unwrap();
        let files: BTreeMap<String, PathBuf> = crate::overlay::ELEMENTS.iter().map(|e| (e.to_string(), PathBuf::from(format!(r"C:\LS\{e}.html")))).collect();
        let file = Path::new(r"C:\LS\transition.webm");
        let make = |transition| {
            let ctx = CollectionCtx { name: "T".into(), canvas: (1920, 1080), obs_version: 553_648_131, overlay_files: &files, overlay_urls: &Default::default(), devices: &ResolvedDevices::default(), vod_safe: false, theme: "relax-deluxe", mask_dir: Path::new("C:/LS"), transition };
            build(&p, &ctx).unwrap()
        };
        let v = make(Some(file));
        assert_eq!(v["current_transition"], v["transitions"][0]["name"]);
        assert_eq!(v["transitions"][0]["id"], "obs_stinger_transition");
        let s = &v["transitions"][0]["settings"];
        assert_eq!((s["path"].as_str(), s["transition_point"].as_u64(), s["tp_type"].as_u64()), (Some("C:/LS/transition.webm"), Some(620), Some(0)));
        let v = make(None);
        assert!(v.get("current_transition").is_none() && v["transitions"].as_array().unwrap().is_empty(), "sans fichier : fondu d'OBS");
    }
}
