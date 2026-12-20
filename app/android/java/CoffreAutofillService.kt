package fr.orhuk.coffrefort

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.CancellationSignal
import android.service.autofill.AutofillService
import android.service.autofill.Dataset
import android.service.autofill.FillCallback
import android.service.autofill.FillRequest
import android.service.autofill.FillResponse
import android.service.autofill.InlinePresentation
import android.service.autofill.SaveCallback
import android.service.autofill.SaveInfo
import android.service.autofill.SaveRequest
import android.view.autofill.AutofillId
import android.view.autofill.AutofillValue
import android.graphics.drawable.Icon
import android.widget.RemoteViews
import android.widget.inline.InlinePresentationSpec
import androidx.autofill.inline.UiVersions
import androidx.autofill.inline.v1.InlineSuggestionUi
import android.widget.Toast
import androidx.annotation.RequiresApi
import org.json.JSONObject

/**
 * Service de saisie automatique d'Android.
 *
 * Coffre déverrouillé : propose directement les identifiants qui correspondent
 * à l'app ou au site. Coffre verrouillé : propose « Déverrouiller Coffre-fort »,
 * qui ouvre [AutofillActivity] (empreinte, PIN ou mot de passe maître).
 */
@RequiresApi(Build.VERSION_CODES.O)
class CoffreAutofillService : AutofillService() {

    override fun onFillRequest(request: FillRequest, cancellationSignal: CancellationSignal, callback: FillCallback) {
        val form = try {
            StructureParser.parse(request.fillContexts.last().structure)
        } catch (e: Exception) {
            callback.onSuccess(null); return
        }
        if (form.isEmpty || form.packageName == packageName) {
            callback.onSuccess(null); return
        }
        try {
            val status = AutofillBridge.obj(this, "status")
            if (!status.optBoolean("exists")) {
                callback.onSuccess(null); return
            }
            val builder = FillResponse.Builder()
            val inline = Inline(request)
            if (status.optBoolean("unlocked")) {
                val found = AutofillBridge.obj(this, "search", target(form))
                val matches = found.getJSONArray("matches")
                // Une place est gardée pour « autre identifiant » dans la barre du clavier.
                val count = minOf(matches.length(), 5, maxOf(inline.max - 1, 1))
                for (i in 0 until count) {
                    val m = matches.getJSONObject(i)
                    val creds = AutofillBridge.obj(this, "fill", JSONObject().put("id", m.getString("id")))
                    val text = label(m)
                    builder.addDataset(dataset(this, form.username, form.password, creds, text, inline.at(this, i, text)))
                }
                val text = if (count == 0) L.t("Coffre-fort : choisir un identifiant") else L.t("Coffre-fort : autre identifiant…")
                builder.addDataset(authDataset(form, text, 1, inline.at(this, count, text)))
            } else {
                val text = L.t("Déverrouiller Coffre-fort")
                builder.addDataset(authDataset(form, text, 0, inline.at(this, 0, text)))
            }
            if (form.password != null) {
                var type = SaveInfo.SAVE_DATA_TYPE_PASSWORD
                if (form.username != null) type = type or SaveInfo.SAVE_DATA_TYPE_USERNAME
                builder.setSaveInfo(SaveInfo.Builder(type, form.ids).build())
            }
            callback.onSuccess(builder.build())
        } catch (e: Exception) {
            callback.onSuccess(null)
        }
    }

