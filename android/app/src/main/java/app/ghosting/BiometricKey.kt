package app.ghosting

import android.content.Context
import android.os.Build
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyPermanentlyInvalidatedException
import android.security.keystore.KeyProperties
import android.security.keystore.StrongBoxUnavailableException
import android.util.Base64
import androidx.biometric.BiometricManager
import androidx.biometric.BiometricManager.Authenticators.BIOMETRIC_STRONG
import androidx.biometric.BiometricManager.Authenticators.DEVICE_CREDENTIAL
import androidx.biometric.BiometricPrompt
import androidx.core.content.ContextCompat
import androidx.fragment.app.FragmentActivity
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Quick unlock with the phone's own screen lock: PIN / pattern, fingerprint or face (from GhostNotes).
 * The storage key is encrypted with an AES key in Android Keystore that only works right after one of
 * those checks. Face unlock works only where the phone rates it "strong" (Class 3). Off until the
 * user turns it on; the password always still unlocks.
 */
object BiometricKey {
    private const val ALIAS = "ghosting_vault_key"
    private const val PREFS = "biometric"

    // Screen-lock credentials can guard a Keystore key per use only from Android 11.
    private val AUTHENTICATORS = if (Build.VERSION.SDK_INT >= 30) BIOMETRIC_STRONG or DEVICE_CREDENTIAL else BIOMETRIC_STRONG

    /** Kept apart from [PREFS] so that turning quick unlock off does not forget it. */
    private fun device(ctx: Context) = ctx.getSharedPreferences("biometric_device", Context.MODE_PRIVATE)

    private fun prefs(ctx: Context) = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
    private fun keyStore() = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }

    /** The phone has a secure screen lock (or enrolled strong biometrics on Android 8-10). */
    fun available(ctx: Context) = BiometricManager.from(ctx).canAuthenticate(AUTHENTICATORS) == BiometricManager.BIOMETRIC_SUCCESS

    fun isEnabled(ctx: Context) = prefs(ctx).contains("blob")

    /**
     * StrongBox chip when the phone has a working one, otherwise the TEE; the key never leaves it.
     * No setUnlockedDeviceRequired: Android 12-14 can wrongly report "locked" after a biometric
     * unlock, and every use already needs a fresh PIN / fingerprint / face.
     */
    private fun createKey(strongBoxAllowed: Boolean): SecretKey {
        fun spec(strongBox: Boolean) = KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .setUserAuthenticationRequired(true)
            .setInvalidatedByBiometricEnrollment(true)
            .apply {
                if (Build.VERSION.SDK_INT >= 30) setUserAuthenticationParameters(0, KeyProperties.AUTH_BIOMETRIC_STRONG or KeyProperties.AUTH_DEVICE_CREDENTIAL)
                if (Build.VERSION.SDK_INT >= 28) setIsStrongBoxBacked(strongBox)
            }
            .build()
        val gen = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        return try {
            gen.init(spec(strongBox = strongBoxAllowed && Build.VERSION.SDK_INT >= 28))
            gen.generateKey()
        } catch (e: StrongBoxUnavailableException) {
            gen.init(spec(strongBox = false))
            gen.generateKey()
        }
    }

    fun encryptCipher(ctx: Context): Cipher {
        runCatching { keyStore().deleteEntry(ALIAS) }
        val strongBox = !device(ctx).getBoolean("no_strongbox", false)
        return Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.ENCRYPT_MODE, createKey(strongBox)) }
    }

    /**
     * The phone accepted the finger but its key chip then refused to work (seen with some StrongBox
     * chips). Forget the key so the next setup uses the TEE, and say what happened.
     */
    fun failed(ctx: Context, e: Throwable): String {
        device(ctx).edit().putBoolean("no_strongbox", true).apply()
        clear(ctx)
        return tr("Quick unlock failed on this phone (%s). Use your password, then turn it on again in Settings.", e.message ?: e.javaClass.simpleName)
    }

    /** Null when not enabled or when the key was reset (new fingerprint/face, screen lock removed). */
    fun decryptCipher(ctx: Context): Cipher? {
        val iv = prefs(ctx).getString("iv", null) ?: return null
        val key = keyStore().getKey(ALIAS, null) as? SecretKey ?: return null.also { clear(ctx) }
        return try {
            Cipher.getInstance("AES/GCM/NoPadding").apply {
                init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, Base64.decode(iv, Base64.NO_WRAP)))
            }
        } catch (e: KeyPermanentlyInvalidatedException) {
            clear(ctx)
            null
        } catch (e: java.security.GeneralSecurityException) {
            clear(ctx)
            null
        }
    }

    fun save(ctx: Context, cipher: Cipher, dataKey: ByteArray) {
        val blob = cipher.doFinal(dataKey)
        dataKey.fill(0)
        prefs(ctx).edit()
            .putString("iv", Base64.encodeToString(cipher.iv, Base64.NO_WRAP))
            .putString("blob", Base64.encodeToString(blob, Base64.NO_WRAP))
            .apply()
    }

    fun load(ctx: Context, cipher: Cipher): ByteArray =
        cipher.doFinal(Base64.decode(prefs(ctx).getString("blob", ""), Base64.NO_WRAP))

    /** Turned off, a new profile, or a wiped one: forget the key. */
    fun clear(ctx: Context) {
        prefs(ctx).edit().clear().apply()
        runCatching { keyStore().deleteEntry(ALIAS) }
    }

    fun prompt(activity: FragmentActivity, title: String, cipher: Cipher, onSuccess: (Cipher) -> Unit, onError: (String) -> Unit) {
        val callback = object : BiometricPrompt.AuthenticationCallback() {
            override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) {
                result.cryptoObject?.cipher?.let(onSuccess) ?: onError(tr("The phone returned no key"))
            }

            override fun onAuthenticationError(errorCode: Int, errString: CharSequence) {
                val cancelled = errorCode == BiometricPrompt.ERROR_NEGATIVE_BUTTON ||
                    errorCode == BiometricPrompt.ERROR_USER_CANCELED || errorCode == BiometricPrompt.ERROR_CANCELED
                if (!cancelled) onError(errString.toString())
            }
        }
        val info = BiometricPrompt.PromptInfo.Builder()
            .setTitle(title)
            .setSubtitle(tr("Use your PIN, fingerprint or face"))
            .setAllowedAuthenticators(AUTHENTICATORS)
        // A cancel button is not allowed when the screen lock is offered (it has its own).
        if (AUTHENTICATORS and DEVICE_CREDENTIAL == 0) info.setNegativeButtonText(tr("Use password"))
        BiometricPrompt(activity, ContextCompat.getMainExecutor(activity), callback)
            .authenticate(info.build(), BiometricPrompt.CryptoObject(cipher))
    }
}

