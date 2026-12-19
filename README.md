# Coffre-fort

Gestionnaire de mots de passe personnel, pour **Windows** et **Android**, avec thème sombre.

## Fonctions
- Coffre chiffré localement : **Argon2id** (64 Mio, 3 passes) + **XChaCha20-Poly1305**.
- Mot de passe maître + **2FA** (code TOTP de Google Authenticator, Aegis…) au déverrouillage.
- Connexions, signets, identités (pour remplir les formulaires), cartes bancaires, notes sécurisées.
- Dossiers et sous-dossiers, tags, favoris, champs personnalisés, historique des mots de passe.
- Affichage en tuiles ou en liste, bouton « Ouvrir et remplir », recherche rapide globale **Ctrl+Maj+Espace**.
- Codes 2FA de tes comptes affichés dans l'app.
- Générateur de mots de passe et de phrases de passe (liste de 4096 mots français).
- Copie avec **effacement automatique du presse-papier**, **verrouillage après inactivité**.
- **Centre de sécurité** : score, mots de passe faibles, réutilisés, anciens, et vérification des fuites (Have I Been Pwned, sans envoyer tes mots de passe).
- Corbeille avec restauration, clés SSH, saisie automatique dans les applis Windows (**Ctrl+Alt+A**).
- Verrouillage quand Windows se verrouille ou sort de veille ; icône dans la zone de notification ; lancement au démarrage (option) ; mode portable (`portable.txt` à côté de l'exe).
- Android : captures d'écran bloquées dans l'app.
- **Import** : Chrome / Edge / Firefox, Bitwarden (CSV/JSON), KeePass / KeePassXC (CSV/XML), CSV générique. Export CSV et sauvegarde chiffrée.
- **Synchronisation** entre appareils via un dépôt GitHub privé (seul le fichier chiffré y est envoyé).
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
