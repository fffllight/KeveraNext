import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/platform/document_platform_bridge.dart';
import 'package:kevera_next/logging/application_log_capture.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/api/logging.dart';
import 'package:kevera_next/theme/tokens/ke_tokens.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

abstract interface class LoggingDataSource {
  Future<LoggingSettingsView> getSettings();

  Future<void> setSettings(LoggingSettingsView settings);

  Future<LogPageView> listEntries(LogCategoryView category, {String? cursor});

  Future<void> clear(LogCategoryView? category);

  Future<PreparedExportView> prepareExport(LogCategoryView? category);

  Future<void> cleanupPreparedFile(String path);
}

class RustLoggingDataSource implements LoggingDataSource {
  const RustLoggingDataSource(this.core);

  final KeveraCore core;

  @override
  Future<void> cleanupPreparedFile(String path) =>
      core.cleanupPreparedFile(localPath: path);

  @override
  Future<void> clear(LogCategoryView? category) async {
    if (category == null || category == LogCategoryView.application) {
      await ApplicationLogCapture.clearNative();
    }
    await clearLogs(core: core, category: category);
  }

  @override
  Future<LoggingSettingsView> getSettings() => getLoggingSettings(core: core);

  @override
  Future<LogPageView> listEntries(
    LogCategoryView category, {
    String? cursor,
  }) async {
    await ApplicationLogCapture.instance.drainNative();
    return listLogEntries(
      core: core,
      category: category,
      limit: 100,
      cursor: cursor,
    );
  }

  @override
  Future<PreparedExportView> prepareExport(LogCategoryView? category) async {
    await ApplicationLogCapture.instance.drainNative();
    return prepareLogExport(core: core, category: category);
  }

  @override
  Future<void> setSettings(LoggingSettingsView settings) async {
    await setLoggingSettings(core: core, settings: settings);
    await ApplicationLogCapture.syncNativeSettings(settings);
  }
}

class LogViewerPage extends StatefulWidget {
  LogViewerPage({
    super.key,
    required KeveraCore core,
    LoggingDataSource? dataSource,
    DocumentPlatformBridge? documentBridge,
  }) : dataSource = dataSource ?? RustLoggingDataSource(core),
       documentBridge = documentBridge ?? DocumentPlatformBridge.instance;

  final LoggingDataSource dataSource;
  final DocumentPlatformBridge documentBridge;

  @override
  State<LogViewerPage> createState() => _LogViewerPageState();
}

