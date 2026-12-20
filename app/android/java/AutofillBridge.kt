package fr.orhuk.coffrefort

import android.content.Context
import org.json.JSONObject

/** Appels vers le code Rust du coffre (voir app/src-tauri/src/autofill.rs). */
object AutofillBridge {
    init {
        System.loadLibrary("coffre_fort_lib")
    }

    @JvmStatic
    external fun call(dataDir: String, method: String, args: String): String

    /** Renvoie la valeur `ok`, ou lève une exception avec le message d'erreur. */
    fun run(ctx: Context, method: String, args: JSONObject = JSONObject()): Any {
        val out = JSONObject(call(ctx.applicationInfo.dataDir, method, args.toString()))
        if (out.has("err")) throw IllegalStateException(out.getString("err"))
        return out.get("ok")
    }

    fun obj(ctx: Context, method: String, args: JSONObject = JSONObject()): JSONObject =
        run(ctx, method, args) as JSONObject
}

/** Textes de la saisie automatique : français si le téléphone est en français, sinon anglais. */
object L {
    private val fr = java.util.Locale.getDefault().language == "fr"
    private val en = mapOf(
        "Erreur" to "Error",
        "Aucun coffre sur ce téléphone : ouvre d'abord l'application Coffre-fort." to "No vault on this phone: open the Coffre-fort app first.",
        "Enregistrer l'identifiant" to "Save the login",
        "Déverrouiller pour remplir" to "Unlock to fill",
        "Utiliser l'empreinte" to "Use fingerprint",
        "Code PIN" to "PIN code",
        "Déverrouiller avec le PIN" to "Unlock with PIN",
        "ou avec le mot de passe maître :" to "or with the master password:",
        "Mot de passe maître" to "Master password",
        "Code 2FA (6 chiffres)" to "2FA code (6 digits)",
        "Déverrouiller" to "Unlock",
        "Annuler" to "Cancel",
        "Vérification…" to "Checking…",
        "Empreinte non configurée" to "Fingerprint not set up",
        "Empreinte refusée" to "Fingerprint rejected",
        "Remplir un identifiant" to "Fill a login",
        "Utiliser le mot de passe" to "Use password",
        "Rechercher dans le coffre" to "Search the vault",
        "Aucun identifiant pour cette app. Recherche-le ci-dessus : il sera associé à l'app pour la prochaine fois." to "No login for this app. Search for it above: it will be linked to the app next time.",
        "Aucun résultat." to "No results.",
        "Autres résultats" to "Other results",
        "Code 2FA copié : colle-le à l'étape suivante" to "2FA code copied: paste it at the next step",
        "Mot de passe mis à jour dans Coffre-fort" to "Password updated in Coffre-fort",
        "Identifiant enregistré dans Coffre-fort" to "Login saved in Coffre-fort",
        "Fermer" to "Close",
        "Coffre-fort : choisir un identifiant" to "Coffre-fort: choose a login",
        "Coffre-fort : autre identifiant…" to "Coffre-fort: another login…",
        "Déverrouiller Coffre-fort" to "Unlock Coffre-fort",
        "Formulaire illisible" to "Unreadable form",
        "Ouvre et déverrouille Coffre-fort pour enregistrer cet identifiant" to "Open and unlock Coffre-fort to save this login",
        "Remplir : " to "Fill: ",
        "Empreinte indisponible : utilise le mot de passe" to "Fingerprint unavailable: use the password",
        "Rechercher" to "Search",
        "Générer" to "Generate",
        "Verrouiller" to "Lock",
        "Mot de passe fort copié" to "Strong password copied",
        "Coffre verrouillé" to "Vault locked",
        "Recherche rapide dans le coffre" to "Quick vault search",
        "Coffre-fort ne gère ici que les clés d'accès" to "Coffre-fort only handles passkeys here",
        "Enregistrer la clé d'accès dans Coffre-fort" to "Save the passkey in Coffre-fort",
        "Clé d'accès enregistrée dans Coffre-fort" to "Passkey saved in Coffre-fort",
        "Navigateur non reconnu pour les clés d'accès" to "Browser not recognized for passkeys",
        "Demande illisible" to "Unreadable request",
        "Utiliser une clé d'accès" to "Use a passkey",
    )

    fun t(s: String): String = if (fr) s else en[s] ?: s
}
