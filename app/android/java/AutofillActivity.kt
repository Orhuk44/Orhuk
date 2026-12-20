package fr.orhuk.coffrefort

import android.app.Activity
import android.content.ClipData
import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.Intent
import android.graphics.Color
import android.graphics.Typeface
import android.os.Build
import android.os.Bundle
import android.os.PersistableBundle
import android.security.keystore.KeyProperties
import android.text.Editable
import android.text.InputType
import android.text.TextWatcher
import android.util.Base64
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.WindowManager
import android.view.autofill.AutofillId
import android.view.autofill.AutofillManager
import android.view.inputmethod.EditorInfo
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import androidx.annotation.RequiresApi
import androidx.appcompat.app.AppCompatActivity
import androidx.biometric.BiometricPrompt
import androidx.core.content.ContextCompat
import org.json.JSONArray
import org.json.JSONObject
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Fenêtre ouverte par le service de saisie automatique : déverrouille le coffre
 * (empreinte, PIN ou mot de passe maître), puis laisse choisir l'identifiant à
 * remplir ou enregistre celui qui vient d'être saisi.
 */
@RequiresApi(Build.VERSION_CODES.O)
class AutofillActivity : AppCompatActivity() {

    companion object {
        const val EXTRA_MODE = "coffre.mode"
        const val EXTRA_PACKAGE = "coffre.package"
        const val EXTRA_DOMAIN = "coffre.domain"
        const val EXTRA_USER_ID = "coffre.user"
        const val EXTRA_PASS_ID = "coffre.pass"
        const val MODE_FILL = "fill"
        const val MODE_SAVE = "save"
        const val MODE_PASSKEY = "passkey"

        /** Identifiant à enregistrer (gardé en mémoire seulement, jamais dans l'intent). */
        @Volatile
        var pendingSave: JSONObject? = null

        // Clé du Keystore créée par le plugin biometric de Tauri (voir biometric.rs).
        private const val KEY_ALIAS = "tauri-plugin-biometric-key"
    }

    private val bg = Color.parseColor("#14161c")
    private val card = Color.parseColor("#1f232c")
    private val fg = Color.parseColor("#e8eaf0")
    private val muted = Color.parseColor("#9aa1b2")
    private val accent = Color.parseColor("#4f8cff")
    private val danger = Color.parseColor("#ff6b6b")

    private lateinit var root: LinearLayout
    private var mode = MODE_FILL
    private var pkg = ""
    private var domain = ""
    private var userId: AutofillId? = null
    private var passId: AutofillId? = null
    private var bioTried = false
    private var unlockedHere = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.setFlags(WindowManager.LayoutParams.FLAG_SECURE, WindowManager.LayoutParams.FLAG_SECURE)
        mode = intent.getStringExtra(EXTRA_MODE) ?: MODE_FILL
        pkg = intent.getStringExtra(EXTRA_PACKAGE) ?: ""
        domain = intent.getStringExtra(EXTRA_DOMAIN) ?: ""
        @Suppress("DEPRECATION")
        userId = intent.getParcelableExtra(EXTRA_USER_ID)
        @Suppress("DEPRECATION")
        passId = intent.getParcelableExtra(EXTRA_PASS_ID)
        if (mode == MODE_SAVE && pendingSave == null) {
            finish(); return
        }