class _LogViewerPageState extends State<LogViewerPage> {
  int _loadEpoch = 0;
  LogCategoryView _category = LogCategoryView.request;
  List<LogEntryView> _entries = const [];
  bool _loading = true;
  bool _loadingMore = false;
  String? _nextCursor;
  List<String> _warnings = const [];
  bool _loadFailed = false;

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    final epoch = ++_loadEpoch;
    setState(() {
      _loading = true;
      _loadingMore = false;
      _nextCursor = null;
      _warnings = const [];
      _loadFailed = false;
    });
    try {
      final page = await widget.dataSource.listEntries(_category);
      if (!mounted || epoch != _loadEpoch) return;
      setState(() {
        _entries = page.entries;
        _nextCursor = page.nextCursor;
        _warnings = page.warnings;
        _loading = false;
      });
    } on Object {
      if (!mounted || epoch != _loadEpoch) return;
      setState(() {
        _entries = const [];
        _loadFailed = true;
        _loading = false;
      });
    }
  }

  Future<void> _loadMore() async {
    final cursor = _nextCursor;
    if (_loading || _loadingMore || cursor == null) return;
    final epoch = _loadEpoch;
    setState(() => _loadingMore = true);
    try {
      final page = await widget.dataSource.listEntries(
        _category,
        cursor: cursor,
      );
      if (!mounted || epoch != _loadEpoch) return;
      setState(() {
        _entries = [..._entries, ...page.entries];
        _nextCursor = page.nextCursor;
        _warnings = {..._warnings, ...page.warnings}.toList();
      });
    } on Object {
      if (mounted && epoch == _loadEpoch) {
        _showMessage(context.l10n.loadOlderLogsFailed);
      }
    } finally {
      if (mounted && epoch == _loadEpoch) setState(() => _loadingMore = false);
    }
  }

  Future<void> _selectCategory(LogCategoryView category) async {
    if (_category == category) return;
    setState(() => _category = category);
    await _load();
  }

  Future<void> _showSettings() async {
    await Navigator.of(context).push(
      MaterialPageRoute<void>(
        builder: (_) => LoggingSettingsPage(dataSource: widget.dataSource),
      ),
    );
    if (mounted) await _load();
  }

  Future<void> _export() async {
    final l10n = context.l10n;
    PreparedExportView? prepared;
    try {
      prepared = await widget.dataSource.prepareExport(_category);
      final saved = await widget.documentBridge.saveDocument(
        sourcePath: prepared.localPath,
        suggestedName: prepared.suggestedFilename,
        mimeType: prepared.mimeType,
      );
      if (saved && mounted) {
        _showMessage(l10n.logExported);
      }
    } on Object {
      if (mounted) _showMessage(l10n.exportLogFailed);
    } finally {
      if (prepared != null) {
        try {
          await widget.dataSource.cleanupPreparedFile(prepared.localPath);
        } on Object {
          if (mounted) {
            _showMessage(l10n.cleanupTemporaryExportFailed);
          }
        }
      }
    }
  }

  Future<void> _clear() async {
    final l10n = context.l10n;
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(l10n.clearCategoryLogs(_category.localizedLabel(l10n))),
        content: Text(l10n.clearLogsPermanentlyDescription),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(false),
            child: Text(l10n.cancel),
          ),
          FilledButton(
            style: FilledButton.styleFrom(
              backgroundColor: Theme.of(context).colorScheme.error,
              foregroundColor: Theme.of(context).colorScheme.onError,
            ),
            onPressed: () => Navigator.of(context).pop(true),
            child: Text(l10n.clear),
          ),
        ],
      ),
    );
    if (confirmed != true || !mounted) return;
    try {
      await widget.dataSource.clear(_category);
      await _load();
    } on Object {
      if (mounted) _showMessage(l10n.clearLogsFailed);
    }
  }

  void _showMessage(String message) {
    ScaffoldMessenger.of(context)
        .showSnackBar(SnackBar(content: Text(message)));
  }

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    return Scaffold(
      extendBodyBehindAppBar: true,
      appBar: KeAppBar(
        title: context.l10n.logs,
        actions: [
          KeIconButton(
            icon: Icons.refresh,
            tooltip: context.l10n.refresh,
            onPressed: _loading ? null : _load,
          ),
          KeIconButton(
            icon: Icons.ios_share_outlined,
            tooltip: context.l10n.exportCurrentLog,
            onPressed: _export,
          ),
          KeIconButton(
            icon: Icons.settings_outlined,
            tooltip: context.l10n.logSettings,
            onPressed: _showSettings,
          ),
        ],
      ),
      body: Padding(
        padding: EdgeInsets.only(
          top: MediaQuery.viewPaddingOf(context).top + tokens.sizes.navHeight,
        ),
        child: Column(
          children: [
            Padding(
              padding: EdgeInsets.fromLTRB(
                tokens.spacing.lg,
                tokens.spacing.md,
                tokens.spacing.lg,
                tokens.spacing.sm,
              ),
              child: KeSegmentedControl<LogCategoryView>(
                segments: [
                  KeSegment(
                    value: LogCategoryView.request,
                    label: context.l10n.requests,
                    icon: Icons.language_outlined,
                  ),
                  KeSegment(
                    value: LogCategoryView.context,
                    label: context.l10n.context,
                    icon: Icons.subject_outlined,
                  ),
                  KeSegment(
                    value: LogCategoryView.application,
                    label: context.l10n.app,
                    icon: Icons.terminal_outlined,
                  ),
                ],
                selected: _category,
                onChanged: _selectCategory,
              ),
            ),
            ValueListenableBuilder<bool>(
              valueListenable: ApplicationLogCapture.warning,
              builder: (context, warning, _) {
                if (_warnings.isEmpty && !warning) {
                  return const SizedBox.shrink();
                }
                return ConstrainedBox(
                  constraints: const BoxConstraints(maxHeight: 100),
                  child: SingleChildScrollView(
                    child: Padding(
                      padding: const EdgeInsets.all(12),
                      child: Text(
                        context.l10n.someLogsUnavailable,
                        style: TextStyle(
                          color: Theme.of(context).colorScheme.error,
                        ),
                      ),
                    ),
                  ),
                );
              },
            ),
            Expanded(child: _buildContent()),
          ],
        ),
      ),
      floatingActionButton: _entries.isEmpty
          ? null
          : KeIconButton(
              tooltip: context.l10n.clearCategoryLogs(
                _category.localizedLabel(context.l10n),
              ),
              onPressed: _clear,
              icon: Icons.delete_outline,
              color: tokens.colors.danger,
              backgroundColor: tokens.colors.surfaceElevated,
            ),
    );
  }

  Widget _buildContent() {
    if (_loading) {
      return const Center(child: CircularProgressIndicator());
    }
    if (_loadFailed) {
      return KeEmptyState(
        icon: Icons.error_outline,
        title: context.l10n.loadLogsFailed,
        action: KeButton(
          label: context.l10n.tryAgain,
          role: KeButtonRole.secondary,
          onPressed: _load,
        ),
      );
    }
    if (_entries.isEmpty) {
      return KeEmptyState(
        icon: _category.icon,
        title: context.l10n.noCategoryLogs(
          _category.localizedLabel(context.l10n),
        ),
        message: _category == LogCategoryView.context
            ? context.l10n.contextLoggingPrivateDescription
            : context.l10n.newLogEntriesDescription,
      );
    }
    final tokens = context.keTokens;
    return ListView.builder(
      padding: EdgeInsets.fromLTRB(
        tokens.spacing.lg,
        tokens.spacing.sm,
        tokens.spacing.lg,
        MediaQuery.viewPaddingOf(context).bottom + tokens.spacing.xxxl,
      ),
      itemCount: _entries.length + (_nextCursor == null ? 0 : 1),
      itemBuilder: (context, index) {
        if (index == _entries.length) {
          return TextButton(
            onPressed: _loadingMore ? null : _loadMore,
            child: Text(
              _loadingMore ? context.l10n.loading : context.l10n.loadOlderLogs,
            ),
          );
        }
        final entry = _entries[index];
        return _LogEntryCard(
          entry: entry,
          onTap: () => Navigator.of(context).push(
            MaterialPageRoute<void>(
              builder: (_) => _LogDetailPage(entry: entry),
            ),
          ),
        );
      },
    );
  }
}

