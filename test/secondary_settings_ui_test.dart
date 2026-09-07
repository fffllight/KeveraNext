import 'package:flutter/material.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/settings/mcp_servers_page.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/settings/provider_profiles_page.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/api/providers.dart';
import 'package:kevera_next/src/rust/error.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

class _SecondarySettingsCore implements KeveraCore {
  _SecondarySettingsCore({
    this.profiles = const [],
    this.servers = const [],
    this.connectError,
  });

  final List<ProviderProfileView> profiles;
  final List<McpServerView> servers;
  Object? connectError;

  @override
  Future<McpServerView> connectMcpServer({required String id}) async {
    if (connectError case final error?) throw error;
    return servers.singleWhere((server) => server.id == id);
  }

  @override
  Future<List<ProviderProfileView>> listProviderProfiles() async => profiles;

  @override
  Future<List<SupplierView>> listSuppliers() async => [
    for (final p in profiles)
      SupplierView(
        id: p.id,
        config: SupplierInput(
          displayName: p.displayName,
          kind: 'openai_compatible',
          baseUrl: p.baseUrl,
          allowInsecureHttp: p.allowInsecureHttp,
          customBody: '{}',
        ),
      ),
  ];

  @override
  Future<List<ModelView>> listModels({String? providerId}) async => [];

  @override
  Future<List<McpServerView>> listMcpServers() async => servers;

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

void main() {
  setUp(() => FlutterSecureStorage.setMockInitialValues({}));

  testWidgets('provider menu uses the shared secondary-page vocabulary', (
    tester,
  ) async {
    final core = _SecondarySettingsCore(
      profiles: const [
        ProviderProfileView(
          id: 'provider-1',
          displayName: 'Daily model',
          kind: ProviderKindView.openAiCompatible,
          baseUrl: 'https://example.com/v1',
          model: 'model-1',
          allowInsecureHttp: false,
          isActive: true,
          position: 0,
          createdAtMs: 0,
          updatedAtMs: 0,
          useResponsesApi: false,
        ),
      ],
    );

    await tester.pumpWidget(
      MaterialApp(
        theme: KeveraTheme.light(),
        home: ProviderProfilesPage(
          core: core,
          credentialStore: ProviderProfileCredentialStore(),
        ),
      ),
    );
    await tester.pumpAndSettle();

    expect(find.byType(KeAppBar), findsOneWidget);
    expect(find.widgetWithText(KeCard, 'Daily model'), findsOneWidget);
    expect(find.widgetWithText(KeListRow, 'Daily model'), findsOneWidget);
    expect(find.text('OpenAI Chat Completions · 0 models'), findsOneWidget);
    expect(find.byTooltip('Add Provider'), findsOneWidget);
    expect(find.byType(ListTile), findsNothing);
  });

  testWidgets('MCP menu uses Ke rows and the shared switch', (tester) async {
    final core = _SecondarySettingsCore(
      servers: const [
        McpServerView(
          id: 'server-1',
          displayName: 'Local tools',
          serverUrl: 'https://example.com/mcp',
          allowInsecureHttp: false,
          enabled: true,
          position: 0,
          state: McpConnectionStateView.disconnected,
          toolCount: 0,
          createdAtMs: 0,
          updatedAtMs: 0,
        ),
      ],
    );

    await tester.pumpWidget(
      MaterialApp(
        theme: KeveraTheme.light(),
        home: McpServersPage(core: core),
      ),
    );
    await tester.pumpAndSettle();

    expect(find.byType(KeAppBar), findsOneWidget);
    expect(find.byType(KeListGroup), findsOneWidget);
    expect(find.byType(KeListRow), findsOneWidget);
    expect(find.byType(KeSwitch), findsOneWidget);
    expect(find.byType(ListTile), findsNothing);
  });

  testWidgets('MCP connection explains runtime busy and permits retry', (
    tester,
  ) async {
    final core = _SecondarySettingsCore(
      connectError: const CoreError(
        kind: CoreErrorKind.runtimeBusy,
        code: 'runtime_busy',
        debugContext: 'Core configuration is currently being updated.',
      ),
      servers: const [
        McpServerView(
          id: 'server-1',
          displayName: 'Local tools',
          serverUrl: 'https://example.com/mcp',
          allowInsecureHttp: false,
          enabled: true,
          position: 0,
          state: McpConnectionStateView.disconnected,
          toolCount: 0,
          createdAtMs: 0,
          updatedAtMs: 0,
        ),
      ],
    );
    await tester.pumpWidget(
      MaterialApp(
        theme: KeveraTheme.light(),
        home: McpServersPage(core: core),
      ),
    );
    await tester.pumpAndSettle();
    await tester.tap(find.byTooltip('Connect'));
    await tester.pumpAndSettle();
    expect(
      find.text('Another operation is still running. Try again shortly.'),
      findsOneWidget,
    );
    expect(find.text('Could not connect to the MCP server.'), findsNothing);

    core.connectError = null;
    ScaffoldMessenger.of(tester.element(find.byType(McpServersPage)))
        .removeCurrentSnackBar();
    await tester.pumpAndSettle();
    await tester.tap(find.byTooltip('Connect'));
    await tester.pumpAndSettle();
    expect(find.textContaining('Connected to Local tools'), findsOneWidget);
  });
}
