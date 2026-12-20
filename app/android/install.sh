#!/usr/bin/env bash
# Ajoute le service de saisie automatique au projet Android généré par
# « tauri android init » (le dossier gen/ n'est pas versionné).
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
A="$HERE/../src-tauri/gen/android/app"
J="$A/src/main/java/fr/orhuk/coffrefort"
test -d "$J" || { echo "Projet Android introuvable : lancer d'abord tauri android init"; exit 1; }
cp "$HERE"/java/*.kt "$J/"
for d in xml layout drawable; do
  mkdir -p "$A/src/main/res/$d"
  cp "$HERE"/res/$d/*.xml "$A/src/main/res/$d/"
done
cp "$HERE/proguard-coffre.pro" "$A/"
G="$A/build.gradle.kts"
grep -q 'androidx.biometric:biometric' "$G" || sed -i 's#^\(\s*\)implementation("androidx.appcompat:appcompat:[^"]*")#&\n\1implementation("androidx.biometric:biometric:1.1.0")#' "$G"
grep -q 'androidx.biometric:biometric' "$G" || { echo "Dépendance biometric non ajoutée"; exit 1; }
grep -q 'androidx.credentials:credentials' "$G" || sed -i 's#^\(\s*\)implementation("androidx.biometric:biometric:[^"]*")#&\n\1implementation("androidx.credentials:credentials:1.5.0")#' "$G"
grep -q 'androidx.credentials:credentials' "$G" || { echo "Dépendance credentials non ajoutée"; exit 1; }
# Suggestions dans la barre du clavier (Android 11+).
grep -q 'androidx.autofill:autofill' "$G" || sed -i 's#^\(\s*\)implementation("androidx.biometric:biometric:[^"]*")#&\n\1implementation("androidx.autofill:autofill:1.1.0")#' "$G"
grep -q 'androidx.autofill:autofill' "$G" || { echo "Dépendance autofill non ajoutée"; exit 1; }
M="$A/src/main/AndroidManifest.xml"
if ! grep -q CoffreAutofillService "$M"; then
  python3 - "$M" "$HERE/manifest-snippet.xml" <<'PY'
import sys
m, snip = sys.argv[1], open(sys.argv[2]).read()
s = open(m).read()
i = s.rindex("</application>")
open(m, "w").write(s[:i] + snip + "    " + s[i:])
PY
fi
if ! grep -q REQUEST_INSTALL_PACKAGES "$M"; then
  # Permission de lancer l'installeur pour les mises à jour intégrées.
  python3 - "$M" <<'PY'
import sys
m = sys.argv[1]
s = open(m).read()
i = s.index("<application")
open(m, "w").write(s[:i] + '<uses-permission android:name="android.permission.REQUEST_INSTALL_PACKAGES" />\n    ' + s[i:])
PY
fi
if ! grep -q 'com.brave.browser' "$M"; then
  # Navigateurs visibles par l'app (état de « Remplir avec un autre service »).
  python3 - "$M" "$HERE/manifest-queries.xml" <<'PY2'
import sys
m, snip = sys.argv[1], open(sys.argv[2]).read()
s = open(m).read()
i = s.index("<application")
open(m, "w").write(s[:i] + snip + s[i:])
PY2
fi
grep -q CoffreAutofillService "$M"
grep -q 'com.brave.browser' "$M"
grep -q REQUEST_INSTALL_PACKAGES "$M"
grep -q CoffreFileProvider "$M"
grep -q CoffreTile "$M"
grep -q CoffreCredentialService "$M"
echo "Service de saisie automatique, widget et tuile ajoutés."
