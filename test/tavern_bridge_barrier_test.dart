import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/tavern/tavern_page.dart';

void main() {
  test('a lost bridge only fails the save barrier for a runtime that started', () {
    TavernBridgeState state({
      required bool bootstrapped,
      required bool disconnected,
      required bool started,
    }) => TavernBridgeState.of(
      bootstrapped: bootstrapped,
      disconnected: disconnected,
      runtimeStarted: started,
    );

    // A chat that never mounted the helper must not be blocked by this rule.
    expect(
      state(
        bootstrapped: false,
        disconnected: false,
        started: false,
      ).barrierProvesPersistence,
      isTrue,
    );
    // A live runtime answers the barrier itself; nothing is assumed here.
    expect(
      state(
        bootstrapped: true,
        disconnected: false,
        started: true,
      ).barrierProvesPersistence,
      isTrue,
    );
    // A bridge that went away before bootstrap never ran a script.
    expect(
      state(
        bootstrapped: false,
        disconnected: true,
        started: false,
      ).barrierProvesPersistence,
      isTrue,
    );
    // Queued script writes cannot be confirmed once the bridge is gone, so the
    // page must fail the barrier and offer the explicit discard path.
    expect(
      state(
        bootstrapped: false,
        disconnected: true,
        started: true,
      ).barrierProvesPersistence,
      isFalse,
    );
  });
}
