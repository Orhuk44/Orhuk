package fr.orhuk.coffrefort

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ClipData
import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.PersistableBundle
import android.widget.RemoteViews
import android.widget.Toast
import java.io.File
import java.security.SecureRandom

/**
 * Widget de l'écran d'accueil : recherche rapide dans le coffre, mot de passe
 * fort généré et copié en un geste, verrouillage immédiat.
 */
class CoffreWidget : AppWidgetProvider() {
    companion object {
        const val GENERATE = "fr.orhuk.coffrefort.widget.GENERATE"
        const val LOCK = "fr.orhuk.coffrefort.widget.LOCK"

        /** Ouvre l'application ; `action` est lu par l'interface au démarrage. */
        fun launchIntent(context: Context, action: String?): Intent {
            if (action != null) {
                try { File(context.applicationInfo.dataDir, "action.txt").writeText(action) } catch (_: Exception) {}
            }
            val i = context.packageManager.getLaunchIntentForPackage(context.packageName) ?: Intent()
            i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP)
            return i
        }

        /** Mot de passe de 20 caractères sans caractères ambigus. */
        fun strongPassword(length: Int = 20): String {
            val lower = "abcdefghijkmnpqrstuvwxyz"
            val upper = "ABCDEFGHJKLMNPQRSTUVWXYZ"
            val digits = "23456789"
            val symbols = "!@#$%^&*-_=+?"
            val all = lower + upper + digits + symbols
            val rnd = SecureRandom()
            while (true) {
                val p = CharArray(length) { all[rnd.nextInt(all.length)] }
                val s = String(p)
                if (s.any { it in lower } && s.any { it in upper } && s.any { it in digits } && s.any { it in symbols }) return s
            }
        }

        fun copySecret(context: Context, text: String) {
            val cm = context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
            val clip = ClipData.newPlainText("Coffre-fort", text)
            // Android 13+ : masque l'aperçu du presse-papier.
            val extras = PersistableBundle()
            extras.putBoolean(if (Build.VERSION.SDK_INT >= 33) ClipDescription.EXTRA_IS_SENSITIVE else "android.content.extra.IS_SENSITIVE", true)
            clip.description.extras = extras
            cm.setPrimaryClip(clip)
        }
    }

    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        for (id in ids) manager.updateAppWidget(id, views(context))
    }

    private fun views(context: Context): RemoteViews {
        val v = RemoteViews(context.packageName, R.layout.coffre_widget)
        val flags = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        v.setTextViewText(R.id.cw_search, "🔍  " + L.t("Rechercher"))
        v.setTextViewText(R.id.cw_generate, "🎲  " + L.t("Générer"))
        v.setTextViewText(R.id.cw_lock, "🔒")
        v.setContentDescription(R.id.cw_lock, L.t("Verrouiller"))
        val search = Intent(context, LaunchActivity::class.java).putExtra("coffre_action", "search").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        v.setOnClickPendingIntent(R.id.cw_search, PendingIntent.getActivity(context, 1, search, flags))
        v.setOnClickPendingIntent(R.id.cw_title, PendingIntent.getActivity(context, 2, launchIntent(context, null), flags))
        val self = ComponentName(context, CoffreWidget::class.java)
        v.setOnClickPendingIntent(R.id.cw_generate, PendingIntent.getBroadcast(context, 3, Intent(GENERATE).setComponent(self), flags))
        v.setOnClickPendingIntent(R.id.cw_lock, PendingIntent.getBroadcast(context, 4, Intent(LOCK).setComponent(self), flags))
        return v
    }

    override fun onReceive(context: Context, intent: Intent) {
        super.onReceive(context, intent)
        when (intent.action) {
            GENERATE -> {
                copySecret(context, strongPassword())
                Toast.makeText(context, L.t("Mot de passe fort copié"), Toast.LENGTH_SHORT).show()
            }
            LOCK -> {
                try { AutofillBridge.call(context.applicationInfo.dataDir, "lock", "{}") } catch (_: Throwable) {}
                Toast.makeText(context, L.t("Coffre verrouillé"), Toast.LENGTH_SHORT).show()
            }
        }
    }
}
