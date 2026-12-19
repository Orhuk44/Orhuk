// Messages d'erreur compréhensibles, avec une piste pour corriger.
// Les erreurs arrivent du Rust sous forme de texte ; on reconnaît les plus
// courantes et on y ajoute un conseil. Les autres restent telles quelles.

const RULES = [
  [/mot de passe maître incorrect/i, "Mot de passe maître incorrect.", "Vérifie le verrouillage des majuscules et que le bon coffre est sélectionné au-dessus. Si tu l'as oublié : « Mot de passe oublié ? » avec ton kit de récupération."],
  [/code 2FA incorrect/i, "Code 2FA refusé.", "Prends le code affiché en ce moment dans ton application d'authentification, et vérifie que l'heure de l'appareil est automatique."],
  [/Code PIN incorrect\. Trop d'essais/i, "Trop d'essais avec le code PIN.", "Déverrouille avec ton mot de passe maître : le PIN sera de nouveau accepté ensuite."],
  [/Code PIN incorrect/i, null, "Le code PIN est propre à cet appareil."],
  [/Coffre verrouillé/i, "Le coffre s'est verrouillé.", "Déverrouille-le pour continuer. La durée avant verrouillage se règle dans Réglages → Sécurité."],
  [/Jeton GitHub refusé ou expiré/i, null, "Crée un nouveau jeton (fine-grained, limité au dépôt de synchro, permission « Contents » en lecture et écriture) puis colle-le dans Réglages → Synchronisation."],
  [/n'a pas le droit d'écrire/i, null, "Sur GitHub, modifie le jeton : Repository permissions → Contents → Read and write."],
  [/Dépôt introuvable ou inaccessible/i, null, "Vérifie le nom « propriétaire/nom » et que le jeton donne accès à ce dépôt précis."],
  [/Dépôt attendu au format/i, null, "Exemple : Orhuk44/coffre-sync."],
  [/^Réseau ?:|error sending request|dns error|timed out|connection/i, "Pas de connexion à Internet ou serveur injoignable.", "Vérifie le réseau puis réessaie. Ton coffre reste utilisable hors ligne."],
  [/autre mot de passe maître/i, null, "Le mot de passe a été changé sur un autre appareil : saisis le nouveau pour fusionner."],
  [/Conflit de synchro répété/i, null, "Un autre appareil synchronise en même temps : réessaie dans quelques secondes."],
  [/Aucun coffre trouvé dans ce dépôt/i, null, "Synchronise d'abord depuis l'appareil qui a déjà le coffre, ou vérifie le nom du fichier (coffre.cfv par défaut)."],
  [/Un coffre existe déjà ici/i, null, "Dans la liste des coffres, choisis « ＋ Nouveau coffre… » pour en créer un vide."],
  [/pas une sauvegarde de Coffre-fort/i, null, "Choisis un fichier .cfv créé par « Sauvegarde chiffrée » ou par la sauvegarde automatique."],
  [/Windows Hello annulée|Empreinte refusée/i, null, "Réessaie, ou utilise ton mot de passe maître."],
  [/Le coffre a changé : déverrouille/i, null, "Déverrouille une fois avec le mot de passe maître, puis réactive Windows Hello / l'empreinte dans Réglages."],
  [/import impossible/i, null, "Vérifie que le fichier vient bien de Chrome, Bitwarden, KeePass ou est un CSV avec une ligne d'en-tête."],
  [/Le titre est obligatoire/i, null, "Donne un nom à l'élément, par exemple le nom du site."],
  [/(10|dix) caractères/i, null, "Une phrase de 4 ou 5 mots est facile à retenir et très solide."],
  [/ne correspondent pas/i, null, "Retape le même mot de passe dans les deux champs."],
  [/Lecture impossible|Permission denied|Accès refusé/i, "Impossible de lire ou d'écrire le fichier.", "Choisis un autre dossier (par exemple Documents) ou vérifie qu'il n'est pas ouvert ailleurs."],
];

/** Découpe une erreur en { text, hint } (hint peut être vide). */
export function explain(err) {
  let raw = String(err?.message ?? err ?? "").trim();
  if (!raw) raw = "Une erreur inconnue s'est produite";
  for (const [re, text, hint] of RULES) {
    if (re.test(raw)) {
      let t = text ?? raw;
      t = t.charAt(0).toUpperCase() + t.slice(1);
      return { text: t, hint: hint ?? "" };
    }
  }
  return { text: raw.charAt(0).toUpperCase() + raw.slice(1), hint: "" };
}
