# Fonction native appelée par le service de saisie automatique (autofill.rs).
-keep class fr.orhuk.coffrefort.AutofillBridge { *; }
-keepclasseswithmembernames class * { native <methods>; }

# Scan QR (plugin barcode-scanner) : ML Kit trouve ses composants par réflexion
# et R8 les supprimait, d'où un plantage au lancement du scan sur l'APK publié.
-keep class app.tauri.barcodescanner.** { *; }
-keep class com.google.mlkit.** { *; }
-keep class com.google.android.gms.internal.mlkit_vision_barcode.** { *; }
-keep class com.google.android.gms.internal.mlkit_vision_barcode_bundled.** { *; }
-keep class com.google.android.gms.internal.mlkit_vision_common.** { *; }
-keep class com.google.android.gms.internal.mlkit_common.** { *; }
-keep class com.google.firebase.components.** { *; }
-keep class * implements com.google.firebase.components.ComponentRegistrar { *; }
-keep class androidx.camera.** { *; }
-keepattributes *Annotation*,Signature,InnerClasses,EnclosingMethod
-dontwarn com.google.mlkit.**
-dontwarn com.google.android.gms.internal.mlkit_vision_barcode_bundled.**

# Mise à jour intégrée : appelée par JNI depuis autoupdate.rs.
-keep class fr.orhuk.coffrefort.UpdateInstaller { *; }
-keep class androidx.credentials.** { *; }

# Réglage « autre service » des navigateurs : appelé par JNI depuis autofill.rs.
-keep class fr.orhuk.coffrefort.BrowserAutofill { *; }
