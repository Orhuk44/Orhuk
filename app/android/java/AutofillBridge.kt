package fr.orhuk.coffrefort

import android.content.Context
import org.json.JSONObject

/** Appels vers le code Rust du coffre (voir app/src-tauri/src/autofill.rs). */
object AutofillBridge {
    init {
        System.loadLibrary("coffre_fort_lib")
    }

    @JvmStatic
    external fun call(dataDir: String, method: String, args: String): String

    /** Renvoie la valeur `ok`, ou lève une exception avec le message d'erreur. */
    fun run(ctx: Context, method: String, args: JSONObject = JSONObject()): Any {
        val out = JSONObject(call(ctx.applicationInfo.dataDir, method, args.toString()))
        if (out.has("err")) throw IllegalStateException(out.getString("err"))
        return out.get("ok")
    }

    fun obj(ctx: Context, method: String, args: JSONObject = JSONObject()): JSONObject =
        run(ctx, method, args) as JSONObject
}