        root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(20), dp(28), dp(20), dp(20))
        }
        val scroll = ScrollView(this).apply {
            setBackgroundColor(bg)
            isFillViewport = true
            addView(root)
        }
        setContentView(scroll)
        refresh()
    }

    private fun target(): JSONObject = JSONObject().put("package", pkg).put("domain", domain)

    private fun refresh() {
        val status = try {
            AutofillBridge.obj(this, "status")
        } catch (e: Exception) {
            showError(e.message ?: L.t("Erreur")); return
        }
        if (!status.optBoolean("exists")) {
            showError(L.t("Aucun coffre sur ce téléphone : ouvre d'abord l'application Coffre-fort."))
            return
        }
        if (!status.optBoolean("unlocked")) {
            showUnlock(status)
        } else if (mode == MODE_PASSKEY) {
            if (unlockedHere || intent.getStringExtra(CoffreCredentialService.EXTRA_PK) == CoffreCredentialService.PK_UNLOCK) finishPasskey() else verifyThenPasskey()
        } else if (mode == MODE_SAVE) {
            doSave()
        } else {
            showPicker("")
        }
    }

    // ---------- Déverrouillage ----------

    private fun showUnlock(status: JSONObject) {
        root.removeAllViews()
        header(if (mode == MODE_SAVE) L.t("Enregistrer l'identifiant") else L.t("Déverrouiller pour remplir"))
        val error = text("", 14f, danger)
        val bio = status.optString("bio", "")
        if (bio.isNotEmpty() && bio != "null") {
            root.addView(button(L.t("Utiliser l'empreinte"), true) { startBiometric(bio, error) })
            if (!bioTried) {
                bioTried = true
                root.post { startBiometric(bio, error) }
            }
        }
        val usePin = status.optBoolean("pin")
        if (usePin) {
            val pin = field(L.t("Code PIN"), InputType.TYPE_CLASS_NUMBER or InputType.TYPE_NUMBER_VARIATION_PASSWORD)
            root.addView(pin)
            root.addView(button(L.t("Déverrouiller avec le PIN"), bio.isEmpty() || bio == "null") {
                runUnlock("unlock_pin", JSONObject().put("pin", pin.text.toString()), error)
            })
            pin.setOnEditorActionListener { _, a, _ ->
                if (a == EditorInfo.IME_ACTION_DONE) runUnlock("unlock_pin", JSONObject().put("pin", pin.text.toString()), error)
                false
            }
            root.addView(text(L.t("ou avec le mot de passe maître :"), 13f, muted).apply { setPadding(0, dp(18), 0, 0) })
        }
        val pw = field(L.t("Mot de passe maître"), InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_PASSWORD)
        root.addView(pw)
        val totp = if (status.optBoolean("totp")) field(L.t("Code 2FA (6 chiffres)"), InputType.TYPE_CLASS_NUMBER).also { root.addView(it) } else null
        root.addView(button(L.t("Déverrouiller"), !usePin && (bio.isEmpty() || bio == "null")) {
            val args = JSONObject().put("password", pw.text.toString())
            if (totp != null) args.put("totp", totp.text.toString())
            runUnlock("unlock", args, error)
        })
        root.addView(error)
        root.addView(button(L.t("Annuler"), false) { cancel() })
        if (!usePin && (bio.isEmpty() || bio == "null")) pw.requestFocus()
    }

    private fun runUnlock(method: String, args: JSONObject, error: TextView) {
        error.text = L.t("Vérification…")
        error.setTextColor(muted)
        Thread {
            val msg = try {
                AutofillBridge.run(this, method, args); null
            } catch (e: Exception) {
                e.message ?: L.t("Erreur")
            }
            runOnUiThread {
                if (msg == null) { unlockedHere = true; refresh() } else {
                    error.text = msg
                    error.setTextColor(danger)
                }
            }
        }.start()
    }

    private fun startBiometric(blob: String, error: TextView) {
        try {
            val parts = blob.split(";")
            val data = Base64.decode(parts[0], Base64.NO_WRAP)
            val iv = Base64.decode(parts[1], Base64.NO_WRAP)
            val ks = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
            val key = ks.getKey(KEY_ALIAS, null) as? SecretKey
                ?: throw IllegalStateException(L.t("Empreinte non configurée"))
            val cipher = Cipher.getInstance("${KeyProperties.KEY_ALGORITHM_AES}/${KeyProperties.BLOCK_MODE_GCM}/${KeyProperties.ENCRYPTION_PADDING_NONE}")
            cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, iv))
            val prompt = BiometricPrompt(this, ContextCompat.getMainExecutor(this), object : BiometricPrompt.AuthenticationCallback() {
                override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) {
                    try {
                        val c = result.cryptoObject?.cipher ?: throw IllegalStateException(L.t("Empreinte refusée"))
                        val keyB64 = String(c.doFinal(data), Charsets.UTF_8)
                        runUnlock("unlock_key", JSONObject().put("key", keyB64), error)
                    } catch (e: Exception) {
                        error.text = e.message ?: L.t("Erreur")
                    }
                }

                override fun onAuthenticationError(code: Int, msg: CharSequence) {
                    if (code != BiometricPrompt.ERROR_USER_CANCELED && code != BiometricPrompt.ERROR_NEGATIVE_BUTTON) error.text = msg
                }
            })
            val info = BiometricPrompt.PromptInfo.Builder()
                .setTitle("Coffre-fort")
                .setSubtitle(if (mode == MODE_SAVE) L.t("Enregistrer l'identifiant") else L.t("Remplir un identifiant"))
                .setNegativeButtonText(L.t("Utiliser le mot de passe"))
                .setAllowedAuthenticators(androidx.biometric.BiometricManager.Authenticators.BIOMETRIC_STRONG)
                .build()
            prompt.authenticate(info, BiometricPrompt.CryptoObject(cipher))
        } catch (e: Exception) {
            error.text = L.t("Empreinte indisponible : utilise le mot de passe") + " (${e.message ?: e.javaClass.simpleName})"
        }
    }

    // ---------- Clés d'accès (Android 14+) ----------

    /** Coffre déjà ouvert : confirmer la présence (empreinte ou verrou de l'écran). */
    private fun verifyThenPasskey() {
        if (Build.VERSION.SDK_INT < 34) { cancel(); return }
        root.removeAllViews()
        header(L.t("Utiliser une clé d'accès"))
        val error = text("", 14f, danger)
        root.addView(error)
        root.addView(button(L.t("Annuler"), false) { cancel() })
        val auth = androidx.biometric.BiometricManager.Authenticators.BIOMETRIC_STRONG or androidx.biometric.BiometricManager.Authenticators.DEVICE_CREDENTIAL
        if (androidx.biometric.BiometricManager.from(this).canAuthenticate(auth) != androidx.biometric.BiometricManager.BIOMETRIC_SUCCESS) {
            // Pas de verrou d'écran : le choix dans la liste vaut confirmation.
            finishPasskey(); return
        }
        val prompt = BiometricPrompt(this, ContextCompat.getMainExecutor(this), object : BiometricPrompt.AuthenticationCallback() {
            override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) { finishPasskey() }
            override fun onAuthenticationError(code: Int, msg: CharSequence) {
                if (code == BiometricPrompt.ERROR_USER_CANCELED || code == BiometricPrompt.ERROR_NEGATIVE_BUTTON) cancel() else error.text = msg
            }
        })
        prompt.authenticate(
            BiometricPrompt.PromptInfo.Builder()
                .setTitle("Coffre-fort")
                .setSubtitle(L.t("Utiliser une clé d'accès"))
                .setAllowedAuthenticators(auth)
                .build()
        )
    }

    private fun finishPasskey() {
        if (Build.VERSION.SDK_INT < 34) { cancel(); return }
        root.removeAllViews()
        header(L.t("Vérification…"))
        Thread {
            val res = try { PasskeyFlow.complete(this, intent) } catch (e: Exception) { null }
            runOnUiThread {
                if (res == null) cancel() else { setResult(Activity.RESULT_OK, res); finish() }
            }
        }.start()
    }

    // ---------- Choix de l'identifiant ----------

    private fun showPicker(query: String) {
        root.removeAllViews()
        val res = try {
            AutofillBridge.obj(this, "search", target().put("query", query))
        } catch (e: Exception) {
            showError(e.message ?: L.t("Erreur")); return
        }
        header(L.t("Remplir : ") + res.optString("title"))
        val search = field(L.t("Rechercher dans le coffre"), InputType.TYPE_CLASS_TEXT)
        search.setText(query)
        root.addView(search)
        val list = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        root.addView(list)
        fun fillList(r: JSONObject) {
            list.removeAllViews()
            val matches = r.getJSONArray("matches")
            val others = r.getJSONArray("others")
            if (matches.length() == 0 && others.length() == 0) {
                list.addView(text(if (search.text.isEmpty()) L.t("Aucun identifiant pour cette app. Recherche-le ci-dessus : il sera associé à l'app pour la prochaine fois.") else L.t("Aucun résultat."), 14f, muted))
            }
            addEntries(list, matches, false)
            if (others.length() > 0) {
                list.addView(text(L.t("Autres résultats"), 13f, muted).apply { setPadding(0, dp(14), 0, dp(4)) })
                addEntries(list, others, true)
            }
        }
        fillList(res)
        search.addTextChangedListener(object : TextWatcher {
            override fun beforeTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}
            override fun onTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}
            override fun afterTextChanged(s: Editable?) {
                try {
                    fillList(AutofillBridge.obj(this@AutofillActivity, "search", target().put("query", s.toString())))
                } catch (_: Exception) {
                }
            }
        })
        root.addView(button(L.t("Annuler"), false) { cancel() })
    }

    private fun addEntries(list: LinearLayout, arr: JSONArray, link: Boolean) {
        for (i in 0 until arr.length()) {
            val e = arr.getJSONObject(i)
            val row = LinearLayout(this).apply {
                orientation = LinearLayout.VERTICAL
                setPadding(dp(14), dp(12), dp(14), dp(12))
                setBackgroundColor(card)
                isClickable = true
                isFocusable = true
                setOnClickListener { choose(e.getString("id"), link) }
            }
            row.addView(text(e.optString("title"), 16f, fg).apply { setTypeface(typeface, Typeface.BOLD) })
            val sub = listOf(e.optString("username"), e.optString("site")).filter { it.isNotEmpty() }.joinToString(" · ")
            if (sub.isNotEmpty()) row.addView(text(sub, 13f, muted))
            val lp = LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT)
            lp.topMargin = dp(8)
            list.addView(row, lp)
        }
    }

    private fun choose(id: String, link: Boolean) {
        try {
            val creds = AutofillBridge.obj(this, "fill", JSONObject().put("id", id))
            if (link && domain.isEmpty() && pkg.isNotEmpty()) {
                try {
                    AutofillBridge.run(this, "link", target().put("id", id))
                } catch (_: Exception) {
                }
            }
            val totp = creds.optString("totp", "")
            if (totp.isNotEmpty() && totp != "null") copySensitive(totp)
            val label = CoffreAutofillService.label(JSONObject().put("title", creds.optString("title")).put("username", creds.optString("username")))
            val dataset = CoffreAutofillService.dataset(this, userId, passId, creds, label)
            setResult(Activity.RESULT_OK, Intent().putExtra(AutofillManager.EXTRA_AUTHENTICATION_RESULT, dataset))
            finish()
        } catch (e: Exception) {
            showError(e.message ?: L.t("Erreur"))
        }
    }

    private fun copySensitive(code: String) {
        val cm = getSystemService(ClipboardManager::class.java) ?: return
        val clip = ClipData.newPlainText("Code 2FA", code)
        clip.description.extras = PersistableBundle().apply {
            putBoolean(if (Build.VERSION.SDK_INT >= 33) ClipDescription.EXTRA_IS_SENSITIVE else "android.content.extra.IS_SENSITIVE", true)
        }
        cm.setPrimaryClip(clip)
        CoffreAutofillService.toast(this, L.t("Code 2FA copié : colle-le à l'étape suivante"))
    }

    // ---------- Enregistrement ----------

    private fun doSave() {
        val args = pendingSave ?: run { finish(); return }
        pendingSave = null
        try {
            val r = AutofillBridge.obj(this, "save", args)
            if (!r.optBoolean("unchanged")) {
                CoffreAutofillService.toast(this, if (r.optBoolean("updated")) L.t("Mot de passe mis à jour dans Coffre-fort") else L.t("Identifiant enregistré dans Coffre-fort"))
            }
        } catch (e: Exception) {
            CoffreAutofillService.toast(this, e.message ?: L.t("Erreur"))
        }
        setResult(Activity.RESULT_OK)
        finish()
    }

    // ---------- Interface ----------

    private fun cancel() {
        setResult(Activity.RESULT_CANCELED)
        finish()
    }

    private fun showError(msg: String) {
        root.removeAllViews()
        header("Coffre-fort")
        root.addView(text(msg, 15f, danger))
        root.addView(button(L.t("Fermer"), true) { cancel() })
    }

    private fun header(sub: String) {
        root.addView(text("Coffre-fort", 22f, fg).apply { setTypeface(typeface, Typeface.BOLD) })
        root.addView(text(sub, 14f, muted).apply { setPadding(0, dp(2), 0, dp(16)) })
    }

    private fun dp(v: Int): Int = TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, v.toFloat(), resources.displayMetrics).toInt()

    private fun text(s: String, size: Float, color: Int) = TextView(this).apply {
        text = s
        textSize = size
        setTextColor(color)
    }

    private fun field(hint: String, type: Int) = EditText(this).apply {
        this.hint = hint
        inputType = type
        setTextColor(fg)
        setHintTextColor(muted)
        isSingleLine = true
        imeOptions = EditorInfo.IME_ACTION_DONE
        // Ne pas proposer nos propres champs à la saisie automatique.
        importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS
    }

    private fun button(label: String, primary: Boolean, onClick: () -> Unit) = Button(this).apply {
        text = label
        isAllCaps = false
        setTextColor(if (primary) Color.WHITE else fg)
        setBackgroundColor(if (primary) accent else card)
        gravity = Gravity.CENTER
        setOnClickListener { onClick() }
        layoutParams = LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(10) }
    }
}
