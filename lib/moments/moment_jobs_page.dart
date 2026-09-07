import 'dart:async';
import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/moments/moment_repository.dart';
import 'package:kevera_next/src/rust/moments/domain.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

class MomentJobsPage extends StatefulWidget {
  const MomentJobsPage({super.key, required this.repository});

  final MomentRepository repository;

  @override
  State<MomentJobsPage> createState() => _MomentJobsPageState();
}

class _MomentJobsPageState extends State<MomentJobsPage> {
  List<MomentJobView> _jobs = [];
  bool _loading = true;
  int _loadEpoch = 0;
  StreamSubscription<int>? _revisionSub;
  Timer? _pollingTimer;

  @override
  void initState() {
    super.initState();
    _loadJobs();
    _revisionSub = widget.repository.revisionStream.listen((_) {
      _loadJobs(silent: true);
    });
    // Poll every 3 seconds while on this page to catch time-based transitions
    _pollingTimer = Timer.periodic(const Duration(seconds: 3), (_) {
      _loadJobs(silent: true);
    });
  }

  @override
  void dispose() {
    _revisionSub?.cancel();
    _pollingTimer?.cancel();
    super.dispose();
  }

  Future<void> _loadJobs({bool silent = false}) async {
    final epoch = ++_loadEpoch;
    if (!silent && mounted) {
      setState(() => _loading = true);
    }
    try {
      final jobs = await widget.repository.core.listMomentJobs();
      if (mounted && epoch == _loadEpoch) {
        setState(() {
          _jobs = jobs;
          _loading = false;
        });
      }
    } catch (e) {
      if (mounted && epoch == _loadEpoch) {
        setState(() => _loading = false);
        if (!silent) {
          ScaffoldMessenger.of(context).showSnackBar(
            SnackBar(content: Text(context.l10n.loadMomentJobsFailed)),
          );
        }
      }
    }
  }

  Color _stateColor(String state, BuildContext context) {
    final tokens = context.keTokens;
    switch (state) {
      case 'done':
        return Colors.green;
      case 'running':
        return tokens.colors.accent;
      case 'queued':
        return Colors.orange;
      case 'partial':
        return Colors.amber;
      case 'failed':
        return tokens.colors.danger;
      case 'cancelled':
      default:
        return tokens.colors.textTertiary;
    }
  }

  String _kindLabel(String kind) {
    switch (kind) {
      case 'post':
        return context.l10n.momentJobPost;
      case 'reactions':
        return context.l10n.momentJobReactions;
      case 'replies':
        return context.l10n.momentJobReplies;
      case 'banter':
        return context.l10n.momentJobBanter;
      case 'regenerate':
        return context.l10n.momentJobRegenerate;
      case 'outreach':
        return context.l10n.momentJobOutreach;
      case 'comment':
        return context.l10n.momentActionComment;
      case 'reply':
        return context.l10n.momentActionReply;
      default:
        return kind;
    }
  }

  String? _imageWarning(MomentJobStepView step) {
    final outcome = step.outcomeJson;
    if (outcome == null) return null;
    try {
      final decoded = jsonDecode(outcome);
      if (decoded is Map<String, dynamic>) {
        final warning = decoded['image_warning'];
        if (warning is String && warning.isNotEmpty) {
          return switch (warning.split(':').first) {
            'picture_none_returned' => context.l10n.imageNotGeneratedNoResult,
            'picture_tool_failed' => context.l10n.imageNotGeneratedToolFailed,
            'picture_no_prompt' => context.l10n.imageNotGeneratedNoPrompt,
            _ => context.l10n.imageNotGenerated,
          };
        }
      }
    } on FormatException {
      return null;
    }
    return null;
  }

  String _stateLabel(String state) => switch (state) {
    'queued' => context.l10n.jobStateQueued,
    'running' => context.l10n.jobStateRunning,
    'done' => context.l10n.jobStateDone,
    'partial' => context.l10n.jobStatePartial,
    'failed' => context.l10n.jobStateFailed,
    'cancelled' => context.l10n.jobStateCancelled,
    'pending' => context.l10n.jobStatePending,
    'answered' => context.l10n.jobStateAnswered,
    _ => state,
  };

  String _progressLabel(MomentJobView job) => job.failedSteps == 0
      ? context.l10n.jobProgress(job.completedSteps, job.totalSteps)
      : context.l10n.jobProgressWithFailures(
          job.completedSteps,
          job.totalSteps,
          job.failedSteps,
        );

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;

