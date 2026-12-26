package app.privatequota;

import java.io.*;
import java.security.*;

final class Verified {
  static void copy(InputStream in, OutputStream out, int length, String sha) throws Exception {
    if (length < 1 || length > 200_000_000 || !sha.matches("[a-fA-F0-9]{64}"))
      throw new IOException("Invalid manifest");
    MessageDigest digest = MessageDigest.getInstance("SHA-256");
    byte[] buffer = new byte[32768];
    int total = 0, n;
    while ((n = in.read(buffer)) != -1) {
      total += n;
      if (total > length) throw new IOException("APK larger than advertised");
      digest.update(buffer, 0, n);
      out.write(buffer, 0, n);
    }
    StringBuilder hex = new StringBuilder();
    for (byte b : digest.digest()) hex.append(String.format("%02x", b & 255));
    if (total != length || !hex.toString().equalsIgnoreCase(sha))
      throw new IOException("APK integrity check failed");
  }
}
