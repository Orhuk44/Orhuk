package fr.orhuk.coffrefort

import android.app.PendingIntent
import android.os.Build
import android.service.quicksettings.Tile
import android.service.quicksettings.TileService

/** Tuile des réglages rapides : ouvre Coffre-fort directement sur la recherche. */
class CoffreTile : TileService() {
    override fun onStartListening() {
        qsTile?.let {
            it.state = Tile.STATE_INACTIVE
            it.label = "Coffre-fort"
            if (Build.VERSION.SDK_INT >= 29) it.subtitle = L.t("Rechercher")
            it.contentDescription = L.t("Recherche rapide dans le coffre")
            it.updateTile()
        }
    }

    override fun onClick() {
        val intent = android.content.Intent(this, LaunchActivity::class.java).putExtra("coffre_action", "search").addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK)
        if (Build.VERSION.SDK_INT >= 34) {
            val pi = PendingIntent.getActivity(this, 10, intent, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
            startActivityAndCollapse(pi)
        } else {
            @Suppress("DEPRECATION")
            startActivityAndCollapse(intent)
        }
    }
}
