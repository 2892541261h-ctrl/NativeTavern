package org.nativetavern.app

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

internal class Vault(context: Context) {
    private val prefs = context.getSharedPreferences("model-secrets", Context.MODE_PRIVATE)
    private val alias = "native-tavern-model-v1"
    private fun key(): SecretKey {
        val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (store.getKey(alias, null) as? SecretKey)?.let { return it }
        return KeyGenerator.getInstance("AES", "AndroidKeyStore").run {
            init(KeyGenParameterSpec.Builder(alias,
                KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256).build())
            generateKey()
        }
    }
    fun write(id: String, endpoint: String, secret: String) {
        if (secret.isBlank()) {
            check(prefs.edit().remove(id).commit())
            return
        }
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.ENCRYPT_MODE, key())
        cipher.updateAAD("$id|$endpoint".toByteArray())
        val box = cipher.iv + cipher.doFinal(secret.toByteArray())
        check(prefs.edit().putString(id, Base64.encodeToString(box, Base64.NO_WRAP)).commit())
    }
    fun read(id: String, endpoint: String): String {
        val box = Base64.decode(prefs.getString(id, null) ?: return "", Base64.NO_WRAP)
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, box, 0, 12))
        cipher.updateAAD("$id|$endpoint".toByteArray())
        return String(cipher.doFinal(box.copyOfRange(12, box.size)), Charsets.UTF_8)
    }
    fun clear() { check(prefs.edit().clear().commit()) }
}
