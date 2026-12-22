//! INI « à la OBS », édition **préservant les lignes**.
//!
//! Points sensibles du format OBS (util/config-file.c) :
//! - UTF-8, BOM toléré en lecture (on le conserve s'il était présent).
//! - Les valeurs sont échappées à l'écriture : `\` → `\\`, saut de ligne → `\n`.
//!   Constaté sur OBS 33 : `FilePath=C:\\Users\\x\\Videos`.
//! - Pas de guillemets, pas de commentaires gérés par OBS (on préserve tout de même
//!   les lignes `;`/`#` inconnues telles quelles).
//! - Sections et clés insensibles à la casse (`astrcmpi` dans config-file.c).
//!
//! On ne **réécrit jamais** un fichier OBS existant en entier depuis un modèle : on modifie
//! uniquement les clés ciblées et toutes les autres lignes restent octet pour octet.
//! C'est la garantie « ne jamais corrompre global.ini / user.ini ».

#[derive(Debug, Clone, PartialEq)]
enum Line {
    Section(String),
    Kv { key: String, raw_value: String },
    Other(String),
}

#[derive(Debug, Clone, Default)]
pub struct IniDoc {
    lines: Vec<Line>,
    bom: bool,
    crlf: bool,
}

pub fn escape(v: &str) -> String {
    v.replace('\\', "\\\\").replace('\r', "").replace('\n', "\\n")
}