class _LogEntryCard extends StatelessWidget {
  const _LogEntryCard({required this.entry, required this.onTap});

  final LogEntryView entry;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final color = switch (entry.level) {
      'error' => tokens.colors.danger,
      'warning' => const Color(0xFFD68A13),
      _ => tokens.colors.accent,
    };
    return KeCard(
      margin: EdgeInsets.only(bottom: tokens.spacing.sm),
      onTap: onTap,
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Container(
            width: 36,
            height: 36,
            decoration: BoxDecoration(
              color: color.withValues(
                alpha: tokens.colors.isDark ? 0.20 : 0.10,
              ),
              borderRadius: BorderRadius.circular(tokens.radii.sm),
            ),
            child: Icon(_levelIcon(entry.level), size: 18, color: color),
          ),
          SizedBox(width: tokens.spacing.md),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  children: [
                    Expanded(
                      child: Text(
                        entry.title,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: tokens.typography.bodyMedium.copyWith(
                          color: tokens.colors.textPrimary,
                          fontWeight: FontWeight.w600,
                        ),
                      ),
                    ),
                    SizedBox(width: tokens.spacing.sm),
                    Text(
                      _formatTimestamp(entry.timestampMs.toInt()),
                      style: tokens.typography.caption.copyWith(
                        color: tokens.colors.textTertiary,
                      ),
                    ),
                  ],
                ),
                SizedBox(height: tokens.spacing.xs),
                Text(
                  entry.summary,
                  maxLines: 2,
                  overflow: TextOverflow.ellipsis,
                  style: tokens.typography.subheadline.copyWith(
                    color: tokens.colors.textSecondary,
                  ),
                ),
              ],
            ),
          ),
          Icon(Icons.chevron_right, color: tokens.colors.textTertiary),
        ],
      ),
    );
  }
}

class _LogDetailPage extends StatelessWidget {
  const _LogDetailPage({required this.entry});

  final LogEntryView entry;

