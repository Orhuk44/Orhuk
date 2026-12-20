package fr.orhuk.coffrefort

import android.content.Context
import android.content.Intent
import android.net.Uri
import org.json.JSONArray
import org.json.JSONObject

/**
 * Navigateurs Chromium (Chrome, Brave, Edge…) : depuis 2025 ils ne passent plus par le
 * mode de compatibilité d'Android. Ils n'appellent le service de saisie automatique que
 * si l'option « Remplir avec un autre service » est choisie dans leurs propres paramètres.
 * Chrome et Brave exposent l'état de cette option et un raccourci vers leur écran de réglage.
 */
object BrowserAutofill {
    private val BROWSERS = listOf(
        "com.brave.browser" to "Brave",
        "com.brave.browser_beta" to "Brave Beta",
        "com.android.chrome" to "Chrome",
        "com.chrome.beta" to "Chrome Beta",
        "com.microsoft.emmx" to "Edge",
        "com.vivaldi.browser" to "Vivaldi",
        "com.opera.browser" to "Opera",
        "com.sec.android.app.sbrowser" to "Samsung Internet",
        "com.kiwibrowser.browser" to "Kiwi",
        "com.duckduckgo.mobile.android" to "DuckDuckGo",
    )

    private fun installed(ctx: Context, pkg: String): Boolean = try {
        @Suppress("DEPRECATION")
        ctx.packageManager.getPackageInfo(pkg, 0)
        true
    } catch (e: Exception) {
        false
    }

    /** "on", "off" ou "unknown" (le navigateur ne donne pas l'information). */
    private fun state(ctx: Context, pkg: String): String = try {
        val uri = Uri.parse("content://$pkg.AutofillThirdPartyModeContentProvider/autofill_third_party_mode")
        ctx.contentResolver.query(uri, arrayOf("autofill_third_party_state"), null, null, null).use { c ->
            if (c == null || !c.moveToFirst()) "unknown"
            else if (c.getInt(c.getColumnIndexOrThrow("autofill_third_party_state")) == 1) "on" else "off"
        }
    } catch (e: Exception) {
        "unknown"
    }

    private fun settingsIntent(pkg: String): Intent =
        Intent(Intent.ACTION_APPLICATION_PREFERENCES)
            .addCategory(Intent.CATEGORY_DEFAULT)
            .addCategory(Intent.CATEGORY_APP_BROWSER)
            .addCategory(Intent.CATEGORY_PREFERENCE)
            .setPackage(pkg)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)

    /** Liste JSON des navigateurs installés : nom, paquet, état, raccourci disponible. */
    @JvmStatic
    fun status(ctx: Context): String {
        val out = JSONArray()
        for ((pkg, name) in BROWSERS) {
            if (!installed(ctx, pkg)) continue
            @Suppress("DEPRECATION")
            val direct = ctx.packageManager.queryIntentActivities(settingsIntent(pkg), 0).isNotEmpty()
            out.put(JSONObject().put("package", pkg).put("name", name).put("state", state(ctx, pkg)).put("direct", direct))
        }
        return out.toString()
    }

    /** Ouvre l'écran de saisie automatique du navigateur, sinon le navigateur lui-même. Renvoie "ok", "app" ou une erreur. */
    @JvmStatic
    fun open(ctx: Context, pkg: String): String = try {
        if (BROWSERS.none { it.first == pkg }) {
            "navigateur inconnu"
        } else try {
            ctx.startActivity(settingsIntent(pkg))
            "ok"
        } catch (e: Exception) {
            val launch = ctx.packageManager.getLaunchIntentForPackage(pkg) ?: throw e
            ctx.startActivity(launch.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            "app"
        }
    } catch (e: Exception) {
        e.message ?: e.toString()
    }
}
