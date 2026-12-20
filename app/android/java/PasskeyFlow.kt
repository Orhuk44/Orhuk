package fr.orhuk.coffrefort

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.os.Build
import android.util.Base64
import androidx.annotation.RequiresApi
import androidx.credentials.CreatePublicKeyCredentialRequest
import androidx.credentials.CreatePublicKeyCredentialResponse
import androidx.credentials.GetCredentialResponse
import androidx.credentials.GetPublicKeyCredentialOption
import androidx.credentials.PublicKeyCredential
import androidx.credentials.exceptions.CreateCredentialUnknownException
import androidx.credentials.exceptions.GetCredentialUnknownException
import androidx.credentials.provider.CallingAppInfo
import androidx.credentials.provider.PendingIntentHandler
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.net.URL
import java.security.MessageDigest

/**
 * Fin du parcours d'une clé d'accès Android, une fois le coffre déverrouillé :
 * création, signature, ou liste des clés après « Déverrouiller Coffre-fort ».
 * À appeler hors du fil principal (téléchargements possibles).
 */
@RequiresApi(Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
object PasskeyFlow {
    private const val ALLOWLIST_URL = "https://www.gstatic.com/gpm-passkeys-privileged-apps/apps.json"
    private const val WEEK_MS = 7L * 24 * 3600 * 1000

    /** Liste des navigateurs reconnus (publiée par Google), en cache 7 jours. */
    private fun allowlist(ctx: Context): String {
        val f = File(ctx.filesDir, "privileged-apps.json")
        if (f.exists() && System.currentTimeMillis() - f.lastModified() < WEEK_MS) return f.readText()
        return try {
            val c = URL(ALLOWLIST_URL).openConnection().apply { connectTimeout = 8000; readTimeout = 8000 }
            val txt = c.getInputStream().bufferedReader().use { it.readText() }
            JSONObject(txt) // doit être un JSON valide
            f.writeText(txt)
            txt
        } catch (e: Exception) {
            if (f.exists()) f.readText() else "{\"apps\":[]}"
        }
    }

    private fun hex(b: ByteArray) = b.joinToString(":") { "%02X".format(it) }

    /** Origine et empreintes de l'appelant pour la vérification côté Rust. */
    private fun caller(ctx: Context, app: CallingAppInfo, args: JSONObject): JSONObject {
        val fps = JSONArray()
        val signers = app.signingInfo.apkContentsSigners
        for (s in signers) fps.put(hex(MessageDigest.getInstance("SHA-256").digest(s.toByteArray())))
        args.put("package", app.packageName).put("certFingerprints", fps)
        val origin = try {
            app.getOrigin(allowlist(ctx))
        } catch (e: IllegalStateException) {
            throw IllegalStateException(L.t("Navigateur non reconnu pour les clés d'accès"))
        }
        if (!origin.isNullOrEmpty()) args.put("origin", origin)
        return args
    }

    private fun b64(b: ByteArray?): String = if (b == null) "" else Base64.encodeToString(b, Base64.NO_WRAP)

    /** Renvoie l'intent résultat à donner à setResult(RESULT_OK, …). */
    fun complete(ctx: Context, intent: Intent): Intent {
        val result = Intent()
        when (intent.getStringExtra(CoffreCredentialService.EXTRA_PK)) {
            CoffreCredentialService.PK_CREATE -> {
                try {
                    val req = PendingIntentHandler.retrieveProviderCreateCredentialRequest(intent)
                        ?: throw IllegalStateException(L.t("Demande illisible"))
                    val pk = req.callingRequest as? CreatePublicKeyCredentialRequest
                        ?: throw IllegalStateException(L.t("Demande illisible"))
                    val args = caller(ctx, req.callingAppInfo, JSONObject().put("requestJson", pk.requestJson).put("clientDataHash", b64(pk.clientDataHash)))
                    val out = AutofillBridge.obj(ctx, "passkey_create", args)
                    PendingIntentHandler.setCreateCredentialResponse(result, CreatePublicKeyCredentialResponse(out.toString()))
                    CoffreAutofillService.toast(ctx, L.t("Clé d'accès enregistrée dans Coffre-fort"))
                } catch (e: Exception) {
                    PendingIntentHandler.setCreateCredentialException(result, CreateCredentialUnknownException(e.message))
                }
            }
            CoffreCredentialService.PK_GET -> {
                try {
                    val req = PendingIntentHandler.retrieveProviderGetCredentialRequest(intent)
                        ?: throw IllegalStateException(L.t("Demande illisible"))
                    val opt = req.credentialOptions.filterIsInstance<GetPublicKeyCredentialOption>().firstOrNull()
                        ?: throw IllegalStateException(L.t("Demande illisible"))
                    val args = caller(
                        ctx, req.callingAppInfo,
                        JSONObject()
                            .put("requestJson", opt.requestJson)
                            .put("clientDataHash", b64(opt.clientDataHash))
                            .put("credentialId", intent.getStringExtra(CoffreCredentialService.EXTRA_CRED) ?: ""),
                    )
                    val out = AutofillBridge.obj(ctx, "passkey_get", args)
                    PendingIntentHandler.setGetCredentialResponse(result, GetCredentialResponse(PublicKeyCredential(out.toString())))
                } catch (e: Exception) {
                    PendingIntentHandler.setGetCredentialException(result, GetCredentialUnknownException(e.message))
                }
            }
            else -> {
                // Après « Déverrouiller Coffre-fort » : proposer les clés.
                val begin = PendingIntentHandler.retrieveBeginGetCredentialRequest(intent)
                if (begin != null) {
                    PendingIntentHandler.setBeginGetCredentialResponse(result, CoffreCredentialService.entries(ctx, begin))
                }
            }
        }
        return result
    }
}
