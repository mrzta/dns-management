package tools.opsdesk.ns

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.AtomicFile
import kotlinx.serialization.json.Json
import java.io.File
import java.security.KeyStore
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.Base64
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * A saved Cloudflare key, with the name and colour shown for it.
 * @property id Picks the folder for its history and copies.
 */
class Account(val id: String, val name: String, val email: String?, val key: String, val colour: Int) {
    val label get() = name.ifEmpty { email ?: "My account" }

    fun with(name: String = this.name, colour: Int = this.colour) = Account(id, name, email, key, colour)
}

/**
 * Keeps the Cloudflare keys, and the key for local data, encrypted by a key that never leaves the phone's keystore.
 * The Windows app does the same with Credential Locker.
 */
class Vault(context: Context) {
    private val file = AtomicFile(File(context.filesDir, "vault.dat"))
    private var last = ""

    var accounts = emptyList<Account>()
        private set

    /** Unlocks history and copies in the Rust core. */
    var dataKey = newKey()
        private set

    /** Something is saved, but Android wouldn't open it. It is only replaced once a new key is added. */
    var broken = false
        private set

    init {
        if (file.baseFile.exists()) {
            try {
                // The keystore sometimes fails once and then works.
                val saved = Json.parseToJsonElement(runCatching { open(file.readFully()) }.getOrElse { open(file.readFully()) }.decodeToString())
                dataKey = saved.text("data_key")!!
                last = saved.text("last").orEmpty()
                accounts = saved.list("accounts").map {
                    Account(it.text("id")!!, it.text("name").orEmpty(), it.text("email"), it.text("key")!!, it.number("colour")!!.toInt())
                }
            } catch (e: Exception) {
                ErrorLog.write("opening the saved keys", e)
                broken = true
            }
        }
    }

    /** The account used most recently, or the first one. */
    fun last() = accounts.find { it.id == last } ?: accounts.firstOrNull()

    /** Adds an account, or replaces the one with the same id, and remembers it as the last one used. */
    fun save(account: Account): Account {
        val others = accounts.filter { it.id != account.id }
        val taken = others.map { it.label.lowercase() }
        val name = generateSequence(1) { it + 1 }.map { if (it == 1) account.name.trim() else "${account.name.trim()} ($it)" }.first { it.lowercase() !in taken }
        val named = account.with(name = name)
        write((others + named).sortedBy { it.label.lowercase() }, named.id)
        return named
    }

    fun remember(account: Account) {
        if (account.id != last) write(accounts, account.id)
    }

    fun remove(account: Account) = write(accounts.filter { it.id != account.id }, last)

    private fun write(accounts: List<Account>, last: String) {
        val text = json(
            "data_key" to dataKey, "last" to last,
            "accounts" to accounts.map { json("id" to it.id, "name" to it.name, "email" to it.email, "key" to it.key, "colour" to it.colour) },
        ).toString()
        val sealed = seal(text.encodeToByteArray())
        val stream = file.startWrite()
        try {
            stream.write(sealed)
            file.finishWrite(stream)
        } catch (e: Exception) {
            file.failWrite(stream)
            throw e
        }
        this.accounts = accounts
        this.last = last
        broken = false
    }

    private fun seal(text: ByteArray): ByteArray {
        val cipher = Cipher.getInstance(CIPHER)
        cipher.init(Cipher.ENCRYPT_MODE, phoneKey() ?: newPhoneKey())
        return byteArrayOf(cipher.iv.size.toByte()) + cipher.iv + cipher.doFinal(text)
    }

    private fun open(sealed: ByteArray): ByteArray {
        val cipher = Cipher.getInstance(CIPHER)
        cipher.init(Cipher.DECRYPT_MODE, phoneKey() ?: error("The phone's key is gone."), GCMParameterSpec(128, sealed, 1, sealed[0].toInt()))
        return cipher.doFinal(sealed, 1 + sealed[0], sealed.size - 1 - sealed[0])
    }

    companion object {
        private const val KEYSTORE = "AndroidKeyStore"
        private const val NAME = "opsdesk-ns"
        private const val CIPHER = "AES/GCM/NoPadding"

        private fun newKey(): String = Base64.getEncoder().encodeToString(ByteArray(32).also(SecureRandom()::nextBytes))

        private fun phoneKey() = KeyStore.getInstance(KEYSTORE).apply { load(null) }.getKey(NAME, null) as SecretKey?

        private fun newPhoneKey(): SecretKey = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE).run {
            init(
                KeyGenParameterSpec.Builder(NAME, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                    .setBlockModes(KeyProperties.BLOCK_MODE_GCM).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).setKeySize(256).build(),
            )
            generateKey()
        }

        /** The same Cloudflare account always gets the same id, so adding it again brings its history back. */
        fun idFor(cloudflareAccounts: List<String>, key: String): String {
            val ids = cloudflareAccounts.filter { it.isNotEmpty() }.distinct().sorted()
            val source = if (ids.isEmpty() || BuildConfig.PRETEND_ACCOUNTS) key else ids.joinToString(",")
            return MessageDigest.getInstance("SHA-256").digest(source.encodeToByteArray()).joinToString("") { "%02x".format(it) }.take(32)
        }

        /** Same rule as the Rust core: only Global API Keys need an email. */
        fun needsEmail(key: String) = key.startsWith("cfk_") || (key.length == 37 && key.all { it in '0'..'9' || it in 'a'..'f' || it in 'A'..'F' })
    }
}
