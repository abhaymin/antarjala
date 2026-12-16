package antarjala.phone

import org.json.JSONObject

/** The Rust core, which every Antarjāla shares: core/src/phone.rs lists what it answers. */
object Core {
    init { System.loadLibrary("antarjala_core") }

    @JvmStatic private external fun call(request: ByteArray): ByteArray

    /** Values go as they are: text, true or false, numbers, lists and maps. */
    fun ask(op: String, vararg with: Pair<String, Any?>): JSONObject {
        val request = JSONObject(with.toMap()).put("op", op)
        return JSONObject(String(call(request.toString().toByteArray())))
    }

    /** A label in the language in use. */
    fun word(en: String): String = ask("word", "text" to en).optString("text", en)

    /** A sentence with {names} in it, in the language in use. */
    fun fill(en: String, vararg with: Pair<String, String>): String =
        ask("fill", "text" to en, "with" to with.toMap()).optString("text", en)
}