  String _copyText(AppLocalizations l10n) {
    final buffer = StringBuffer()
      ..writeln(
        l10n.logDetailTime(
          _formatTimestamp(entry.timestampMs.toInt(), seconds: true),
        ),
      )
      ..writeln(l10n.logDetailLevel(entry.level))
      ..writeln(l10n.logDetailTitle(entry.title))
      ..writeln(l10n.logDetailSummary(entry.summary));
    if (entry.details case final details? when details.isNotEmpty) {
      buffer
        ..writeln()
        ..write(details);
    }
    return buffer.toString();
  }

  Future<void> _copy(BuildContext context) async {
    final l10n = context.l10n;
    await Clipboard.setData(ClipboardData(text: _copyText(l10n)));
    if (context.mounted) {
      ScaffoldMessenger.of(context)
          .showSnackBar(SnackBar(content: Text(l10n.logDetailsCopied)));
    }
  }

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    return Scaffold(
      extendBodyBehindAppBar: true,
      appBar: KeAppBar(
        title: entry.title,
        actions: [
          KeIconButton(
            icon: Icons.copy_all_outlined,
            tooltip: context.l10n.copyAllVisibleDetails,
            onPressed: () => _copy(context),
          ),
        ],
      ),
      body: SingleChildScrollView(
        padding: EdgeInsets.fromLTRB(
          tokens.spacing.lg,
          MediaQuery.viewPaddingOf(context).top +
              tokens.sizes.navHeight +
              tokens.spacing.md,
          tokens.spacing.lg,
          MediaQuery.viewPaddingOf(context).bottom + tokens.spacing.lg,
        ),
        child: SelectableText(
          _copyText(context.l10n),
          style: tokens.typography.code.copyWith(
            color: tokens.colors.textPrimary,
            height: 1.45,
          ),
        ),
      ),
    );
  }
}

class LoggingSettingsPage extends StatefulWidget {
  const LoggingSettingsPage({super.key, required this.dataSource});

  final LoggingDataSource dataSource;

  @override
  State<LoggingSettingsPage> createState() => _LoggingSettingsPageState();
}

