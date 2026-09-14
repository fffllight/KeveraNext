import 'package:kevera_next/l10n/app_localizations.dart';
import 'package:kevera_next/src/rust/error.dart';

String coreErrorMessage(AppLocalizations l10n, Object error) {
  if (error case CoreError(:final code, :final kind)) {
    if (code == 'restore_committed_reinitialize') {
      return l10n.restoreCommittedReinitialize;
    }
    if (code == 'prompt_expansion_limit') return l10n.interopExpansionLimit;
    if (code == 'preset_sampling_unsupported') {
      return l10n.interopSamplingUnsupported;
    }
    if (code == 'context_summary_failed') return l10n.contextSummaryFailed;
    if (code == 'tavern_conflict') return l10n.errorTavernConflict;
    if (code == 'tavern_unsupported') return l10n.tavernUnsupported;
    if (code == 'worldbook_context_unknown') {
      return l10n.worldbookContextUnknown;
    }
    if (code == 'named_messages_unsupported') {
      return l10n.namedMessagesUnsupported;
    }
    if (code == 'prompt_budget_exceeded') {
      return l10n.errorPromptBudgetExceeded;
    }
    return switch (kind) {
      CoreErrorKind.network => l10n.errorNetwork,
      CoreErrorKind.authentication => l10n.errorAuthentication,
      CoreErrorKind.rateLimit => l10n.errorRateLimit,
      CoreErrorKind.provider => l10n.errorProvider,
      CoreErrorKind.protocol => l10n.errorProtocol,
      CoreErrorKind.tool => l10n.errorTool,
      CoreErrorKind.storage => l10n.errorStorage,
      CoreErrorKind.cancelled => l10n.errorCancelled,
      CoreErrorKind.invalidInput => l10n.errorInvalidInput,
      CoreErrorKind.internal => l10n.errorInternal,
      CoreErrorKind.conversationBusy => l10n.errorConversationBusy,
      CoreErrorKind.runtimeBusy => l10n.errorRuntimeBusy,
      CoreErrorKind.notFound => l10n.errorNotFound,
    };
  }
  if (error is FormatException) return l10n.errorInvalidInput;
  return l10n.errorUnknown;
}

String coreErrorCodeMessage(AppLocalizations l10n, String code) =>
    switch (code) {
      'connection_successful' => l10n.connectionSuccessful,
      'prompt_budget_exceeded' => l10n.errorPromptBudgetExceeded,
      'network_unavailable' => l10n.errorNetwork,
      'authentication_failed' => l10n.errorAuthentication,
      'rate_limited' => l10n.errorRateLimit,
      'provider_failed' => l10n.errorProvider,
      'protocol_error' => l10n.errorProtocol,
      'tool_failed' => l10n.errorTool,
      'storage_unavailable' || 'storage_operation_failed' => l10n.errorStorage,
      'generation_cancelled' => l10n.errorCancelled,
      'generation_interrupted' => l10n.conversationPreviewGenerationInterrupted,
      'model_test_cancelled' => l10n.statusCancelled,
      'invalid_input' || 'card_parse_failed' => l10n.errorInvalidInput,
      'tavern_conflict' => l10n.errorTavernConflict,
      'tavern_unsupported' => l10n.tavernUnsupported,
      'worldbook_context_unknown' => l10n.worldbookContextUnknown,
      'named_messages_unsupported' => l10n.namedMessagesUnsupported,
      'internal_error' => l10n.errorInternal,
      'conversation_busy' => l10n.errorConversationBusy,
      'runtime_busy' => l10n.errorRuntimeBusy,
      'not_found' => l10n.errorNotFound,
      _ => l10n.errorUnknown,
    };
