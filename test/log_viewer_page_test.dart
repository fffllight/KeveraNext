import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/logging/log_viewer_page.dart';
import 'package:kevera_next/src/rust/api/backup.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/api/logging.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

class _FakeCore implements KeveraCore {
  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

class _FakeLoggingDataSource implements LoggingDataSource {
  LoggingSettingsView settings = const LoggingSettingsView(
    applicationEnabled: true,
    requestEnabled: true,
    contextEnabled: false,
    retentionDays: 7,
    maxTotalSizeMb: 50,
  );

  @override
  Future<void> cleanupPreparedFile(String path) async {}

  @override
  Future<void> clear(LogCategoryView? category) async {}

  @override
  Future<LoggingSettingsView> getSettings() async => settings;

  @override
  Future<LogPageView> listEntries(
    LogCategoryView category, {
    String? cursor,
  }) async {
    if (category != LogCategoryView.request) {
      return const LogPageView(entries: [], warnings: []);
    }
    return const LogPageView(
      entries: [
        LogEntryView(
          id: 'request-1',
          timestampMs: 1,
          level: 'info',
          title: 'openai_responses request',
          summary: 'completed · 42 ms · 3 messages · 1 tools',
          details: '{"outcome":"completed","total_tokens":12}',
        ),
      ],
      warnings: [],
    );
  }

  @override
  Future<PreparedExportView> prepareExport(LogCategoryView? category) async {
    return const PreparedExportView(
      localPath: '/tmp/log.jsonl',
      suggestedFilename: 'log.jsonl',
      mimeType: 'application/x-ndjson',
    );
  }

  @override
  Future<void> setSettings(LoggingSettingsView settings) async {
    this.settings = settings;
  }
}

class _PagedLogs extends _FakeLoggingDataSource {
  final cursors = <String?>[];
  @override
  Future<LogPageView> listEntries(
    LogCategoryView category, {
    String? cursor,
  }) async {
    cursors.add(cursor);
    return LogPageView(
      entries: [
        LogEntryView(
          id: cursor ?? 'first',
          timestampMs: 1,
          level: 'error',
          title: cursor == null ? 'Newest error' : 'Older error',
          summary: 'Failure summary',
          details: 'Full stack tail',
        ),
      ],
      nextCursor: cursor == null ? 'older' : null,
      warnings: const ['A damaged record was retained in the export.'],
    );
  }
}

void main() {
  testWidgets('request log opens a detail page with all visible fields', (
    tester,
  ) async {
    final source = _FakeLoggingDataSource();
    await tester.pumpWidget(
      MaterialApp(
        theme: KeveraTheme.light(),
        home: LogViewerPage(core: _FakeCore(), dataSource: source),
      ),
    );
    await tester.pumpAndSettle();

    expect(find.text('openai_responses request'), findsOneWidget);
    expect(find.textContaining('completed · 42 ms'), findsOneWidget);

    await tester.tap(find.text('openai_responses request'));
    await tester.pumpAndSettle();

    expect(find.textContaining('Level: info'), findsOneWidget);
    expect(find.textContaining('"total_tokens":12'), findsOneWidget);
    expect(find.byTooltip('Copy all visible details'), findsOneWidget);
  });

  testWidgets('loads older pages and shows incomplete-log warnings', (
    tester,
  ) async {
    final source = _PagedLogs();
    await tester.pumpWidget(
      MaterialApp(
        theme: KeveraTheme.light(),
        home: LogViewerPage(core: _FakeCore(), dataSource: source),
      ),
    );
    await tester.pumpAndSettle();
    expect(
      find.text('Some logs could not be loaded or saved.'),
      findsOneWidget,
    );
    await tester.tap(find.text('Load older logs'));
    await tester.pumpAndSettle();
    expect(source.cursors, [null, 'older']);
    expect(find.text('Older error'), findsOneWidget);
    expect(find.text('Newest error'), findsOneWidget);
    expect(find.text('Load older logs'), findsNothing);
  });

  testWidgets('context tab explains the private-text opt-in', (tester) async {
    final source = _FakeLoggingDataSource();
    await tester.pumpWidget(
      MaterialApp(
        theme: KeveraTheme.light(),
        home: LogViewerPage(core: _FakeCore(), dataSource: source),
      ),
    );
    await tester.pumpAndSettle();

    await tester.tap(find.text('Context'));
    await tester.pumpAndSettle();

    expect(find.textContaining('stores private prompt text'), findsOneWidget);
  });

  testWidgets('log settings make private context capture an explicit opt-in', (
    tester,
  ) async {
    final source = _FakeLoggingDataSource();
    await tester.pumpWidget(
      MaterialApp(
        theme: KeveraTheme.light(),
        home: LogViewerPage(core: _FakeCore(), dataSource: source),
      ),
    );
    await tester.pumpAndSettle();

    await tester.tap(find.byTooltip('Log Settings'));
    await tester.pumpAndSettle();

    expect(find.text('Context Logs'), findsOneWidget);
    expect(
      find.textContaining('May contain private conversations'),
      findsOneWidget,
    );
    expect(source.settings.contextEnabled, isFalse);

    await tester.tap(find.byType(KeSwitch).at(2));
    await tester.pumpAndSettle();
    expect(source.settings.contextEnabled, isTrue);
  });
}
