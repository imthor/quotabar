package app.privatequota;

import java.io.*;
import java.security.*;
import java.util.concurrent.atomic.AtomicBoolean;

final class Verified {
  interface Progress {
    void onBytes(int written, int total);
  }

  static void copy(InputStream in, OutputStream out, int length, String sha) throws Exception {
    copy(in, out, length, sha, null, null);
  }

  static void copy(
      InputStream in,
      OutputStream out,
      int length,
      String sha,
      Progress progress,
      AtomicBoolean cancelled)
      throws Exception {
    if (length < 1 || length > 200_000_000 || !sha.matches("[a-fA-F0-9]{64}"))
      throw new IOException("Invalid manifest");
    MessageDigest digest = MessageDigest.getInstance("SHA-256");
    byte[] buffer = new byte[32768];
    int total = 0, n;
    long lastEmit = 0;
    while ((n = in.read(buffer)) != -1) {
      if (cancelled != null && cancelled.get()) throw new IOException("CANCELLED");
      total += n;
      if (total > length) throw new IOException("APK larger than advertised");
      digest.update(buffer, 0, n);
      out.write(buffer, 0, n);
      if (progress != null) {
        long now = System.currentTimeMillis();
        if (now - lastEmit >= 150) {
          progress.onBytes(total, length);
          lastEmit = now;
        }
      }
    }
    if (progress != null) progress.onBytes(total, length);
    StringBuilder hex = new StringBuilder();
    for (byte b : digest.digest()) hex.append(String.format("%02x", b & 255));
    if (total != length || !hex.toString().equalsIgnoreCase(sha))
      throw new IOException("APK integrity check failed");
  }
}
