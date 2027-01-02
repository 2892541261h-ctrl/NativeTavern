package org.nativetavern.app

import android.util.JsonReader
import android.util.JsonToken
import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject
import java.io.StringReader

private fun JsonReader.readNumber(): Number {
    val text = nextString()
    text.toIntOrNull()?.let { return it }
    text.toLongOrNull()?.let { return it }
    // Rust's serde_json also keeps unsigned 64-bit integers. Android's
    // JSONTokener would round these values to Double, including inside lists.
    if (text.length <= 20 && text.all { it in '0'..'9' }) {
        val integer = text.toBigInteger()
        if (integer.bitLength() <= Long.SIZE_BITS) return integer
    }
    return text.toDouble().also { require(it.isFinite()) { "数值超出 JSON 范围" } }
}

private fun JsonReader.readValue(depth: Int = 0): Any {
    // Allow the native JSON depth limit to fit inside response envelopes and
    // reject deeply nested user input before exhausting the JVM stack.
    require(depth < 256) { "JSON 嵌套层级过多" }
    return when (peek()) {
        JsonToken.BEGIN_OBJECT -> JSONObject().also { result ->
            beginObject()
            while (hasNext()) result.put(nextName(),readValue(depth + 1))
            endObject()
        }
        JsonToken.BEGIN_ARRAY -> JSONArray().also { result ->
            beginArray()
            while (hasNext()) result.put(readValue(depth + 1))
            endArray()
        }
        JsonToken.STRING -> nextString()
        JsonToken.NUMBER -> readNumber()
        JsonToken.BOOLEAN -> nextBoolean()
        JsonToken.NULL -> { nextNull(); JSONObject.NULL }
        else -> throw JSONException("需要一个 JSON 值")
    }
}

internal fun readJsonObject(raw: String): JSONObject = JsonReader(StringReader(raw)).use { reader ->
    val value = reader.readValue() as JSONObject
    require(reader.peek() == JsonToken.END_DOCUMENT)
    value
}

// Android's strict JsonReader expects an array or object at the root.
internal fun parseVariable(raw: String): Any = JsonReader(StringReader("[$raw]")).use { reader ->
    reader.beginArray()
    val value = reader.readValue()
    reader.endArray()
    require(reader.peek() == JsonToken.END_DOCUMENT)
    value
}