    override fun onSaveRequest(request: SaveRequest, callback: SaveCallback) {
        val form = try {
            StructureParser.parse(request.fillContexts.last().structure)
        } catch (e: Exception) {
            callback.onFailure(L.t("Formulaire illisible")); return
        }
        if (form.passwordValue.isEmpty()) {
            callback.onSuccess(); return
        }
        val args = target(form).put("username", form.usernameValue).put("password", form.passwordValue)
        try {
            val status = AutofillBridge.obj(this, "status")
            if (status.optBoolean("unlocked")) {
                val r = AutofillBridge.obj(this, "save", args)
                if (!r.optBoolean("unchanged")) {
                    toast(this, if (r.optBoolean("updated")) L.t("Mot de passe mis à jour dans Coffre-fort") else L.t("Identifiant enregistré dans Coffre-fort"))
                }
                callback.onSuccess(); return
            }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                // Coffre verrouillé : la fenêtre demande le déverrouillage puis enregistre.
                AutofillActivity.pendingSave = args
                val intent = Intent(this, AutofillActivity::class.java)
                    .putExtra(AutofillActivity.EXTRA_MODE, AutofillActivity.MODE_SAVE)
                    .putExtra(AutofillActivity.EXTRA_PACKAGE, form.packageName)
                    .putExtra(AutofillActivity.EXTRA_DOMAIN, form.webDomain)
                val pi = PendingIntent.getActivity(this, 2, intent, PendingIntent.FLAG_CANCEL_CURRENT or mutableFlag())
                callback.onSuccess(pi.intentSender)
            } else {
                callback.onFailure(L.t("Ouvre et déverrouille Coffre-fort pour enregistrer cet identifiant"))
            }
        } catch (e: Exception) {
            callback.onFailure(e.message ?: L.t("Erreur"))
        }
    }

    private fun authDataset(form: ParsedForm, text: String, code: Int, inline: InlinePresentation?): Dataset {
        val intent = Intent(this, AutofillActivity::class.java)
            .putExtra(AutofillActivity.EXTRA_MODE, AutofillActivity.MODE_FILL)
            .putExtra(AutofillActivity.EXTRA_PACKAGE, form.packageName)
            .putExtra(AutofillActivity.EXTRA_DOMAIN, form.webDomain)
            .putExtra(AutofillActivity.EXTRA_USER_ID, form.username)
            .putExtra(AutofillActivity.EXTRA_PASS_ID, form.password)
        val pi = PendingIntent.getActivity(this, 1000 + code, intent, PendingIntent.FLAG_CANCEL_CURRENT or mutableFlag())
        val views = presentation(this, text)
        @Suppress("DEPRECATION")
        val b = Dataset.Builder(views)
        // Valeurs vides : la fenêtre renvoie l'identifiant choisi.
        for (id in form.ids) {
            @Suppress("DEPRECATION")
            b.setValue(id, null, views)
        }
        if (inline != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            @Suppress("DEPRECATION")
            b.setInlinePresentation(inline)
        }
        b.setAuthentication(pi.intentSender)
        return b.build()
    }

    companion object {
        fun target(form: ParsedForm): JSONObject =
            JSONObject().put("package", form.packageName).put("domain", form.webDomain)

        fun label(m: JSONObject): String {
            val user = m.optString("username")
            return if (user.isEmpty()) m.optString("title") else "${m.optString("title")} · $user"
        }

        fun mutableFlag(): Int = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) PendingIntent.FLAG_MUTABLE else 0

        fun presentation(ctx: Context, text: String): RemoteViews {
            // Mise en page à couleurs fixes : simple_list_item_1 prenait la couleur de texte
            // du thème de l'app (blanc) sur la liste claire de Brave/Chrome.
            val v = RemoteViews(ctx.packageName, R.layout.coffre_autofill_item)
            v.setTextViewText(R.id.coffre_autofill_text, text)
            return v
        }

        @Suppress("DEPRECATION")
        fun dataset(ctx: Context, userId: AutofillId?, passId: AutofillId?, creds: JSONObject, text: String, inline: InlinePresentation? = null): Dataset {
            val views = presentation(ctx, text)
            val b = Dataset.Builder(views)
            if (inline != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) b.setInlinePresentation(inline)
            if (userId != null) b.setValue(userId, AutofillValue.forText(creds.optString("username")), views)
            if (passId != null) b.setValue(passId, AutofillValue.forText(creds.optString("password")), views)
            return b.build()
        }

        fun toast(ctx: Context, text: String) {
            android.os.Handler(android.os.Looper.getMainLooper()).post {
                Toast.makeText(ctx.applicationContext, text, Toast.LENGTH_SHORT).show()
            }
        }
    }
}

/**
 * Suggestions dans la barre du clavier (Android 11+, claviers comme Gboard ou Samsung).
 * Le clavier les propose à chaque fois que le champ reprend le focus, même quand la
 * liste déroulante n'est plus réaffichée (Brave, Chrome).
 */
class Inline(request: FillRequest) {
    private val specs: List<InlinePresentationSpec> =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) request.inlineSuggestionsRequest?.inlinePresentationSpecs ?: emptyList() else emptyList()

    /** Nombre de suggestions accepté par le clavier (5 sans clavier compatible). */
    val max: Int =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R && specs.isNotEmpty()) request.inlineSuggestionsRequest!!.maxSuggestionCount else 5

    fun at(ctx: Context, index: Int, text: String): InlinePresentation? {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R || specs.isEmpty() || index >= max) return null
        return try {
            val spec = specs[minOf(index, specs.size - 1)]
            if (!UiVersions.getVersions(spec.style).contains(UiVersions.INLINE_UI_VERSION_1)) return null
            val attribution = PendingIntent.getActivity(
                ctx, 3000, Intent(ctx, AutofillActivity::class.java), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
            )
            val slice = InlineSuggestionUi.newContentBuilder(attribution)
                .setTitle(text)
                .setContentDescription(text)
                .setStartIcon(Icon.createWithResource(ctx, R.drawable.coffre_tile))
                .build()
                .slice
            InlinePresentation(slice, spec, false)
        } catch (e: Exception) {
            null
        }
    }
}