    return Scaffold(
      extendBodyBehindAppBar: true,
      appBar: KeAppBar(
        title: context.l10n.momentJobQueue,
        actions: [
          KeIconButton(
            icon: Icons.refresh,
            tooltip: context.l10n.refreshAction,
            onPressed: () => _loadJobs(),
          ),
        ],
      ),
      body: _loading
          ? const Center(child: CircularProgressIndicator())
          : _jobs.isEmpty
          ? Padding(
              padding: EdgeInsets.only(
                top:
                    MediaQuery.viewPaddingOf(context).top +
                    tokens.sizes.navHeight,
              ),
              child: KeEmptyState(
                icon: Icons.task_alt_outlined,
                title: context.l10n.noBackgroundJobs,
                message: context.l10n.noBackgroundJobsHint,
              ),
            )
          : RefreshIndicator(
              onRefresh: () => _loadJobs(),
              child: ListView.separated(
                padding: EdgeInsets.fromLTRB(
                  16,
                  MediaQuery.viewPaddingOf(context).top +
                      tokens.sizes.navHeight +
                      12,
                  16,
                  32,
                ),
                itemCount: _jobs.length,
                separatorBuilder: (_, _) => const SizedBox(height: 12),
                itemBuilder: (context, index) {
                  final job = _jobs[index];
                  final isRunning =
                      job.state == 'queued' || job.state == 'running';
                  final isFailed = job.state == 'failed';

                  return KeCard(
                    padding: const EdgeInsets.all(12),
                    child: ExpansionTile(
                      tilePadding: EdgeInsets.zero,
                      shape: const Border(),
                      collapsedShape: const Border(),
                      title: Wrap(
                        spacing: 8,
                        runSpacing: 4,
                        crossAxisAlignment: WrapCrossAlignment.center,
                        children: [
                          Container(
                            width: 8,
                            height: 8,
                            decoration: BoxDecoration(
                              shape: BoxShape.circle,
                              color: _stateColor(job.state, context),
                            ),
                          ),
                          Text(
                            _kindLabel(job.kind),
                            style: tokens.typography.headline,
                          ),
                          Container(
                            padding: const EdgeInsets.symmetric(
                              horizontal: 6,
                              vertical: 2,
                            ),
                            decoration: BoxDecoration(
                              color: _stateColor(
                                job.state,
                                context,
                              ).withValues(alpha: 0.12),
                              borderRadius: BorderRadius.circular(4),
                            ),
                            child: Text(
                              _stateLabel(job.state),
                              style: tokens.typography.caption.copyWith(
                                color: _stateColor(job.state, context),
                                fontWeight: FontWeight.bold,
                              ),
                            ),
                          ),
                          Text(
                            _progressLabel(job),
                            style: tokens.typography.subheadline.copyWith(
                              color: tokens.colors.textSecondary,
                            ),
                          ),
                        ],
                      ),
                      subtitle: Padding(
                        padding: const EdgeInsets.only(top: 4),
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            if (job.model != null)
                              Text(
                                context.l10n.modelLabelValue(job.model!),
                                style: tokens.typography.caption.copyWith(
                                  color: tokens.colors.textTertiary,
                                ),
                              ),
                            if (job.error != null)
                              Text(
                                context.l10n.momentJobFailed,
                                style: tokens.typography.caption.copyWith(
                                  color: tokens.colors.danger,
                                ),
                              ),
                          ],
                        ),
                      ),
                      children: [
                        const Divider(height: 16),
                        ...job.steps.map((step) {
                          final imageWarning = _imageWarning(step);
                          return Padding(
                            padding: const EdgeInsets.symmetric(vertical: 4),
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: [
                                Row(
                                  children: [
                                    Icon(
                                      step.state == 'answered'
                                          ? Icons.check_circle_outline
                                          : step.state == 'running'
                                          ? Icons.sync
                                          : step.state == 'failed'
                                          ? Icons.error_outline
                                          : Icons.schedule,
                                      size: 16,
                                      color: _stateColor(step.state, context),
                                    ),
                                    const SizedBox(width: 8),
                                    Text(
                                      step.characterName.isEmpty
                                          ? context.l10n.deletedCharacter
                                          : step.characterName,
                                      style: tokens.typography.subheadline
                                          .copyWith(
                                            fontWeight: FontWeight.bold,
                                          ),
                                    ),
                                    const SizedBox(width: 6),
                                    Text(
                                      '(${_kindLabel(step.action)})',
                                      style: tokens.typography.caption.copyWith(
                                        color: tokens.colors.textTertiary,
                                      ),
                                    ),
                                    const Spacer(),
                                    Text(
                                      _stateLabel(step.state),
                                      style: tokens.typography.caption.copyWith(
                                        color: _stateColor(step.state, context),
                                      ),
                                    ),
                                  ],
                                ),
                                if (imageWarning != null)
                                  Padding(
                                    padding: const EdgeInsets.only(
                                      left: 24,
                                      top: 4,
                                    ),
                                    child: Text(
                                      imageWarning,
                                      style: tokens.typography.caption.copyWith(
                                        color: Colors.amber.shade800,
                                      ),
                                    ),
                                  ),
                              ],
                            ),
                          );
                        }),
                        if (isRunning || isFailed)
                          Padding(
                            padding: const EdgeInsets.only(top: 12),
                            child: Row(
                              mainAxisAlignment: MainAxisAlignment.end,
                              children: [
                                if (isRunning)
                                  KeButton(
                                    label: context.l10n.cancelJob,
                                    role: KeButtonRole.secondary,
                                    onPressed: () async {
                                      await widget.repository.core
                                          .cancelMomentJob(jobId: job.id);
                                      _loadJobs(silent: true);
                                    },
                                  ),
                                if (isFailed)
                                  KeButton(
                                    label: context.l10n.retryFailedSteps,
                                    role: KeButtonRole.primary,
                                    onPressed: () async {
                                      await widget.repository.core
                                          .retryMomentJob(jobId: job.id);
                                      _loadJobs(silent: true);
                                    },
                                  ),
                              ],
                            ),
                          ),
                      ],
                    ),
                  );
                },
              ),
            ),
    );
  }
}
