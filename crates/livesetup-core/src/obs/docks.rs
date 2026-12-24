//! Fenêtre « Chat Twitch » d'OBS : un dock de navigateur personnalisé (OBS → Docks → Docks de
//! navigateur personnalisés), pour lire et écrire dans son chat sans quitter OBS.
//!
//! ✅ OBS 33.0.3 : `user.ini [BasicWindow] ExtraBrowserDocks` = tableau JSON `{title, url, uuid}`.
//! Un dock ajouté là, OBS fermé, s'ouvre tout seul à droite au lancement suivant, même avec un
//! `DockState` existant ; OBS réécrit la liste telle quelle en fermant.
//!
//! Mais Qt donne à un dock inconnu sa taille minimale, 80 px : une bande illisible à droite, ou écrasée
//! par le dock vertical d'Aitum. À la première pose seulement, [`make_room`] lui réserve donc sa place
//! dans `DockState` (une colonne, ou une part de celle qui existe) ; un format qui n'est pas exactement celui attendu est laissé tel quel.
//!
//! Sans `DockState` (OBS jamais refermé), OBS remet ses fenêtres par défaut et masque la nôtre pour de
//! bon : elle n'est alors pas posée, et le sera à l'injection suivante.
//!
//! Rien d'autre ne change dans `user.ini` (contrôlé avant écriture), OBS fermé ; `global.ini` n'est
//! jamais touché. Notre dock se reconnaît à son [`UUID`] : déplacé ou renommé dans OBS, il le reste.

use crate::error::{Error, Result};
use crate::ini::IniDoc;
use crate::paths::ObsPaths;
use crate::util;
use serde_json::{json, Value};

/// Identifiant fixe de notre dock (32 chiffres hexadécimaux, comme ceux d'OBS).
pub const UUID: &str = "6c69766573657475702d636861740001";
pub const TITLE: &str = "Chat Twitch";
const SECTION: &str = "BasicWindow";
const KEY: &str = "ExtraBrowserDocks";
const STATE: &str = "DockState";
/// Part donnée au chat dans une colonne de droite déjà occupée, en %.
const SHARE: i64 = 45;
/// Largeur d'une colonne créée pour lui : 30 % de l'aperçu, entre ces bornes (px).
const WIDTH: (i64, i64) = (280, 360);

/// Ce que l'injection fait du dock.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ChatDock {
    /// Rien à faire (TikTok seul, pas de chaîne Twitch, collection compagnon).
    #[default]
    Keep,
    /// Présent, sur cette chaîne (déjà validée par [`crate::overlay::Branding::twitch_channel`]).
    Show(String),
    /// Retiré (option coupée).
    Remove,
}

fn url(channel: &str) -> String {
    format!("https://www.twitch.tv/popout/{channel}/chat?popout=")
}

fn ours(d: &Value) -> bool {
    d["uuid"].as_str().is_some_and(|u| u.replace(['-', '{', '}'], "").eq_ignore_ascii_case(UUID))
}

/// Dock du même chat ajouté par l'utilisateur lui-même : pas de doublon.
fn same_chat(d: &Value, channel: &str) -> bool {
    d["url"].as_str().is_some_and(|u| u.to_ascii_lowercase().contains(&format!("twitch.tv/popout/{channel}/chat")))
}

/// Lecteur strict de `QMainWindow::saveState` (Qt 6, version 0) : entiers gros-boutistes, une liste de
/// docks par bord de la fenêtre. ✅ OBS 33.0.3. Tout octet inattendu arrête la lecture (`None`).
struct Reader<'a> {
    b: &'a [u8],
    p: usize,
}

/// Élément de premier niveau d'un bord.
struct Slot {
    /// Position de ses 4 entiers (position, taille, minimum, maximum).
    geom: usize,
    size: i64,
    visible: bool,
}

struct Line {
    marker: u8,
    vertical: bool,
    count_at: usize,
    slots: Vec<Slot>,
}

