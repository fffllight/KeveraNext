import 'dart:async';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/moments/moment_job_monitor.dart';
import 'package:kevera_next/platform/generation_platform_bridge.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/moments/domain.dart';

class _FakeMomentMonitorCore implements KeveraCore {
  final calls = <String>[];
  final jobs = <MomentJobView>[];
  final watchController = StreamController<MomentWatchEvent>.broadcast();
  String? cancelledJobId;

  @override
  Stream<MomentWatchEvent> watchMoments() {
    calls.add('watch');
    return watchController.stream;
  }

  @override
  Future<List<MomentJobView>> listMomentJobs() async {
    calls.add('list');
    return List.of(jobs);
  }

  @override
  Future<void> startMomentRunner() async {
    calls.add('start');
  }

  @override
  Future<bool> cancelMomentJob({required String jobId}) async {
    cancelledJobId = jobId;
    jobs.clear();
    return true;
  }

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  test('monitor presents recovered jobs before starting the runner', () async {
    final calls = <MethodCall>[];
    const channel = MethodChannel('kevera/platform/generation_presentation');
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
        .setMockMethodCallHandler(channel, (call) async {
          calls.add(call);
          return null;
        });
    final bridge = GenerationPlatformBridge(channel: channel);
    final core = _FakeMomentMonitorCore();
    core.jobs.add(
      const MomentJobView(
        id: 'job-1',
        kind: 'post',
        state: 'running',
        payloadJson: '{}',
        createdAtMs: 1,
        steps: [],
        completedSteps: 0,
        totalSteps: 1,
        failedSteps: 0,
      ),
    );
    final monitor = MomentJobMonitor(core: core, platformBridge: bridge);

    await monitor.start();

    expect(core.calls.indexOf('list'), lessThan(core.calls.indexOf('start')));
    expect(calls, hasLength(1));
    expect(calls.single.method, 'updatePresentation');
    expect((calls.single.arguments as Map)['generationId'], 'moment-job:job-1');

    final cancelCall = const StandardMethodCodec().encodeMethodCall(
      const MethodCall('cancelGeneration', {
        'generationId': 'moment-job:job-1',
      }),
    );
    await TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
        .handlePlatformMessage(
          'kevera/platform/generation_presentation',
          cancelCall,
          (ByteData? reply) {},
        );
    await Future<void>.delayed(Duration.zero);
    await Future<void>.delayed(Duration.zero);

    expect(core.cancelledJobId, 'job-1');
    expect(calls.last.method, 'clearPresentation');

    monitor.dispose();
    await core.watchController.close();
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
        .setMockMethodCallHandler(channel, null);
  });
}
