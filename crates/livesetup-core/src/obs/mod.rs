//! Génération des fichiers OBS : profil (`basic.ini`) et collection de scènes (`.json`).
//!
//! Stratégie de compatibilité : on écrit le **format historique** (positions absolues
//! `pos`/`scale`/`bounds`, sans `pos_rel`/`scale_rel`/`version: 2`/`canvas_uuid`) que toutes les
//! versions d'OBS ≥ 28 savent charger, et on laisse OBS migrer vers son format courant
//! à la première sauvegarde. C'est plus robuste que d'imiter un format interne non documenté.
//! Voir `docs/OBS_FORMAT_NOTES.md` pour la liste des champs à vérifier.

pub mod collection;
pub mod docks;
pub mod ids;
pub mod plugins;
pub mod profile;
pub mod vertical;
pub mod websocket;
