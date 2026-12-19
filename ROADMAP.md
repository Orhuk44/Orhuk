# Feuille de route Coffre-fort

Légende : ✅ fait · 🚧 en cours · ⬜ à faire · 🔑 demande un service ou un compte externe

## Fait
- ✅ 0.1 Coffre chiffré (Argon2id + XChaCha20-Poly1305), mot de passe maître + 2FA TOTP, générateur, presse-papier auto-effacé, verrouillage auto, tags, notes, audit, import Chrome/Bitwarden/KeePass/CSV, synchro GitHub privée, exe Windows + APK Android
- ✅ 0.2 Remplissage automatique dans le navigateur (choix du compte si plusieurs)
- ✅ 0.3 Interface par catégories façon RoboForm : connexions, signets, identités, cartes, notes ; dossiers ; tuiles/liste ; « Ouvrir et remplir » ; centre de sécurité ; identités dans les formulaires web ; proposition d'enregistrer les nouveaux mots de passe ; recherche rapide globale Ctrl+Maj+Espace ; champs personnalisés par entrée

## 0.4 Confort et protection (🚧)
- 🚧 Corbeille avec restauration (vidée après 30 jours)
- 🚧 Verrouillage quand Windows se verrouille ou se met en veille
- 🚧 Saisie automatique (auto-type) dans les applis Windows : Ctrl+Alt+A
- 🚧 Clés SSH (stockage, copie de la clé publique)
- 🚧 Vérification des fuites de mots de passe (Have I Been Pwned, k-anonymat : le mot de passe ne quitte jamais l'appareil)
- 🚧 Blocage des captures d'écran sur Android
- 🚧 Mode portable : coffre rangé à côté de l'exe s'il y a un fichier `portable.txt`
- 🚧 Icône dans la zone de notification (ouvrir, verrouiller, quitter) et lancement au démarrage de Windows (option)

## 0.5 Android et appareils
- ⬜ Service de remplissage automatique Android (applis et Chrome)
- ⬜ Déverrouillage par empreinte (Android) et Windows Hello (PC)
- ⬜ Transfert initial PC → téléphone par QR code
- ⬜ Scanner un QR code 2FA (caméra sur Android, écran sur PC)

## 0.6 Synchro et organisation
- ⬜ Coffres multiples (perso, travail…), chacun synchronisable à part
- ⬜ Historique des versions d'une entrée (au-delà du mot de passe)
- ⬜ Détection des doublons et fusion
- ⬜ Imports supplémentaires : 1Password, LastPass, Dashlane, RoboForm, Proton Pass
- ⬜ Pièces jointes chiffrées

## 0.7 Sécurité avancée
- ⬜ 2FA intégrée au chiffrement + clé de récupération imprimable (kit d'urgence PDF)
- ⬜ Rappels de changement de mot de passe par entrée (expiration)
- ⬜ Partage ponctuel sécurisé d'une entrée (lien chiffré à usage unique)
- ⬜ Accès d'urgence (une personne de confiance peut demander l'accès après un délai)
- ⬜ 🔑 Surveillance des fuites pour les adresses e-mail (clé API Have I Been Pwned payante)
- ⬜ Passkeys : stockage et utilisation (WebAuthn) — gros chantier, dépend du navigateur

## 1.0
- ⬜ Revue de sécurité complète du code
- ⬜ Tests sur un vrai téléphone et sur Windows 10/11
- ⬜ Mises à jour automatiques de l'app
- ⬜ 🔑 Exe signé (certificat de signature de code) pour supprimer l'alerte SmartScreen
- ⬜ Thème clair en option, raccourcis clavier complets
- Extension non publiée sur les stores (choix d'Orhuk) : installation manuelle
