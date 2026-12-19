package fr.orhuk.coffrefort

import android.app.assist.AssistStructure
import android.os.Build
import android.text.InputType
import android.view.View
import android.view.autofill.AutofillId
import androidx.annotation.RequiresApi

/** Champs trouvés dans l'écran à remplir. */
class ParsedForm(
    val packageName: String,
    val webDomain: String,
    val username: AutofillId?,
    val password: AutofillId?,
    val usernameValue: String,
    val passwordValue: String,
) {
    val ids: Array<AutofillId> get() = listOfNotNull(username, password).toTypedArray()
    val isEmpty: Boolean get() = username == null && password == null
}

/** Repère les champs identifiant et mot de passe d'une application ou d'une page web. */
@RequiresApi(Build.VERSION_CODES.O)
object StructureParser {
    private val PASSWORD_WORDS = listOf("password", "passwd", "passwort", "motdepasse", "mot de passe", "mdp", "pwd", "pin", "passcode", "secret")
    private val USER_WORDS = listOf("user", "login", "email", "e-mail", "mail", "identifiant", "pseudo", "account", "compte", "phone", "telephone", "téléphone", "nom d'utilisateur")
    private val IGNORE_WORDS = listOf("search", "recherche", "captcha", "otp", "code de vérification", "verification code", "2fa")

    private class Field(val id: AutofillId, val kind: Int, val value: String)

    private const val OTHER = 0
    private const val USER = 1
    private const val PASS = 2

    fun parse(structure: AssistStructure): ParsedForm {
        var domain = ""
        val fields = mutableListOf<Field>()
        for (i in 0 until structure.windowNodeCount) {
            walk(structure.getWindowNodeAt(i).rootViewNode, fields) { d -> if (domain.isEmpty()) domain = d }
        }
        val pkg = structure.activityComponent?.packageName ?: ""
        val passIndex = fields.indexOfFirst { it.kind == PASS }
        val pass = if (passIndex >= 0) fields[passIndex] else null
        var user = fields.firstOrNull { it.kind == USER }
        if (user == null && passIndex > 0) {
            // Sans indice clair, l'identifiant est le champ texte juste avant le mot de passe.
            user = fields.subList(0, passIndex).lastOrNull { it.kind == OTHER }
        }
        return ParsedForm(pkg, domain, user?.id, pass?.id, user?.value ?: "", pass?.value ?: "")
    }

    private fun walk(node: AssistStructure.ViewNode, out: MutableList<Field>, onDomain: (String) -> Unit) {
        node.webDomain?.let { if (it.isNotBlank()) onDomain(it.lowercase()) }
        val id = node.autofillId
        if (id != null && node.autofillType == View.AUTOFILL_TYPE_TEXT && node.visibility == View.VISIBLE) {
            val kind = classify(node)
            if (kind != null) {
                val value = node.autofillValue?.takeIf { it.isText }?.textValue?.toString() ?: ""
                out.add(Field(id, kind, value))
            }
        }
        for (i in 0 until node.childCount) walk(node.getChildAt(i), out, onDomain)
    }

    /** USER, PASS, OTHER (champ texte quelconque) ou null (à ignorer). */
    private fun classify(node: AssistStructure.ViewNode): Int? {
        node.autofillHints?.forEach { h ->
            val hint = h.lowercase()
            when {
                hint.contains("password") -> return PASS
                hint.contains("username") || hint.contains("email") || hint == "phone" -> return USER
                hint.contains("otp") || hint.contains("creditcard") -> return null
            }
        }
        val html = node.htmlInfo
        if (html != null) {
            if (!html.tag.equals("input", true)) return null
            val attrs = html.attributes?.associate { it.first.lowercase() to (it.second ?: "").lowercase() } ?: emptyMap()
            val type = attrs["type"] ?: "text"
            val auto = attrs["autocomplete"] ?: ""
            when {
                type == "password" -> return PASS
                auto.contains("username") || auto.contains("email") || type == "email" -> return USER
                type in listOf("hidden", "submit", "button", "checkbox", "radio", "search", "number", "date", "file") -> return null
            }
        }
        val input = node.inputType
        val cls = input and InputType.TYPE_MASK_CLASS
        val variation = input and InputType.TYPE_MASK_VARIATION
        if (cls == InputType.TYPE_CLASS_TEXT) {
            when (variation) {
                InputType.TYPE_TEXT_VARIATION_PASSWORD,
                InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD,
                InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD -> return PASS
                InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS,
                InputType.TYPE_TEXT_VARIATION_WEB_EMAIL_ADDRESS -> return USER
            }
        }
        if (cls == InputType.TYPE_CLASS_NUMBER && variation == InputType.TYPE_NUMBER_VARIATION_PASSWORD) return PASS
        val text = listOfNotNull(node.idEntry, node.hint, node.contentDescription?.toString(), html?.attributes?.firstOrNull { it.first.equals("name", true) }?.second)
            .joinToString(" ").lowercase()
        if (IGNORE_WORDS.any { text.contains(it) }) return null
        if (PASSWORD_WORDS.any { text.contains(it) } && cls != InputType.TYPE_CLASS_NUMBER) return PASS
        if (USER_WORDS.any { text.contains(it) }) return USER
        val isEditable = node.className?.contains("EditText") == true || html != null
        return if (isEditable) OTHER else null
    }
}
