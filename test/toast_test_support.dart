import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

const toastChannel = MethodChannel('kevera/platform/toast');
final toastCalls = <MethodCall>[];

void setUpToastMock() {
  setUp(() {
    toastCalls.clear();
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
        .setMockMethodCallHandler(toastChannel, (call) async {
          toastCalls.add(call);
          return null;
        });
  });
  tearDown(() {
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
        .setMockMethodCallHandler(toastChannel, null);
  });
}

void expectToast(String message, {String duration = 'long'}) {
  expect(
    toastCalls
        .where((call) => call.method == 'show')
        .map((call) => call.arguments),
    contains(equals({'message': message, 'duration': duration})),
  );
}
