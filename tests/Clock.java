package app.privatequota;

class Clock {
  public static void main(String[] args) {
    assert !Timing.due(99, 100, false);
    assert Timing.due(100, 100, false);
    assert !Timing.due(101, 100, true);
    assert !Timing.due(100, 150, false);
    assert Timing.due(100, 80, false);
  }
}