impl Reader<'_> {
    fn u8(&mut self) -> Option<u8> {
        let v = *self.b.get(self.p)?;
        self.p += 1;
        Some(v)
    }
    fn i32(&mut self) -> Option<i32> {
        let v = i32::from_be_bytes(self.b.get(self.p..self.p + 4)?.try_into().ok()?);
        self.p += 4;
        Some(v)
    }
    fn skip(&mut self, ints: usize) -> Option<()> {
        (0..ints).try_for_each(|_| self.i32().map(drop))
    }
    fn name(&mut self) -> Option<String> {
        let n = usize::try_from(self.i32()?).ok().filter(|n| n % 2 == 0)?;
        let raw = self.b.get(self.p..self.p.checked_add(n)?)?;
        self.p += n;
        String::from_utf16(&raw.as_chunks::<2>().0.iter().map(|c| u16::from_be_bytes(*c)).collect::<Vec<_>>()).ok()
    }
    /// Suite (0xfc) ou onglets (0xfa) ; les noms rencontrés vont dans `names`.
    fn line(&mut self, names: &mut Vec<String>, depth: u8) -> Option<Line> {
        let marker = self.u8()?;
        match marker {
            0xfa => self.skip(1)?,
            0xfc => {}
            _ => return None,
        }
        let vertical = match self.u8()? {
            1 => false,
            2 => true,
            _ => return None,
        };
        let count_at = self.p;
        let count = self.i32().filter(|n| (0..=256).contains(n) && depth < 16)?;
        let mut slots = Vec::new();
        for _ in 0..count {
            let kind = self.u8()?;
            let shown = match kind {
                0xfb => {
                    names.push(self.name()?);
                    Some(self.u8()? & 3 == 1) // visible et ancré
                }
                0xfc => None,
                _ => return None,
            };
            let geom = self.p;
            self.skip(1)?;
            let size = self.i32()? as i64;
            self.skip(2)?;
            let visible = match shown {
                Some(v) => v,
                None => self.line(names, depth + 1)?.slots.iter().any(|s| s.visible),
            };
            slots.push(Slot { geom, size, visible });
        }
        Some(Line { marker, vertical, count_at, slots })
    }
}

