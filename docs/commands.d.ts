/**
 * Contrats des commandes de l'Espace Utilisateur (profil, thème, réinitialisation).
 *
 * L'interface de LiveSetup est en JavaScript sans étape de compilation : ce fichier documente les
 * types échangés avec Rust (`crates/livesetup-ui/src/space.rs`). Un test Rust vérifie que chaque
 * commande y figure.
 *
 * Appel : `window.__TAURI__.core.invoke('profile_get')`. En cas d'échec, la promesse est rejetée avec
 * une phrase en français, affichable telle quelle.
 */

/** Nuit : thème d'origine. */
export type Theme = 'night' | 'day';

export interface ProfileView {
  /** Nom choisi à la main (40 caractères). Vide : le nom affiché suit le pseudo des overlays. */
  display_name: string;
  theme: Theme;
  /** `data:image/webp;base64,…`. `null` : aucun avatar valide, afficher les initiales. */
  avatar: string | null;
  avatar_bytes: number;
}

/** Au moins une des deux cases ; les deux pour une remise à zéro complète. */
export interface ResetScope {
  obs: boolean;
  livesetup: boolean;
}

/** Résumé exact, à montrer avant toute suppression. */
export interface ResetPreview {
  scope: ResetScope;
  /** `null` si la case OBS n'est pas cochée. */
  obs: null | {
    /** Noms affichés dans OBS. */
    profiles: string[];
    collections: string[];
    /** Profils supprimés qui contiennent un réglage de stream (clé comprise). */
    with_stream_settings: number;
    /** Ce qu'OBS ouvrira ensuite. `null` : sa sélection ne change pas. */
    next_profile: string | null;
    next_collection: string | null;
  };
  /** Vide si la case LiveSetup n'est pas cochée. */
  livesetup: { label: string; count: number; bytes: number }[];
  warnings: string[];
  kept: string[];
  /** `true` : une sauvegarde permet de revenir en arrière depuis l'Historique. */
  reversible: boolean;
  /** Mot à taper. `null` : seconde pression du bouton (envoyer `'double-clic'`). */
  phrase: 'EFFACER' | null;
  /** À renvoyer à `reset_run` : refusé si la liste a changé entre-temps. */
  plan_id: string;
}

export interface ResetReport {
  scope: ResetScope;
  /** Sauvegarde prise avant la réinitialisation d'OBS seul. */
  snapshot_id: string | null;
  removed: number;
  /** Éléments encore utilisés par un autre programme, donc non effacés. */
  locked: string[];
  notes: string[];
  /** `true` : appeler `reset_restart` pour finir d'effacer le cache de la fenêtre. */
  restart: boolean;
}

/** Événement `reset-progress`, dans cet ordre (les étapes inutiles sont omises). */
export type ResetStep = 'obs' | 'programs' | 'clean-obs' | 'clean-app' | 'cache';

export interface SpaceCommands {
  profile_get: () => Promise<ProfileView>;
  /** Vide pour suivre à nouveau le pseudo des overlays. */
  profile_set_name: (args: { name: string }) => Promise<ProfileView>;
  /**
   * WebP fixe, carré, 256 px et 64 Ko au maximum. Rust relit le fichier et le reconstruit sans
   * métadonnées ; tout autre contenu est refusé et l'avatar précédent est gardé.
   */
  profile_set_avatar: (args: { webp: number[] }) => Promise<ProfileView>;
  profile_remove_avatar: () => Promise<ProfileView>;
  /** Enregistre le thème et l'applique à la barre de titre et au fond natif de la fenêtre. */
  theme_set: (args: { theme: Theme }) => Promise<void>;
  /** Première image présentée, dans le bon thème : lève le voile posé sur la fenêtre à sa création. */
  page_ready: () => Promise<void>;
  /** Lecture seule. */
  reset_preview: (args: { scope: ResetScope }) => Promise<ResetPreview>;
  /**
   * Ferme OBS proprement (refusé pendant un live ou un enregistrement), arrête le relais et les scènes
   * automatiques, puis efface. `confirm` : `phrase`, ou `'double-clic'` si elle est `null`.
   */
  reset_run: (args: { scope: ResetScope; planId: string; confirm: string }) => Promise<ResetReport>;
  /** Redémarre LiveSetup à neuf. Refusé s'il n'y a rien à terminer. */
  reset_restart: () => Promise<void>;
}
