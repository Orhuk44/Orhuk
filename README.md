# Coffre-fort

Gestionnaire de mots de passe personnel, pour **Windows** et **Android**, thème sombre ou clair.

## Fonctions
- Coffre chiffré localement : **Argon2id** (64 Mio, 3 passes) + **XChaCha20-Poly1305**.
- Mot de passe maître + **2FA** (code TOTP de Google Authenticator, Aegis…) au déverrouillage.
- **Kit d'urgence** imprimable (clé de récupération) et **code PIN** de déverrouillage rapide par appareil.
- **Plusieurs coffres** (perso, travail…), chacun avec son mot de passe et sa synchro.
- Connexions, signets, identités (pour remplir les formulaires), cartes bancaires, notes sécurisées.
- Dossiers et sous-dossiers, tags, favoris, champs personnalisés, **pièces jointes chiffrées**, historique des mots de passe et des 10 dernières versions de chaque entrée, rappel de changement (expiration).
- Affichage en tuiles ou en liste, bouton « Ouvrir et remplir », recherche rapide globale **Ctrl+Maj+Espace**.
- Codes 2FA de tes comptes affichés dans l'app ; ajout en scannant le QR code (caméra sur Android, image sur PC).
- Générateur de mots de passe et de phrases de passe (liste de 4096 mots français).
- Copie avec **effacement automatique du presse-papier** (et exclusion de l'historique Win+V), **verrouillage après inactivité**.
- **Centre de sécurité** : score, mots de passe faibles, réutilisés, anciens, et vérification des fuites (Have I Been Pwned, sans envoyer tes mots de passe), doublons avec fusion, surveillance des adresses e-mail (clé API HIBP facultative).
- **Partage sécurisé** d'une entrée : fichier HTML chiffré à ouvrir dans n'importe quel navigateur, avec une phrase secrète transmise à part.
- Corbeille avec restauration, clés SSH, saisie automatique dans les applis Windows (**Ctrl+Alt+A**).
- Verrouillage quand Windows se verrouille ou sort de veille ; icône dans la zone de notification ; lancement au démarrage (option) ; mode portable (`portable.txt` à côté de l'exe).
- Android : captures d'écran bloquées dans l'app.
- **Import** : Chrome / Edge / Firefox, Bitwarden (CSV/JSON), KeePass / KeePassXC (CSV/XML), 1Password, LastPass, Dashlane, RoboForm, Proton Pass, CSV générique. Export CSV et sauvegarde chiffrée.
- **Synchronisation** entre appareils via un dépôt GitHub privé (seul le fichier chiffré y est envoyé) ; transfert vers le téléphone par QR code.
- **Extension navigateur** (Chrome, Edge, Firefox) : remplissage automatique des connexions, remplissage des formulaires avec une identité, proposition d'enregistrer les nouveaux mots de passe.

## Télécharger
Les builds sont produits par GitHub Actions (onglet **Actions** ou **Releases**) :
- `Coffre-fort-portable.exe` : exécutable Windows sans installation ;
- `Coffre-fort_x.y.z_x64-setup.exe` / `.msi` : installeurs Windows ;
- `Coffre-fort.apk` : Android (autoriser l'installation depuis des sources inconnues) ;
- `coffre-fort-extension.zip` : extension navigateur.

## Mise en place de la synchro
1. Crée un dépôt GitHub **privé** dédié, par exemple `coffre-sync`.
2. GitHub → Settings → Developer settings → Personal access tokens → *Fine-grained tokens* : accès au seul dépôt `coffre-sync`, permission **Contents : Read and write**.
3. Sur le PC : Réglages → Synchronisation → dépôt + jeton.
4. Sur le téléphone : au premier lancement, « Récupérer depuis GitHub » avec le même dépôt, le jeton et ton mot de passe maître.

## Extension navigateur
1. Décompresse `coffre-fort-extension.zip`.
2. Chrome/Edge : `chrome://extensions` → mode développeur → « Charger l'extension non empaquetée ». Firefox : `about:debugging` → « Charger un module temporaire ».
3. Dans l'app : Réglages → Extension navigateur → créer un jeton, puis colle-le dans les options de l'extension.

Remplissage automatique : quand un seul compte correspond au site (domaine exact ou sous-domaine, en HTTPS),
l'identifiant et le mot de passe sont remplis dès l'ouverture de la page. S'il y en a plusieurs, une icône 🛡
apparaît dans le champ et un menu propose les comptes. Rien n'est jamais écrasé si tu as déjà tapé quelque chose.
L'option se désactive dans les options de l'extension.

## Raccourcis clavier
| Raccourci | Action |
|---|---|
| Ctrl+Maj+Espace | (partout) afficher Coffre-fort et rechercher |
| Ctrl+Alt+A | (partout) saisie automatique dans l'application active |
| Ctrl+F / Ctrl+N / Ctrl+L | rechercher / nouvelle entrée / verrouiller |
| Ctrl+G / Ctrl+, | générateur / réglages |
| ↑ ↓ | parcourir la liste |
| Ctrl+B / Ctrl+C / Ctrl+T | copier identifiant / mot de passe / code 2FA de l'entrée ouverte |
| Ctrl+E / Échap | modifier / fermer |

## Mises à jour
Réglages → À propos → « Voir la dernière version » ouvre la page Releases. Télécharge le nouvel installeur
(ou le nouvel exe portable / APK) et lance-le : le coffre est conservé. Les mises à jour automatiques ne sont pas
possibles tant que le dépôt est privé (l'app n'a pas d'accès anonyme aux Releases).

## Sécurité, en bref
- Rien ne quitte l'appareil en clair : la synchro et les sauvegardes ne contiennent que le fichier chiffré.
- Le pont de l'extension n'écoute que sur 127.0.0.1, exige le jeton d'appairage, refuse les requêtes venant de pages web,
  et ne donne un mot de passe que pour le site de l'entrée.
- Après 3 échecs, chaque tentative de déverrouillage est ralentie ; le code PIN est effacé après 3 erreurs.
- La clé Android de signature est dans le dépôt (privé, usage perso) : ne rends pas le dépôt public sans la changer.

Voir aussi la [feuille de route](ROADMAP.md).

## Développement
```
cargo test -p vault-core      # tests du coeur
cd app && npm install
npx tauri dev                 # lancer l'app
npx tauri build               # exécutable Windows
npx tauri android build --apk # Android
```

Structure : `crates/vault-core` (crypto, modèle, import, audit, synchro), `app/` (Tauri 2 + Svelte), `extension/`.