/// `DockState` avec une place à droite pour le dock `object`. `None` : dock déjà placé, place
/// insuffisante ou format inattendu.
fn make_room(state: &str, object: &str) -> Option<String> {
    use base64::{engine::general_purpose::STANDARD, Engine};
    const RIGHT: i32 = 1;
    let b = STANDARD.decode(state.trim()).ok()?;
    let mut r = Reader { b: &b, p: 0 };
    if (r.i32()?, r.i32()?, r.u8()?) != (0xff, 0, 0xfd) {
        return None;
    }
    let (mut names, mut right, mut height) = (Vec::new(), None, 0);
    let areas_at = r.p;
    let areas = r.i32().filter(|n| (0..=4).contains(n))?;
    for _ in 0..areas {
        let side = r.i32()?;
        let size_at = r.p;
        r.skip(1)?;
        height = height.max(r.i32()? as i64);
        let line = r.line(&mut names, 0)?;
        if side == RIGHT {
            right = Some((size_at, line));
        }
    }
    // Taille du centre et 4 coins, puis les barres d'outils (0xfc).
    let center_at = r.p;
    let center = r.i32()? as i64;
    height = height.max(r.i32()? as i64);
    r.skip(4)?;
    if r.u8()? != 0xfc || names.iter().any(|n| n == object) || !(300..=20_000).contains(&height) {
        return None;
    }

    let mut out = b.clone();
    let mut put = |at: usize, v: i64| out[at..at + 4].copy_from_slice(&(v as i32).to_be_bytes());
    let item = |size: i64| {
        let utf16: Vec<u8> = object.encode_utf16().flat_map(u16::to_be_bytes).collect();
        let mut i = vec![0xfb];
        i.extend((utf16.len() as i32).to_be_bytes());
        i.extend(utf16);
        i.push(1); // visible, ancré
        i.extend([0, size, 80, 0xff_ffff].iter().flat_map(|v| (*v as i32).to_be_bytes()));
        i
    };
    let shown: i64 = right.iter().flat_map(|(_, l)| &l.slots).filter(|s| s.visible).map(|s| s.size).sum();
    if shown > 0 {
        // Colonne occupée : une part, en haut.
        let (_, line) = right.filter(|(_, l)| l.marker == 0xfc && l.vertical && shown >= 300)?;
        put(line.count_at, line.slots.len() as i64 + 1);
        for s in line.slots.iter().filter(|s| s.visible) {
            put(s.geom + 4, s.size * (100 - SHARE) / 100);
        }
        let at = line.count_at + 4;
        out.splice(at..at, item(shown * SHARE / 100));
        return Some(STANDARD.encode(out));
    }
    // Rien à droite : une colonne, prise sur l'aperçu.
    let width = (center * 30 / 100).clamp(WIDTH.0, WIDTH.1);
    if !(WIDTH.0 * 2..=20_000).contains(&center) {
        return None;
    }
    put(center_at, center - width - 4);
    match right {
        Some((size_at, line)) => {
            if line.marker != 0xfc || !line.vertical {
                return None;
            }
            put(size_at, width);
            put(size_at + 4, height);
            put(line.count_at, line.slots.len() as i64 + 1);
            let at = line.count_at + 4;
            out.splice(at..at, item(height));
        }
        None => {
            put(areas_at, areas as i64 + 1);
            let mut area: Vec<u8> = [RIGHT, width as i32, height as i32].iter().flat_map(|v| v.to_be_bytes()).collect();
            area.extend([0xfc, 2, 0, 0, 0, 1]);
            area.extend(item(height));
            out.splice(center_at..center_at, area);
        }
    }
    Some(STANDARD.encode(out))
}

/// Nouveau contenu de `user.ini`, `None` si rien ne change.
fn edit(text: &str, want: &ChatDock) -> Result<Option<String>> {
    let mut doc = IniDoc::parse(text);
    let raw = doc.get(SECTION, KEY).unwrap_or_default();
    let mut list: Vec<Value> = if raw.trim().is_empty() {
        vec![]
    } else {
        serde_json::from_str(&raw).map_err(|_| Error::Other("liste des docks d'OBS illisible : laissée telle quelle".into()))?
    };
    let before = list.clone();
    match want {
        ChatDock::Keep => return Ok(None),
        ChatDock::Remove => list.retain(|d| !ours(d)),
        ChatDock::Show(c) => {
            if let Some(d) = list.iter_mut().find(|d| ours(d)) {
                // Titre et place : ceux de l'utilisateur. Seule la chaîne peut changer.
                if !same_chat(d, c) {
                    d["url"] = json!(url(c));
                }
            } else if !list.iter().any(|d| same_chat(d, c)) {
                if doc.get(SECTION, STATE).unwrap_or_default().trim().is_empty() {
                    return Err(Error::Other("elle s'ajoutera à la prochaine préparation, quand OBS aura été ouvert puis fermé une fois".into()));
                }
                list.push(json!({ "title": TITLE, "url": url(c), "uuid": UUID }));
                // Nom interne donné par OBS à ces docks.
                if let Some(s) = doc.get(SECTION, STATE).and_then(|s| make_room(&s, &format!("{TITLE}_extraBrowser"))) {
                    doc.set(SECTION, STATE, &s);
                }
            }
        }
    }
    if list == before {
        return Ok(None);
    }
    doc.set(SECTION, KEY, &serde_json::to_string(&list)?);
    let new = doc.to_string();
    // Contrôle : mêmes lignes hors des nôtres (et de l'en-tête de section, si elle n'existait pas).
    let keep = |s: &str| -> Vec<String> {
        s.lines().map(str::trim_end).filter(|l| !l.is_empty() && ![KEY, STATE].iter().any(|k| l.starts_with(&format!("{k}="))) && *l != format!("[{SECTION}]")).map(String::from).collect()
    };
    if keep(text) != keep(&new) {
        return Err(Error::Integrity("user.ini : réécriture non conforme, rien n'a été écrit".into()));
    }
    Ok(Some(new))
}

