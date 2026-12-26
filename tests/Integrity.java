package app.privatequota;

import java.io.*;

class Integrity {
  public static void main(String[] args) throws Exception {
    String expected = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    for (String input : new String[] {"abc", "abd", "abcd", "ab"}) {
      boolean success = false;
      try {
        Verified.copy(
            new ByteArrayInputStream(input.getBytes("UTF-8")),
            new ByteArrayOutputStream(),
            3,
            expected);
        success = true;
      } catch (IOException invalid) {
      }
      assert success == input.equals("abc");
    }
  }
}
