package io.ymusic.android;

import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.security.GeneralSecurityException;
import java.security.SecureRandom;
import java.util.Arrays;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import javax.crypto.Cipher;
import javax.crypto.Mac;
import javax.crypto.spec.GCMParameterSpec;
import javax.crypto.spec.SecretKeySpec;

/** Wire-only code. The user's track ID is encrypted and sent only to the paired listener. */
final class PhoneFollowWire {
    private static final byte[] MAGIC = "YMF2".getBytes(StandardCharsets.US_ASCII);
    private static final byte[] CONTEXT = "YMusic Phone Follow v2".getBytes(StandardCharsets.US_ASCII);
    private static final Pattern CODE = Pattern.compile("(\\d{1,3})\\.(\\d{1,3})\\.(\\d{1,3})\\.(\\d{1,3}):(\\d{1,5})/([A-Za-z0-9_-]{12})");
    private static final String BASE64 = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    private static final Pattern VIDEO = Pattern.compile("[A-Za-z0-9_-]{11}");
    private static final SecureRandom RANDOM = new SecureRandom();
    private final DataInputStream input;
    private final DataOutputStream output;
    private final SecretKeySpec key;
    private long seq;

    static final class Pair {
        final InetSocketAddress address;
        private final byte[] secret;
        Pair(InetSocketAddress address, byte[] secret) { this.address = address; this.secret = secret; }
    }

    static Pair parse(String text) throws IOException {
        if (text.length() > 80) throw new IOException("Invalid pairing code");
        String value = text.trim();
        if (value.startsWith("ymf2://")) value = value.substring(7);
        Matcher match = CODE.matcher(value);
        if (!match.matches()) throw new IOException("Enter the address and code displayed on the PC");
        byte[] ip = new byte[4];
        for (int i = 0; i < 4; i++) {
            int octet = Integer.parseInt(match.group(i + 1));
            if (octet > 255) throw new IOException("Invalid PC address");
            ip[i] = (byte) octet;
        }
        InetAddress address = InetAddress.getByAddress(ip);
        int port = Integer.parseInt(match.group(5));
        if ((!address.isSiteLocalAddress() && !address.isLinkLocalAddress()) || port < 1 || port > 65535) {
            throw new IOException("Use a private Wi-Fi address");
        }
        // java.util.Base64 is not available on Android 7. These three blocks have no padding.
        byte[] secret = new byte[9];
        String code = match.group(6);
        for (int i = 0; i < 3; i++) {
            int value24 = 0;
            for (int j = 0; j < 4; j++) value24 = (value24 << 6) | BASE64.indexOf(code.charAt(i * 4 + j));
            secret[i * 3] = (byte) (value24 >>> 16);
            secret[i * 3 + 1] = (byte) (value24 >>> 8);
            secret[i * 3 + 2] = (byte) value24;
        }
        return new Pair(new InetSocketAddress(address, port), secret);
    }

    PhoneFollowWire(DataInputStream input, DataOutputStream output, Pair pair) throws IOException, GeneralSecurityException {
        this.input = input;
        this.output = output;
        byte[] magic = new byte[4], server = new byte[16], phone = new byte[16];
        input.readFully(magic);
        if (!Arrays.equals(MAGIC, magic)) throw new IOException("Not a YMusic Phone Follow listener");
        input.readFully(server);
        RANDOM.nextBytes(phone);
        output.write(phone);
        Mac mac = Mac.getInstance("HmacSHA256");
        mac.init(new SecretKeySpec(pair.secret, "HmacSHA256"));
        mac.update(CONTEXT);
        mac.update(server);
        key = new SecretKeySpec(Arrays.copyOf(mac.doFinal(phone), 16), "AES");
    }

    private Cipher cipher(int mode, int direction, long sequence) throws GeneralSecurityException {
        byte[] nonce = ByteBuffer.allocate(12).putInt(direction << 24).putLong(sequence).array();
        Cipher cipher = Cipher.getInstance("AES/GCM/NoPadding");
        cipher.init(mode, key, new GCMParameterSpec(128, nonce));
        cipher.updateAAD(CONTEXT);
        return cipher;
    }

    void send(String video, long positionMs, boolean playing) throws IOException, GeneralSecurityException {
        if (video == null || !VIDEO.matcher(video).matches()) {
            write(1, false, 0, new byte[11]);
        } else {
            write(1, playing, Math.max(0, Math.min(positionMs, 86400000)), video.getBytes(StandardCharsets.US_ASCII));
        }
    }

    void acknowledge() throws IOException, GeneralSecurityException {
        byte[] bytes = new byte[16];
        input.readFully(bytes);
        if (cipher(Cipher.DECRYPT_MODE, 1, 0).doFinal(bytes).length != 0) throw new IOException("Invalid pairing response");
    }

    void stop() throws IOException, GeneralSecurityException { write(2, false, 0, new byte[11]); }

    private void write(int kind, boolean playing, long positionMs, byte[] video) throws IOException, GeneralSecurityException {
        byte[] state = ByteBuffer.allocate(21).put((byte) kind).put((byte) (playing ? 1 : 0)).putLong(positionMs).put(video).array();
        output.write(cipher(Cipher.ENCRYPT_MODE, 0, seq++).doFinal(state));
        output.flush();
    }
}