pub fn unescape(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    let mut it = v.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.peek() {
                Some('\\') => {
                    out.push('\\');
                    it.next();
                }
                Some('n') => {
                    out.push('\n');
                    it.next();
                }
                _ => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

impl IniDoc {
    pub fn new() -> Self {
        // OBS écrit des fins de ligne Windows sous Windows ; VERIFY(OBS) : OBS relit les deux.
        IniDoc { lines: Vec::new(), bom: false, crlf: cfg!(windows) }
    }

    pub fn parse(text: &str) -> Self {
        let bom = text.starts_with('\u{feff}');
        let text = text.trim_start_matches('\u{feff}');
        let crlf = text.contains("\r\n");
        let lines = text
            .lines()
            .map(|l| {
                let t = l.trim();
                if t.starts_with('[') && t.ends_with(']') && t.len() >= 2 {
                    Line::Section(t[1..t.len() - 1].to_string())
                } else if let Some((k, v)) = l.split_once('=') {
                    if t.starts_with(';') || t.starts_with('#') || k.trim().is_empty() {
                        Line::Other(l.to_string())
                    } else {
                        Line::Kv { key: k.trim().to_string(), raw_value: v.to_string() }
                    }
                } else {
                    Line::Other(l.to_string())
                }
            })
            .collect();
        IniDoc { lines, bom, crlf }
    }

    pub fn sections(&self) -> Vec<&str> {
        self.lines
            .iter()
            .filter_map(|l| if let Line::Section(s) = l { Some(s.as_str()) } else { None })
            .collect()
    }

    /// Valeur dés-échappée de `[section] key`.
    pub fn get(&self, section: &str, key: &str) -> Option<String> {
        let mut cur: Option<&str> = None;
        for l in &self.lines {
            match l {
                Line::Section(s) => cur = Some(s),
                Line::Kv { key: k, raw_value } if cur.is_some_and(|s| s.eq_ignore_ascii_case(section)) && k.eq_ignore_ascii_case(key) => {
                    return Some(unescape(raw_value));
                }
                _ => {}
            }
        }
        None
    }

    /// Définit `[section] key=value` : remplace en place si la clé existe, sinon l'ajoute
    /// à la fin de la section (créée si besoin). Les autres lignes sont intactes.
    pub fn set(&mut self, section: &str, key: &str, value: &str) {
        let escaped = escape(value);
        let mut cur: Option<String> = None;
        let mut last_in_section: Option<usize> = None;
        for (i, l) in self.lines.iter_mut().enumerate() {
            match l {
                Line::Section(s) => cur = Some(s.clone()),
                Line::Kv { key: k, raw_value } if cur.as_deref().is_some_and(|s| s.eq_ignore_ascii_case(section)) => {
                    if k.eq_ignore_ascii_case(key) {
                        *raw_value = escaped;
                        return;
                    }
                    last_in_section = Some(i);
                }
                Line::Other(o) if cur.as_deref().is_some_and(|s| s.eq_ignore_ascii_case(section)) && !o.trim().is_empty() => {
                    last_in_section = Some(i)
                }
                _ => {}
            }
        }
        let kv = Line::Kv { key: key.to_string(), raw_value: escaped };
        if let Some(i) = last_in_section {
            self.lines.insert(i + 1, kv);
        } else if let Some(pos) =
            self.lines.iter().position(|l| matches!(l, Line::Section(s) if s.eq_ignore_ascii_case(section)))
        {
            self.lines.insert(pos + 1, kv);
        } else {
            if !self.lines.is_empty() && !matches!(self.lines.last(), Some(Line::Other(o)) if o.trim().is_empty()) {
                self.lines.push(Line::Other(String::new()));
            }
            self.lines.push(Line::Section(section.to_string()));
            self.lines.push(kv);
        }
    }

    fn render(&self) -> String {
        let nl = if self.crlf { "\r\n" } else { "\n" };
        let mut out = String::new();
        if self.bom {
            out.push('\u{feff}');
        }
        for l in &self.lines {
            match l {
                Line::Section(s) => {
                    out.push('[');
                    out.push_str(s);
                    out.push(']');
                }
                Line::Kv { key, raw_value } => {
                    out.push_str(key);
                    out.push('=');
                    out.push_str(raw_value);
                }
                Line::Other(o) => out.push_str(o),
            }
            out.push_str(nl);
        }
        out
    }
}

impl std::fmt::Display for IniDoc {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.render())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "[General]\nName=Sans nom\n\n[SimpleOutput]\nFilePath=C:\\\\Users\\\\x\\\\Videos\nVBitrate=6000\n; commentaire\n\n[Hotkeys]\nOBSBasic.SaveReplayBuffer={\"bindings\":[]}\n";

    #[test]
    fn roundtrip_is_byte_identical() {
        let doc = IniDoc::parse(SAMPLE);
        assert_eq!(doc.to_string(), SAMPLE);
    }

    #[test]
    fn get_unescapes_paths() {
        let doc = IniDoc::parse(SAMPLE);
        assert_eq!(doc.get("SimpleOutput", "FilePath").unwrap(), r"C:\Users\x\Videos");
        assert_eq!(doc.get("Hotkeys", "OBSBasic.SaveReplayBuffer").unwrap(), "{\"bindings\":[]}");
        assert_eq!(doc.get("General", "Missing"), None);
    }

    #[test]
    fn set_is_surgical() {
        let mut doc = IniDoc::parse(SAMPLE);
        doc.set("SimpleOutput", "VBitrate", "8000");
        doc.set("SimpleOutput", "ABitrate", "160");
        doc.set("Video", "FPSCommon", "60");
        let out = doc.to_string();
        assert!(out.contains("VBitrate=8000\n"));
        assert!(out.contains("; commentaire\nABitrate=160\n"), "ajout en fin de section : {out}");
        assert!(out.ends_with("[Video]\nFPSCommon=60\n"));
        // Les autres lignes sont intactes.
        assert!(out.contains("FilePath=C:\\\\Users\\\\x\\\\Videos\n"));
        assert!(out.contains("OBSBasic.SaveReplayBuffer={\"bindings\":[]}\n"));
    }

    #[test]
    fn bom_and_crlf_preserved() {
        let src = "\u{feff}[Basic]\r\nProfile=A\r\n";
        let mut doc = IniDoc::parse(src);
        doc.set("Basic", "Profile", "B");
        assert_eq!(doc.to_string(), "\u{feff}[Basic]\r\nProfile=B\r\n");
    }

    #[test]
    fn escape_roundtrip() {
        for v in [r"C:\a\b", "x\ny", r"\\server\share", "plain"] {
            assert_eq!(unescape(&escape(v)), v);
        }
    }
}
