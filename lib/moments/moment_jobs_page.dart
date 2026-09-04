import 'dart:async';
import 'dart:convert';

import 'package:flutter/material.dart';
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
          ScaffoldMessenger.of(context)
              .showSnackBar(SnackBar(content: Text('加载任务失败: $e')));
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
        return '动态发布';
      case 'reactions':
        return '互动邀请';
      case 'replies':
        return '回复讨论';
      case 'banter':
        return '角色搭话';
      case 'regenerate':
        return '重新生成';
      case 'outreach':
        return '主动私聊';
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
        if (warning is String && warning.isNotEmpty) return warning;
      }
    } on FormatException {
      return null;
    }
    return null;
  }

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;

    return Scaffold(
      extendBodyBehindAppBar: true,
      appBar: KeAppBar(
        title: '朋友圈任务队列',
        actions: [
          KeIconButton(
            icon: Icons.refresh,
            tooltip: '刷新',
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
              child: const KeEmptyState(
                icon: Icons.task_alt_outlined,
                title: '暂无后台任务',
                message: '角色动态生成任务会显示在这里。',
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
                      title: Row(
                        children: [
                          Container(
                            width: 8,
                            height: 8,
                            decoration: BoxDecoration(
                              shape: BoxShape.circle,
                              color: _stateColor(job.state, context),
                            ),
                          ),
                          const SizedBox(width: 8),
                          Text(
                            _kindLabel(job.kind),
                            style: tokens.typography.headline,
                          ),
                          const SizedBox(width: 8),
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
                              job.state.toUpperCase(),
                              style: tokens.typography.caption.copyWith(
                                color: _stateColor(job.state, context),
                                fontWeight: FontWeight.bold,
                              ),
                            ),
                          ),
                          const Spacer(),
                          Text(
                            job.progressLabel,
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
                                '模型: ${job.model}',
                                style: tokens.typography.caption.copyWith(
                                  color: tokens.colors.textTertiary,
                                ),
                              ),
                            if (job.error != null)
                              Text(
                                '错误: ${job.error}',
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
                                      step.characterName,
                                      style: tokens.typography.subheadline
                                          .copyWith(
                                            fontWeight: FontWeight.bold,
                                          ),
                                    ),
                                    const SizedBox(width: 6),
                                    Text(
                                      '(${step.action})',
                                      style: tokens.typography.caption.copyWith(
                                        color: tokens.colors.textTertiary,
                                      ),
                                    ),
                                    const Spacer(),
                                    Text(
                                      step.state,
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
                                      '配图未生成：$imageWarning',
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
                                    label: '取消任务',
                                    role: KeButtonRole.secondary,
                                    onPressed: () async {
                                      await widget.repository.core.cancelMomentJob(
                                        jobId: job.id,
                                      );
                                      _loadJobs(silent: true);
                                    },
                                  ),
                                if (isFailed)
                                  KeButton(
                                    label: '重试失败步骤',
                                    role: KeButtonRole.primary,
                                    onPressed: () async {
                                      await widget.repository.core.retryMomentJob(
                                        jobId: job.id,
                                      );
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
