package io.ymusic.android;

import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Paths;

/** Runs the Android protocol with desktop JCA against the actual Rust listener. */
public final class WireClient {
    public static void main(String[] args) throws Exception {
        String code = new String(Files.readAllBytes(Paths.get(args[0])), StandardCharsets.US_ASCII).trim();
        PhoneFollowWire.Pair pair = PhoneFollowWire.parse("ymf2://" + code);
        try (Socket socket = new Socket()) {
            socket.connect(pair.address, 1800);
            socket.setSoTimeout(2000);
            PhoneFollowWire sender = new PhoneFollowWire(new DataInputStream(socket.getInputStream()), new DataOutputStream(socket.getOutputStream()), pair);
            sender.send("M7lc1UVf-VE", 42000, true);
            sender.acknowledge();
            Thread.sleep(500);
            sender.send("M7lc1UVf-VE", 42500, false);
            Thread.sleep(500);
            sender.send("kJQP7kiw5Fk", 13000, true);
            Thread.sleep(500);
            sender.send(null, 0, false);
            Thread.sleep(500);
            sender.stop();
        }
        System.out.println("Java: authenticated; sent play, pause, new track, empty, disconnect");
    }
}
