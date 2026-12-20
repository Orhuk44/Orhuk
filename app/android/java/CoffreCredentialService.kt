package fr.orhuk.coffrefort

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.CancellationSignal
import android.os.OutcomeReceiver
import androidx.annotation.RequiresApi
import androidx.credentials.exceptions.ClearCredentialException
import androidx.credentials.exceptions.CreateCredentialException
import androidx.credentials.exceptions.CreateCredentialUnknownException
import androidx.credentials.exceptions.GetCredentialException
import androidx.credentials.exceptions.GetCredentialUnknownException
import androidx.credentials.provider.AuthenticationAction
import androidx.credentials.provider.BeginCreateCredentialRequest
import androidx.credentials.provider.BeginCreateCredentialResponse
import androidx.credentials.provider.BeginCreatePublicKeyCredentialRequest
import androidx.credentials.provider.BeginGetCredentialRequest
import androidx.credentials.provider.BeginGetCredentialResponse
import androidx.credentials.provider.BeginGetPublicKeyCredentialOption
import androidx.credentials.provider.CreateEntry
import androidx.credentials.provider.CredentialProviderService
import androidx.credentials.provider.ProviderClearCredentialStateRequest
import androidx.credentials.provider.PublicKeyCredentialEntry
import org.json.JSONArray
import org.json.JSONObject

/**
 * Fournisseur de clés d'accès (passkeys) pour le Gestionnaire d'identifiants
 * d'Android 14+. Les clés sont celles du coffre (synchronisées avec le PC et
 * l'extension). La création et la signature se font dans [AutofillActivity]
 * (mode passkey), après déverrouillage ; voir app/src-tauri/src/android_passkey.rs.
 */
@RequiresApi(Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
class CoffreCredentialService : CredentialProviderService() {

    companion object {
        const val EXTRA_PK = "coffre.pk"
        const val EXTRA_CRED = "coffre.cred"
        const val PK_CREATE = "create"
        const val PK_GET = "get"
        const val PK_UNLOCK = "unlock"
        private var code = 7000

        fun intentFor(ctx: Context, op: String, cred: String = ""): PendingIntent {
            val i = Intent(ctx, AutofillActivity::class.java)
                .putExtra(AutofillActivity.EXTRA_MODE, AutofillActivity.MODE_PASSKEY)
                .putExtra(EXTRA_PK, op)
                .putExtra(EXTRA_CRED, cred)
            code += 1
            return PendingIntent.getActivity(ctx, code, i, PendingIntent.FLAG_MUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        }

        /** Clés du coffre pour chaque demande (coffre déverrouillé). */
        fun entries(ctx: Context, request: BeginGetCredentialRequest): BeginGetCredentialResponse {
            val b = BeginGetCredentialResponse.Builder()
            for (opt in request.beginGetCredentialOptions) {
                if (opt !is BeginGetPublicKeyCredentialOption) continue
                val req = JSONObject(opt.requestJson)
                val allow = JSONArray()
                val ac = req.optJSONArray("allowCredentials")
                if (ac != null) for (i in 0 until ac.length()) allow.put(ac.getJSONObject(i).optString("id"))
                val list = AutofillBridge.run(ctx, "passkey_list", JSONObject().put("rpId", req.optString("rpId")).put("allow", allow)) as JSONArray
                for (i in 0 until list.length()) {
                    val p = list.getJSONObject(i)
                    val user = p.optString("userName").ifEmpty { p.optString("title") }
                    b.addCredentialEntry(
                        PublicKeyCredentialEntry.Builder(ctx, user, intentFor(ctx, PK_GET, p.getString("credentialId")), opt)
                            .setDisplayName(p.optString("displayName").ifEmpty { p.optString("title") })
                            .build()
                    )
                }
            }
            return b.build()
        }
    }

    override fun onBeginCreateCredentialRequest(
        request: BeginCreateCredentialRequest,
        cancellationSignal: CancellationSignal,
        callback: OutcomeReceiver<BeginCreateCredentialResponse, CreateCredentialException>,
    ) {
        if (request !is BeginCreatePublicKeyCredentialRequest) {
            callback.onError(CreateCredentialUnknownException(L.t("Coffre-fort ne gère ici que les clés d'accès")))
            return
        }
        val entry = CreateEntry.Builder("Coffre-fort", intentFor(this, PK_CREATE))
            .setDescription(L.t("Enregistrer la clé d'accès dans Coffre-fort"))
            .build()
        callback.onResult(BeginCreateCredentialResponse.Builder().addCreateEntry(entry).build())
    }

    override fun onBeginGetCredentialRequest(
        request: BeginGetCredentialRequest,
        cancellationSignal: CancellationSignal,
        callback: OutcomeReceiver<BeginGetCredentialResponse, GetCredentialException>,
    ) {
        try {
            if (request.beginGetCredentialOptions.none { it is BeginGetPublicKeyCredentialOption }) {
                callback.onResult(BeginGetCredentialResponse.Builder().build()); return
            }
            val status = AutofillBridge.obj(this, "status")
            if (!status.optBoolean("exists")) {
                callback.onResult(BeginGetCredentialResponse.Builder().build()); return
            }
            if (!status.optBoolean("unlocked")) {
                callback.onResult(
                    BeginGetCredentialResponse.Builder()
                        .addAuthenticationAction(AuthenticationAction(L.t("Déverrouiller Coffre-fort"), intentFor(this, PK_UNLOCK)))
                        .build()
                )
                return
            }
            callback.onResult(entries(this, request))
        } catch (e: Exception) {
            callback.onError(GetCredentialUnknownException(e.message))
        }
    }

    override fun onClearCredentialStateRequest(
        request: ProviderClearCredentialStateRequest,
        cancellationSignal: CancellationSignal,
        callback: OutcomeReceiver<Void?, ClearCredentialException>,
    ) {
        callback.onResult(null)
    }
}