/// Pose, met à jour ou retire le dock. **OBS doit être fermé** (il réécrit `user.ini` en fermant) :
/// à vérifier par l'appelant. Retourne `true` si le fichier a changé.
pub fn apply(obs: &ObsPaths, want: &ChatDock) -> Result<bool> {
    if *want == ChatDock::Keep || !obs.user_ini.is_file() {
        return Ok(false); // OBS < 31 : ces docks sont dans global.ini, que LiveSetup n'écrit jamais
    }
    let text = std::fs::read_to_string(&obs.user_ini).map_err(|e| Error::Other(format!("user.ini : {e}")))?;
    match edit(&text, want)? {
        Some(new) => util::write_atomic(&obs.user_ini, new.as_bytes()).map(|_| true),
        None => Ok(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INI: &str = "\u{feff}[General]\r\nFirstRun=true\r\n\r\n[BasicWindow]\r\nDockState=AAAA/wAAAAD9\r\nExtraBrowserDocks=[]\r\nDocksLocked=false\r\n\r\n[Basic]\r\nProfile=C:\\\\x\r\n";
    fn show(c: &str) -> ChatDock {
        ChatDock::Show(c.into())
    }
    fn docks(ini: &str) -> Vec<Value> {
        serde_json::from_str(&IniDoc::parse(ini).get(SECTION, KEY).unwrap()).unwrap()
    }

    #[test]
    fn adds_one_dock_and_touches_one_line() {
        let new = edit(INI, &show("lunaa")).unwrap().unwrap();
        let d = docks(&new);
        assert_eq!((d.len(), d[0]["title"].as_str(), d[0]["url"].as_str()), (1, Some(TITLE), Some("https://www.twitch.tv/popout/lunaa/chat?popout=")));
        let diff: Vec<_> = INI.split("\r\n").zip(new.split("\r\n")).filter(|(a, b)| a != b).collect();
        assert_eq!(diff.len(), 1, "une seule ligne modifiée : {diff:?}");
        assert_eq!(INI.split("\r\n").count(), new.split("\r\n").count());
        assert_eq!(edit(&new, &show("lunaa")).unwrap(), None, "déjà en place : aucune écriture");
        assert_eq!(edit(&new, &ChatDock::Remove).unwrap().unwrap(), INI, "retiré : fichier d'origine");
        assert_eq!(edit(INI, &ChatDock::Remove).unwrap(), None);
    }

    #[test]
    fn follows_the_channel_and_respects_the_user() {
        // Renommé dans OBS, à côté d'un autre dock : titre, ordre et voisin conservés.
        let list = json!([{ "title": "Musique \"\\ n", "url": "https://exemple.fr/?a=1", "uuid": "ab" }, { "title": "Mon chat", "url": url("lunaa"), "uuid": UUID }]);
        let mut doc = IniDoc::parse(INI);
        doc.set(SECTION, KEY, &list.to_string());
        let new = docks(&edit(&doc.to_string(), &show("marco")).unwrap().unwrap());
        assert_eq!((&new[0], &new[1]["title"], &new[1]["url"]), (&list[0], &json!("Mon chat"), &json!(url("marco"))));
        // Même chat déjà ajouté à la main : pas de doublon, et jamais retiré.
        let mut doc = IniDoc::parse(INI);
        doc.set(SECTION, KEY, &json!([{ "title": "Chat", "url": "https://www.twitch.tv/popout/Lunaa/chat", "uuid": "cd" }]).to_string());
        assert_eq!(edit(&doc.to_string(), &show("lunaa")).unwrap(), None);
        assert_eq!(edit(&doc.to_string(), &ChatDock::Remove).unwrap(), None);
    }

    /// Disposition enregistrée par OBS 33.0.3 avec le dock vertical d'Aitum à droite.
    const AITUM: &str = "AAAA/wAAAAD9AAAAAwAAAAAAAACYAAADtPwCAAAABPsAAAAUAHMAYwBlAG4AZQBzAEQAbwBjAGsBAAAAGwAAASUAAACHAP////sAAAAwAFYAZQByAHQAaQBjAGEAbABDAGEAbgB2AGEAcwBEAG8AYwBrAFMAYwBlAG4AZQBzAQAAAUQAAACcAAAARwD////7AAAAFgBzAG8AdQByAGMAZQBzAEQAbwBjAGsBAAAB5AAAASMAAACHAP////sAAAAyAFYAZQByAHQAaQBjAGEAbABDAGEAbgB2AGEAcwBEAG8AYwBrAFMAbwB1AHIAYwBlAHMBAAADCwAAAMQAAABHAP///wAAAAEAAAHoAAADtPwCAAAAAfsAAAAkAFYAZQByAHQAaQBjAGEAbABDAGEAbgB2AGEAcwBEAG8AYwBrAQAAABsAAAO0AAAAkgD///8AAAADAAAE+AAAAQH8AQAAAAT7AAAAEgBtAGkAeABlAHIARABvAGMAawEAAACcAAACAwAAAQcA/////AAAAqMAAAD/AAAAggD////8AgAAAAL7AAAAHgB0AHIAYQBuAHMAaQB0AGkAbwBuAHMARABvAGMAawEAAALOAAAAmwAAAF4A////+wAAADoAVgBlAHIAdABpAGMAYQBsAEMAYQBuAHYAYQBzAEQAbwBjAGsAVAByAGEAbgBzAGkAdABpAG8AbgBzAQAAA20AAABiAAAARwD////7AAAAGABjAG8AbgB0AHIAbwBsAHMARABvAGMAawEAAAOmAAAB7gAAAPwA////+wAAABIAcwB0AGEAdABzAEQAbwBjAGsC///64gAAAbAAAAK8AAAAyAAABPgAAAKvAAAAAQAAAAIAAAABAAAAAvwAAAAA";
    /// Disposition par défaut d'OBS 33.0.3 : rien à droite.
    /// En deux morceaux : ce base64 ressemble par hasard à une clé pour `pre-release-check.ps1`.
    const DEFAULT: &str = concat!(
        "AAAA/wAAAAD9AAAAAgAAAAAAAAEYAAADg/wCAAAAAvsAAAAUAHMAYwBlAG4AZQBzAEQAbwBjAGsBAAAAGwAAAcAAAACHAP////sAAAAWAHMAbwB1AHIAYwBlAHMARABvAGMAawEAAAHfAAABvwAAAIcA////AAAAAwAAA+QAAAD3/AEAAAAE+wAAABIAbQBpAHgAZQByAEQAbwBjAGsBAAABHAAAAjIAAAEHAP////sAAAAeAHQAcgBhAG4AcwBpAHQAaQBvAG4AcwBEAG8AYwBrAQAAA1IAAACuAAAAggD////7AAAAGABjAG8AbgB0AHIAbwBsAHMARABvAGMAawEAAAQEAAAA/AAAAPwA////+wAAABIAcwB0AGEAdABzAEQAbwBjAGsCAAACYgAAAdcAAAK8AAAAyAAAA+QAAAKIAAAAA",
        "QAAAAIAAAABAAAAAvwAAAAA"
    );
    fn read(state: &str) -> (Vec<String>, usize) {
        use base64::{engine::general_purpose::STANDARD, Engine};
        let b = STANDARD.decode(state).unwrap();
        let (mut r, mut names) = (Reader { b: &b, p: 9 }, Vec::new());
        for _ in 0..r.i32().unwrap() {
            r.p += 12;
            r.line(&mut names, 0).unwrap();
        }
        (names, b.len() - r.p)
    }

    #[test]
    fn makes_a_column_when_the_right_side_is_free() {
        let dock = "Chat Twitch_extraBrowser";
        let state = make_room(DEFAULT, dock).unwrap();
        let ((was, tail), (now, tail2)) = (read(DEFAULT), read(&state));
        assert_eq!((now.len(), tail), (was.len() + 1, tail2));
        assert!(was.iter().all(|n| now.contains(n)));
        assert_eq!(make_room(&state, dock), None);
        // Un deuxième dock partage alors la colonne créée.
        assert_eq!(read(&make_room(&state, "autre").unwrap()).0.len(), was.len() + 2);
    }

    #[test]
    fn makes_room_beside_the_vertical_dock_once() {
        let ini = INI.replace("AAAA/wAAAAD9", AITUM);
        let new = edit(&ini, &show("lunaa")).unwrap().unwrap();
        let state = IniDoc::parse(&new).get(SECTION, STATE).unwrap();
        let ((was, tail), (now, tail2)) = (read(AITUM), read(&state));
        assert_eq!((now.len(), tail), (was.len() + 1, tail2));
        assert_eq!(now.iter().filter(|n| *n != "Chat Twitch_extraBrowser").collect::<Vec<_>>(), was.iter().collect::<Vec<_>>(), "les autres docks restent, dans l'ordre");
        assert_eq!(make_room(&state, "Chat Twitch_extraBrowser"), None, "une fois placé, la place est à l'utilisateur");
        assert_eq!(edit(&new, &show("lunaa")).unwrap(), None);
        assert_eq!(IniDoc::parse(&edit(&new, &show("marco")).unwrap().unwrap()).get(SECTION, STATE).unwrap(), state, "changer de chaîne ne déplace rien");
    }

    #[test]
    fn unexpected_layouts_are_never_rewritten() {
        use base64::{engine::general_purpose::STANDARD, Engine};
        for state in [AITUM, DEFAULT] {
            let b = STANDARD.decode(state).unwrap();
            for n in 0..b.len() - 4 {
                assert_eq!(make_room(&STANDARD.encode(&b[..n]), "x"), None, "coupé à {n} octets");
            }
        }
        let b = STANDARD.decode(AITUM).unwrap();
        for i in 0..9 {
            let mut c = b.clone();
            c[i] ^= 0x55;
            assert_eq!(make_room(&STANDARD.encode(&c), "x"), None, "en-tête abîmé");
        }
        assert_eq!(make_room("pas du base64 !", "x"), None);
    }

    /// Essai réel : `LIVESETUP_TEST_OBS_CONFIG` = dossier `obs-studio` d'un OBS **portable** fermé.
    #[test]
    #[ignore]
    fn real_portable_obs() {
        let dir = std::path::PathBuf::from(std::env::var("LIVESETUP_TEST_OBS_CONFIG").unwrap());
        assert!(dir.join("../../portable_mode.txt").exists(), "réservé à un OBS portable");
        assert!(apply(&ObsPaths::from_config_dir(dir, true), &show("twitchdev")).unwrap());
    }

    #[test]
    fn unreadable_list_is_left_alone_and_missing_key_is_created() {
        assert!(edit("[Basic]\nProfile=x\n", &show("lunaa")).is_err(), "sans disposition, OBS masquerait la fenêtre");
        assert!(edit(&INI.replace("=[]", "=[{oups"), &show("lunaa")).is_err());
        let bare = "[Basic]\nProfile=x\n[BasicWindow]\nDockState=AAAA\n";
        let new = edit(bare, &show("lunaa")).unwrap().unwrap();
        assert!(new.starts_with(bare) && docks(&new).len() == 1);
    }
}
