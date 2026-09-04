import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:kevera_next/chat/generation_presentation.dart';
import 'package:kevera_next/platform/generation_platform_bridge.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/moments/domain.dart';

/// Repository coordinating Moments domain operations between Flutter UI and Rust Core.
class MomentRepository {
  MomentRepository({required this.core});

  final KeveraCore core;
  StreamSubscription<MomentWatchEvent>? _watchSubscription;
  final _revisionController = StreamController<int>.broadcast();
  int _latestRevision = 0;

  Stream<int> get revisionStream => _revisionController.stream;
  int get latestRevision => _latestRevision;

  void startWatching() {
    if (_watchSubscription != null) return;
    try {
      final stream = core.watchMoments();
      _watchSubscription = stream.listen(
        (event) {
          _latestRevision = event.revision.toInt();
          if (!_revisionController.isClosed) {
            _revisionController.add(event.revision.toInt());
          }
        },
        onError: (e) {
          debugPrint('Moments watch stream error: $e');
        },
      );
    } catch (e) {
      debugPrint('Failed to start watching moments: $e');
    }
  }

  void stopWatching() {
    _watchSubscription?.cancel();
    _watchSubscription = null;
  }

  void dispose() {
    stopWatching();
    _revisionController.close();
  }

  Future<List<MomentPostView>> fetchFeed() async {
    return core.momentFeed();
  }

  Future<MomentPostView> composeUserMoment(
    String body, {
    List<String> imagePaths = const [],
  }) async {
    return core.composeUserMoment(body: body, imagePaths: imagePaths);
  }

  Future<AssetView?> getAsset(String assetId) => core.getAsset(id: assetId);

  Future<String> createPostJob({
    required String characterId,
    List<String> audienceIds = const [],
  }) async {
    return core.createMomentPostJob(
      characterId: characterId,
      audienceIds: audienceIds,
    );
  }

  Future<String> inviteReactions({
    required String momentId,
    List<String> audienceIds = const [],
  }) async {
    return core.inviteMomentReactions(
      momentId: momentId,
      audienceIds: audienceIds,
    );
  }

  Future<MomentReactionView> addUserComment({
    required String momentId,
    required String body,
    String? replyToId,
  }) async {
    return core.addUserMomentComment(
      momentId: momentId,
      body: body,
      replyToId: replyToId,
    );
  }

  Future<bool> toggleLike(String momentId) async {
    return core.toggleUserMomentLike(momentId: momentId);
  }

  Future<String> regenerateReaction(String reactionId) async {
    return core.regenerateMomentReaction(reactionId: reactionId);
  }

  Future<String> startBanter(String momentId) async {
    return core.startMomentBanter(momentId: momentId);
  }

  Future<String> startOutreach({
    required String momentId,
    required String characterId,
  }) async {
    return core.startMomentOutreach(
      momentId: momentId,
      characterId: characterId,
    );
  }

  Future<List<MomentJobView>> listJobs() async {
    final jobs = await core.listMomentJobs();
    _syncForegroundPresentation(jobs);
    return jobs;
  }

  Future<bool> cancelJob(String jobId) async {
    final res = await core.cancelMomentJob(jobId: jobId);
    // Refresh jobs and presentation
    await listJobs();
    return res;
  }

  Future<bool> retryJob(String jobId) async {
    final res = await core.retryMomentJob(jobId: jobId);
    await listJobs();
    return res;
  }

  Future<MomentSettingsView> getSettings() async {
    return core.getMomentSettings();
  }

  Future<MomentSettingsView> updateSettings(String patchJson) async {
    return core.updateMomentSettings(patchJson: patchJson);
  }

  void setMomentsPresetApiKey(String? apiKey) {
    core.setMomentsPresetApiKey(apiKey: apiKey);
  }

  void clearForegroundPresentation() {
    GenerationPlatformBridge.instance.clearPresentation('moments-active');
  }

  void _syncForegroundPresentation(List<MomentJobView> jobs) {
    final active = jobs
        .where((j) => j.state == 'queued' || j.state == 'running')
        .toList();

    if (active.isEmpty) {
      clearForegroundPresentation();
      return;
    }

    final topJob = active.first;
    GenerationPlatformBridge.instance.updatePresentation(
      GenerationPresentation(
        version: 1,
        generationId: 'moments-active',
        phase: GenerationPhase.generating,
        title: 'Moments (朋友圈)',
        subtitle: '${active.length} 个任务进行中',
        detail: '${topJob.kind}: ${topJob.progressLabel}',
        progressMode: GenerationProgressMode.indeterminate,
        progress: null,
        terminal: false,
      ),
    );
  }
}
