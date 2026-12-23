# Coffre-fort

Gestionnaire de mots de passe personnel, pour **Windows** et **Android**, thème sombre ou clair, en français ou en anglais.

## Fonctions
- Coffre chiffré localement : **Argon2id** (64 Mio, 3 passes) + **XChaCha20-Poly1305**.
- Mot de passe maître + **2FA** (code TOTP de Google Authenticator, Aegis…) au déverrouillage.
- **Kit d'urgence** imprimable (clé de récupération), **accès d'urgence par des proches** (parts du secret, par ex. 2 sur 3), **code PIN**, **Windows Hello** ou **clé de sécurité FIDO2** (YubiKey…) sur PC et **empreinte** sur Android.
- **Passkeys** (clés d'accès) dans le navigateur via l'extension, synchronisées avec le coffre.
- **Coffre partagé** : un coffre dédié synchronisé sur un dépôt GitHub commun ; chaque membre l'ouvre avec sa propre clé (code de partage X25519 + ML-KEM-768, résistant aux ordinateurs quantiques), sans mot de passe commun.
- **Accès d'urgence avec délai** : un proche demande l'accès sur GitHub ; sans refus de ta part avant le délai choisi, GitHub Actions lui remet un texte que seule son application peut utiliser. Voir [SECURITY.md](SECURITY.md).
- **Plusieurs coffres** (perso, travail…), chacun avec son mot de passe et sa synchro.
- Connexions, signets, identités (pour remplir les formulaires), cartes bancaires, notes sécurisées, réseaux Wi-Fi (avec QR code de connexion), licences logicielles, pièces d'identité.
- **Archivage** : garde les vieux comptes sans qu'ils encombrent la recherche ni le remplissage. **Historique du générateur** : chaque mot de passe utilisé est gardé 30 jours.
- Dossiers et sous-dossiers, tags, favoris, champs personnalisés, **pièces jointes chiffrées**, historique des mots de passe et des 10 dernières versions de chaque entrée, rappel de changement (expiration).
- Affichage en grille ou en liste avec **logos des sites**, tri et filtres rapides, **glisser-déposer** vers les dossiers, **sélection multiple** et actions groupées, bouton « Ouvrir et remplir », recherche rapide globale **Ctrl+Maj+Espace**, **palette de commandes Ctrl+K**, **mini-fenêtre** de recherche depuis la zone de notification.
- **Assistant de premier lancement**, messages d'erreur avec une piste pour corriger, thèmes (clair, sombre, système, OLED, contraste élevé), couleur d'accent, taille du texte, mode compact.
- Codes 2FA de tes comptes (y compris Steam Guard) ; ajout en scannant le QR code (caméra sur Android, image sur PC).
- Générateur de mots de passe et de phrases de passe (liste de 4096 mots français).
- Copie avec **effacement automatique du presse-papier** (et exclusion de l'historique Win+V), **verrouillage après inactivité**.
- **Centre de sécurité** : score avec plan d'action et **« Corriger en 1 clic »** (nouveau mot de passe copié + page de changement du site ouverte), mots de passe faibles, réutilisés, anciens, et vérification des fuites (Have I Been Pwned, sans envoyer tes mots de passe), doublons avec fusion, surveillance gratuite des adresses e-mail (XposedOrNot, ou Have I Been Pwned avec ta clé), vérification automatique chaque semaine avec notification.
- **Protection de l'identité** : alias e-mail jetables (SimpleLogin, addy.io), liste des sites où activer la 2FA (2fa.directory), alerte quand un site imite un site du coffre (hameçonnage), **mode voyage** pour retirer des coffres de l'appareil avant un passage de frontière.
- **Partage sécurisé** d'une entrée : **lien** chiffré avec date limite (la clé reste dans le lien, la page de lecture `docs/partage` est servie par GitHub Pages : Settings › Pages › branche `main`, dossier `/docs`), ou fichier HTML chiffré avec une phrase secrète transmise à part.
- Corbeille avec restauration, clés SSH, saisie automatique dans les applis Windows (**Ctrl+Alt+A**).
- Verrouillage quand Windows se verrouille ou sort de veille ; icône dans la zone de notification ; lancement au démarrage (option) ; mode portable (`portable.txt` à côté de l'exe).
- Android : balayage d'un élément pour copier (droite : mot de passe, gauche : identifiant), **widget** d'écran d'accueil (recherche, mot de passe généré, verrouillage) et **tuile des réglages rapides** ; captures d'écran bloquées dans l'app ; **remplissage automatique** dans les applications et les navigateurs (Paramètres › Remplissage automatique dans les apps), avec enregistrement des nouveaux identifiants ; **clés d'accès (passkeys)** dans les apps et navigateurs sur Android 14+.
- **Import** : fichiers KeePass `.kdbx`, Chrome / Edge / Firefox, Bitwarden (CSV/JSON), KeePass / KeePassXC (CSV/XML), 1Password, LastPass, Dashlane, RoboForm, Proton Pass, CSV générique, format standard CXF (passkeys comprises). Export CSV, export CXF et sauvegarde chiffrée.
- **Sauvegardes automatiques** quotidiennes dans le dossier de ton choix, restauration depuis un fichier.
- **Agent SSH** sous Windows : `ssh` et `git` utilisent les clés SSH du coffre.
- **Mises à jour automatiques** (version installée sur Windows) ; sur Android et avec l'exe portable, l'app prévient et ouvre la page de téléchargement.
- **Synchronisation** entre appareils via un dépôt GitHub privé (seul le fichier chiffré y est envoyé) ; transfert vers le téléphone par QR code.
- **Extension navigateur** (Chrome, Edge, Firefox) : remplissage automatique des connexions, remplissage des formulaires avec une identité ou une carte bancaire, générateur (clic droit dans un champ), proposition d'enregistrer les nouveaux mots de passe et de mettre à jour un mot de passe changé, « Ne jamais proposer sur ce site », formulaires en plusieurs étapes, popup avec recherche dans tout le coffre et générateur.

## Télécharger
Les builds sont produits par GitHub Actions (onglet **Actions** ou **Releases**) :
- `Coffre-fort-portable.exe` : exécutable Windows sans installation ;
- `Coffre-fort_x.y.z_x64-setup.exe` / `.msi` : installeurs Windows ;
- `coffre.exe` : outil en ligne de commande facultatif (`coffre get github`, `coffre run -e API_KEY=openai -- commande`), chaque session est approuvée dans l'app ;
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

## Adblock perso
Le dossier [`adblock/`](adblock/README.md) contient une extension séparée qui bloque pubs et traqueurs en local (Brave, Chrome, Opera).

## Raccourcis clavier
| Raccourci | Action |
|---|---|
| Ctrl+Maj+Espace | (partout, modifiable) afficher Coffre-fort et rechercher |
| Ctrl+Alt+A | (partout, modifiable) saisie automatique dans l'application active |
| Ctrl+K | palette de commandes : chercher, puis Entrée (ouvrir), Ctrl+Entrée (copier le mot de passe), Ctrl+B, Ctrl+T, Maj+Entrée (site) |
| Ctrl+F / Ctrl+N / Ctrl+L | rechercher / nouvelle entrée / verrouiller |
| Ctrl+clic / Maj+clic / Ctrl+A | sélection multiple ; Suppr met la sélection à la corbeille |
| Ctrl+G / Ctrl+, | générateur / réglages |
| ↑ ↓ | parcourir la liste |
| Ctrl+B / Ctrl+C / Ctrl+T | copier identifiant / mot de passe / code 2FA de l'entrée ouverte |
| Ctrl+E / Échap | modifier / fermer |

## Mises à jour
L'app vérifie une fois par jour s'il existe une nouvelle version. Version installée sur Windows : Réglages → À propos →
« Rechercher une mise à jour » télécharge, vérifie la signature et installe. Android et exe portable : la page de
téléchargement s'ouvre. Le coffre est toujours conservé.

## Secrets de publication (GitHub Actions)
Le dépôt ne contient aucune clé. Pour que la CI signe les fichiers, ajoute dans GitHub → Settings → Secrets and
variables → Actions :
- `ANDROID_KEYSTORE` : le fichier de clé Android encodé en base64, et `ANDROID_KEYSTORE_PASSWORD` : son mot de passe.
  Sans eux, l'APK est signé avec une clé temporaire et n'est pas publié (il ne pourrait pas mettre à jour l'app installée).
- `TAURI_SIGNING_PRIVATE_KEY` : la clé privée des mises à jour (la clé publique est dans `tauri.conf.json`).
  Sans elle, la version est publiée mais sans mise à jour automatique.

## Sécurité, en bref
- Rien ne quitte l'appareil en clair : la synchro et les sauvegardes ne contiennent que le fichier chiffré.
- Le pont de l'extension n'écoute que sur 127.0.0.1, exige le jeton d'appairage, refuse les requêtes venant de pages web,
  et ne donne un mot de passe que pour le site de l'entrée.
- Après 3 échecs, chaque tentative de déverrouillage est ralentie ; le code PIN est effacé après 3 erreurs.
- Aucune clé de signature n'est dans le dépôt : elles sont dans les secrets GitHub Actions.
- Windows Hello et l'empreinte ne remplacent pas le mot de passe maître : la clé du coffre est protégée par ton compte Windows (DPAPI) ou par la puce de sécurité du téléphone.

Voir aussi la [feuille de route](ROADMAP.md).

## Développement
```
cargo test -p vault-core      # tests du coeur
cd app && npm install
npx tauri dev                 # lancer l'app
npx tauri build               # exécutable Windows
npx tauri android init && bash android/install.sh  # une fois : projet Android + service de remplissage
npx tauri android build --apk # Android
```

Structure : `crates/vault-core` (crypto, modèle, import, audit, synchro), `app/` (Tauri 2 + Svelte), `extension/`.
