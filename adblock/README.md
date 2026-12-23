# Adblock perso

Bloqueur de pubs et de traqueurs pour **Brave, Chrome et Opera**, qui fonctionne entièrement sur ton ordinateur.
Extension séparée de Coffre-fort : l'une n'a pas besoin de l'autre.

## Installer
1. Décompresse le dossier `extension` à un endroit fixe (le navigateur le relit à chaque démarrage).
2. Ouvre `brave://extensions`, `chrome://extensions` ou `opera://extensions` et active le **mode développeur**.
3. « Charger l'extension non empaquetée » → choisis le dossier `extension`.
4. Opera seulement : dans les détails de l'extension, autorise l'accès aux **résultats de recherche**.
5. Pour la navigation privée : dans les détails, « Autoriser en navigation privée ».

Désactive les autres bloqueurs pour éviter les conflits. Les Shields de Brave peuvent rester actifs.

## Ce qu'elle fait
- Bloque plus de 100 000 domaines de pub et de suivi (EasyList, EasyPrivacy, Liste FR) avant l'envoi de la requête.
- Masque les emplacements vides et les messages « désactivez votre bloqueur » connus.
- **Discrétion** : les scripts de pub que les sites surveillent sont remplacés par des copies locales vides, les
  détecteurs courants répondent « pas de bloqueur », et les éléments appâts restent visibles.
- Retire des adresses les identifiants de suivi (`utm_…`, `gclid`, `fbclid`…).
- Bloque les cookies tiers et coupe des envois annexes du navigateur (suggestions de recherche, préchargement,
  correcteur en ligne, Topics…).
- Par site : **Normal**, **Strict** (aucun script, cadre ni envoi vers un autre site) ou **Pause**.
- YouTube : retrait des annonces du lecteur, **expérimental** (testé sur une page simulée, pas sur le vrai site).

## Pourquoi l'extension elle-même ne laisse rien sortir
- `connect-src 'self'` dans `manifest.json` : le navigateur refuse toute connexion de l'extension vers un serveur.
- Aucune dépendance, aucun code distant, aucune mise à jour automatique. Les réglages restent dans `storage.local`.
- Le badge affiche un compteur tenu par le navigateur ; l'extension ne garde aucun historique.

## Ce qu'elle ne peut pas garantir
- Le site que tu visites reçoit toujours ce que tu lui envoies (adresse IP, formulaires, compte connecté), et peut le
  transmettre lui-même à d'autres.
- Un traqueur absent des listes passe en mode Normal. Même en Strict, les images, vidéos et polices d'autres sites se
  chargent.
- Le navigateur (synchronisation, mises à jour, navigation sécurisée), les autres extensions, Windows et les autres
  applications ne sont pas concernés.
- Certains sites détecteront quand même le bloqueur. Aucun bloqueur ne passe partout.
- Les extensions n'ont pas accès aux pages internes du navigateur ni au Chrome Web Store.

## Mettre à jour les listes
Les listes sont figées dans l'extension. Pour les renouveler (Node 20 ou plus), environ une fois par mois :
```
node adblock/outils/mettre-a-jour.mjs
```
puis « Actualiser » sur la page des extensions. C'est la seule étape qui utilise Internet, et tu la lances toi-même.

## Tests
```
node --test adblock/tests/convertir.test.mjs    # conversion des listes
node --test adblock/tests/navigateur.test.mjs   # vrai Chromium (Playwright et openssl requis)
```

## Listes utilisées
`extension/regles/{pubs,traqueurs}.json` et `extension/cosmetique/` sont dérivés de listes publiques et restent sous
leurs licences : [EasyList et EasyPrivacy](https://easylist.to/pages/licence.html) (GPL v3 ou CC BY-SA 3.0),
[Liste FR](https://github.com/easylist/listefr) (CC BY-SA 3.0) et
[Adblock Warning Removal List](https://github.com/easylist/antiadblockfilters).
