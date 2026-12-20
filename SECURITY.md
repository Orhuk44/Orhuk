# Sécurité de Coffre-fort

Ce document décrit ce que Coffre-fort protège, comment, et les limites connues.
Il a été relu pour la version 3.0 (décembre 2026). Ce n'est pas un audit externe.

## Ce qui est protégé

- **Le fichier du coffre** (`.cfv`) : contenu chiffré par XChaCha20-Poly1305 avec une clé
  de données aléatoire de 256 bits. Cette clé est enveloppée par le mot de passe maître
  (Argon2id), et en option par la clé de récupération, les parts d'urgence (Shamir),
  les membres d'un coffre partagé et les accès d'urgence avec délai.
- **Sur l'appareil seulement** : code PIN (Argon2id, 3 essais), Windows Hello (DPAPI +
  vérification Hello), empreinte Android (Keystore), clé de sécurité FIDO2 (hmac-secret,
  code PIN de la clé exigé). Ces déverrouillages ne demandent pas la 2FA du coffre.
- **La synchro** ne transporte que le fichier chiffré (dépôt GitHub privé, jeton limité).

## Ce qui n'est pas protégé

- Un logiciel malveillant qui tourne avec ton compte, pendant que le coffre est ouvert,
  peut lire la mémoire, le presse-papier, et utiliser le pont local comme l'extension.
- L'en-tête du fichier (enveloppes de clés, liste des membres) n'est pas chiffré : il
  révèle le nombre de membres et d'accès d'urgence, leurs noms et empreintes.

## Surfaces exposées et protections

| Surface | Protection |
|---|---|
| Pont local 127.0.0.1:47863 (extension) | jeton d'appairage, refus de tout en-tête `Origin` http(s), cadres d'un autre site refusés |
| Routes `/cli/*` (outil `coffre`) | refus d'`Origin`, `Host` limité à 127.0.0.1/localhost (DNS rebinding), accord dans l'app pour chaque session de 15 min, journal des accès |
| Lien de partage | contenu et clé dans le fragment `#` (jamais envoyé au serveur), effacé de la barre d'adresse à l'ouverture, page sans requête réseau (CSP `connect-src 'none'`), date limite chiffrée |
| Clés d'accès Android | navigateurs vérifiés par la liste « privileged apps » de Google (signature du paquet), apps natives vérifiées par Digital Asset Links, confirmation par empreinte ou verrou d'écran |
| Coffre partagé | la clé de données est chiffrée pour chaque membre en hybride X25519 + ML-KEM-768 ; chaque fiche de membre porte un HMAC par la clé de données (un code remplacé dans le dépôt est ignoré) ; un changement de clé n'est accepté par un membre que s'il porte une preuve HMAC par l'ancienne clé |
| Accès d'urgence avec délai | le texte de déblocage est chiffré pour l'identité du proche (inutile sans son coffre), gardé dans un secret GitHub Actions et publié seulement après N jours sans fermeture de la demande ; une demande fermée une fois ne compte plus ; le proche doit être invité en **lecture seule** |

## Revue 3.0 : points relevés et corrigés

1. *Remplacement du code d'un membre dans l'en-tête* par quelqu'un qui peut écrire dans le
   dépôt sans connaître la clé : au retrait suivant d'un membre, la nouvelle clé lui aurait
   été chiffrée. Corrigé : fiches de membres authentifiées (HMAC), seules les fiches valides
   sont reprises.
2. *Faux coffre fabriqué avec le code public d'un membre* et poussé dans le dépôt : sa synchro
   aurait adopté la clé de l'attaquant. Corrigé : preuve de changement de clé exigée.
3. *Retrait d'un membre sans le bon mot de passe* : la fiche était retirée avant l'échec.
   Corrigé : mot de passe vérifié avant toute modification.
4. *DNS rebinding sur les routes de l'outil en ligne de commande*. Corrigé : vérification de `Host`.
5. *Demande d'accès d'urgence refusée puis rouverte*. Corrigé : le workflow ignore toute
   demande qui a déjà été fermée.

## Limites connues

- **Première adhésion à un coffre partagé** : un membre qui rejoint fait confiance au fichier
  présent dans le dépôt. Seul le propriétaire doit pouvoir y écrire.
- **Membre retiré** : il a pu copier les données qu'il voyait. Le changement de clé protège
  la suite ; retire-lui aussi l'accès au dépôt GitHub.
- **Accès d'urgence avec délai** : si le proche reçoit par erreur le rôle Write sur le dépôt, il
  peut modifier le workflow et lire le secret tout de suite. Invite-le en Read.
  GitHub désactive les workflows planifiés d'un dépôt sans activité depuis 60 jours ; la
  synchro régulière du coffre suffit à l'éviter.
- **Exe non signé** (alerte SmartScreen) et builds non reproductibles : voir ROADMAP.md.

## Signaler un problème

Ouvre une issue privée (Security › Report a vulnerability) sur le dépôt.
