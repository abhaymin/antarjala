package antarjala.phone

import org.json.JSONObject

/** The Rust core, which every Antarjāla shares: core/src/phone.rs lists what it answers. */
object Core {
    init { System.loadLibrary("antarjala_core") }

    @JvmStatic private external fun call(request: ByteArray): ByteArray

    fun ask(op: String, vararg with: Pair<String, String>): JSONObject {
        val request = JSONObject(with.toMap()).put("op", op)
        return JSONObject(String(call(request.toString().toByteArray())))
    }

    /** A label in the language in use. */
    fun word(en: String): String = ask("word", "text" to en).optString("text", en)
}