/**
 * App lock turned off: the storage key is encrypted with an AES key in Android Keystore that needs no
 * check, so the app opens by itself. The profile stays encrypted and is useless on another device, but
 * whoever can use this phone can read it. Off until the user asks for it with their password.
 */
object OpenKey {
    private const val ALIAS = "ghosting_open_key"

    private fun prefs(ctx: Context) = ctx.getSharedPreferences("open_key", Context.MODE_PRIVATE)
    private fun keyStore() = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }

    fun isOn(ctx: Context) = prefs(ctx).contains("blob")

    fun save(ctx: Context, dataKey: ByteArray) {
        val gen = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        gen.init(
            KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).setKeySize(256).build(),
        )
        val cipher = Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.ENCRYPT_MODE, gen.generateKey()) }
        val blob = cipher.doFinal(dataKey)
        dataKey.fill(0)
        prefs(ctx).edit()
            .putString("iv", Base64.encodeToString(cipher.iv, Base64.NO_WRAP))
            .putString("blob", Base64.encodeToString(blob, Base64.NO_WRAP))
            .apply()
    }

    fun load(ctx: Context): ByteArray {
        val key = keyStore().getKey(ALIAS, null) as SecretKey
        val iv = Base64.decode(prefs(ctx).getString("iv", ""), Base64.NO_WRAP)
        val cipher = Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, iv)) }
        return cipher.doFinal(Base64.decode(prefs(ctx).getString("blob", ""), Base64.NO_WRAP))
    }

    fun clear(ctx: Context) {
        prefs(ctx).edit().clear().apply()
        runCatching { keyStore().deleteEntry(ALIAS) }
    }
}
