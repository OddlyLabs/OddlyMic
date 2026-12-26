package dev.oddlymic;

import android.content.SharedPreferences;
import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;
import android.util.Base64;
import java.nio.charset.StandardCharsets;
import java.security.KeyStore;
import javax.crypto.Cipher;
import javax.crypto.KeyGenerator;
import javax.crypto.SecretKey;
import javax.crypto.spec.GCMParameterSpec;

/** Migrate legacy plaintext only on the next explicit connection save. */
final class PairingStorage {
    private static final String ALIAS = "dev.oddlymic.pairing.v1";
    private static final String FIELD = "pairing_v1";
    private static final String STORE = "AndroidKeyStore";
    private static final String ALGORITHM = "AES/GCM/NoPadding";

    private static synchronized SecretKey getKey(boolean create) throws Exception {
        KeyStore store = KeyStore.getInstance(STORE);
        store.load(null);
        SecretKey key = (SecretKey) store.getKey(ALIAS, null);
        if (key != null) return key;
        if (!create) throw new IllegalStateException("Missing pairing key");
        KeyGenerator generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, STORE);
        generator.init(new KeyGenParameterSpec.Builder(ALIAS,
                KeyProperties.PURPOSE_ENCRYPT | KeyProperties.PURPOSE_DECRYPT)
                .setKeySize(256).setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).build());
        return generator.generateKey();
    }

    static SharedPreferences.Editor save(SharedPreferences.Editor edit, String secret) {
        if (!secret.matches("[0-9a-fA-F]{64}")) throw new IllegalArgumentException("配对密钥格式错误");
        try {
            Cipher cipher = Cipher.getInstance(ALGORITHM);
            cipher.init(Cipher.ENCRYPT_MODE, getKey(true));
            byte[] encrypted = cipher.doFinal(secret.getBytes(StandardCharsets.US_ASCII));
            String value = Base64.encodeToString(cipher.getIV(), Base64.NO_WRAP) + "."
                    + Base64.encodeToString(encrypted, Base64.NO_WRAP);
            return edit.putString(FIELD, value).remove("key");
        } catch (Exception failure) {
            throw new IllegalStateException("无法使用系统密钥库保存配对，请解锁手机后重试", failure);
        }
    }

    static String read(SharedPreferences prefs) {
        try {
            if (!prefs.contains(FIELD)) return prefs.getString("key", "");
            String[] parts = prefs.getString(FIELD, "").split("\\.", -1);
            if (parts.length != 2) throw new IllegalArgumentException();
            Cipher cipher = Cipher.getInstance(ALGORITHM);
            cipher.init(Cipher.DECRYPT_MODE, getKey(false),
                    new GCMParameterSpec(128, Base64.decode(parts[0], Base64.NO_WRAP)));
            String value = new String(cipher.doFinal(Base64.decode(parts[1], Base64.NO_WRAP)), StandardCharsets.US_ASCII);
            if (!value.matches("[0-9a-fA-F]{64}")) throw new IllegalArgumentException();
            return value;
        } catch (Exception failure) {
            throw new IllegalStateException("无法读取配对密钥，请解锁后重试或重新导入配对码", failure);
        }
    }

    private PairingStorage() { }
}
