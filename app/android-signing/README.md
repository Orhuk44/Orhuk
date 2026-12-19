# Signature Android

`coffre-fort.jks` signe l'APK pour que les mises à jour s'installent par-dessus
l'ancienne version (sans perdre le coffre local). Le dépôt est privé et l'appli
à usage personnel, d'où ce choix pratique.

Pour utiliser ta propre clé : ajoute les secrets `ANDROID_KEYSTORE` (fichier .jks
en base64) et `ANDROID_KEYSTORE_PASSWORD` dans les réglages du dépôt ; le build
les utilisera à la place de ce fichier. Attention : changer de clé oblige à
désinstaller l'appli une fois (exporte/synchronise ton coffre avant).