class _LoggingSettingsPageState extends State<LoggingSettingsPage> {
  LoggingSettingsView? _settings;
  bool _saving = false;
  bool _loadFailed = false;

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    try {
      final settings = await widget.dataSource.getSettings();
      if (mounted) setState(() => _settings = settings);
    } on Object {
      if (mounted) setState(() => _loadFailed = true);
    }
  }

  Future<void> _update(LoggingSettingsView next) async {
    final previous = _settings;
    if (previous == null || previous == next || _saving) return;
    setState(() {
      _settings = next;
      _saving = true;
    });
    try {
      await widget.dataSource.setSettings(next);
    } on Object {
      if (!mounted) return;
      setState(() => _settings = previous);
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(content: Text(context.l10n.saveLogSettingsFailed)),
      );
    } finally {
      if (mounted) setState(() => _saving = false);
    }
  }

  LoggingSettingsView _copy({
    bool? applicationEnabled,
    bool? requestEnabled,
    bool? contextEnabled,
    int? retentionDays,
    int? maxTotalSizeMb,
  }) {
    final current = _settings!;
    return LoggingSettingsView(
      applicationEnabled: applicationEnabled ?? current.applicationEnabled,
      requestEnabled: requestEnabled ?? current.requestEnabled,
      contextEnabled: contextEnabled ?? current.contextEnabled,
      retentionDays: retentionDays ?? current.retentionDays,
      maxTotalSizeMb: maxTotalSizeMb ?? current.maxTotalSizeMb,
    );
  }

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    return Scaffold(
      extendBodyBehindAppBar: true,
      appBar: KeAppBar(
        title: context.l10n.logSettings,
        subtitle: _saving ? context.l10n.saving : null,
      ),
      body: Padding(
        padding: EdgeInsets.only(
          top: MediaQuery.viewPaddingOf(context).top + tokens.sizes.navHeight,
        ),
        child: _loadFailed
            ? KeEmptyState(
                icon: Icons.error_outline,
                title: context.l10n.loadSettingsFailed,
                action: KeButton(
                  label: context.l10n.tryAgain,
                  role: KeButtonRole.secondary,
                  onPressed: () {
                    setState(() => _loadFailed = false);
                    _load();
                  },
                ),
              )
            : _settings == null
            ? const Center(child: CircularProgressIndicator())
            : ListView(
                padding: EdgeInsets.only(
                  top: tokens.spacing.md,
                  bottom:
                      MediaQuery.viewPaddingOf(context).bottom +
                      tokens.spacing.lg,
                ),
                children: [
                  KeListGroup(
                    header: context.l10n.capture,
                    children: [
                      _switchRow(
                        context.l10n.applicationLogs,
                        context.l10n.applicationLogsDescription,
                        _settings!.applicationEnabled,
                        (value) => _update(_copy(applicationEnabled: value)),
                      ),
                      _switchRow(
                        context.l10n.requestLogs,
                        context.l10n.requestLogsDescription,
                        _settings!.requestEnabled,
                        (value) => _update(_copy(requestEnabled: value)),
                      ),
                      _switchRow(
                        context.l10n.contextLogs,
                        context.l10n.contextLogsDescription,
                        _settings!.contextEnabled,
                        (value) => _update(_copy(contextEnabled: value)),
                      ),
                    ],
                  ),
                  KeListGroup(
                    header: context.l10n.storage,
                    footer: context.l10n.logStorageDescription,
                    children: [
                      _optionRow(
                        title: context.l10n.retention,
                        subtitle: context.l10n.retentionDescription,
                        value: _settings!.retentionDays,
                        options: const [0, 3, 7, 14, 30],
                        label: (value) => value == 0
                            ? context.l10n.forever
                            : context.l10n.dayCount(value),
                        onChanged: (value) =>
                            _update(_copy(retentionDays: value)),
                      ),
                      _optionRow(
                        title: context.l10n.storageLimit,
                        subtitle: context.l10n.storageLimitDescription,
                        value: _settings!.maxTotalSizeMb,
                        options: const [0, 25, 50, 100, 200, 500],
                        label: (value) => value == 0
                            ? context.l10n.unlimited
                            : context.l10n.megabytes(value),
                        onChanged: (value) =>
                            _update(_copy(maxTotalSizeMb: value)),
                      ),
                    ],
                  ),
                ],
              ),
      ),
    );
  }

  Widget _switchRow(
    String title,
    String subtitle,
    bool value,
    ValueChanged<bool> onChanged,
  ) {
    return KeListRow(
      title: title,
      subtitle: subtitle,
      subtitleMaxLines: 3,
      trailing: KeSwitch(
        value: value,
        enabled: !_saving,
        semanticLabel: title,
        onChanged: onChanged,
      ),
    );
  }

  Widget _optionRow({
    required String title,
    required String subtitle,
    required int value,
    required List<int> options,
    required String Function(int) label,
    required ValueChanged<int> onChanged,
  }) {
    return KeListRow(
      title: title,
      subtitle: subtitle,
      trailing: DropdownButtonHideUnderline(
        child: DropdownButton<int>(
          value: value,
          items: [
            for (final option in options)
              DropdownMenuItem(value: option, child: Text(label(option))),
          ],
          onChanged: _saving
              ? null
              : (next) {
                  if (next != null) onChanged(next);
                },
        ),
      ),
    );
  }
}

extension on LogCategoryView {
  String localizedLabel(AppLocalizations l10n) => switch (this) {
    LogCategoryView.application => l10n.application,
    LogCategoryView.request => l10n.request,
    LogCategoryView.context => l10n.context,
  };

  IconData get icon => switch (this) {
    LogCategoryView.application => Icons.terminal_outlined,
    LogCategoryView.request => Icons.language_outlined,
    LogCategoryView.context => Icons.subject_outlined,
  };
}

IconData _levelIcon(String level) => switch (level) {
  'error' => Icons.error_outline,
  'warning' => Icons.warning_amber_rounded,
  _ => Icons.info_outline,
};

String _formatTimestamp(int timestampMs, {bool seconds = false}) {
  final time = DateTime.fromMillisecondsSinceEpoch(timestampMs).toLocal();
  String two(int value) => value.toString().padLeft(2, '0');
  final date = '${time.year}-${two(time.month)}-${two(time.day)}';
  final clock = '${two(time.hour)}:${two(time.minute)}';
  return seconds ? '$date $clock:${two(time.second)}' : '$date $clock';
}
