# Dépendances modifiées

## tauri-plugin-barcode-scanner 2.5.3

Copie du crate officiel (Apache-2.0 OR MIT) avec un seul fichier modifié :
`android/src/main/java/BarcodeScannerPlugin.kt`. Toute erreur levée pendant
l'ouverture de la caméra ou l'analyse (CameraX, ML Kit) rejette la promesse
`scan()` avec un message au lieu de tuer l'application
(bug amont : tauri-apps/plugins-workspace#3842).

Pour revenir au crate officiel : supprimer la section `[patch.crates-io]` du
`Cargo.toml` racine et ce dossier.
