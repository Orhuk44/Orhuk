# Feuille de route Coffre-fort

Légende : ✅ fait · 🚧 en cours · ⬜ à faire · 🔑 demande un service ou un compte externe · 🧪 à tester par toi

## Fait
- ✅ 0.1 Coffre chiffré (Argon2id + XChaCha20-Poly1305), mot de passe maître + 2FA TOTP, générateur, presse-papier auto-effacé, verrouillage auto, tags, notes, audit, import Chrome/Bitwarden/KeePass/CSV, synchro GitHub privée, exe Windows + APK Android
- ✅ 0.2 Remplissage automatique dans le navigateur (choix du compte si plusieurs)
- ✅ 0.3 Interface par catégories façon RoboForm : connexions, signets, identités, cartes, notes ; dossiers ; tuiles/liste ; « Ouvrir et remplir » ; centre de sécurité ; identités dans les formulaires web ; proposition d'enregistrer les nouveaux mots de passe ; recherche rapide globale Ctrl+Maj+Espace ; champs personnalisés par entrée

## 0.4 Confort et protection ✅
- ✅ Corbeille avec restauration (vidée après 30 jours)
- ✅ Verrouillage quand Windows se verrouille ou se met en veille
- ✅ Saisie automatique (auto-type) dans les applis Windows : Ctrl+Alt+A
- ✅ Clés SSH (stockage, copie de la clé publique)
- ✅ Vérification des fuites de mots de passe (Have I Been Pwned, k-anonymat : le mot de passe ne quitte jamais l'appareil)
- ✅ Blocage des captures d'écran sur Android
- ✅ Mode portable : coffre rangé à côté de l'exe s'il y a un fichier `portable.txt`
- ✅ Icône dans la zone de notification (ouvrir, verrouiller, quitter) et lancement au démarrage de Windows (option)

## 0.5 Appareils et récupération ✅
- ✅ Transfert initial PC → téléphone par QR code
- ✅ Scanner un QR code 2FA (caméra sur Android, image ou capture sur PC)
- ✅ Clé de récupération imprimable (kit d'urgence) et format de coffre v2
- ✅ Déverrouillage rapide par code PIN sur l'appareil (3 essais)

## 0.6 Synchro et organisation ✅
- ✅ Coffres multiples (perso, travail…), chacun synchronisable à part
- ✅ Historique des versions d'une entrée (10 dernières, restaurables)
- ✅ Détection des doublons et fusion
- ✅ Imports supplémentaires : 1Password, LastPass, Dashlane, RoboForm, Proton Pass, Firefox
- ✅ Pièces jointes chiffrées (5 Mo par fichier, 20 Mo par entrée)
- ✅ Rappels de changement de mot de passe par entrée (expiration)

## 0.7 Sécurité avancée ✅
- ✅ Partage ponctuel sécurisé d'une entrée : fichier HTML chiffré (AES-256-GCM) + phrase secrète transmise à part, sans serveur
- ✅ Surveillance des fuites pour les adresses e-mail (XposedOrNot gratuit, ou Have I Been Pwned avec ta clé)

## 1.0 ✅
- ✅ Revue de sécurité du code (pont de l'extension, correspondance des domaines, presse-papier exclu de l'historique Windows, corbeille exclue du remplissage)
- ✅ Thème clair en option, raccourcis clavier complets
- ✅ Page « À propos » avec la version et le lien vers la dernière version
- 🧪 Tests sur un vrai téléphone et sur Windows 10/11 : à faire par toi, dis-moi ce qui coince
- Extension non publiée sur les stores (choix d'Orhuk) : installation manuelle

# Après la 1.0

Ordre proposé : d'abord ce qui sert tous les jours, ensuite les gros chantiers.

## 1.1–1.2 ✅ (sauf mention contraire)

### Android au quotidien
- ✅ (1.3) Service de remplissage automatique Android (applis et navigateurs) : empreinte, PIN ou mot de passe, association app ↔ entrée, enregistrement des nouveaux identifiants, code 2FA copié
- ✅ Déverrouillage par empreinte sur Android (clé protégée par le Keystore du téléphone)
- ⬜ Export et partage sécurisé depuis le téléphone (enregistrement via le sélecteur de fichiers Android)
- ⬜ Synchro automatique à l'ouverture et en arrière-plan sur le téléphone

### Windows et navigateur
- ✅ Déverrouillage par Windows Hello (empreinte, visage ou PIN Windows), clé protégée par le compte Windows
- ✅ Liste publique des suffixes (PSL) pour reconnaître les domaines comme `github.io` ou `co.uk`
- ✅ Remplissage des cartes bancaires dans le navigateur (HTTPS uniquement)
- ✅ Générateur dans l'extension (clic droit sur un champ, ou depuis la fenêtre de l'extension)
- ⬜ Extension Firefox signée « non listée » (installation permanente sans publication sur le store)

## 1.3 Passkeys et clés matérielles
- ✅ (1.6) Menu de suggestions au clic dans un champ (extension) : compte, code 2FA, mot de passe généré, identité, carte
- ✅ (1.4) Passkeys (WebAuthn) : création et connexion depuis l'extension (Chrome, Edge, Firefox), clés synchronisées avec le coffre
- ⬜ Passkeys sur Android (Credential Manager, Android 14+)
- ⬜ Déverrouillage avec une clé de sécurité (YubiKey, FIDO2 hmac-secret) en plus ou à la place de la 2FA
- ✅ Agent SSH : utiliser les clés SSH du coffre directement (Windows OpenSSH)

## 1.4 Partage et proches
- ✅ (1.4) Coffre partagé : coffre dédié synchronisé sur un dépôt GitHub commun, fusion entrée par entrée, invitation à copier
- ⬜ Coffre partagé sans mot de passe commun (chiffrement à clé publique X25519 par membre)
- ✅ (1.4) Accès d'urgence par des proches : secret découpé en parts (Shamir, par ex. 2 sur 3), une page imprimable par personne
- ⬜ Accès d'urgence avec délai (demande puis accès automatique si tu ne refuses pas) : demande un petit serveur

## 1.5 Confort
- ✅ Mises à jour automatiques (dépôt public) ; Android et exe portable : avertissement + lien
- ✅ Import direct des fichiers KeePass `.kdbx` (mot de passe et/ou fichier-clé depuis la 2.3)
- ✅ Sauvegardes chiffrées automatiques dans un dossier (OneDrive, clé USB…) et restauration depuis un fichier
- ✅ Notifications : mots de passe expirés, nouvelles fuites détectées (vérification hebdomadaire)
- ✅ Codes Steam Guard
- ✅ (1.5) Interface en anglais (Réglages › Apparence › Langue ; remplissage Android selon la langue du téléphone) — l'extension navigateur reste en français
- ✅ (2.3) Raccourcis personnalisables

## 1.7 → 2.0 Expérience utilisateur ✅
- ✅ 1.7 Prise en main : assistant de premier lancement (import, kit de récupération, Windows Hello, synchro, extension ou remplissage Android), écran de déverrouillage plus clair (coffre sélectionné, Windows Hello en un clic, Verr. Maj), messages d'erreur avec une piste pour corriger
- ✅ 1.8 Navigation : palette Ctrl+K (chercher, copier, ouvrir au clavier), logos des sites (téléchargés depuis le site lui-même, en cache local), tri et filtres rapides, glisser-déposer vers les dossiers / favoris / corbeille, sélection multiple et actions groupées, mini-fenêtre de recherche depuis la zone de notification
- ✅ 1.9 Extension : nouveau popup (comptes du site, recherche dans tout le coffre, générateur réglable), mise à jour proposée après un changement de mot de passe, « Ne jamais proposer sur ce site », remplissage en un clic des formulaires en plusieurs étapes
- ✅ 2.0 Finitions : animations douces (désactivables), compte à rebours visible après une copie avec « Effacer maintenant », thèmes (clair, sombre, système, OLED, contraste élevé), couleurs d'accent, taille du texte, mode compact, accessibilité (lecteur d'écran, focus visible, navigation au clavier dans la grille et les fenêtres), centre de sécurité avec plan d'action et « Corriger en 1 clic », Android : balayage pour copier, widget d'écran d'accueil et tuile des réglages rapides

## 2.1 → 3.0 (feuille de route du 20 décembre 2026)
Inspirée des nouveautés 2025-2026 de Bitwarden, 1Password, Proton Pass, KeePassXC, Dashlane et Apple Passwords.

- ✅ 2.1 Mise à jour automatique (PC portable, PC installé, Android)
- ✅ 2.2 Toujours disponible : la croix range l'app dans la zone de notification (option), démarrage avec Windows proposé dans l'assistant, l'extension ouvre la fenêtre de déverrouillage quand le coffre est verrouillé, synchro automatique toutes les 15 minutes et au retour sur l'app, export et partage depuis le téléphone, sauvegardes relues après écriture, journal de diagnostic
- ✅ 2.3 Organisation : archivage (caché de la recherche et du remplissage), historique du générateur (30 jours, synchronisé), alerte d'entrée incomplète, aperçu des images et PDF joints, types Wi-Fi (avec QR code de connexion) / licence / pièce d'identité, raccourcis globaux personnalisables, fichier-clé KeePass
- ✅ 2.4 Remplissage précis : règles de mot de passe par site (attribut passwordrules, liste publique d'Apple, limites du champ), formulaires dans les cadres du même site, fenêtres HTTP Basic Auth, identités et cartes remplies dans le seul formulaire choisi, comptes avec clé d'accès en premier, code 2FA copié après remplissage (option), enregistrer un compte tapé depuis le menu
- ✅ 2.5 Identité : alias e-mail (SimpleLogin, addy.io) dans l'éditeur et l'extension, sites proposant la 2FA (2fa.directory) dans le centre de sécurité, alerte anti-hameçonnage dans l'extension (site qui imite un site du coffre : lettres échangées, cyrillique, faute de frappe), génération de clés SSH Ed25519, mode voyage (coffres synchronisés retirés de l'appareil puis récupérés depuis GitHub)
- ✅ 2.6 Échange et Android : import/export au format standard CXF 1.0 de la FIDO Alliance (identifiants, 2FA, clés d'accès, cartes, Wi-Fi, notes, identités, champs perso, historique du générateur), clés d'accès dans les apps et navigateurs d'Android 14+ (Gestionnaire d'identifiants : navigateurs reconnus, apps vérifiées par Digital Asset Links, confirmation par empreinte)
- ✅ 2.7 Déverrouillage par clé de sécurité FIDO2 sur Windows (YubiKey 5 et autres clés hmac-secret, code PIN de la clé exigé, plusieurs clés dont une de secours)
- ✅ 2.8 Partage par lien : contenu chiffré dans le lien (après le #, jamais envoyé au serveur), page de lecture sur GitHub Pages (docs/partage), date limite chiffrée, phrase secrète en option ; le fichier HTML chiffré reste disponible
- ✅ 2.9 Outil en ligne de commande `coffre` (list, get, totp, gen, run avec secrets en variables d'environnement) : passe par l'app ouverte, chaque session de 15 minutes est approuvée dans l'app, journal des accès
- ✅ 3.0 Clés personnelles hybrides X25519 + ML-KEM-768 (code de partage), coffres partagés par membres (chacun ouvre avec sa clé, retrait = nouvelle clé du coffre), accès d'urgence avec délai via GitHub Actions (demande du proche, refus en fermant la demande), revue de sécurité (SECURITY.md)
  - Choix : le chiffrement entrée par entrée (« format v3 ») n'a pas été fait. Il aurait obligé à mettre à jour tous les appareils en même temps et laissé en clair le nombre d'entrées et leurs dates, pour peu de gain (la synchro envoie de toute façon le fichier entier). Les nouveautés 3.0 restent lisibles par les versions 2.x.
- Plus tard, à la demande : mise à jour automatique de l'extension

## Nouvelles idées (recherche de décembre 2026)
- ✅ (2.5) Sites qui proposent la 2FA alors que tu ne l'as pas activée (liste publique 2fa.directory)
- ✅ (2.5) Alias e-mail à l'inscription (SimpleLogin ou addy.io, avec ta clé) pour ne jamais donner ta vraie adresse
- ✅ (2.5) Mode voyage : cacher certains coffres de l'appareil le temps d'un passage de frontière
- ✅ (2.4) Règles de mot de passe par site (longueur maximale, caractères refusés) reconnues automatiquement

## Sécurité à long terme
- ⬜ 🔑 Exe signé (certificat de signature de code, ou Azure Trusted Signing ~10 $/mois) pour supprimer l'alerte SmartScreen
- ✅ Empreintes SHA-256 des fichiers publiés (SHA256SUMS.txt dans chaque version)
- ⬜ Builds reproductibles
- ⬜ Audit de sécurité externe si l'app est un jour partagée à d'autres personnes
