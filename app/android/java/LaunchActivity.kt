package fr.orhuk.coffrefort

import android.app.Activity
import android.os.Bundle

/**
 * Activité relais sans interface (widget, tuile) : note l'action demandée
 * pour l'interface (« search » = recherche rapide), puis ouvre l'application.
 */
class LaunchActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val action = intent?.getStringExtra("coffre_action")
        startActivity(CoffreWidget.launchIntent(this, action))
        finish()
    }
}
