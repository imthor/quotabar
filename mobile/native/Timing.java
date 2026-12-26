package app.privatequota;

final class Timing {
  static boolean due(long now, long reset, boolean delivered) {
    return !delivered && now >= reset;
  }
}
