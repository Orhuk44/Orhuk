# Fonction native appelée par le service de saisie automatique (autofill.rs).
-keep class fr.orhuk.coffrefort.AutofillBridge { *; }
-keepclasseswithmembernames class * { native <methods>; }
