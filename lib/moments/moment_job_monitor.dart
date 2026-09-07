import 'package:kevera_next/logging/application_log_capture.dart';

import 'dart:async';

import 'package:flutter/widgets.dart';
import 'package:kevera_next/chat/generation_presentation.dart';
import 'package:kevera_next/l10n/app_localizations.dart';
import 'package:kevera_next/platform/generation_platform_bridge.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/moments/domain.dart';

class MomentJobMonitor {
  MomentJobMonitor({
    required this.core,
    GenerationPlatformBridge? platformBridge,
    this.localizations,
  }) : _platformBridge = platformBridge ?? GenerationPlatformBridge.instance;

  final KeveraCore core;
  final GenerationPlatformBridge _platformBridge;
  final AppLocalizations Function()? localizations;
  final Object _cancelHandlerOwner = Object();

  StreamSubscription<MomentWatchEvent>? _watchSubscription;
  String? _presentedGenerationId;
  String? _presentedJobId;
  bool _started = false;
  bool _disposed = false;
  bool _refreshRequested = false;
  Future<void>? _activeRefresh;

  Future<void> start() async {
    if (_started || _disposed) return;
    _started = true;
    _platformBridge.setCancelHandler(
      owner: _cancelHandlerOwner,
      handler: _handleCancel,
    );

    try {
      _watchSubscription = core.watchMoments().listen(
        (_) => unawaited(_refresh()),
        onError: (Object error, StackTrace stack) {
          ApplicationLogCapture.capture(
            'moments/moment_job_monitor stream',
            error,
            stack,
          );
          debugPrint('Moments job watch failed: $error');
        },
      );
    } on Object catch (error) {
      debugPrint('Could not watch Moments jobs: $error');
    }
    await _refresh();
    if (_disposed) return;
    try {
      await core.startMomentRunner();
    } on Object catch (error) {
      debugPrint('Could not start Moments runner: $error');
    }
  }

  Future<void> _refresh() {
    if (_disposed) return Future.value();
    _refreshRequested = true;
    return _activeRefresh ??= _drainRefresh();
  }

  Future<void> _drainRefresh() async {
    try {
      do {
        _refreshRequested = false;
        try {
          final jobs = await core.listMomentJobs();
          if (_disposed) return;
          await _syncPresentation(jobs);
        } on Object catch (error) {
          debugPrint('Could not refresh Moments jobs: $error');
        }
      } while (_refreshRequested && !_disposed);
    } finally {
      _activeRefresh = null;
      if (_refreshRequested && !_disposed) {
        unawaited(_refresh());
      }
    }
  }

  Future<void> _syncPresentation(List<MomentJobView> jobs) async {
    final active = jobs
        .where((job) => job.state == 'queued' || job.state == 'running')
        .toList();
    if (active.isEmpty) {
      final generationId = _presentedGenerationId;
      _presentedGenerationId = null;
      _presentedJobId = null;
      if (generationId != null) {
        await _platformBridge.clearPresentation(
          generationId,
          lane: GenerationPresentationLane.moments,
        );
      }
      return;
    }

    final topJob = active.first;
    final l10n =
        localizations?.call() ?? lookupAppLocalizations(const Locale('en'));
    final kind = switch (topJob.kind) {
      'post' => l10n.momentJobPost,
      'reactions' => l10n.momentJobReactions,
      'replies' => l10n.momentJobReplies,
      'banter' => l10n.momentJobBanter,
      'regenerate' => l10n.momentJobRegenerate,
      'outreach' => l10n.momentJobOutreach,
      _ => topJob.kind,
    };
    final generationId = 'moment-job:${topJob.id}';
    _presentedGenerationId = generationId;
    _presentedJobId = topJob.id;
    await _platformBridge.updatePresentation(
      GenerationPresentation(
        version: 1,
        generationId: generationId,
        phase: GenerationPhase.generating,
        title: l10n.momentsTitle,
        subtitle: l10n.activeMomentJobs(active.length),
        detail: l10n.momentJobNotificationDetail(
          kind,
          topJob.completedSteps,
          topJob.totalSteps,
        ),
        progressMode: GenerationProgressMode.indeterminate,
        progress: null,
        terminal: false,
      ),
      lane: GenerationPresentationLane.moments,
    );
  }

  void _handleCancel(String generationId) {
    if (generationId != _presentedGenerationId) return;
    final jobId = _presentedJobId;
    if (jobId == null) return;
    unawaited(_cancelJob(jobId));
  }

  Future<void> _cancelJob(String jobId) async {
    try {
      await core.cancelMomentJob(jobId: jobId);
      await _refresh();
    } on Object catch (error) {
      debugPrint('Could not cancel Moments job: $error');
    }
  }

  void dispose() {
    if (_disposed) return;
    _disposed = true;
    unawaited(_watchSubscription?.cancel());
    _platformBridge.setCancelHandler(owner: _cancelHandlerOwner);
    final generationId = _presentedGenerationId;
    if (generationId != null) {
      unawaited(
        _platformBridge.clearPresentation(
          generationId,
          lane: GenerationPresentationLane.moments,
        ),
      );
    }
  }
}
