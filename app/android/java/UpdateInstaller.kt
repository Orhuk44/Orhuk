package fr.orhuk.coffrefort

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.core.content.FileProvider
import java.io.File

/** Partage de l'APK téléchargé avec l'installeur d'Android (voir res/xml/coffre_maj_paths.xml). */
class CoffreFileProvider : FileProvider()

/** Mise à jour : ouvre l'installeur d'Android sur l'APK préparé par autoupdate.rs. */
object UpdateInstaller {
    /** Renvoie "ok", "permission" (réglage d'Android ouvert) ou un message d'erreur. */
    @JvmStatic
    fun install(ctx: Context, path: String): String = try {
        val dir = File(ctx.cacheDir, "maj").canonicalPath + File.separator
        val apk = File(path)
        if (!apk.canonicalPath.startsWith(dir) || !apk.isFile) {
            "fichier de mise à jour introuvable"
        } else if (Build.VERSION.SDK_INT >= 26 && !ctx.packageManager.canRequestPackageInstalls()) {
            // Première fois : Android demande d'autoriser Coffre-fort à installer des applications.
            ctx.startActivity(
                Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:" + ctx.packageName))
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            )
            "permission"
        } else {
            val uri = FileProvider.getUriForFile(ctx, ctx.packageName + ".maj", apk)
            ctx.startActivity(
                Intent(Intent.ACTION_VIEW)
                    .setDataAndType(uri, "application/vnd.android.package-archive")
                    .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
            )
            "ok"
        }
    } catch (e: Exception) {
        e.message ?: e.toString()
    }
}
