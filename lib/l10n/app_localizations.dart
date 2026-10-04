import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:intl/intl.dart' as intl;

import 'app_localizations_en.dart';
import 'app_localizations_zh.dart';

// ignore_for_file: type=lint

/// Callers can lookup localized strings with an instance of AppLocalizations
/// returned by `AppLocalizations.of(context)`.
///
/// Applications need to include `AppLocalizations.delegate()` in their app's
/// `localizationDelegates` list, and the locales they support in the app's
/// `supportedLocales` list. For example:
///
/// ```dart
/// import 'l10n/app_localizations.dart';
///
/// return MaterialApp(
///   localizationsDelegates: AppLocalizations.localizationsDelegates,
///   supportedLocales: AppLocalizations.supportedLocales,
///   home: MyApplicationHome(),
/// );
/// ```
///
/// ## Update pubspec.yaml
///
/// Please make sure to update your pubspec.yaml to include the following
/// packages:
///
/// ```yaml
/// dependencies:
///   # Internationalization support.
///   flutter_localizations:
///     sdk: flutter
///   intl: any # Use the pinned version from flutter_localizations
///
///   # Rest of dependencies
/// ```
///
/// ## iOS Applications
///
/// iOS applications define key application metadata, including supported
/// locales, in an Info.plist file that is built into the application bundle.
/// To configure the locales supported by your app, you’ll need to edit this
/// file.
///
/// First, open your project’s ios/Runner.xcworkspace Xcode workspace file.
/// Then, in the Project Navigator, open the Info.plist file under the Runner
/// project’s Runner folder.
///
/// Next, select the Information Property List item, select Add Item from the
/// Editor menu, then select Localizations from the pop-up menu.
///
/// Select and expand the newly-created Localizations item then, for each
/// locale your application supports, add a new item and select the locale
/// you wish to add from the pop-up menu in the Value field. This list should
/// be consistent with the languages listed in the AppLocalizations.supportedLocales
/// property.
abstract class AppLocalizations {
  AppLocalizations(String locale)
    : localeName = intl.Intl.canonicalizedLocale(locale.toString());

  final String localeName;

  static AppLocalizations of(BuildContext context) {
    return Localizations.of<AppLocalizations>(context, AppLocalizations)!;
  }

  static const LocalizationsDelegate<AppLocalizations> delegate =
      _AppLocalizationsDelegate();

  /// A list of this localizations delegate along with the default localizations
  /// delegates.
  ///
  /// Returns a list of localizations delegates containing this delegate along with
  /// GlobalMaterialLocalizations.delegate, GlobalCupertinoLocalizations.delegate,
  /// and GlobalWidgetsLocalizations.delegate.
  ///
  /// Additional delegates can be added by appending to this list in
  /// MaterialApp. This list does not have to be used at all if a custom list
  /// of delegates is preferred or required.
  static const List<LocalizationsDelegate<dynamic>> localizationsDelegates =
      <LocalizationsDelegate<dynamic>>[
        delegate,
        GlobalMaterialLocalizations.delegate,
        GlobalCupertinoLocalizations.delegate,
        GlobalWidgetsLocalizations.delegate,
      ];

  /// A list of this localizations delegate's supported locales.
  static const List<Locale> supportedLocales = <Locale>[
    Locale('en'),
    Locale('zh'),
  ];

  /// No description provided for @tavernWorldbookEntryName.
  ///
  /// In en, this message translates to:
  /// **'Entry name'**
  String get tavernWorldbookEntryName;

  /// No description provided for @tavernWorldbooks.
  ///
  /// In en, this message translates to:
  /// **'Worldbooks'**
  String get tavernWorldbooks;

  /// No description provided for @tavernNewWorldbook.
  ///
  /// In en, this message translates to:
  /// **'New worldbook'**
  String get tavernNewWorldbook;

  /// No description provided for @tavernNewWorldbookEntry.
  ///
  /// In en, this message translates to:
  /// **'New entry'**
  String get tavernNewWorldbookEntry;

  /// No description provided for @tavernWorldbookName.
  ///
  /// In en, this message translates to:
  /// **'Worldbook name'**
  String get tavernWorldbookName;

  /// No description provided for @tavernWorldbookContent.
  ///
  /// In en, this message translates to:
  /// **'Entry content'**
  String get tavernWorldbookContent;

  /// No description provided for @tavernBindChatWorldbook.
  ///
  /// In en, this message translates to:
  /// **'Bind to this chat'**
  String get tavernBindChatWorldbook;

  /// No description provided for @restoreCommittedReinitialize.
  ///
  /// In en, this message translates to:
  /// **'Backup restored, but runtime initialization failed. Restart the app before generating again.'**
  String get restoreCommittedReinitialize;

  /// No description provided for @tavernScriptSettings.
  ///
  /// In en, this message translates to:
  /// **'Script settings'**
  String get tavernScriptSettings;

  /// No description provided for @tavernScripts.
  ///
  /// In en, this message translates to:
  /// **'Assistant scripts'**
  String get tavernScripts;

  /// No description provided for @tavernRegexes.
  ///
  /// In en, this message translates to:
  /// **'Tavern regular expressions'**
  String get tavernRegexes;

  /// No description provided for @tavernGlobalRegexes.
  ///
  /// In en, this message translates to:
  /// **'Global regular expressions'**
  String get tavernGlobalRegexes;

  /// No description provided for @tavernUnnamedRegex.
  ///
  /// In en, this message translates to:
  /// **'Unnamed'**
  String get tavernUnnamedRegex;

  /// No description provided for @tavernGlobalScripts.
  ///
  /// In en, this message translates to:
  /// **'Global scripts'**
  String get tavernGlobalScripts;

  /// No description provided for @tavernNewScript.
  ///
  /// In en, this message translates to:
  /// **'New script'**
  String get tavernNewScript;

  /// No description provided for @tavernScriptName.
  ///
  /// In en, this message translates to:
  /// **'Script name'**
  String get tavernScriptName;

  /// No description provided for @tavernScriptSource.
  ///
  /// In en, this message translates to:
  /// **'JavaScript source'**
  String get tavernScriptSource;

  /// No description provided for @appTitle.
  ///
  /// In en, this message translates to:
  /// **'Kevera'**
  String get appTitle;

  /// No description provided for @about.
  ///
  /// In en, this message translates to:
  /// **'About'**
  String get about;

  /// No description provided for @aboutDescription.
  ///
  /// In en, this message translates to:
  /// **'An Android app for LLM chat and roleplay.'**
  String get aboutDescription;

  /// No description provided for @aboutRepository.
  ///
  /// In en, this message translates to:
  /// **'Project repository'**
  String get aboutRepository;

  /// No description provided for @aboutReferences.
  ///
  /// In en, this message translates to:
  /// **'Reference projects and specifications'**
  String get aboutReferences;

  /// No description provided for @aboutLinkOpenFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not open the link. Check that a browser is available.'**
  String get aboutLinkOpenFailed;

  /// No description provided for @referenceKevera.
  ///
  /// In en, this message translates to:
  /// **'Legacy Kevera'**
  String get referenceKevera;

  /// No description provided for @referenceKeveraDescription.
  ///
  /// In en, this message translates to:
  /// **'Reference for feature requirements, interactions, and platform behavior.'**
  String get referenceKeveraDescription;

  /// No description provided for @referenceAndroidLiquidGlass.
  ///
  /// In en, this message translates to:
  /// **'AndroidLiquidGlass'**
  String get referenceAndroidLiquidGlass;

  /// No description provided for @referenceAndroidLiquidGlassDescription.
  ///
  /// In en, this message translates to:
  /// **'Reference for the bottom navigation drag, spring, and selection-lens interactions (not its glass rendering).'**
  String get referenceAndroidLiquidGlassDescription;

  /// No description provided for @referenceZeroAI.
  ///
  /// In en, this message translates to:
  /// **'ZeroAI'**
  String get referenceZeroAI;

  /// No description provided for @referenceZeroAIDescription.
  ///
  /// In en, this message translates to:
  /// **'Reference for Android and Rust integration.'**
  String get referenceZeroAIDescription;

  /// No description provided for @referenceZeroClaw.
  ///
  /// In en, this message translates to:
  /// **'ZeroClaw'**
  String get referenceZeroClaw;

  /// No description provided for @referenceZeroClawDescription.
  ///
  /// In en, this message translates to:
  /// **'Reference for provider protocols, streaming, and tool execution.'**
  String get referenceZeroClawDescription;

  /// No description provided for @referenceSillyTavern.
  ///
  /// In en, this message translates to:
  /// **'SillyTavern'**
  String get referenceSillyTavern;

  /// No description provided for @referenceSillyTavernDescription.
  ///
  /// In en, this message translates to:
  /// **'Reference for roleplay, prompts, and interoperability behavior.'**
  String get referenceSillyTavernDescription;

  /// No description provided for @referenceTavernHelper.
  ///
  /// In en, this message translates to:
  /// **'Tavern Helper (JS-Slash-Runner)'**
  String get referenceTavernHelper;

  /// No description provided for @referenceTavernHelperDescription.
  ///
  /// In en, this message translates to:
  /// **'Source for the built-in Tavern Helper interfaces and runtime.'**
  String get referenceTavernHelperDescription;

  /// No description provided for @referenceCharacterCardV2.
  ///
  /// In en, this message translates to:
  /// **'Character Card V2'**
  String get referenceCharacterCardV2;

  /// No description provided for @referenceCharacterCardV2Description.
  ///
  /// In en, this message translates to:
  /// **'Reference specification for the V2 character card format.'**
  String get referenceCharacterCardV2Description;

  /// No description provided for @referenceCharacterCardV3.
  ///
  /// In en, this message translates to:
  /// **'Character Card V3'**
  String get referenceCharacterCardV3;

  /// No description provided for @referenceCharacterCardV3Description.
  ///
  /// In en, this message translates to:
  /// **'Reference specification for the V3 character card format.'**
  String get referenceCharacterCardV3Description;

  /// No description provided for @referenceSillyTavernDocs.
  ///
  /// In en, this message translates to:
  /// **'SillyTavern Docs'**
  String get referenceSillyTavernDocs;

  /// No description provided for @referenceSillyTavernDocsDescription.
  ///
  /// In en, this message translates to:
  /// **'Documentation reference for character cards and interoperability.'**
  String get referenceSillyTavernDocsDescription;

  /// No description provided for @referenceGroupGreetings.
  ///
  /// In en, this message translates to:
  /// **'Extension-GroupGreetings'**
  String get referenceGroupGreetings;

  /// No description provided for @referenceGroupGreetingsDescription.
  ///
  /// In en, this message translates to:
  /// **'Reference for group greeting behavior.'**
  String get referenceGroupGreetingsDescription;

  /// No description provided for @settings.
  ///
  /// In en, this message translates to:
  /// **'Settings'**
  String get settings;

  /// No description provided for @display.
  ///
  /// In en, this message translates to:
  /// **'Display'**
  String get display;

  /// No description provided for @appLanguage.
  ///
  /// In en, this message translates to:
  /// **'App Language'**
  String get appLanguage;

  /// No description provided for @appLanguageSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Choose the interface language'**
  String get appLanguageSubtitle;

  /// No description provided for @languageSystem.
  ///
  /// In en, this message translates to:
  /// **'Follow system'**
  String get languageSystem;

  /// No description provided for @languageSimplifiedChinese.
  ///
  /// In en, this message translates to:
  /// **'Simplified Chinese'**
  String get languageSimplifiedChinese;

  /// No description provided for @languageEnglish.
  ///
  /// In en, this message translates to:
  /// **'English'**
  String get languageEnglish;

  /// No description provided for @colorMode.
  ///
  /// In en, this message translates to:
  /// **'Color Mode'**
  String get colorMode;

  /// No description provided for @theme.
  ///
  /// In en, this message translates to:
  /// **'Theme'**
  String get theme;

  /// No description provided for @themeSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Light, dark, or follow the system'**
  String get themeSubtitle;

  /// No description provided for @themeAuto.
  ///
  /// In en, this message translates to:
  /// **'Auto'**
  String get themeAuto;

  /// No description provided for @themeLight.
  ///
  /// In en, this message translates to:
  /// **'Light'**
  String get themeLight;

  /// No description provided for @themeDark.
  ///
  /// In en, this message translates to:
  /// **'Dark'**
  String get themeDark;

  /// No description provided for @rendering.
  ///
  /// In en, this message translates to:
  /// **'Rendering'**
  String get rendering;

  /// No description provided for @userMarkdown.
  ///
  /// In en, this message translates to:
  /// **'User Markdown'**
  String get userMarkdown;

  /// No description provided for @userMarkdownSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Render your messages with Markdown'**
  String get userMarkdownSubtitle;

  /// No description provided for @assistantMarkdown.
  ///
  /// In en, this message translates to:
  /// **'Assistant Markdown'**
  String get assistantMarkdown;

  /// No description provided for @assistantMarkdownSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Render assistant replies with Markdown'**
  String get assistantMarkdownSubtitle;

  /// No description provided for @reasoningMarkdown.
  ///
  /// In en, this message translates to:
  /// **'Reasoning Markdown'**
  String get reasoningMarkdown;

  /// No description provided for @reasoningMarkdownSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Render thinking text with Markdown'**
  String get reasoningMarkdownSubtitle;

  /// No description provided for @collapseCodeBlocks.
  ///
  /// In en, this message translates to:
  /// **'Collapse Code Blocks'**
  String get collapseCodeBlocks;

  /// No description provided for @collapseCodeBlocksSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Auto-collapse long code blocks'**
  String get collapseCodeBlocksSubtitle;

  /// No description provided for @collapseThreshold.
  ///
  /// In en, this message translates to:
  /// **'Collapse Threshold'**
  String get collapseThreshold;

  /// No description provided for @collapseThresholdSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Lines before a code block collapses'**
  String get collapseThresholdSubtitle;

  /// No description provided for @wrapCode.
  ///
  /// In en, this message translates to:
  /// **'Wrap Code'**
  String get wrapCode;

  /// No description provided for @wrapCodeSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Wrap long code lines instead of horizontal scrolling'**
  String get wrapCodeSubtitle;

  /// No description provided for @cancel.
  ///
  /// In en, this message translates to:
  /// **'Cancel'**
  String get cancel;

  /// No description provided for @save.
  ///
  /// In en, this message translates to:
  /// **'Save'**
  String get save;

  /// No description provided for @saving.
  ///
  /// In en, this message translates to:
  /// **'Saving…'**
  String get saving;

  /// No description provided for @delete.
  ///
  /// In en, this message translates to:
  /// **'Delete'**
  String get delete;

  /// No description provided for @edit.
  ///
  /// In en, this message translates to:
  /// **'Edit'**
  String get edit;

  /// No description provided for @retry.
  ///
  /// In en, this message translates to:
  /// **'Retry'**
  String get retry;

  /// No description provided for @tryAgain.
  ///
  /// In en, this message translates to:
  /// **'Try Again'**
  String get tryAgain;

  /// No description provided for @close.
  ///
  /// In en, this message translates to:
  /// **'Close'**
  String get close;

  /// No description provided for @done.
  ///
  /// In en, this message translates to:
  /// **'Done'**
  String get done;

  /// No description provided for @add.
  ///
  /// In en, this message translates to:
  /// **'Add'**
  String get add;

  /// No description provided for @search.
  ///
  /// In en, this message translates to:
  /// **'Search'**
  String get search;

  /// No description provided for @refresh.
  ///
  /// In en, this message translates to:
  /// **'Refresh'**
  String get refresh;

  /// No description provided for @copy.
  ///
  /// In en, this message translates to:
  /// **'Copy'**
  String get copy;

  /// No description provided for @codeLanguage.
  ///
  /// In en, this message translates to:
  /// **'Code'**
  String get codeLanguage;

  /// No description provided for @clear.
  ///
  /// In en, this message translates to:
  /// **'Clear'**
  String get clear;

  /// No description provided for @none.
  ///
  /// In en, this message translates to:
  /// **'None'**
  String get none;

  /// No description provided for @enabled.
  ///
  /// In en, this message translates to:
  /// **'Enabled'**
  String get enabled;

  /// No description provided for @disabled.
  ///
  /// In en, this message translates to:
  /// **'Disabled'**
  String get disabled;

  /// No description provided for @unspecified.
  ///
  /// In en, this message translates to:
  /// **'Unspecified'**
  String get unspecified;

  /// No description provided for @loading.
  ///
  /// In en, this message translates to:
  /// **'Loading…'**
  String get loading;

  /// No description provided for @processing.
  ///
  /// In en, this message translates to:
  /// **'Processing…'**
  String get processing;

  /// No description provided for @generationGenerating.
  ///
  /// In en, this message translates to:
  /// **'Generating…'**
  String get generationGenerating;

  /// No description provided for @generationGeneratingDetail.
  ///
  /// In en, this message translates to:
  /// **'Generating response…'**
  String get generationGeneratingDetail;

  /// No description provided for @generationThinking.
  ///
  /// In en, this message translates to:
  /// **'Thinking…'**
  String get generationThinking;

  /// No description provided for @generationUsingTool.
  ///
  /// In en, this message translates to:
  /// **'Using {toolName}…'**
  String generationUsingTool(String toolName);

  /// No description provided for @generationCompleted.
  ///
  /// In en, this message translates to:
  /// **'Completed'**
  String get generationCompleted;

  /// No description provided for @generationCancelled.
  ///
  /// In en, this message translates to:
  /// **'Cancelled'**
  String get generationCancelled;

  /// No description provided for @generationFailed.
  ///
  /// In en, this message translates to:
  /// **'Generation failed'**
  String get generationFailed;

  /// No description provided for @notificationChannelGeneration.
  ///
  /// In en, this message translates to:
  /// **'Generation'**
  String get notificationChannelGeneration;

  /// No description provided for @notificationChannelGenerationDescription.
  ///
  /// In en, this message translates to:
  /// **'Active LLM generation background execution status'**
  String get notificationChannelGenerationDescription;

  /// No description provided for @notificationCancelAction.
  ///
  /// In en, this message translates to:
  /// **'Cancel'**
  String get notificationCancelAction;

  /// No description provided for @errorNetwork.
  ///
  /// In en, this message translates to:
  /// **'Could not reach the model provider.'**
  String get errorNetwork;

  /// No description provided for @errorAuthentication.
  ///
  /// In en, this message translates to:
  /// **'Authentication failed. Check the provider credentials.'**
  String get errorAuthentication;

  /// No description provided for @errorRateLimit.
  ///
  /// In en, this message translates to:
  /// **'The model provider rate limit was reached. Try again later.'**
  String get errorRateLimit;

  /// No description provided for @errorProvider.
  ///
  /// In en, this message translates to:
  /// **'The model provider could not complete the response.'**
  String get errorProvider;

  /// No description provided for @errorProtocol.
  ///
  /// In en, this message translates to:
  /// **'The model provider returned an incomplete response.'**
  String get errorProtocol;

  /// No description provided for @errorTool.
  ///
  /// In en, this message translates to:
  /// **'The tool could not complete the request.'**
  String get errorTool;

  /// No description provided for @errorStorage.
  ///
  /// In en, this message translates to:
  /// **'Could not access local app data.'**
  String get errorStorage;

  /// No description provided for @errorCancelled.
  ///
  /// In en, this message translates to:
  /// **'Generation was cancelled.'**
  String get errorCancelled;

  /// No description provided for @errorInvalidInput.
  ///
  /// In en, this message translates to:
  /// **'The provided information is invalid.'**
  String get errorInvalidInput;

  /// No description provided for @errorTavernConflict.
  ///
  /// In en, this message translates to:
  /// **'The script state has changed. Reload the assistant before continuing.'**
  String get errorTavernConflict;

  /// No description provided for @tavernHelper.
  ///
  /// In en, this message translates to:
  /// **'Tavern Helper'**
  String get tavernHelper;

  /// No description provided for @tavernNoFrontend.
  ///
  /// In en, this message translates to:
  /// **'This conversation has no complete frontend HTML blocks.'**
  String get tavernNoFrontend;

  /// No description provided for @tavernEngineFailed.
  ///
  /// In en, this message translates to:
  /// **'The built-in browser or assistant connection failed.'**
  String get tavernEngineFailed;

  /// No description provided for @tavernFlushFailed.
  ///
  /// In en, this message translates to:
  /// **'Script changes could not be saved. Keep this panel open and retry.'**
  String get tavernFlushFailed;

  /// No description provided for @tavernUnsupported.
  ///
  /// In en, this message translates to:
  /// **'This Tavern Helper capability is not supported yet.'**
  String get tavernUnsupported;

  /// No description provided for @worldbookContextUnknown.
  ///
  /// In en, this message translates to:
  /// **'Activating the World Book needs a context window for this model. Fill in the context window and response reserve in model settings.'**
  String get worldbookContextUnknown;

  /// No description provided for @namedMessagesUnsupported.
  ///
  /// In en, this message translates to:
  /// **'This connection does not support messages with participant names. Use an OpenAI Chat Completions connection.'**
  String get namedMessagesUnsupported;

  /// No description provided for @errorPromptBudgetExceeded.
  ///
  /// In en, this message translates to:
  /// **'The prompt configuration exceeds the context budget. Increase the context window, reduce the response reserve, or shorten prompt modules.'**
  String get errorPromptBudgetExceeded;

  /// No description provided for @errorInternal.
  ///
  /// In en, this message translates to:
  /// **'Kevera could not complete that operation.'**
  String get errorInternal;

  /// No description provided for @errorConversationBusy.
  ///
  /// In en, this message translates to:
  /// **'A generation is already running. Stop it first.'**
  String get errorConversationBusy;

  /// No description provided for @errorRuntimeBusy.
  ///
  /// In en, this message translates to:
  /// **'Another operation is still running. Try again shortly.'**
  String get errorRuntimeBusy;

  /// No description provided for @errorNotFound.
  ///
  /// In en, this message translates to:
  /// **'The requested item no longer exists.'**
  String get errorNotFound;

  /// No description provided for @errorUnknown.
  ///
  /// In en, this message translates to:
  /// **'Something went wrong.'**
  String get errorUnknown;

  /// No description provided for @connectionSuccessful.
  ///
  /// In en, this message translates to:
  /// **'Connection successful'**
  String get connectionSuccessful;

  /// No description provided for @connectionSuccessfulWithLatency.
  ///
  /// In en, this message translates to:
  /// **'Connection successful · {latency} ms'**
  String connectionSuccessfulWithLatency(int latency);

  /// No description provided for @bootstrapStorageFailure.
  ///
  /// In en, this message translates to:
  /// **'Kevera could not open local storage. Restart the app to try again.'**
  String get bootstrapStorageFailure;

  /// No description provided for @exportDiagnostics.
  ///
  /// In en, this message translates to:
  /// **'Export diagnostics'**
  String get exportDiagnostics;

  /// No description provided for @exportDiagnosticsFailure.
  ///
  /// In en, this message translates to:
  /// **'Could not export diagnostics. Check available storage.'**
  String get exportDiagnosticsFailure;

  /// No description provided for @chats.
  ///
  /// In en, this message translates to:
  /// **'Chats'**
  String get chats;

  /// No description provided for @characters.
  ///
  /// In en, this message translates to:
  /// **'Characters'**
  String get characters;

  /// No description provided for @discover.
  ///
  /// In en, this message translates to:
  /// **'Discover'**
  String get discover;

  /// No description provided for @socialAndMedia.
  ///
  /// In en, this message translates to:
  /// **'Social & Media'**
  String get socialAndMedia;

  /// No description provided for @moments.
  ///
  /// In en, this message translates to:
  /// **'Moments'**
  String get moments;

  /// No description provided for @momentsSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Character updates and shared stories'**
  String get momentsSubtitle;

  /// No description provided for @gallery.
  ///
  /// In en, this message translates to:
  /// **'Gallery'**
  String get gallery;

  /// No description provided for @gallerySubtitle.
  ///
  /// In en, this message translates to:
  /// **'Character visual assets and generated images'**
  String get gallerySubtitle;

  /// No description provided for @comingSoon.
  ///
  /// In en, this message translates to:
  /// **'{feature} will be available in a future update.'**
  String comingSoon(String feature);

  /// No description provided for @newChat.
  ///
  /// In en, this message translates to:
  /// **'New chat'**
  String get newChat;

  /// No description provided for @recent.
  ///
  /// In en, this message translates to:
  /// **'Recent'**
  String get recent;

  /// No description provided for @searchConversations.
  ///
  /// In en, this message translates to:
  /// **'Search'**
  String get searchConversations;

  /// No description provided for @longPressForActions.
  ///
  /// In en, this message translates to:
  /// **'Long-press for actions'**
  String get longPressForActions;

  /// No description provided for @noConversations.
  ///
  /// In en, this message translates to:
  /// **'No conversations yet.'**
  String get noConversations;

  /// No description provided for @conversationCount.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 conversation} other{{count} conversations}}'**
  String conversationCount(int count);

  /// No description provided for @noMessagesYet.
  ///
  /// In en, this message translates to:
  /// **'No messages yet'**
  String get noMessagesYet;

  /// No description provided for @pin.
  ///
  /// In en, this message translates to:
  /// **'Pin'**
  String get pin;

  /// No description provided for @unpin.
  ///
  /// In en, this message translates to:
  /// **'Unpin'**
  String get unpin;

  /// No description provided for @rename.
  ///
  /// In en, this message translates to:
  /// **'Rename'**
  String get rename;

  /// No description provided for @archive.
  ///
  /// In en, this message translates to:
  /// **'Archive'**
  String get archive;

  /// No description provided for @unarchive.
  ///
  /// In en, this message translates to:
  /// **'Unarchive'**
  String get unarchive;

  /// No description provided for @archived.
  ///
  /// In en, this message translates to:
  /// **'Archived'**
  String get archived;

  /// No description provided for @renameConversation.
  ///
  /// In en, this message translates to:
  /// **'Rename conversation'**
  String get renameConversation;

  /// No description provided for @titleLabel.
  ///
  /// In en, this message translates to:
  /// **'Title'**
  String get titleLabel;

  /// No description provided for @deleteConversationQuestion.
  ///
  /// In en, this message translates to:
  /// **'Delete conversation?'**
  String get deleteConversationQuestion;

  /// No description provided for @deleteConversationMessage.
  ///
  /// In en, this message translates to:
  /// **'Are you sure you want to delete “{title}”? This permanently removes messages and local attachments.'**
  String deleteConversationMessage(String title);

  /// No description provided for @deleteConversationWithToolsMessage.
  ///
  /// In en, this message translates to:
  /// **'Are you sure you want to delete “{title}”? This permanently removes messages and local attachments.\n\nExternal tool actions that already happened will not be undone.'**
  String deleteConversationWithToolsMessage(String title);

  /// No description provided for @conversationArchived.
  ///
  /// In en, this message translates to:
  /// **'Conversation archived'**
  String get conversationArchived;

  /// No description provided for @conversationUnarchived.
  ///
  /// In en, this message translates to:
  /// **'Conversation unarchived'**
  String get conversationUnarchived;

  /// No description provided for @conversationDeleted.
  ///
  /// In en, this message translates to:
  /// **'Conversation deleted'**
  String get conversationDeleted;

  /// No description provided for @generationMustStopBeforeArchive.
  ///
  /// In en, this message translates to:
  /// **'A generation is running. Stop it before archiving.'**
  String get generationMustStopBeforeArchive;

  /// No description provided for @generationMustStopBeforeDelete.
  ///
  /// In en, this message translates to:
  /// **'A generation is running. Stop it before deleting.'**
  String get generationMustStopBeforeDelete;

  /// No description provided for @generationMustStopBeforeBackup.
  ///
  /// In en, this message translates to:
  /// **'A generation is running. Stop it before backing up.'**
  String get generationMustStopBeforeBackup;

  /// No description provided for @generationMustStopBeforeRestore.
  ///
  /// In en, this message translates to:
  /// **'A generation is running. Stop it before restoring.'**
  String get generationMustStopBeforeRestore;

  /// No description provided for @generationMustStopBeforeExport.
  ///
  /// In en, this message translates to:
  /// **'A generation is running. Stop it before exporting.'**
  String get generationMustStopBeforeExport;

  /// No description provided for @loadConversationsFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not load conversations.'**
  String get loadConversationsFailed;

  /// No description provided for @loadArchivedConversationsFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not load archived conversations.'**
  String get loadArchivedConversationsFailed;

  /// No description provided for @createConversationFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not create the conversation.'**
  String get createConversationFailed;

  /// No description provided for @updatePinFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not update the pin.'**
  String get updatePinFailed;

  /// No description provided for @renameConversationFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not rename the conversation.'**
  String get renameConversationFailed;

  /// No description provided for @archiveConversationFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not archive the conversation.'**
  String get archiveConversationFailed;

  /// No description provided for @unarchiveConversationFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not unarchive the conversation.'**
  String get unarchiveConversationFailed;

  /// No description provided for @deleteConversationFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not delete the conversation.'**
  String get deleteConversationFailed;

  /// No description provided for @verifyToolActivityFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not verify external tool activity.'**
  String get verifyToolActivityFailed;

  /// No description provided for @noArchivedConversations.
  ///
  /// In en, this message translates to:
  /// **'No archived conversations.'**
  String get noArchivedConversations;

  /// No description provided for @archivedConversationsHint.
  ///
  /// In en, this message translates to:
  /// **'Chats you archive will appear here.'**
  String get archivedConversationsHint;

  /// No description provided for @backupKevera.
  ///
  /// In en, this message translates to:
  /// **'Back Up Kevera'**
  String get backupKevera;

  /// No description provided for @backup.
  ///
  /// In en, this message translates to:
  /// **'Back Up'**
  String get backup;

  /// No description provided for @backupDescription.
  ///
  /// In en, this message translates to:
  /// **'Creates a full local backup including conversations, the RP library (characters, personas, and presets), attachments, and API keys.\n\nThis backup is not encrypted. Keep it private. Custom request headers and other secure credentials are not included.'**
  String get backupDescription;

  /// No description provided for @backupSaved.
  ///
  /// In en, this message translates to:
  /// **'Backup saved'**
  String get backupSaved;

  /// No description provided for @backupFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not create the backup.'**
  String get backupFailed;

  /// No description provided for @restoreBackup.
  ///
  /// In en, this message translates to:
  /// **'Restore Backup'**
  String get restoreBackup;

  /// No description provided for @restore.
  ///
  /// In en, this message translates to:
  /// **'Restore'**
  String get restore;

  /// No description provided for @restoreDescription.
  ///
  /// In en, this message translates to:
  /// **'Restoring will replace all current local conversations, RP library items, and attachments with the contents of the backup.\n\nAPI keys included in the backup will be restored to secure storage. Older backups without keys leave existing keys unchanged.\n\nThis action cannot be undone.'**
  String get restoreDescription;

  /// No description provided for @backupRestored.
  ///
  /// In en, this message translates to:
  /// **'Backup restored.'**
  String get backupRestored;

  /// No description provided for @restoreFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not restore the backup.'**
  String get restoreFailed;

  /// No description provided for @exportConversation.
  ///
  /// In en, this message translates to:
  /// **'Export conversation'**
  String get exportConversation;

  /// No description provided for @exportMarkdown.
  ///
  /// In en, this message translates to:
  /// **'Markdown (.md)'**
  String get exportMarkdown;

  /// No description provided for @exportJson.
  ///
  /// In en, this message translates to:
  /// **'JSON (.json)'**
  String get exportJson;

  /// No description provided for @conversationExported.
  ///
  /// In en, this message translates to:
  /// **'Conversation exported'**
  String get conversationExported;

  /// No description provided for @exportConversationFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not export the conversation.'**
  String get exportConversationFailed;

  /// No description provided for @aiAndTools.
  ///
  /// In en, this message translates to:
  /// **'AI & Tools'**
  String get aiAndTools;

  /// No description provided for @modelSettings.
  ///
  /// In en, this message translates to:
  /// **'Model Settings'**
  String get modelSettings;

  /// No description provided for @modelSettingsSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Global chat, title summaries, chat suggestions, Scene State, and prompts'**
  String get modelSettingsSubtitle;

  /// No description provided for @modelProvider.
  ///
  /// In en, this message translates to:
  /// **'Model Provider'**
  String get modelProvider;

  /// No description provided for @noProviderSelected.
  ///
  /// In en, this message translates to:
  /// **'No provider selected'**
  String get noProviderSelected;

  /// No description provided for @mcpTools.
  ///
  /// In en, this message translates to:
  /// **'MCP Tools'**
  String get mcpTools;

  /// No description provided for @mcpServersSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Model Context Protocol servers'**
  String get mcpServersSubtitle;

  /// No description provided for @connectedCount.
  ///
  /// In en, this message translates to:
  /// **'{count} connected'**
  String connectedCount(int count);

  /// No description provided for @displayAndAppearance.
  ///
  /// In en, this message translates to:
  /// **'Display & Appearance'**
  String get displayAndAppearance;

  /// No description provided for @displaySubtitle.
  ///
  /// In en, this message translates to:
  /// **'Color mode and rendering preferences'**
  String get displaySubtitle;

  /// No description provided for @roleplayAndPersonas.
  ///
  /// In en, this message translates to:
  /// **'Roleplay & Personas'**
  String get roleplayAndPersonas;

  /// No description provided for @userPersonas.
  ///
  /// In en, this message translates to:
  /// **'User Personas'**
  String get userPersonas;

  /// No description provided for @personas.
  ///
  /// In en, this message translates to:
  /// **'Personas'**
  String get personas;

  /// No description provided for @promptPresets.
  ///
  /// In en, this message translates to:
  /// **'Prompt Presets'**
  String get promptPresets;

  /// No description provided for @dataAndConversations.
  ///
  /// In en, this message translates to:
  /// **'Data & Conversations'**
  String get dataAndConversations;

  /// No description provided for @archivedChats.
  ///
  /// In en, this message translates to:
  /// **'Archived Chats'**
  String get archivedChats;

  /// No description provided for @restoreKevera.
  ///
  /// In en, this message translates to:
  /// **'Restore Kevera'**
  String get restoreKevera;

  /// No description provided for @diagnostics.
  ///
  /// In en, this message translates to:
  /// **'Diagnostics'**
  String get diagnostics;

  /// No description provided for @logs.
  ///
  /// In en, this message translates to:
  /// **'Logs'**
  String get logs;

  /// No description provided for @system.
  ///
  /// In en, this message translates to:
  /// **'System'**
  String get system;

  /// No description provided for @platformSummary.
  ///
  /// In en, this message translates to:
  /// **'Android 17 / HyperOS 4 • Rust Core'**
  String get platformSummary;

  /// No description provided for @modelTaskChat.
  ///
  /// In en, this message translates to:
  /// **'Global Default Chat Model'**
  String get modelTaskChat;

  /// No description provided for @modelTaskTitle.
  ///
  /// In en, this message translates to:
  /// **'Title Summary'**
  String get modelTaskTitle;

  /// No description provided for @modelTaskSuggestions.
  ///
  /// In en, this message translates to:
  /// **'Chat Suggestions'**
  String get modelTaskSuggestions;

  /// No description provided for @modelTaskSceneState.
  ///
  /// In en, this message translates to:
  /// **'Scene State'**
  String get modelTaskSceneState;

  /// No description provided for @selectModel.
  ///
  /// In en, this message translates to:
  /// **'Select Model'**
  String get selectModel;

  /// No description provided for @prompt.
  ///
  /// In en, this message translates to:
  /// **'Prompt'**
  String get prompt;

  /// No description provided for @followChatModel.
  ///
  /// In en, this message translates to:
  /// **'Follow chat model (tool updates)'**
  String get followChatModel;

  /// No description provided for @off.
  ///
  /// In en, this message translates to:
  /// **'Off'**
  String get off;

  /// No description provided for @modelUnavailable.
  ///
  /// In en, this message translates to:
  /// **'Model unavailable. Select another model.'**
  String get modelUnavailable;

  /// No description provided for @modelNotSelected.
  ///
  /// In en, this message translates to:
  /// **'No model selected'**
  String get modelNotSelected;

  /// No description provided for @modelSettingsLoadFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not load or save model settings.'**
  String get modelSettingsLoadFailed;

  /// No description provided for @modelTasksExplanation.
  ///
  /// In en, this message translates to:
  /// **'The title is generated after the first successful reply. Chat suggestions are generated after a successful reply and can be inserted into the draft in order. The Scene State model updates after replies while preserving field locks and reply branches. Core assembles the global chat prompt together with the character and conversation preset.'**
  String get modelTasksExplanation;

  /// No description provided for @searchProviderOrModel.
  ///
  /// In en, this message translates to:
  /// **'Search providers or models'**
  String get searchProviderOrModel;

  /// No description provided for @addModelFirst.
  ///
  /// In en, this message translates to:
  /// **'Add a model in Provider settings first.'**
  String get addModelFirst;

  /// No description provided for @promptEditorTitle.
  ///
  /// In en, this message translates to:
  /// **'{title} Prompt'**
  String promptEditorTitle(String title);

  /// No description provided for @restorePreset.
  ///
  /// In en, this message translates to:
  /// **'Restore Preset'**
  String get restorePreset;

  /// No description provided for @taskPromptHint.
  ///
  /// In en, this message translates to:
  /// **'Enter a prompt. Core appends the conversation context and structured output constraints.'**
  String get taskPromptHint;

  /// No description provided for @mcpServers.
  ///
  /// In en, this message translates to:
  /// **'MCP Servers'**
  String get mcpServers;

  /// No description provided for @addServer.
  ///
  /// In en, this message translates to:
  /// **'Add Server'**
  String get addServer;

  /// No description provided for @servers.
  ///
  /// In en, this message translates to:
  /// **'Servers'**
  String get servers;

  /// No description provided for @connect.
  ///
  /// In en, this message translates to:
  /// **'Connect'**
  String get connect;

  /// No description provided for @disconnect.
  ///
  /// In en, this message translates to:
  /// **'Disconnect'**
  String get disconnect;

  /// No description provided for @connecting.
  ///
  /// In en, this message translates to:
  /// **'Connecting'**
  String get connecting;

  /// No description provided for @disconnected.
  ///
  /// In en, this message translates to:
  /// **'Disconnected'**
  String get disconnected;

  /// No description provided for @error.
  ///
  /// In en, this message translates to:
  /// **'Error'**
  String get error;

  /// No description provided for @toolCount.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 tool} other{{count} tools}}'**
  String toolCount(int count);

  /// No description provided for @connectedToServer.
  ///
  /// In en, this message translates to:
  /// **'Connected to {server} ({count, plural, =1{1 tool} other{{count} tools}})'**
  String connectedToServer(String server, int count);

  /// No description provided for @disconnectedFromServer.
  ///
  /// In en, this message translates to:
  /// **'Disconnected from {server}'**
  String disconnectedFromServer(String server);

  /// No description provided for @mcpConnectFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not connect to the MCP server.'**
  String get mcpConnectFailed;

  /// No description provided for @mcpDisconnectFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not disconnect from the MCP server.'**
  String get mcpDisconnectFailed;

  /// No description provided for @mcpUpdateFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not update the MCP server.'**
  String get mcpUpdateFailed;

  /// No description provided for @mcpDeleteFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not delete the MCP server.'**
  String get mcpDeleteFailed;

  /// No description provided for @mcpServerError.
  ///
  /// In en, this message translates to:
  /// **'Server connection error'**
  String get mcpServerError;

  /// No description provided for @deleteMcpServer.
  ///
  /// In en, this message translates to:
  /// **'Delete MCP Server'**
  String get deleteMcpServer;

  /// No description provided for @deleteMcpServerQuestion.
  ///
  /// In en, this message translates to:
  /// **'Are you sure you want to delete “{server}”?'**
  String deleteMcpServerQuestion(String server);

  /// No description provided for @mcpServerDeleted.
  ///
  /// In en, this message translates to:
  /// **'Deleted “{server}”'**
  String mcpServerDeleted(String server);

  /// No description provided for @noMcpServers.
  ///
  /// In en, this message translates to:
  /// **'No MCP servers configured'**
  String get noMcpServers;

  /// No description provided for @noMcpServersHint.
  ///
  /// In en, this message translates to:
  /// **'Add a server to make tools available to models.'**
  String get noMcpServersHint;

  /// No description provided for @addMcpServer.
  ///
  /// In en, this message translates to:
  /// **'Add MCP Server'**
  String get addMcpServer;

  /// No description provided for @editMcpServer.
  ///
  /// In en, this message translates to:
  /// **'Edit MCP Server'**
  String get editMcpServer;

  /// No description provided for @newMcpServer.
  ///
  /// In en, this message translates to:
  /// **'New MCP Server'**
  String get newMcpServer;

  /// No description provided for @serverSettings.
  ///
  /// In en, this message translates to:
  /// **'Server Settings'**
  String get serverSettings;

  /// No description provided for @serverName.
  ///
  /// In en, this message translates to:
  /// **'Server Name'**
  String get serverName;

  /// No description provided for @serverNameHint.
  ///
  /// In en, this message translates to:
  /// **'e.g. Local MCP, Weather Tools'**
  String get serverNameHint;

  /// No description provided for @serverNameRequired.
  ///
  /// In en, this message translates to:
  /// **'Server name cannot be empty.'**
  String get serverNameRequired;

  /// No description provided for @serverEndpoint.
  ///
  /// In en, this message translates to:
  /// **'Streamable HTTP Endpoint'**
  String get serverEndpoint;

  /// No description provided for @serverEndpointHint.
  ///
  /// In en, this message translates to:
  /// **'https://example.com/mcp'**
  String get serverEndpointHint;

  /// No description provided for @serverUrlRequired.
  ///
  /// In en, this message translates to:
  /// **'Server URL cannot be empty.'**
  String get serverUrlRequired;

  /// No description provided for @options.
  ///
  /// In en, this message translates to:
  /// **'Options'**
  String get options;

  /// No description provided for @mcpEnabledSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Allow connecting and using tools from this server'**
  String get mcpEnabledSubtitle;

  /// No description provided for @allowInsecureHttp.
  ///
  /// In en, this message translates to:
  /// **'Allow Insecure HTTP'**
  String get allowInsecureHttp;

  /// No description provided for @allowInsecureHttpSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Permit unencrypted http:// connections'**
  String get allowInsecureHttpSubtitle;

  /// No description provided for @mcpSaveFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not save the MCP server.'**
  String get mcpSaveFailed;

  /// No description provided for @providers.
  ///
  /// In en, this message translates to:
  /// **'Providers'**
  String get providers;

  /// No description provided for @addProvider.
  ///
  /// In en, this message translates to:
  /// **'Add Provider'**
  String get addProvider;

  /// No description provided for @connectModelProvider.
  ///
  /// In en, this message translates to:
  /// **'Connect your model provider'**
  String get connectModelProvider;

  /// No description provided for @connectModelProviderHint.
  ///
  /// In en, this message translates to:
  /// **'Add an API connection, then fetch the model list or add models manually.'**
  String get connectModelProviderHint;

  /// No description provided for @providerCountSummary.
  ///
  /// In en, this message translates to:
  /// **'{providers} providers · {models} models'**
  String providerCountSummary(int providers, int models);

  /// No description provided for @noMatchingProviders.
  ///
  /// In en, this message translates to:
  /// **'No matching providers'**
  String get noMatchingProviders;

  /// No description provided for @editProvider.
  ///
  /// In en, this message translates to:
  /// **'Edit provider'**
  String get editProvider;

  /// No description provided for @providerModelSummary.
  ///
  /// In en, this message translates to:
  /// **'{protocol} · {count, plural, =1{1 model} other{{count} models}}'**
  String providerModelSummary(String protocol, int count);

  /// No description provided for @currentModelName.
  ///
  /// In en, this message translates to:
  /// **'Current: {name}'**
  String currentModelName(String name);

  /// No description provided for @deleteModelsQuestion.
  ///
  /// In en, this message translates to:
  /// **'Delete {count, plural, =1{1 model} other{{count} models}}?'**
  String deleteModelsQuestion(int count);

  /// No description provided for @deleteModelsDescription.
  ///
  /// In en, this message translates to:
  /// **'This removes the selected models and their request headers. Change any default or task model that currently uses them first.'**
  String get deleteModelsDescription;

  /// No description provided for @modelsAdded.
  ///
  /// In en, this message translates to:
  /// **'Added {count, plural, =1{1 model} other{{count} models}}'**
  String modelsAdded(int count);

  /// No description provided for @selectedModels.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 model selected} other{{count} models selected}}'**
  String selectedModels(int count);

  /// No description provided for @providerSettings.
  ///
  /// In en, this message translates to:
  /// **'Provider Settings'**
  String get providerSettings;

  /// No description provided for @addModel.
  ///
  /// In en, this message translates to:
  /// **'Add Model'**
  String get addModel;

  /// No description provided for @modelCountFavorites.
  ///
  /// In en, this message translates to:
  /// **'{models} models · {favorites} favorites'**
  String modelCountFavorites(int models, int favorites);

  /// No description provided for @fetchModels.
  ///
  /// In en, this message translates to:
  /// **'Fetch Models'**
  String get fetchModels;

  /// No description provided for @searchModelNameOrId.
  ///
  /// In en, this message translates to:
  /// **'Search model name or ID'**
  String get searchModelNameOrId;

  /// No description provided for @favoritesOnly.
  ///
  /// In en, this message translates to:
  /// **'Favorites only'**
  String get favoritesOnly;

  /// No description provided for @bulkManage.
  ///
  /// In en, this message translates to:
  /// **'Bulk Manage'**
  String get bulkManage;

  /// No description provided for @selectAllResults.
  ///
  /// In en, this message translates to:
  /// **'Select all results'**
  String get selectAllResults;

  /// No description provided for @clearAllSelection.
  ///
  /// In en, this message translates to:
  /// **'Clear selection'**
  String get clearAllSelection;

  /// No description provided for @test.
  ///
  /// In en, this message translates to:
  /// **'Test'**
  String get test;

  /// No description provided for @cancelTest.
  ///
  /// In en, this message translates to:
  /// **'Cancel Test'**
  String get cancelTest;

  /// No description provided for @noModels.
  ///
  /// In en, this message translates to:
  /// **'No models yet'**
  String get noModels;

  /// No description provided for @noMatchingModels.
  ///
  /// In en, this message translates to:
  /// **'No matching models'**
  String get noMatchingModels;

  /// No description provided for @noModelsHint.
  ///
  /// In en, this message translates to:
  /// **'Fetch the model list from the provider or add a model ID manually.'**
  String get noModelsHint;

  /// No description provided for @noMatchingModelsHint.
  ///
  /// In en, this message translates to:
  /// **'Try another keyword or turn off the favorites filter.'**
  String get noMatchingModelsHint;

  /// No description provided for @capabilityVision.
  ///
  /// In en, this message translates to:
  /// **'Image Input (Vision)'**
  String get capabilityVision;

  /// No description provided for @capabilityTools.
  ///
  /// In en, this message translates to:
  /// **'Tools'**
  String get capabilityTools;

  /// No description provided for @capabilityReasoning.
  ///
  /// In en, this message translates to:
  /// **'Reasoning'**
  String get capabilityReasoning;

  /// No description provided for @favoriteModel.
  ///
  /// In en, this message translates to:
  /// **'Favorite Model'**
  String get favoriteModel;

  /// No description provided for @unfavoriteModel.
  ///
  /// In en, this message translates to:
  /// **'Remove from Favorites'**
  String get unfavoriteModel;

  /// No description provided for @currentDefaultModel.
  ///
  /// In en, this message translates to:
  /// **'Current default model'**
  String get currentDefaultModel;

  /// No description provided for @modelActions.
  ///
  /// In en, this message translates to:
  /// **'Model actions'**
  String get modelActions;

  /// No description provided for @setDefaultModel.
  ///
  /// In en, this message translates to:
  /// **'Set as Default Model'**
  String get setDefaultModel;

  /// No description provided for @clearDefaultModel.
  ///
  /// In en, this message translates to:
  /// **'Clear Default Model'**
  String get clearDefaultModel;

  /// No description provided for @editModel.
  ///
  /// In en, this message translates to:
  /// **'Edit Model'**
  String get editModel;

  /// No description provided for @copyModel.
  ///
  /// In en, this message translates to:
  /// **'Copy Model'**
  String get copyModel;

  /// No description provided for @addSelected.
  ///
  /// In en, this message translates to:
  /// **'Add Selected'**
  String get addSelected;

  /// No description provided for @selectedCount.
  ///
  /// In en, this message translates to:
  /// **'{count} selected'**
  String selectedCount(int count);

  /// No description provided for @alreadyAdded.
  ///
  /// In en, this message translates to:
  /// **'Already added'**
  String get alreadyAdded;

  /// No description provided for @providerReadCredentialsFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not read secure credentials. Try again.'**
  String get providerReadCredentialsFailed;

  /// No description provided for @providerNameRequired.
  ///
  /// In en, this message translates to:
  /// **'Enter a provider name.'**
  String get providerNameRequired;

  /// No description provided for @invalidJsonObject.
  ///
  /// In en, this message translates to:
  /// **'{label} must be a valid JSON object.'**
  String invalidJsonObject(String label);

  /// No description provided for @providerCredentialsRefreshFailed.
  ///
  /// In en, this message translates to:
  /// **'The configuration was saved, but Moments model credentials could not be refreshed.'**
  String get providerCredentialsRefreshFailed;

  /// No description provided for @credentialRollbackFailed.
  ///
  /// In en, this message translates to:
  /// **'Credential rollback also failed. Check the configuration again.'**
  String get credentialRollbackFailed;

  /// No description provided for @deleteProviderQuestion.
  ///
  /// In en, this message translates to:
  /// **'Delete provider?'**
  String get deleteProviderQuestion;

  /// No description provided for @deleteProviderDescription.
  ///
  /// In en, this message translates to:
  /// **'Remove this provider’s models first. Deleting it also clears its API key and request headers.'**
  String get deleteProviderDescription;

  /// No description provided for @quickStart.
  ///
  /// In en, this message translates to:
  /// **'Quick Start'**
  String get quickStart;

  /// No description provided for @quickStartDescription.
  ///
  /// In en, this message translates to:
  /// **'Choose a common protocol and enter an API key, or connect a custom service that supports the protocol.'**
  String get quickStartDescription;

  /// No description provided for @connection.
  ///
  /// In en, this message translates to:
  /// **'Connection'**
  String get connection;

  /// No description provided for @connectionDescription.
  ///
  /// In en, this message translates to:
  /// **'Enter the API root URL. The selected model protocol determines the request path. The key is stored only in secure device storage.'**
  String get connectionDescription;

  /// No description provided for @providerName.
  ///
  /// In en, this message translates to:
  /// **'Provider Name'**
  String get providerName;

  /// No description provided for @protocolType.
  ///
  /// In en, this message translates to:
  /// **'Protocol Type'**
  String get protocolType;

  /// No description provided for @openAiCompatible.
  ///
  /// In en, this message translates to:
  /// **'OpenAI Compatible'**
  String get openAiCompatible;

  /// No description provided for @openAi.
  ///
  /// In en, this message translates to:
  /// **'OpenAI'**
  String get openAi;

  /// No description provided for @openAiChatCompletions.
  ///
  /// In en, this message translates to:
  /// **'OpenAI Chat Completions'**
  String get openAiChatCompletions;

  /// No description provided for @openAiResponses.
  ///
  /// In en, this message translates to:
  /// **'OpenAI Responses'**
  String get openAiResponses;

  /// No description provided for @googleGemini.
  ///
  /// In en, this message translates to:
  /// **'Google Gemini'**
  String get googleGemini;

  /// No description provided for @geminiInteractions.
  ///
  /// In en, this message translates to:
  /// **'Gemini Interactions'**
  String get geminiInteractions;

  /// No description provided for @geminiGenerateContent.
  ///
  /// In en, this message translates to:
  /// **'Gemini Generate Content'**
  String get geminiGenerateContent;

  /// No description provided for @claudeMessages.
  ///
  /// In en, this message translates to:
  /// **'Claude Messages'**
  String get claudeMessages;

  /// No description provided for @claude.
  ///
  /// In en, this message translates to:
  /// **'Claude'**
  String get claude;

  /// No description provided for @apiRootUrl.
  ///
  /// In en, this message translates to:
  /// **'API Root URL'**
  String get apiRootUrl;

  /// No description provided for @officialUrlHint.
  ///
  /// In en, this message translates to:
  /// **'Leave empty to use the official URL'**
  String get officialUrlHint;

  /// No description provided for @apiKey.
  ///
  /// In en, this message translates to:
  /// **'API Key'**
  String get apiKey;

  /// No description provided for @hideSecret.
  ///
  /// In en, this message translates to:
  /// **'Hide key'**
  String get hideSecret;

  /// No description provided for @showSecret.
  ///
  /// In en, this message translates to:
  /// **'Show key'**
  String get showSecret;

  /// No description provided for @advancedConfiguration.
  ///
  /// In en, this message translates to:
  /// **'Advanced Configuration'**
  String get advancedConfiguration;

  /// No description provided for @advancedProviderDescription.
  ///
  /// In en, this message translates to:
  /// **'Default request body, request headers, and HTTP connection'**
  String get advancedProviderDescription;

  /// No description provided for @allowHttpConnection.
  ///
  /// In en, this message translates to:
  /// **'Allow HTTP Connection'**
  String get allowHttpConnection;

  /// No description provided for @allowHttpConnectionSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Enable only when a custom service requires unencrypted HTTP.'**
  String get allowHttpConnectionSubtitle;

  /// No description provided for @defaultRequestBody.
  ///
  /// In en, this message translates to:
  /// **'Default Request Body (JSON)'**
  String get defaultRequestBody;

  /// No description provided for @requestHeaders.
  ///
  /// In en, this message translates to:
  /// **'Request Headers (JSON)'**
  String get requestHeaders;

  /// No description provided for @modelOverridesProviderHint.
  ///
  /// In en, this message translates to:
  /// **'Model-level settings override provider defaults. Request header values must be strings and are stored securely.'**
  String get modelOverridesProviderHint;

  /// No description provided for @deleteProvider.
  ///
  /// In en, this message translates to:
  /// **'Delete Provider'**
  String get deleteProvider;

  /// No description provided for @modelHeadersReadFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not read model request headers. Try again.'**
  String get modelHeadersReadFailed;

  /// No description provided for @tokenLimitInteger.
  ///
  /// In en, this message translates to:
  /// **'Token limits must be integers.'**
  String get tokenLimitInteger;

  /// No description provided for @modelIdRequired.
  ///
  /// In en, this message translates to:
  /// **'Enter a model ID.'**
  String get modelIdRequired;

  /// No description provided for @copyModelTitle.
  ///
  /// In en, this message translates to:
  /// **'Copy Model'**
  String get copyModelTitle;

  /// No description provided for @modelSettingsTitle.
  ///
  /// In en, this message translates to:
  /// **'Model Settings'**
  String get modelSettingsTitle;

  /// No description provided for @model.
  ///
  /// In en, this message translates to:
  /// **'Model'**
  String get model;

  /// No description provided for @modelDescription.
  ///
  /// In en, this message translates to:
  /// **'When the display name is empty, the model ID is used. Copy a model to save different parameter combinations.'**
  String get modelDescription;

  /// No description provided for @modelId.
  ///
  /// In en, this message translates to:
  /// **'Model ID'**
  String get modelId;

  /// No description provided for @modelIdHint.
  ///
  /// In en, this message translates to:
  /// **'Model identifier provided by the provider'**
  String get modelIdHint;

  /// No description provided for @displayName.
  ///
  /// In en, this message translates to:
  /// **'Display Name'**
  String get displayName;

  /// No description provided for @apiProtocol.
  ///
  /// In en, this message translates to:
  /// **'API Protocol'**
  String get apiProtocol;

  /// No description provided for @connectionTest.
  ///
  /// In en, this message translates to:
  /// **'Connection Test'**
  String get connectionTest;

  /// No description provided for @connectionTestDescription.
  ///
  /// In en, this message translates to:
  /// **'Send a short test request with the current configuration without saving first.'**
  String get connectionTestDescription;

  /// No description provided for @testConnection.
  ///
  /// In en, this message translates to:
  /// **'Test Connection'**
  String get testConnection;

  /// No description provided for @modelCapabilities.
  ///
  /// In en, this message translates to:
  /// **'Model Capabilities'**
  String get modelCapabilities;

  /// No description provided for @modelCapabilitiesDescription.
  ///
  /// In en, this message translates to:
  /// **'Image input, tool calling, and reasoning'**
  String get modelCapabilitiesDescription;

  /// No description provided for @reasoningEffort.
  ///
  /// In en, this message translates to:
  /// **'Reasoning Effort'**
  String get reasoningEffort;

  /// No description provided for @useModelDefault.
  ///
  /// In en, this message translates to:
  /// **'Use model default'**
  String get useModelDefault;

  /// No description provided for @singleSystemMessage.
  ///
  /// In en, this message translates to:
  /// **'Qwen Template Compatibility (Single System)'**
  String get singleSystemMessage;

  /// No description provided for @singleSystemMessageDescription.
  ///
  /// In en, this message translates to:
  /// **'Merge all system messages into one at the beginning; system prompts originally injected mid-conversation are also moved forward. This changes prompt order and is not a semantics-preserving conversion. The chat template is still applied by the inference server.'**
  String get singleSystemMessageDescription;

  /// No description provided for @capabilityHint.
  ///
  /// In en, this message translates to:
  /// **'Set capabilities according to actual provider support. Overrides cannot add capabilities the model does not have.'**
  String get capabilityHint;

  /// No description provided for @contextBudget.
  ///
  /// In en, this message translates to:
  /// **'Context Budget'**
  String get contextBudget;

  /// No description provided for @contextBudgetDescription.
  ///
  /// In en, this message translates to:
  /// **'Context window and response token reserve'**
  String get contextBudgetDescription;

  /// No description provided for @contextWindowTokens.
  ///
  /// In en, this message translates to:
  /// **'Context Window Tokens'**
  String get contextWindowTokens;

  /// No description provided for @responseReserveTokens.
  ///
  /// In en, this message translates to:
  /// **'Response Reserve Tokens'**
  String get responseReserveTokens;

  /// No description provided for @contextBudgetHint.
  ///
  /// In en, this message translates to:
  /// **'Fill in both fields or leave both empty. The response reserve must be smaller than the context window.'**
  String get contextBudgetHint;

  /// No description provided for @requestOverrides.
  ///
  /// In en, this message translates to:
  /// **'Request Overrides'**
  String get requestOverrides;

  /// No description provided for @requestOverridesDescription.
  ///
  /// In en, this message translates to:
  /// **'Override this model’s request parameters and headers'**
  String get requestOverridesDescription;

  /// No description provided for @modelRequestBody.
  ///
  /// In en, this message translates to:
  /// **'Model Request Body (JSON)'**
  String get modelRequestBody;

  /// No description provided for @modelRequestHeaders.
  ///
  /// In en, this message translates to:
  /// **'Model Request Headers (JSON)'**
  String get modelRequestHeaders;

  /// No description provided for @requestMergeHint.
  ///
  /// In en, this message translates to:
  /// **'The request body is merged with provider defaults, with model values taking precedence. Request headers are stored securely.'**
  String get requestMergeHint;

  /// No description provided for @refreshModelTasksFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not refresh model task results.'**
  String get refreshModelTasksFailed;

  /// No description provided for @selectImagesFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not select images.'**
  String get selectImagesFailed;

  /// No description provided for @externalToolsWarning.
  ///
  /// In en, this message translates to:
  /// **'External Tools Warning'**
  String get externalToolsWarning;

  /// No description provided for @externalToolsChangeWarning.
  ///
  /// In en, this message translates to:
  /// **'This operation replaces conversation history that executed external tools. Past tool actions and external side effects will not be rolled back. Do you wish to proceed?'**
  String get externalToolsChangeWarning;

  /// No description provided for @proceed.
  ///
  /// In en, this message translates to:
  /// **'Proceed'**
  String get proceed;

  /// No description provided for @observeGenerationFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not observe generation.'**
  String get observeGenerationFailed;

  /// No description provided for @startGenerationFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not start generation.'**
  String get startGenerationFailed;

  /// No description provided for @messageCannotBeEmpty.
  ///
  /// In en, this message translates to:
  /// **'Message cannot be empty.'**
  String get messageCannotBeEmpty;

  /// No description provided for @regenerateMessageFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not regenerate message.'**
  String get regenerateMessageFailed;

  /// No description provided for @saveEditFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not save edit.'**
  String get saveEditFailed;

  /// No description provided for @switchVariantFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not switch variant.'**
  String get switchVariantFailed;

  /// No description provided for @verifyToolActivityDeleteFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not verify external tool activity. The message was not deleted.'**
  String get verifyToolActivityDeleteFailed;

  /// No description provided for @deleteFromHereQuestion.
  ///
  /// In en, this message translates to:
  /// **'Delete from here?'**
  String get deleteFromHereQuestion;

  /// No description provided for @deleteFromHereWithToolsMessage.
  ///
  /// In en, this message translates to:
  /// **'This will delete this message and everything after it.\n\nExternal tool actions that already happened will not be undone.'**
  String get deleteFromHereWithToolsMessage;

  /// No description provided for @deleteFromHereMessage.
  ///
  /// In en, this message translates to:
  /// **'Delete this message and all subsequent messages in the conversation?'**
  String get deleteFromHereMessage;

  /// No description provided for @deleteMessagesFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not delete messages.'**
  String get deleteMessagesFailed;

  /// No description provided for @stopGenerationFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not stop generation.'**
  String get stopGenerationFailed;

  /// No description provided for @activatedProvider.
  ///
  /// In en, this message translates to:
  /// **'Activated {name}'**
  String activatedProvider(String name);

  /// No description provided for @activateProviderFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not activate provider.'**
  String get activateProviderFailed;

  /// No description provided for @conversationGeneratingStopFirst.
  ///
  /// In en, this message translates to:
  /// **'Conversation is currently generating. Please stop it first.'**
  String get conversationGeneratingStopFirst;

  /// No description provided for @refreshMessagesFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not refresh local messages.'**
  String get refreshMessagesFailed;

  /// No description provided for @selectProvider.
  ///
  /// In en, this message translates to:
  /// **'Select a provider'**
  String get selectProvider;

  /// No description provided for @defaultAssistant.
  ///
  /// In en, this message translates to:
  /// **'Default Assistant'**
  String get defaultAssistant;

  /// No description provided for @conversationOptions.
  ///
  /// In en, this message translates to:
  /// **'Conversation options'**
  String get conversationOptions;

  /// No description provided for @sceneState.
  ///
  /// In en, this message translates to:
  /// **'Scene State'**
  String get sceneState;

  /// No description provided for @promptPreview.
  ///
  /// In en, this message translates to:
  /// **'Prompt Preview'**
  String get promptPreview;

  /// No description provided for @conversationSettings.
  ///
  /// In en, this message translates to:
  /// **'Conversation Settings'**
  String get conversationSettings;

  /// No description provided for @scrollToBottom.
  ///
  /// In en, this message translates to:
  /// **'Scroll to bottom'**
  String get scrollToBottom;

  /// No description provided for @scrollToTop.
  ///
  /// In en, this message translates to:
  /// **'Scroll to top'**
  String get scrollToTop;

  /// No description provided for @insertDraft.
  ///
  /// In en, this message translates to:
  /// **'Insert drafted message'**
  String get insertDraft;

  /// No description provided for @chatPromptContext.
  ///
  /// In en, this message translates to:
  /// **'Chat Prompt Context'**
  String get chatPromptContext;

  /// No description provided for @chatPromptContextHint.
  ///
  /// In en, this message translates to:
  /// **'Tap an item to immediately update the conversation context'**
  String get chatPromptContextHint;

  /// No description provided for @character.
  ///
  /// In en, this message translates to:
  /// **'Character'**
  String get character;

  /// No description provided for @persona.
  ///
  /// In en, this message translates to:
  /// **'Persona'**
  String get persona;

  /// No description provided for @preset.
  ///
  /// In en, this message translates to:
  /// **'Preset'**
  String get preset;

  /// No description provided for @advancedProfileSettings.
  ///
  /// In en, this message translates to:
  /// **'Advanced Profile Settings'**
  String get advancedProfileSettings;

  /// No description provided for @noneDefaultAssistant.
  ///
  /// In en, this message translates to:
  /// **'None (Default Assistant)'**
  String get noneDefaultAssistant;

  /// No description provided for @standardHelpfulAssistant.
  ///
  /// In en, this message translates to:
  /// **'Standard helpful AI persona'**
  String get standardHelpfulAssistant;

  /// No description provided for @noDefinition.
  ///
  /// In en, this message translates to:
  /// **'No definition'**
  String get noDefinition;

  /// No description provided for @noneDefaultUser.
  ///
  /// In en, this message translates to:
  /// **'None (Default User)'**
  String get noneDefaultUser;

  /// No description provided for @standardUserPersona.
  ///
  /// In en, this message translates to:
  /// **'Standard user persona'**
  String get standardUserPersona;

  /// No description provided for @noPersonaContent.
  ///
  /// In en, this message translates to:
  /// **'No persona content'**
  String get noPersonaContent;

  /// No description provided for @defaultPreset.
  ///
  /// In en, this message translates to:
  /// **'Default preset'**
  String get defaultPreset;

  /// No description provided for @customPreset.
  ///
  /// In en, this message translates to:
  /// **'Custom preset'**
  String get customPreset;

  /// No description provided for @updateContextFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not update context.'**
  String get updateContextFailed;

  /// No description provided for @modelTaskSuggestionsLabel.
  ///
  /// In en, this message translates to:
  /// **'Chat suggestions'**
  String get modelTaskSuggestionsLabel;

  /// No description provided for @modelTaskTitleLabel.
  ///
  /// In en, this message translates to:
  /// **'Title summary'**
  String get modelTaskTitleLabel;

  /// No description provided for @modelTaskFailed.
  ///
  /// In en, this message translates to:
  /// **'Generation failed. Check the model configuration.'**
  String get modelTaskFailed;

  /// No description provided for @manageProviders.
  ///
  /// In en, this message translates to:
  /// **'Manage Providers'**
  String get manageProviders;

  /// No description provided for @messageDetails.
  ///
  /// In en, this message translates to:
  /// **'Message details'**
  String get messageDetails;

  /// No description provided for @copyText.
  ///
  /// In en, this message translates to:
  /// **'Copy text'**
  String get copyText;

  /// No description provided for @copiedToClipboard.
  ///
  /// In en, this message translates to:
  /// **'Copied to clipboard'**
  String get copiedToClipboard;

  /// No description provided for @quoteReply.
  ///
  /// In en, this message translates to:
  /// **'Quote reply'**
  String get quoteReply;

  /// No description provided for @editMessage.
  ///
  /// In en, this message translates to:
  /// **'Edit message'**
  String get editMessage;

  /// No description provided for @regenerate.
  ///
  /// In en, this message translates to:
  /// **'Regenerate'**
  String get regenerate;

  /// No description provided for @continueGeneration.
  ///
  /// In en, this message translates to:
  /// **'Continue'**
  String get continueGeneration;

  /// No description provided for @previousVariant.
  ///
  /// In en, this message translates to:
  /// **'Previous variant'**
  String get previousVariant;

  /// No description provided for @nextVariant.
  ///
  /// In en, this message translates to:
  /// **'Next variant'**
  String get nextVariant;

  /// No description provided for @saveAndRegenerate.
  ///
  /// In en, this message translates to:
  /// **'Save & Regenerate'**
  String get saveAndRegenerate;

  /// No description provided for @attachImages.
  ///
  /// In en, this message translates to:
  /// **'Attach images'**
  String get attachImages;

  /// No description provided for @draftNextMessage.
  ///
  /// In en, this message translates to:
  /// **'Draft my next message'**
  String get draftNextMessage;

  /// No description provided for @moreActions.
  ///
  /// In en, this message translates to:
  /// **'More actions'**
  String get moreActions;

  /// No description provided for @closeViewer.
  ///
  /// In en, this message translates to:
  /// **'Close'**
  String get closeViewer;

  /// No description provided for @editingMessage.
  ///
  /// In en, this message translates to:
  /// **'Editing message'**
  String get editingMessage;

  /// No description provided for @saveOnly.
  ///
  /// In en, this message translates to:
  /// **'Save only'**
  String get saveOnly;

  /// No description provided for @editMessageHint.
  ///
  /// In en, this message translates to:
  /// **'Edit message…'**
  String get editMessageHint;

  /// No description provided for @messageHint.
  ///
  /// In en, this message translates to:
  /// **'Message'**
  String get messageHint;

  /// No description provided for @stop.
  ///
  /// In en, this message translates to:
  /// **'Stop'**
  String get stop;

  /// No description provided for @send.
  ///
  /// In en, this message translates to:
  /// **'Send'**
  String get send;

  /// No description provided for @imageFileUnavailable.
  ///
  /// In en, this message translates to:
  /// **'Image file unavailable or moved'**
  String get imageFileUnavailable;

  /// No description provided for @messageInformation.
  ///
  /// In en, this message translates to:
  /// **'Message Information'**
  String get messageInformation;

  /// No description provided for @tokenUsage.
  ///
  /// In en, this message translates to:
  /// **'Token usage'**
  String get tokenUsage;

  /// No description provided for @messageStatus.
  ///
  /// In en, this message translates to:
  /// **'Status: {status}'**
  String messageStatus(String status);

  /// No description provided for @statusPending.
  ///
  /// In en, this message translates to:
  /// **'Pending'**
  String get statusPending;

  /// No description provided for @statusStreaming.
  ///
  /// In en, this message translates to:
  /// **'Streaming'**
  String get statusStreaming;

  /// No description provided for @statusComplete.
  ///
  /// In en, this message translates to:
  /// **'Complete'**
  String get statusComplete;

  /// No description provided for @statusFailed.
  ///
  /// In en, this message translates to:
  /// **'Failed'**
  String get statusFailed;

  /// No description provided for @statusInterrupted.
  ///
  /// In en, this message translates to:
  /// **'Interrupted'**
  String get statusInterrupted;

  /// No description provided for @statusCancelled.
  ///
  /// In en, this message translates to:
  /// **'Cancelled'**
  String get statusCancelled;

  /// No description provided for @deleteResponse.
  ///
  /// In en, this message translates to:
  /// **'Delete response'**
  String get deleteResponse;

  /// No description provided for @deleteFromHere.
  ///
  /// In en, this message translates to:
  /// **'Delete from here'**
  String get deleteFromHere;

  /// No description provided for @branchFromHere.
  ///
  /// In en, this message translates to:
  /// **'New chat from here'**
  String get branchFromHere;

  /// No description provided for @branchConversationTitle.
  ///
  /// In en, this message translates to:
  /// **'{title} (branch)'**
  String branchConversationTitle(String title);

  /// No description provided for @branchConversationFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not create a chat from this message.'**
  String get branchConversationFailed;

  /// No description provided for @assistant.
  ///
  /// In en, this message translates to:
  /// **'Assistant'**
  String get assistant;

  /// No description provided for @messageActions.
  ///
  /// In en, this message translates to:
  /// **'Message actions'**
  String get messageActions;

  /// No description provided for @attachment.
  ///
  /// In en, this message translates to:
  /// **'Attachment'**
  String get attachment;

  /// No description provided for @unknownTool.
  ///
  /// In en, this message translates to:
  /// **'Unknown tool'**
  String get unknownTool;

  /// No description provided for @toolRequested.
  ///
  /// In en, this message translates to:
  /// **'Tool requested'**
  String get toolRequested;

  /// No description provided for @toolCompleted.
  ///
  /// In en, this message translates to:
  /// **'Tool completed'**
  String get toolCompleted;

  /// No description provided for @imageUnavailable.
  ///
  /// In en, this message translates to:
  /// **'Image unavailable'**
  String get imageUnavailable;

  /// No description provided for @currentModel.
  ///
  /// In en, this message translates to:
  /// **'Current Model'**
  String get currentModel;

  /// No description provided for @currentModelDescription.
  ///
  /// In en, this message translates to:
  /// **'Used for upcoming generations across all chats.'**
  String get currentModelDescription;

  /// No description provided for @searchModels.
  ///
  /// In en, this message translates to:
  /// **'Search models'**
  String get searchModels;

  /// No description provided for @copied.
  ///
  /// In en, this message translates to:
  /// **'Copied'**
  String get copied;

  /// No description provided for @collapse.
  ///
  /// In en, this message translates to:
  /// **'Collapse'**
  String get collapse;

  /// No description provided for @expandMoreLines.
  ///
  /// In en, this message translates to:
  /// **'Expand {count} more lines'**
  String expandMoreLines(int count);

  /// No description provided for @thinkingEllipsis.
  ///
  /// In en, this message translates to:
  /// **'Thinking…'**
  String get thinkingEllipsis;

  /// No description provided for @thoughtProcess.
  ///
  /// In en, this message translates to:
  /// **'Thought process'**
  String get thoughtProcess;

  /// No description provided for @usingNamedTool.
  ///
  /// In en, this message translates to:
  /// **'Using {name}…'**
  String usingNamedTool(String name);

  /// No description provided for @namedTool.
  ///
  /// In en, this message translates to:
  /// **'Tool: {name}'**
  String namedTool(String name);

  /// No description provided for @toolArguments.
  ///
  /// In en, this message translates to:
  /// **'ARGUMENTS'**
  String get toolArguments;

  /// No description provided for @toolOutput.
  ///
  /// In en, this message translates to:
  /// **'OUTPUT'**
  String get toolOutput;

  /// No description provided for @tokenUsageBreakdown.
  ///
  /// In en, this message translates to:
  /// **'{total} tokens ({input} in · {output} out)'**
  String tokenUsageBreakdown(String total, String input, String output);

  /// No description provided for @tokenCount.
  ///
  /// In en, this message translates to:
  /// **'{count} tokens'**
  String tokenCount(String count);

  /// No description provided for @editCharacter.
  ///
  /// In en, this message translates to:
  /// **'Edit Character'**
  String get editCharacter;

  /// No description provided for @newCharacter.
  ///
  /// In en, this message translates to:
  /// **'New Character'**
  String get newCharacter;

  /// No description provided for @characterName.
  ///
  /// In en, this message translates to:
  /// **'Character Name'**
  String get characterName;

  /// No description provided for @characterDefinition.
  ///
  /// In en, this message translates to:
  /// **'Character Definition'**
  String get characterDefinition;

  /// No description provided for @showLess.
  ///
  /// In en, this message translates to:
  /// **'Show less'**
  String get showLess;

  /// No description provided for @readMore.
  ///
  /// In en, this message translates to:
  /// **'Read more'**
  String get readMore;

  /// No description provided for @noDefinitionProvided.
  ///
  /// In en, this message translates to:
  /// **'No definition provided.'**
  String get noDefinitionProvided;

  /// No description provided for @continueChat.
  ///
  /// In en, this message translates to:
  /// **'Continue Chat'**
  String get continueChat;

  /// No description provided for @startChat.
  ///
  /// In en, this message translates to:
  /// **'Start Chat'**
  String get startChat;

  /// No description provided for @recentChats.
  ///
  /// In en, this message translates to:
  /// **'Recent Chats'**
  String get recentChats;

  /// No description provided for @loadRpEntitiesFailed.
  ///
  /// In en, this message translates to:
  /// **'Failed to load RP entities.'**
  String get loadRpEntitiesFailed;

  /// No description provided for @updateConversationProfileFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not update conversation profile.'**
  String get updateConversationProfileFailed;

  /// No description provided for @conversationProfile.
  ///
  /// In en, this message translates to:
  /// **'Conversation Profile'**
  String get conversationProfile;

  /// No description provided for @saveProfile.
  ///
  /// In en, this message translates to:
  /// **'Save Profile'**
  String get saveProfile;

  /// No description provided for @characterAiPersona.
  ///
  /// In en, this message translates to:
  /// **'Character (AI Persona)'**
  String get characterAiPersona;

  /// No description provided for @personaUserPersona.
  ///
  /// In en, this message translates to:
  /// **'Persona (User Persona)'**
  String get personaUserPersona;

  /// No description provided for @promptPreset.
  ///
  /// In en, this message translates to:
  /// **'Prompt Preset'**
  String get promptPreset;

  /// No description provided for @namedDefault.
  ///
  /// In en, this message translates to:
  /// **'{name} (Default)'**
  String namedDefault(String name);

  /// No description provided for @saveProfileBeforePreview.
  ///
  /// In en, this message translates to:
  /// **'Save profile before previewing.'**
  String get saveProfileBeforePreview;

  /// No description provided for @preview.
  ///
  /// In en, this message translates to:
  /// **'Preview'**
  String get preview;

  /// No description provided for @rpLibrary.
  ///
  /// In en, this message translates to:
  /// **'RP Library'**
  String get rpLibrary;

  /// No description provided for @discardChangesQuestion.
  ///
  /// In en, this message translates to:
  /// **'Discard changes?'**
  String get discardChangesQuestion;

  /// No description provided for @discardChangesMessage.
  ///
  /// In en, this message translates to:
  /// **'You have unsaved changes that will be lost.'**
  String get discardChangesMessage;

  /// No description provided for @keepEditing.
  ///
  /// In en, this message translates to:
  /// **'Keep editing'**
  String get keepEditing;

  /// No description provided for @discard.
  ///
  /// In en, this message translates to:
  /// **'Discard'**
  String get discard;

  /// No description provided for @fieldCannotBeEmpty.
  ///
  /// In en, this message translates to:
  /// **'{field} cannot be empty.'**
  String fieldCannotBeEmpty(String field);

  /// No description provided for @saveEntityFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not save changes.'**
  String get saveEntityFailed;

  /// No description provided for @buildPromptPreviewFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not build prompt preview.'**
  String get buildPromptPreviewFailed;

  /// No description provided for @canonicalPromptEmpty.
  ///
  /// In en, this message translates to:
  /// **'The canonical prompt is empty.'**
  String get canonicalPromptEmpty;

  /// No description provided for @estimatedTokenCount.
  ///
  /// In en, this message translates to:
  /// **'~{count} tokens'**
  String estimatedTokenCount(String count);

  /// No description provided for @roleSystem.
  ///
  /// In en, this message translates to:
  /// **'system'**
  String get roleSystem;

  /// No description provided for @roleUser.
  ///
  /// In en, this message translates to:
  /// **'user'**
  String get roleUser;

  /// No description provided for @roleAssistant.
  ///
  /// In en, this message translates to:
  /// **'assistant'**
  String get roleAssistant;

  /// No description provided for @sourceScenario.
  ///
  /// In en, this message translates to:
  /// **'Scenario'**
  String get sourceScenario;

  /// No description provided for @sourceCustomPrompt.
  ///
  /// In en, this message translates to:
  /// **'Custom prompt'**
  String get sourceCustomPrompt;

  /// No description provided for @sourceExampleDialogue.
  ///
  /// In en, this message translates to:
  /// **'Example dialogue'**
  String get sourceExampleDialogue;

  /// No description provided for @sourceConversation.
  ///
  /// In en, this message translates to:
  /// **'Conversation'**
  String get sourceConversation;

  /// No description provided for @sourceCurrentUser.
  ///
  /// In en, this message translates to:
  /// **'Current user'**
  String get sourceCurrentUser;

  /// No description provided for @sourceHistoryTruncation.
  ///
  /// In en, this message translates to:
  /// **'History truncation'**
  String get sourceHistoryTruncation;

  /// No description provided for @loadRpLibraryFailed.
  ///
  /// In en, this message translates to:
  /// **'Failed to load RP library.'**
  String get loadRpLibraryFailed;

  /// No description provided for @duplicateCharacterFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not duplicate character.'**
  String get duplicateCharacterFailed;

  /// No description provided for @deleteCharacterQuestion.
  ///
  /// In en, this message translates to:
  /// **'Delete Character?'**
  String get deleteCharacterQuestion;

  /// No description provided for @deleteCharacterMessage.
  ///
  /// In en, this message translates to:
  /// **'“{name}” will be removed. Conversations bound to it will fall back to having no character.'**
  String deleteCharacterMessage(String name);

  /// No description provided for @deleteCharacterFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not delete character.'**
  String get deleteCharacterFailed;

  /// No description provided for @characterCardTooLarge.
  ///
  /// In en, this message translates to:
  /// **'Character card exceeds 10 MiB.'**
  String get characterCardTooLarge;

  /// No description provided for @characterImported.
  ///
  /// In en, this message translates to:
  /// **'Character “{name}” imported.'**
  String characterImported(String name);

  /// No description provided for @characterImportedWithoutImage.
  ///
  /// In en, this message translates to:
  /// **'Character “{name}” imported (card image could not be stored).'**
  String characterImportedWithoutImage(String name);

  /// No description provided for @importCharacterCardFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not import character card.'**
  String get importCharacterCardFailed;

  /// No description provided for @exportCharacterCard.
  ///
  /// In en, this message translates to:
  /// **'Export character card'**
  String get exportCharacterCard;

  /// No description provided for @jsonFileFormat.
  ///
  /// In en, this message translates to:
  /// **'JSON (.json)'**
  String get jsonFileFormat;

  /// No description provided for @pngCharacterCardFormat.
  ///
  /// In en, this message translates to:
  /// **'PNG with embedded card (.png)'**
  String get pngCharacterCardFormat;

  /// No description provided for @characterCardExported.
  ///
  /// In en, this message translates to:
  /// **'Card exported for “{name}”.'**
  String characterCardExported(String name);

  /// No description provided for @exportCharacterCardFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not export character card.'**
  String get exportCharacterCardFailed;

  /// No description provided for @newPersona.
  ///
  /// In en, this message translates to:
  /// **'New Persona'**
  String get newPersona;

  /// No description provided for @editPersona.
  ///
  /// In en, this message translates to:
  /// **'Edit Persona'**
  String get editPersona;

  /// No description provided for @personaName.
  ///
  /// In en, this message translates to:
  /// **'Persona Name'**
  String get personaName;

  /// No description provided for @personaContent.
  ///
  /// In en, this message translates to:
  /// **'Persona Content'**
  String get personaContent;

  /// No description provided for @duplicatePersonaFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not duplicate persona.'**
  String get duplicatePersonaFailed;

  /// No description provided for @deletePersonaQuestion.
  ///
  /// In en, this message translates to:
  /// **'Delete Persona?'**
  String get deletePersonaQuestion;

  /// No description provided for @deletePersonaMessage.
  ///
  /// In en, this message translates to:
  /// **'“{name}” will be removed. Conversations bound to it will fall back to having no persona.'**
  String deletePersonaMessage(String name);

  /// No description provided for @deletePersonaFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not delete persona.'**
  String get deletePersonaFailed;

  /// No description provided for @newPromptPreset.
  ///
  /// In en, this message translates to:
  /// **'New Prompt Preset'**
  String get newPromptPreset;

  /// No description provided for @presetName.
  ///
  /// In en, this message translates to:
  /// **'Preset name'**
  String get presetName;

  /// No description provided for @createPromptPresetFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not create prompt preset.'**
  String get createPromptPresetFailed;

  /// No description provided for @duplicatePromptPresetFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not duplicate prompt preset.'**
  String get duplicatePromptPresetFailed;

  /// No description provided for @deletePromptPresetQuestion.
  ///
  /// In en, this message translates to:
  /// **'Delete Prompt Preset?'**
  String get deletePromptPresetQuestion;

  /// No description provided for @deletePromptPresetMessage.
  ///
  /// In en, this message translates to:
  /// **'“{name}” will be removed. Any conversations using this preset will atomically rebind to the Default preset.'**
  String deletePromptPresetMessage(String name);

  /// No description provided for @deletePromptPresetFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not delete prompt preset.'**
  String get deletePromptPresetFailed;

  /// No description provided for @create.
  ///
  /// In en, this message translates to:
  /// **'Create'**
  String get create;

  /// No description provided for @addCharacter.
  ///
  /// In en, this message translates to:
  /// **'Add Character'**
  String get addCharacter;

  /// No description provided for @addPersona.
  ///
  /// In en, this message translates to:
  /// **'Add Persona'**
  String get addPersona;

  /// No description provided for @addPreset.
  ///
  /// In en, this message translates to:
  /// **'Add Preset'**
  String get addPreset;

  /// No description provided for @importCharacterCard.
  ///
  /// In en, this message translates to:
  /// **'Import character card'**
  String get importCharacterCard;

  /// No description provided for @noCharactersInLibrary.
  ///
  /// In en, this message translates to:
  /// **'No characters in library.\nTap + to create one.'**
  String get noCharactersInLibrary;

  /// No description provided for @duplicate.
  ///
  /// In en, this message translates to:
  /// **'Duplicate'**
  String get duplicate;

  /// No description provided for @exportCard.
  ///
  /// In en, this message translates to:
  /// **'Export card'**
  String get exportCard;

  /// No description provided for @noPersonasInLibrary.
  ///
  /// In en, this message translates to:
  /// **'No personas in library'**
  String get noPersonasInLibrary;

  /// No description provided for @noPersonasInLibraryHint.
  ///
  /// In en, this message translates to:
  /// **'Create a persona to define who you are in roleplay chats.'**
  String get noPersonasInLibraryHint;

  /// No description provided for @noContent.
  ///
  /// In en, this message translates to:
  /// **'No content'**
  String get noContent;

  /// No description provided for @noPromptPresetsInLibrary.
  ///
  /// In en, this message translates to:
  /// **'No prompt presets in library'**
  String get noPromptPresetsInLibrary;

  /// No description provided for @noPromptPresetsInLibraryHint.
  ///
  /// In en, this message translates to:
  /// **'Create a preset to control prompt assembly.'**
  String get noPromptPresetsInLibraryHint;

  /// No description provided for @defaultLabel.
  ///
  /// In en, this message translates to:
  /// **'Default'**
  String get defaultLabel;

  /// No description provided for @galleryTitle.
  ///
  /// In en, this message translates to:
  /// **'Gallery'**
  String get galleryTitle;

  /// No description provided for @loadSceneChangesFailed.
  ///
  /// In en, this message translates to:
  /// **'Failed to load scene state changes.'**
  String get loadSceneChangesFailed;

  /// No description provided for @sceneChanges.
  ///
  /// In en, this message translates to:
  /// **'Scene Changes'**
  String get sceneChanges;

  /// No description provided for @turnUpdateCount.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =0{No turn updates} =1{1 turn update} other{{count} turn updates}}'**
  String turnUpdateCount(int count);

  /// No description provided for @viewCurrentSceneState.
  ///
  /// In en, this message translates to:
  /// **'View Current Scene State'**
  String get viewCurrentSceneState;

  /// No description provided for @noSceneChanges.
  ///
  /// In en, this message translates to:
  /// **'No scene changes recorded for this turn.'**
  String get noSceneChanges;

  /// No description provided for @sceneChangeCount.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 scene change} other{{count} scene changes}}'**
  String sceneChangeCount(int count);

  /// No description provided for @emptyValue.
  ///
  /// In en, this message translates to:
  /// **'(empty)'**
  String get emptyValue;

  /// No description provided for @clearedValue.
  ///
  /// In en, this message translates to:
  /// **'(cleared)'**
  String get clearedValue;

  /// No description provided for @sceneStateSettings.
  ///
  /// In en, this message translates to:
  /// **'Scene State Settings'**
  String get sceneStateSettings;

  /// No description provided for @loadSceneStateSettingsFailed.
  ///
  /// In en, this message translates to:
  /// **'Failed to load Scene State settings.'**
  String get loadSceneStateSettingsFailed;

  /// No description provided for @saveSettingsFailed.
  ///
  /// In en, this message translates to:
  /// **'Failed to save settings.'**
  String get saveSettingsFailed;

  /// No description provided for @enableSceneState.
  ///
  /// In en, this message translates to:
  /// **'Enable Scene State'**
  String get enableSceneState;

  /// No description provided for @enableSceneStateDescription.
  ///
  /// In en, this message translates to:
  /// **'Track scene environment, characters, and variables'**
  String get enableSceneStateDescription;

  /// No description provided for @allowModelUpdates.
  ///
  /// In en, this message translates to:
  /// **'Allow Model Updates'**
  String get allowModelUpdates;

  /// No description provided for @allowModelUpdatesDescription.
  ///
  /// In en, this message translates to:
  /// **'Model can dynamically update state via tools'**
  String get allowModelUpdatesDescription;

  /// No description provided for @injectIntoPrompt.
  ///
  /// In en, this message translates to:
  /// **'Inject into Prompt'**
  String get injectIntoPrompt;

  /// No description provided for @injectIntoPromptDescription.
  ///
  /// In en, this message translates to:
  /// **'Include active scene state in generation context'**
  String get injectIntoPromptDescription;

  /// No description provided for @showStateChanges.
  ///
  /// In en, this message translates to:
  /// **'Show State Changes'**
  String get showStateChanges;

  /// No description provided for @showStateChangesDescription.
  ///
  /// In en, this message translates to:
  /// **'Display change badge on assistant messages'**
  String get showStateChangesDescription;

  /// No description provided for @loadSceneStateFailed.
  ///
  /// In en, this message translates to:
  /// **'Failed to load Scene State.'**
  String get loadSceneStateFailed;

  /// No description provided for @updateSceneLockFailed.
  ///
  /// In en, this message translates to:
  /// **'Failed to update lock.'**
  String get updateSceneLockFailed;

  /// No description provided for @sceneStateUpdated.
  ///
  /// In en, this message translates to:
  /// **'Scene state updated'**
  String get sceneStateUpdated;

  /// No description provided for @updateSceneStateFailed.
  ///
  /// In en, this message translates to:
  /// **'Failed to update scene state.'**
  String get updateSceneStateFailed;

  /// No description provided for @addVariable.
  ///
  /// In en, this message translates to:
  /// **'Add Variable'**
  String get addVariable;

  /// No description provided for @keyLabel.
  ///
  /// In en, this message translates to:
  /// **'Key'**
  String get keyLabel;

  /// No description provided for @variableKeyHint.
  ///
  /// In en, this message translates to:
  /// **'e.g. affinity, weather_detail'**
  String get variableKeyHint;

  /// No description provided for @typeLabel.
  ///
  /// In en, this message translates to:
  /// **'Type'**
  String get typeLabel;

  /// No description provided for @typeString.
  ///
  /// In en, this message translates to:
  /// **'String'**
  String get typeString;

  /// No description provided for @typeNumber.
  ///
  /// In en, this message translates to:
  /// **'Number'**
  String get typeNumber;

  /// No description provided for @typeInteger.
  ///
  /// In en, this message translates to:
  /// **'Integer'**
  String get typeInteger;

  /// No description provided for @typeBoolean.
  ///
  /// In en, this message translates to:
  /// **'Boolean'**
  String get typeBoolean;

  /// No description provided for @initialValue.
  ///
  /// In en, this message translates to:
  /// **'Initial Value'**
  String get initialValue;

  /// No description provided for @valueLabel.
  ///
  /// In en, this message translates to:
  /// **'Value'**
  String get valueLabel;

  /// No description provided for @saveChanges.
  ///
  /// In en, this message translates to:
  /// **'Save Changes'**
  String get saveChanges;

  /// No description provided for @editScene.
  ///
  /// In en, this message translates to:
  /// **'Edit Scene'**
  String get editScene;

  /// No description provided for @revisionNumber.
  ///
  /// In en, this message translates to:
  /// **'Revision #{revision}'**
  String revisionNumber(String revision);

  /// No description provided for @initialState.
  ///
  /// In en, this message translates to:
  /// **'Initial State'**
  String get initialState;

  /// No description provided for @notYetPersisted.
  ///
  /// In en, this message translates to:
  /// **'Not yet persisted'**
  String get notYetPersisted;

  /// No description provided for @editing.
  ///
  /// In en, this message translates to:
  /// **'Editing'**
  String get editing;

  /// No description provided for @environment.
  ///
  /// In en, this message translates to:
  /// **'Environment'**
  String get environment;

  /// No description provided for @location.
  ///
  /// In en, this message translates to:
  /// **'Location'**
  String get location;

  /// No description provided for @timeLabel.
  ///
  /// In en, this message translates to:
  /// **'Time'**
  String get timeLabel;

  /// No description provided for @weather.
  ///
  /// In en, this message translates to:
  /// **'Weather'**
  String get weather;

  /// No description provided for @situation.
  ///
  /// In en, this message translates to:
  /// **'Situation'**
  String get situation;

  /// No description provided for @locationHint.
  ///
  /// In en, this message translates to:
  /// **'e.g. Castle library, 2nd floor'**
  String get locationHint;

  /// No description provided for @timeHint.
  ///
  /// In en, this message translates to:
  /// **'e.g. Late evening, dusk'**
  String get timeHint;

  /// No description provided for @weatherHint.
  ///
  /// In en, this message translates to:
  /// **'e.g. Heavy rain outside'**
  String get weatherHint;

  /// No description provided for @situationHint.
  ///
  /// In en, this message translates to:
  /// **'e.g. Discussing the ancient artifact'**
  String get situationHint;

  /// No description provided for @present.
  ///
  /// In en, this message translates to:
  /// **'Present'**
  String get present;

  /// No description provided for @absent.
  ///
  /// In en, this message translates to:
  /// **'Absent'**
  String get absent;

  /// No description provided for @affectState.
  ///
  /// In en, this message translates to:
  /// **'Affect State (Emotion)'**
  String get affectState;

  /// No description provided for @valence.
  ///
  /// In en, this message translates to:
  /// **'Valence'**
  String get valence;

  /// No description provided for @valenceDescription.
  ///
  /// In en, this message translates to:
  /// **'Pleasantness (-100..+100)'**
  String get valenceDescription;

  /// No description provided for @arousal.
  ///
  /// In en, this message translates to:
  /// **'Arousal'**
  String get arousal;

  /// No description provided for @arousalDescription.
  ///
  /// In en, this message translates to:
  /// **'Energy level (0..100)'**
  String get arousalDescription;

  /// No description provided for @stress.
  ///
  /// In en, this message translates to:
  /// **'Stress'**
  String get stress;

  /// No description provided for @stressDescription.
  ///
  /// In en, this message translates to:
  /// **'Tension (0..100)'**
  String get stressDescription;

  /// No description provided for @control.
  ///
  /// In en, this message translates to:
  /// **'Control'**
  String get control;

  /// No description provided for @controlDescription.
  ///
  /// In en, this message translates to:
  /// **'Dominance (0..100)'**
  String get controlDescription;

  /// No description provided for @openness.
  ///
  /// In en, this message translates to:
  /// **'Openness'**
  String get openness;

  /// No description provided for @opennessDescription.
  ///
  /// In en, this message translates to:
  /// **'Receptivity (0..100)'**
  String get opennessDescription;

  /// No description provided for @runtimeDescriptors.
  ///
  /// In en, this message translates to:
  /// **'Runtime Descriptors'**
  String get runtimeDescriptors;

  /// No description provided for @outfit.
  ///
  /// In en, this message translates to:
  /// **'Outfit'**
  String get outfit;

  /// No description provided for @pose.
  ///
  /// In en, this message translates to:
  /// **'Pose'**
  String get pose;

  /// No description provided for @actionLabel.
  ///
  /// In en, this message translates to:
  /// **'Action'**
  String get actionLabel;

  /// No description provided for @expression.
  ///
  /// In en, this message translates to:
  /// **'Expression'**
  String get expression;

  /// No description provided for @physicalState.
  ///
  /// In en, this message translates to:
  /// **'Physical State'**
  String get physicalState;

  /// No description provided for @mentalContext.
  ///
  /// In en, this message translates to:
  /// **'Mental Context'**
  String get mentalContext;

  /// No description provided for @characterLocationHint.
  ///
  /// In en, this message translates to:
  /// **'e.g. Near the desk'**
  String get characterLocationHint;

  /// No description provided for @outfitHint.
  ///
  /// In en, this message translates to:
  /// **'e.g. Dark robes, casual shirt'**
  String get outfitHint;

  /// No description provided for @poseHint.
  ///
  /// In en, this message translates to:
  /// **'e.g. Leaning against bookshelf'**
  String get poseHint;

  /// No description provided for @actionHint.
  ///
  /// In en, this message translates to:
  /// **'e.g. Turning a page quietly'**
  String get actionHint;

  /// No description provided for @expressionHint.
  ///
  /// In en, this message translates to:
  /// **'e.g. Thoughtful, slight smirk'**
  String get expressionHint;

  /// No description provided for @physicalStateHint.
  ///
  /// In en, this message translates to:
  /// **'e.g. Slightly exhausted'**
  String get physicalStateHint;

  /// No description provided for @mentalContextHint.
  ///
  /// In en, this message translates to:
  /// **'e.g. Wondering about the user’s motives'**
  String get mentalContextHint;

  /// No description provided for @heldItems.
  ///
  /// In en, this message translates to:
  /// **'Held Items'**
  String get heldItems;

  /// No description provided for @noneParenthesized.
  ///
  /// In en, this message translates to:
  /// **'(none)'**
  String get noneParenthesized;

  /// No description provided for @addHeldItemHint.
  ///
  /// In en, this message translates to:
  /// **'Add held item…'**
  String get addHeldItemHint;

  /// No description provided for @customVariables.
  ///
  /// In en, this message translates to:
  /// **'Custom Variables'**
  String get customVariables;

  /// No description provided for @noCustomVariables.
  ///
  /// In en, this message translates to:
  /// **'No custom variables defined.'**
  String get noCustomVariables;

  /// No description provided for @conversationNoLongerExists.
  ///
  /// In en, this message translates to:
  /// **'Conversation no longer exists.'**
  String get conversationNoLongerExists;

  /// No description provided for @loadConversationFailed.
  ///
  /// In en, this message translates to:
  /// **'Failed to load conversation.'**
  String get loadConversationFailed;

  /// No description provided for @promptSettings.
  ///
  /// In en, this message translates to:
  /// **'Prompt Settings'**
  String get promptSettings;

  /// No description provided for @presetNotFound.
  ///
  /// In en, this message translates to:
  /// **'Preset not found.'**
  String get presetNotFound;

  /// No description provided for @loadPromptPresetFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not load prompt preset.'**
  String get loadPromptPresetFailed;

  /// No description provided for @promptPresetSaved.
  ///
  /// In en, this message translates to:
  /// **'Prompt preset saved.'**
  String get promptPresetSaved;

  /// No description provided for @savePromptPresetFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not save prompt preset.'**
  String get savePromptPresetFailed;

  /// No description provided for @reorderPromptLayoutFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not reorder layout.'**
  String get reorderPromptLayoutFailed;

  /// No description provided for @togglePromptEntryFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not toggle layout entry.'**
  String get togglePromptEntryFailed;

  /// No description provided for @addCustomPromptFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not add custom prompt.'**
  String get addCustomPromptFailed;

  /// No description provided for @updateCustomPromptFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not update custom prompt.'**
  String get updateCustomPromptFailed;

  /// No description provided for @deleteCustomPromptQuestion.
  ///
  /// In en, this message translates to:
  /// **'Delete custom prompt?'**
  String get deleteCustomPromptQuestion;

  /// No description provided for @removeNamedItem.
  ///
  /// In en, this message translates to:
  /// **'“{name}” will be removed.'**
  String removeNamedItem(String name);

  /// No description provided for @deleteCustomPromptFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not delete custom prompt.'**
  String get deleteCustomPromptFailed;

  /// No description provided for @systemPrompt.
  ///
  /// In en, this message translates to:
  /// **'System Prompt'**
  String get systemPrompt;

  /// No description provided for @scenario.
  ///
  /// In en, this message translates to:
  /// **'Scenario'**
  String get scenario;

  /// No description provided for @editPreset.
  ///
  /// In en, this message translates to:
  /// **'Edit Preset: {name}'**
  String editPreset(String name);

  /// No description provided for @editDefaultPreset.
  ///
  /// In en, this message translates to:
  /// **'Edit Preset: {name} (Default)'**
  String editDefaultPreset(String name);

  /// No description provided for @presetInfo.
  ///
  /// In en, this message translates to:
  /// **'Preset info'**
  String get presetInfo;

  /// No description provided for @promptLayoutOrdering.
  ///
  /// In en, this message translates to:
  /// **'Prompt layout & ordering'**
  String get promptLayoutOrdering;

  /// No description provided for @addCustomPrompt.
  ///
  /// In en, this message translates to:
  /// **'Add custom prompt'**
  String get addCustomPrompt;

  /// No description provided for @noLayoutEntries.
  ///
  /// In en, this message translates to:
  /// **'No layout entries.'**
  String get noLayoutEntries;

  /// No description provided for @savePreviewCanonicalPrompt.
  ///
  /// In en, this message translates to:
  /// **'Save and preview canonical prompt'**
  String get savePreviewCanonicalPrompt;

  /// No description provided for @noSystemPromptConfigured.
  ///
  /// In en, this message translates to:
  /// **'No system prompt configured'**
  String get noSystemPromptConfigured;

  /// No description provided for @configuredInCharacterSettings.
  ///
  /// In en, this message translates to:
  /// **'Configured in Character Settings'**
  String get configuredInCharacterSettings;

  /// No description provided for @userPersona.
  ///
  /// In en, this message translates to:
  /// **'User Persona'**
  String get userPersona;

  /// No description provided for @configuredInPersonaSettings.
  ///
  /// In en, this message translates to:
  /// **'Configured in Persona Settings'**
  String get configuredInPersonaSettings;

  /// No description provided for @noScenarioConfigured.
  ///
  /// In en, this message translates to:
  /// **'No scenario configured'**
  String get noScenarioConfigured;

  /// No description provided for @exampleDialogue.
  ///
  /// In en, this message translates to:
  /// **'Example Dialogue'**
  String get exampleDialogue;

  /// No description provided for @noExampleTurns.
  ///
  /// In en, this message translates to:
  /// **'No example turns'**
  String get noExampleTurns;

  /// No description provided for @exampleTurnPreview.
  ///
  /// In en, this message translates to:
  /// **'{count} turn(s): {content}'**
  String exampleTurnPreview(int count, String content);

  /// No description provided for @chatHistory.
  ///
  /// In en, this message translates to:
  /// **'Chat History'**
  String get chatHistory;

  /// No description provided for @chatHistoryAnchorDescription.
  ///
  /// In en, this message translates to:
  /// **'Previous turns and current user turn insert here'**
  String get chatHistoryAnchorDescription;

  /// No description provided for @namedAnchor.
  ///
  /// In en, this message translates to:
  /// **'Anchor: {id}'**
  String namedAnchor(String id);

  /// No description provided for @requiredAnchor.
  ///
  /// In en, this message translates to:
  /// **'Required anchor — cannot be disabled'**
  String get requiredAnchor;

  /// No description provided for @anchor.
  ///
  /// In en, this message translates to:
  /// **'Anchor'**
  String get anchor;

  /// No description provided for @missingModule.
  ///
  /// In en, this message translates to:
  /// **'Module: {id} (Missing)'**
  String missingModule(String id);

  /// No description provided for @placementInChatDepth.
  ///
  /// In en, this message translates to:
  /// **'In-Chat (D={depth})'**
  String placementInChatDepth(int depth);

  /// No description provided for @placementRelative.
  ///
  /// In en, this message translates to:
  /// **'Relative'**
  String get placementRelative;

  /// No description provided for @triggerCount.
  ///
  /// In en, this message translates to:
  /// **'Triggers ({count})'**
  String triggerCount(int count);

  /// No description provided for @emptyPrompt.
  ///
  /// In en, this message translates to:
  /// **'Empty prompt'**
  String get emptyPrompt;

  /// No description provided for @addTurn.
  ///
  /// In en, this message translates to:
  /// **'Add turn'**
  String get addTurn;

  /// No description provided for @noExampleTurnsHint.
  ///
  /// In en, this message translates to:
  /// **'No example turns yet. Tap + to add.'**
  String get noExampleTurnsHint;

  /// No description provided for @contentLabel.
  ///
  /// In en, this message translates to:
  /// **'Content'**
  String get contentLabel;

  /// No description provided for @deleteTurn.
  ///
  /// In en, this message translates to:
  /// **'Delete turn'**
  String get deleteTurn;

  /// No description provided for @newPrompt.
  ///
  /// In en, this message translates to:
  /// **'New prompt'**
  String get newPrompt;

  /// No description provided for @editCustomPrompt.
  ///
  /// In en, this message translates to:
  /// **'Edit custom prompt'**
  String get editCustomPrompt;

  /// No description provided for @nameLabel.
  ///
  /// In en, this message translates to:
  /// **'Name'**
  String get nameLabel;

  /// No description provided for @roleLabel.
  ///
  /// In en, this message translates to:
  /// **'Message Role'**
  String get roleLabel;

  /// No description provided for @placementLabel.
  ///
  /// In en, this message translates to:
  /// **'Placement'**
  String get placementLabel;

  /// No description provided for @placementInChat.
  ///
  /// In en, this message translates to:
  /// **'In-Chat'**
  String get placementInChat;

  /// No description provided for @injectionDepth.
  ///
  /// In en, this message translates to:
  /// **'Injection depth'**
  String get injectionDepth;

  /// No description provided for @injectionDepthHint.
  ///
  /// In en, this message translates to:
  /// **'e.g. 4 (messages from the end, including the current user message, 0–64)'**
  String get injectionDepthHint;

  /// No description provided for @triggerWordsOptional.
  ///
  /// In en, this message translates to:
  /// **'Trigger words (optional)'**
  String get triggerWordsOptional;

  /// No description provided for @triggerWordsHint.
  ///
  /// In en, this message translates to:
  /// **'e.g. sword, blade (comma-separated)'**
  String get triggerWordsHint;

  /// No description provided for @triggerWordsHelp.
  ///
  /// In en, this message translates to:
  /// **'Leave empty to always activate'**
  String get triggerWordsHelp;

  /// No description provided for @promptContent.
  ///
  /// In en, this message translates to:
  /// **'Prompt content'**
  String get promptContent;

  /// No description provided for @yesterday.
  ///
  /// In en, this message translates to:
  /// **'Yesterday'**
  String get yesterday;

  /// No description provided for @searchFailed.
  ///
  /// In en, this message translates to:
  /// **'Search failed.'**
  String get searchFailed;

  /// No description provided for @titleSource.
  ///
  /// In en, this message translates to:
  /// **'Title'**
  String get titleSource;

  /// No description provided for @characterSource.
  ///
  /// In en, this message translates to:
  /// **'Character: {name}'**
  String characterSource(String name);

  /// No description provided for @you.
  ///
  /// In en, this message translates to:
  /// **'You'**
  String get you;

  /// No description provided for @clearSearch.
  ///
  /// In en, this message translates to:
  /// **'Clear search'**
  String get clearSearch;

  /// No description provided for @searchUnavailable.
  ///
  /// In en, this message translates to:
  /// **'Search unavailable'**
  String get searchUnavailable;

  /// No description provided for @searchConversationsMessages.
  ///
  /// In en, this message translates to:
  /// **'Search conversations and messages'**
  String get searchConversationsMessages;

  /// No description provided for @searchDescription.
  ///
  /// In en, this message translates to:
  /// **'Find conversation titles, characters, and message text.'**
  String get searchDescription;

  /// No description provided for @noMatchesFound.
  ///
  /// In en, this message translates to:
  /// **'No matches found'**
  String get noMatchesFound;

  /// No description provided for @noMatchesHint.
  ///
  /// In en, this message translates to:
  /// **'Try a different name or phrase.'**
  String get noMatchesHint;

  /// No description provided for @results.
  ///
  /// In en, this message translates to:
  /// **'Results'**
  String get results;

  /// No description provided for @momentContentRequired.
  ///
  /// In en, this message translates to:
  /// **'Enter a post or select an image.'**
  String get momentContentRequired;

  /// No description provided for @publishMomentFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not publish the post.'**
  String get publishMomentFailed;

  /// No description provided for @publishMyMoment.
  ///
  /// In en, this message translates to:
  /// **'Create My Moment'**
  String get publishMyMoment;

  /// No description provided for @triggerCharacterMoment.
  ///
  /// In en, this message translates to:
  /// **'Create Character Moment'**
  String get triggerCharacterMoment;

  /// No description provided for @publisher.
  ///
  /// In en, this message translates to:
  /// **'Publisher'**
  String get publisher;

  /// No description provided for @myselfUser.
  ///
  /// In en, this message translates to:
  /// **'Myself (User)'**
  String get myselfUser;

  /// No description provided for @namedCharacter.
  ///
  /// In en, this message translates to:
  /// **'Character: {name}'**
  String namedCharacter(String name);

  /// No description provided for @momentThoughtHint.
  ///
  /// In en, this message translates to:
  /// **'What’s on your mind…'**
  String get momentThoughtHint;

  /// No description provided for @removeImage.
  ///
  /// In en, this message translates to:
  /// **'Remove image'**
  String get removeImage;

  /// No description provided for @selectImagesCount.
  ///
  /// In en, this message translates to:
  /// **'Select images ({count}/9)'**
  String selectImagesCount(int count);

  /// No description provided for @selectAudienceOptional.
  ///
  /// In en, this message translates to:
  /// **'Select character viewers for reactions (optional):'**
  String get selectAudienceOptional;

  /// No description provided for @characterMomentHint.
  ///
  /// In en, this message translates to:
  /// **'The character will create a post and image prompt from their profile and recent life. Selected viewers may like or comment when appropriate.'**
  String get characterMomentHint;

  /// No description provided for @sending.
  ///
  /// In en, this message translates to:
  /// **'Sending…'**
  String get sending;

  /// No description provided for @publish.
  ///
  /// In en, this message translates to:
  /// **'Publish'**
  String get publish;

  /// No description provided for @loadMomentsFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not load Moments.'**
  String get loadMomentsFailed;

  /// No description provided for @publishCommentFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not publish comment.'**
  String get publishCommentFailed;

  /// No description provided for @justNow.
  ///
  /// In en, this message translates to:
  /// **'Just now'**
  String get justNow;

  /// No description provided for @minutesAgo.
  ///
  /// In en, this message translates to:
  /// **'{count}m ago'**
  String minutesAgo(int count);

  /// No description provided for @hoursAgo.
  ///
  /// In en, this message translates to:
  /// **'{count}h ago'**
  String hoursAgo(int count);

  /// No description provided for @daysAgo.
  ///
  /// In en, this message translates to:
  /// **'{count}d ago'**
  String daysAgo(int count);

  /// No description provided for @monthDay.
  ///
  /// In en, this message translates to:
  /// **'{month}/{day}'**
  String monthDay(int month, int day);

  /// No description provided for @inviteCharacterInteraction.
  ///
  /// In en, this message translates to:
  /// **'Invite Characters to Interact'**
  String get inviteCharacterInteraction;

  /// No description provided for @inviteCount.
  ///
  /// In en, this message translates to:
  /// **'Invite ({count})'**
  String inviteCount(int count);

  /// No description provided for @inviteInteractionFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not invite characters.'**
  String get inviteInteractionFailed;

  /// No description provided for @momentsTitle.
  ///
  /// In en, this message translates to:
  /// **'Moments'**
  String get momentsTitle;

  /// No description provided for @momentJobQueue.
  ///
  /// In en, this message translates to:
  /// **'Moment Job Queue'**
  String get momentJobQueue;

  /// No description provided for @publishMoment.
  ///
  /// In en, this message translates to:
  /// **'Create Moment'**
  String get publishMoment;

  /// No description provided for @momentSettings.
  ///
  /// In en, this message translates to:
  /// **'Moment Settings'**
  String get momentSettings;

  /// No description provided for @noMoments.
  ///
  /// In en, this message translates to:
  /// **'No Moments yet'**
  String get noMoments;

  /// No description provided for @noMomentsHint.
  ///
  /// In en, this message translates to:
  /// **'Character posts and shared stories will appear here.'**
  String get noMomentsHint;

  /// No description provided for @publishFirstMoment.
  ///
  /// In en, this message translates to:
  /// **'Create the first Moment'**
  String get publishFirstMoment;

  /// No description provided for @replyToAuthor.
  ///
  /// In en, this message translates to:
  /// **'Reply to {name}:'**
  String replyToAuthor(String name);

  /// No description provided for @replyContentHint.
  ///
  /// In en, this message translates to:
  /// **'Write a reply…'**
  String get replyContentHint;

  /// No description provided for @commentMomentHint.
  ///
  /// In en, this message translates to:
  /// **'Comment on this Moment…'**
  String get commentMomentHint;

  /// No description provided for @startBanterFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not start character banter.'**
  String get startBanterFailed;

  /// No description provided for @outreachStarted.
  ///
  /// In en, this message translates to:
  /// **'A proactive chat was started. Open Chats to view it.'**
  String get outreachStarted;

  /// No description provided for @startOutreachFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not start proactive chat.'**
  String get startOutreachFailed;

  /// No description provided for @characterBanter.
  ///
  /// In en, this message translates to:
  /// **'Character banter'**
  String get characterBanter;

  /// No description provided for @startOutreach.
  ///
  /// In en, this message translates to:
  /// **'Start private chat (Outreach)'**
  String get startOutreach;

  /// No description provided for @like.
  ///
  /// In en, this message translates to:
  /// **'Like'**
  String get like;

  /// No description provided for @comment.
  ///
  /// In en, this message translates to:
  /// **'Comment'**
  String get comment;

  /// No description provided for @replyConnector.
  ///
  /// In en, this message translates to:
  /// **' replied to '**
  String get replyConnector;

  /// No description provided for @regenerateComment.
  ///
  /// In en, this message translates to:
  /// **'Regenerate this comment'**
  String get regenerateComment;

  /// No description provided for @regenerateCommentFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not regenerate comment.'**
  String get regenerateCommentFailed;

  /// No description provided for @savedToGallery.
  ///
  /// In en, this message translates to:
  /// **'Saved to gallery'**
  String get savedToGallery;

  /// No description provided for @saveToGalleryFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not save to gallery.'**
  String get saveToGalleryFailed;

  /// No description provided for @saveToGallery.
  ///
  /// In en, this message translates to:
  /// **'Save to gallery'**
  String get saveToGallery;

  /// No description provided for @loadMomentJobsFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not load jobs.'**
  String get loadMomentJobsFailed;

  /// No description provided for @momentJobPost.
  ///
  /// In en, this message translates to:
  /// **'Publish post'**
  String get momentJobPost;

  /// No description provided for @momentJobReactions.
  ///
  /// In en, this message translates to:
  /// **'Invite reactions'**
  String get momentJobReactions;

  /// No description provided for @momentJobReplies.
  ///
  /// In en, this message translates to:
  /// **'Discussion replies'**
  String get momentJobReplies;

  /// No description provided for @momentJobBanter.
  ///
  /// In en, this message translates to:
  /// **'Character banter'**
  String get momentJobBanter;

  /// No description provided for @momentJobRegenerate.
  ///
  /// In en, this message translates to:
  /// **'Regenerate'**
  String get momentJobRegenerate;

  /// No description provided for @momentJobOutreach.
  ///
  /// In en, this message translates to:
  /// **'Proactive chat'**
  String get momentJobOutreach;

  /// No description provided for @momentActionComment.
  ///
  /// In en, this message translates to:
  /// **'Comment'**
  String get momentActionComment;

  /// No description provided for @momentActionReply.
  ///
  /// In en, this message translates to:
  /// **'Reply'**
  String get momentActionReply;

  /// No description provided for @refreshAction.
  ///
  /// In en, this message translates to:
  /// **'Refresh'**
  String get refreshAction;

  /// No description provided for @noBackgroundJobs.
  ///
  /// In en, this message translates to:
  /// **'No background jobs'**
  String get noBackgroundJobs;

  /// No description provided for @noBackgroundJobsHint.
  ///
  /// In en, this message translates to:
  /// **'Character Moment generation jobs will appear here.'**
  String get noBackgroundJobsHint;

  /// No description provided for @jobStateQueued.
  ///
  /// In en, this message translates to:
  /// **'QUEUED'**
  String get jobStateQueued;

  /// No description provided for @jobStateRunning.
  ///
  /// In en, this message translates to:
  /// **'RUNNING'**
  String get jobStateRunning;

  /// No description provided for @jobStateDone.
  ///
  /// In en, this message translates to:
  /// **'DONE'**
  String get jobStateDone;

  /// No description provided for @jobStatePartial.
  ///
  /// In en, this message translates to:
  /// **'PARTIAL'**
  String get jobStatePartial;

  /// No description provided for @jobStateFailed.
  ///
  /// In en, this message translates to:
  /// **'FAILED'**
  String get jobStateFailed;

  /// No description provided for @jobStateCancelled.
  ///
  /// In en, this message translates to:
  /// **'CANCELLED'**
  String get jobStateCancelled;

  /// No description provided for @jobStatePending.
  ///
  /// In en, this message translates to:
  /// **'PENDING'**
  String get jobStatePending;

  /// No description provided for @jobStateAnswered.
  ///
  /// In en, this message translates to:
  /// **'ANSWERED'**
  String get jobStateAnswered;

  /// No description provided for @jobProgress.
  ///
  /// In en, this message translates to:
  /// **'{completed}/{total} completed'**
  String jobProgress(int completed, int total);

  /// No description provided for @jobProgressWithFailures.
  ///
  /// In en, this message translates to:
  /// **'{completed}/{total} completed · {failed} failed'**
  String jobProgressWithFailures(int completed, int total, int failed);

  /// No description provided for @modelLabelValue.
  ///
  /// In en, this message translates to:
  /// **'Model: {model}'**
  String modelLabelValue(String model);

  /// No description provided for @momentJobFailed.
  ///
  /// In en, this message translates to:
  /// **'The job failed.'**
  String get momentJobFailed;

  /// No description provided for @imageNotGeneratedNoResult.
  ///
  /// In en, this message translates to:
  /// **'Image not generated: the tool returned no image.'**
  String get imageNotGeneratedNoResult;

  /// No description provided for @imageNotGeneratedToolFailed.
  ///
  /// In en, this message translates to:
  /// **'Image not generated: the image tool failed.'**
  String get imageNotGeneratedToolFailed;

  /// No description provided for @imageNotGeneratedNoPrompt.
  ///
  /// In en, this message translates to:
  /// **'Image not generated: the model returned no image prompt.'**
  String get imageNotGeneratedNoPrompt;

  /// No description provided for @imageNotGenerated.
  ///
  /// In en, this message translates to:
  /// **'Image was not generated.'**
  String get imageNotGenerated;

  /// No description provided for @deletedCharacter.
  ///
  /// In en, this message translates to:
  /// **'(Deleted)'**
  String get deletedCharacter;

  /// No description provided for @cancelJob.
  ///
  /// In en, this message translates to:
  /// **'Cancel Job'**
  String get cancelJob;

  /// No description provided for @retryFailedSteps.
  ///
  /// In en, this message translates to:
  /// **'Retry Failed Steps'**
  String get retryFailedSteps;

  /// No description provided for @activeMomentJobs.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 job in progress} other{{count} jobs in progress}}'**
  String activeMomentJobs(int count);

  /// No description provided for @momentJobNotificationDetail.
  ///
  /// In en, this message translates to:
  /// **'{kind}: {completed}/{total} completed'**
  String momentJobNotificationDetail(String kind, int completed, int total);

  /// No description provided for @loadMomentSettingsFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not load settings.'**
  String get loadMomentSettingsFailed;

  /// No description provided for @loadMcpToolsFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not load MCP tools.'**
  String get loadMcpToolsFailed;

  /// No description provided for @selectProviderModelRequired.
  ///
  /// In en, this message translates to:
  /// **'Select a provider model first.'**
  String get selectProviderModelRequired;

  /// No description provided for @selectMcpImageToolRequired.
  ///
  /// In en, this message translates to:
  /// **'Select a connected MCP image tool first.'**
  String get selectMcpImageToolRequired;

  /// No description provided for @imageToolArgumentsJsonObject.
  ///
  /// In en, this message translates to:
  /// **'Image tool arguments must be a JSON object.'**
  String get imageToolArgumentsJsonObject;

  /// No description provided for @imageToolArgumentsPromptRequired.
  ///
  /// In en, this message translates to:
  /// **'Image tool arguments must contain \'{{prompt}}\'.'**
  String get imageToolArgumentsPromptRequired;

  /// No description provided for @saveMomentSettingsFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not save settings.'**
  String get saveMomentSettingsFailed;

  /// No description provided for @momentSettingsSaved.
  ///
  /// In en, this message translates to:
  /// **'Settings saved'**
  String get momentSettingsSaved;

  /// No description provided for @generalSettings.
  ///
  /// In en, this message translates to:
  /// **'General Settings'**
  String get generalSettings;

  /// No description provided for @myMomentDisplayName.
  ///
  /// In en, this message translates to:
  /// **'My Moment display name'**
  String get myMomentDisplayName;

  /// No description provided for @pullToPost.
  ///
  /// In en, this message translates to:
  /// **'Pull to create a post'**
  String get pullToPost;

  /// No description provided for @pullToPostDescription.
  ///
  /// In en, this message translates to:
  /// **'Show quick post creation when refreshing Moments'**
  String get pullToPostDescription;

  /// No description provided for @momentImagesMcp.
  ///
  /// In en, this message translates to:
  /// **'Moment Images (MCP)'**
  String get momentImagesMcp;

  /// No description provided for @generateCharacterMomentImages.
  ///
  /// In en, this message translates to:
  /// **'Generate images for character Moments'**
  String get generateCharacterMomentImages;

  /// No description provided for @generateCharacterMomentImagesDescription.
  ///
  /// In en, this message translates to:
  /// **'Call the selected MCP tool after post text is ready. Image failure does not block publishing.'**
  String get generateCharacterMomentImagesDescription;

  /// No description provided for @mcpServer.
  ///
  /// In en, this message translates to:
  /// **'MCP Server'**
  String get mcpServer;

  /// No description provided for @namedDisabled.
  ///
  /// In en, this message translates to:
  /// **'{name} (Disabled)'**
  String namedDisabled(String name);

  /// No description provided for @namedDisconnected.
  ///
  /// In en, this message translates to:
  /// **'{name} (Disconnected)'**
  String namedDisconnected(String name);

  /// No description provided for @noAvailableToolsForServer.
  ///
  /// In en, this message translates to:
  /// **'This server has no available tools. Connect the MCP server first.'**
  String get noAvailableToolsForServer;

  /// No description provided for @configuredToolDisconnected.
  ///
  /// In en, this message translates to:
  /// **'Configured tool: {name} (server is disconnected)'**
  String configuredToolDisconnected(String name);

  /// No description provided for @toolArgumentsJson.
  ///
  /// In en, this message translates to:
  /// **'Tool Arguments JSON'**
  String get toolArgumentsJson;

  /// No description provided for @toolArgumentsTemplateHelp.
  ///
  /// In en, this message translates to:
  /// **'Must contain \'{{prompt}}\'; \'{{seed}}\' is optional.'**
  String get toolArgumentsTemplateHelp;

  /// No description provided for @openMcpManagement.
  ///
  /// In en, this message translates to:
  /// **'Open MCP Management'**
  String get openMcpManagement;

  /// No description provided for @imageTool.
  ///
  /// In en, this message translates to:
  /// **'Image Tool'**
  String get imageTool;

  /// No description provided for @schedulingAndInteraction.
  ///
  /// In en, this message translates to:
  /// **'Scheduling & Interaction'**
  String get schedulingAndInteraction;

  /// No description provided for @automaticReplies.
  ///
  /// In en, this message translates to:
  /// **'Automatic replies'**
  String get automaticReplies;

  /// No description provided for @automaticRepliesDescription.
  ///
  /// In en, this message translates to:
  /// **'Schedule character replies automatically when you comment'**
  String get automaticRepliesDescription;

  /// No description provided for @realTimeStagger.
  ///
  /// In en, this message translates to:
  /// **'Real-time stagger'**
  String get realTimeStagger;

  /// No description provided for @realTimeStaggerDescription.
  ///
  /// In en, this message translates to:
  /// **'Randomly stagger viewer comments by 4–16 minutes for more natural activity'**
  String get realTimeStaggerDescription;

  /// No description provided for @banterLevel.
  ///
  /// In en, this message translates to:
  /// **'Character banter level:'**
  String get banterLevel;

  /// No description provided for @banterOff.
  ///
  /// In en, this message translates to:
  /// **'Off — no automatic cross-comments'**
  String get banterOff;

  /// No description provided for @banterNormal.
  ///
  /// In en, this message translates to:
  /// **'Normal — moderate interaction'**
  String get banterNormal;

  /// No description provided for @banterLively.
  ///
  /// In en, this message translates to:
  /// **'Lively — frequent discussion'**
  String get banterLively;

  /// No description provided for @concurrencyLimit.
  ///
  /// In en, this message translates to:
  /// **'Concurrency limit:'**
  String get concurrencyLimit;

  /// No description provided for @independentModelPreset.
  ///
  /// In en, this message translates to:
  /// **'Independent Model Preset'**
  String get independentModelPreset;

  /// No description provided for @useIndependentModel.
  ///
  /// In en, this message translates to:
  /// **'Use independent model settings'**
  String get useIndependentModel;

  /// No description provided for @useIndependentModelDescription.
  ///
  /// In en, this message translates to:
  /// **'Select a configured provider model instead of the main chat model'**
  String get useIndependentModelDescription;

  /// No description provided for @noConfiguredProviderModels.
  ///
  /// In en, this message translates to:
  /// **'No provider models are configured. Add one first.'**
  String get noConfiguredProviderModels;

  /// No description provided for @openProviderManagement.
  ///
  /// In en, this message translates to:
  /// **'Open Provider Management'**
  String get openProviderManagement;

  /// No description provided for @selectProviderModel.
  ///
  /// In en, this message translates to:
  /// **'Select provider model:'**
  String get selectProviderModel;

  /// No description provided for @modelName.
  ///
  /// In en, this message translates to:
  /// **'Model Name'**
  String get modelName;

  /// No description provided for @endpoint.
  ///
  /// In en, this message translates to:
  /// **'Endpoint'**
  String get endpoint;

  /// No description provided for @promptTemplates.
  ///
  /// In en, this message translates to:
  /// **'Prompt Templates'**
  String get promptTemplates;

  /// No description provided for @postPromptLabel.
  ///
  /// In en, this message translates to:
  /// **'Post Prompt'**
  String get postPromptLabel;

  /// No description provided for @commentPromptLabel.
  ///
  /// In en, this message translates to:
  /// **'Comment Prompt'**
  String get commentPromptLabel;

  /// No description provided for @replyPromptLabel.
  ///
  /// In en, this message translates to:
  /// **'Reply Prompt'**
  String get replyPromptLabel;

  /// No description provided for @outreachPromptLabel.
  ///
  /// In en, this message translates to:
  /// **'Outreach Prompt'**
  String get outreachPromptLabel;

  /// No description provided for @restoredGeneratedImages.
  ///
  /// In en, this message translates to:
  /// **'Restored {count} generated images'**
  String restoredGeneratedImages(String count);

  /// No description provided for @noLegacyImagesToRestore.
  ///
  /// In en, this message translates to:
  /// **'No historical images need restoring'**
  String get noLegacyImagesToRestore;

  /// No description provided for @scanImagesFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not scan historical images.'**
  String get scanImagesFailed;

  /// No description provided for @favorites.
  ///
  /// In en, this message translates to:
  /// **'Favorites'**
  String get favorites;

  /// No description provided for @scanHistoricalImages.
  ///
  /// In en, this message translates to:
  /// **'Scan historical images'**
  String get scanHistoricalImages;

  /// No description provided for @loadGalleryFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not load gallery'**
  String get loadGalleryFailed;

  /// No description provided for @myFavorites.
  ///
  /// In en, this message translates to:
  /// **'My Favorites'**
  String get myFavorites;

  /// No description provided for @photoCount.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 photo} other{{count} photos}}'**
  String photoCount(int count);

  /// No description provided for @noFavoritePhotos.
  ///
  /// In en, this message translates to:
  /// **'No favorite photos'**
  String get noFavoritePhotos;

  /// No description provided for @noPhotosInGallery.
  ///
  /// In en, this message translates to:
  /// **'No photos in gallery'**
  String get noPhotosInGallery;

  /// No description provided for @noPhotosInGalleryHint.
  ///
  /// In en, this message translates to:
  /// **'Images generated in chats will be organized here by character.'**
  String get noPhotosInGalleryHint;

  /// No description provided for @removeFromFavorites.
  ///
  /// In en, this message translates to:
  /// **'Remove from Favorites'**
  String get removeFromFavorites;

  /// No description provided for @favoritePhoto.
  ///
  /// In en, this message translates to:
  /// **'Favorite Photo'**
  String get favoritePhoto;

  /// No description provided for @removedFromFavorites.
  ///
  /// In en, this message translates to:
  /// **'Removed from Favorites'**
  String get removedFromFavorites;

  /// No description provided for @addedToFavorites.
  ///
  /// In en, this message translates to:
  /// **'Added to Favorites'**
  String get addedToFavorites;

  /// No description provided for @photoActionFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not update photo.'**
  String get photoActionFailed;

  /// No description provided for @imageAssetNotFound.
  ///
  /// In en, this message translates to:
  /// **'Image asset not found'**
  String get imageAssetNotFound;

  /// No description provided for @imageSaved.
  ///
  /// In en, this message translates to:
  /// **'Image saved'**
  String get imageSaved;

  /// No description provided for @hidePhoto.
  ///
  /// In en, this message translates to:
  /// **'Hide Photo'**
  String get hidePhoto;

  /// No description provided for @photoHidden.
  ///
  /// In en, this message translates to:
  /// **'Photo hidden'**
  String get photoHidden;

  /// No description provided for @hidePhotoFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not hide photo. Try again.'**
  String get hidePhotoFailed;

  /// No description provided for @goToMessage.
  ///
  /// In en, this message translates to:
  /// **'Go to Message'**
  String get goToMessage;

  /// No description provided for @noPhotosInThisGallery.
  ///
  /// In en, this message translates to:
  /// **'No photos in this gallery'**
  String get noPhotosInThisGallery;

  /// No description provided for @promptLabel.
  ///
  /// In en, this message translates to:
  /// **'Prompt'**
  String get promptLabel;

  /// No description provided for @noPromptRecorded.
  ///
  /// In en, this message translates to:
  /// **'No prompt recorded'**
  String get noPromptRecorded;

  /// No description provided for @noPhotos.
  ///
  /// In en, this message translates to:
  /// **'No photos'**
  String get noPhotos;

  /// No description provided for @back.
  ///
  /// In en, this message translates to:
  /// **'Back'**
  String get back;

  /// No description provided for @more.
  ///
  /// In en, this message translates to:
  /// **'More'**
  String get more;

  /// No description provided for @photoSemantics.
  ///
  /// In en, this message translates to:
  /// **'Photo {index}: {title}'**
  String photoSemantics(int index, String title);

  /// No description provided for @favorite.
  ///
  /// In en, this message translates to:
  /// **'Favorite'**
  String get favorite;

  /// No description provided for @photoInformation.
  ///
  /// In en, this message translates to:
  /// **'Photo information'**
  String get photoInformation;

  /// No description provided for @photoMetadata.
  ///
  /// In en, this message translates to:
  /// **'{width} × {height} · {bytes} bytes'**
  String photoMetadata(String width, String height, String bytes);

  /// No description provided for @photoDateTime.
  ///
  /// In en, this message translates to:
  /// **'{year}/{month}/{day} {time}'**
  String photoDateTime(int year, int month, int day, String time);

  /// No description provided for @unnamedImage.
  ///
  /// In en, this message translates to:
  /// **'Untitled image'**
  String get unnamedImage;

  /// No description provided for @saveImageFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not save image.'**
  String get saveImageFailed;

  /// No description provided for @exportCurrentLog.
  ///
  /// In en, this message translates to:
  /// **'Export current log'**
  String get exportCurrentLog;

  /// No description provided for @logSettings.
  ///
  /// In en, this message translates to:
  /// **'Log Settings'**
  String get logSettings;

  /// No description provided for @requests.
  ///
  /// In en, this message translates to:
  /// **'Requests'**
  String get requests;

  /// No description provided for @context.
  ///
  /// In en, this message translates to:
  /// **'Context'**
  String get context;

  /// No description provided for @app.
  ///
  /// In en, this message translates to:
  /// **'App'**
  String get app;

  /// No description provided for @application.
  ///
  /// In en, this message translates to:
  /// **'Application'**
  String get application;

  /// No description provided for @request.
  ///
  /// In en, this message translates to:
  /// **'Request'**
  String get request;

  /// No description provided for @someLogsUnavailable.
  ///
  /// In en, this message translates to:
  /// **'Some logs could not be loaded or saved.'**
  String get someLogsUnavailable;

  /// No description provided for @clearCategoryLogs.
  ///
  /// In en, this message translates to:
  /// **'Clear {category} logs'**
  String clearCategoryLogs(String category);

  /// No description provided for @clearLogsPermanentlyDescription.
  ///
  /// In en, this message translates to:
  /// **'This permanently deletes the displayed log history.'**
  String get clearLogsPermanentlyDescription;

  /// No description provided for @clearLogsFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not clear logs.'**
  String get clearLogsFailed;

  /// No description provided for @loadLogsFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not load logs'**
  String get loadLogsFailed;

  /// No description provided for @noCategoryLogs.
  ///
  /// In en, this message translates to:
  /// **'No {category} logs'**
  String noCategoryLogs(String category);

  /// No description provided for @contextLoggingPrivateDescription.
  ///
  /// In en, this message translates to:
  /// **'Context logging is off by default because it stores private prompt text.'**
  String get contextLoggingPrivateDescription;

  /// No description provided for @newLogEntriesDescription.
  ///
  /// In en, this message translates to:
  /// **'New entries will appear here when this log is enabled.'**
  String get newLogEntriesDescription;

  /// No description provided for @loadOlderLogs.
  ///
  /// In en, this message translates to:
  /// **'Load older logs'**
  String get loadOlderLogs;

  /// No description provided for @loadOlderLogsFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not load older logs.'**
  String get loadOlderLogsFailed;

  /// No description provided for @logExported.
  ///
  /// In en, this message translates to:
  /// **'Log exported'**
  String get logExported;

  /// No description provided for @exportLogFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not export log.'**
  String get exportLogFailed;

  /// No description provided for @cleanupTemporaryExportFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not remove the temporary export.'**
  String get cleanupTemporaryExportFailed;

  /// No description provided for @logDetailsCopied.
  ///
  /// In en, this message translates to:
  /// **'Log details copied'**
  String get logDetailsCopied;

  /// No description provided for @copyAllVisibleDetails.
  ///
  /// In en, this message translates to:
  /// **'Copy all visible details'**
  String get copyAllVisibleDetails;

  /// No description provided for @logDetailTime.
  ///
  /// In en, this message translates to:
  /// **'Time: {value}'**
  String logDetailTime(String value);

  /// No description provided for @logDetailLevel.
  ///
  /// In en, this message translates to:
  /// **'Level: {value}'**
  String logDetailLevel(String value);

  /// No description provided for @logDetailTitle.
  ///
  /// In en, this message translates to:
  /// **'Title: {value}'**
  String logDetailTitle(String value);

  /// No description provided for @logDetailSummary.
  ///
  /// In en, this message translates to:
  /// **'Summary: {value}'**
  String logDetailSummary(String value);

  /// No description provided for @saveLogSettingsFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not save log settings.'**
  String get saveLogSettingsFailed;

  /// No description provided for @loadSettingsFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not load settings'**
  String get loadSettingsFailed;

  /// No description provided for @capture.
  ///
  /// In en, this message translates to:
  /// **'Capture'**
  String get capture;

  /// No description provided for @applicationLogs.
  ///
  /// In en, this message translates to:
  /// **'Application Logs'**
  String get applicationLogs;

  /// No description provided for @applicationLogsDescription.
  ///
  /// In en, this message translates to:
  /// **'Flutter, Rust and Android errors with diagnostic details'**
  String get applicationLogsDescription;

  /// No description provided for @requestLogs.
  ///
  /// In en, this message translates to:
  /// **'Request Logs'**
  String get requestLogs;

  /// No description provided for @requestLogsDescription.
  ///
  /// In en, this message translates to:
  /// **'Request start, outcome, duration, usage and error details'**
  String get requestLogsDescription;

  /// No description provided for @contextLogs.
  ///
  /// In en, this message translates to:
  /// **'Context Logs'**
  String get contextLogs;

  /// No description provided for @contextLogsDescription.
  ///
  /// In en, this message translates to:
  /// **'Stores canonical prompt text. May contain private conversations.'**
  String get contextLogsDescription;

  /// No description provided for @storage.
  ///
  /// In en, this message translates to:
  /// **'Storage'**
  String get storage;

  /// No description provided for @logStorageDescription.
  ///
  /// In en, this message translates to:
  /// **'0 means no automatic limit. Limits delete older log files. Full details are kept until deletion. Logs are excluded from Kevera backups.'**
  String get logStorageDescription;

  /// No description provided for @retention.
  ///
  /// In en, this message translates to:
  /// **'Retention'**
  String get retention;

  /// No description provided for @retentionDescription.
  ///
  /// In en, this message translates to:
  /// **'Delete logs older than this'**
  String get retentionDescription;

  /// No description provided for @forever.
  ///
  /// In en, this message translates to:
  /// **'Forever'**
  String get forever;

  /// No description provided for @dayCount.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 day} other{{count} days}}'**
  String dayCount(int count);

  /// No description provided for @storageLimit.
  ///
  /// In en, this message translates to:
  /// **'Storage Limit'**
  String get storageLimit;

  /// No description provided for @storageLimitDescription.
  ///
  /// In en, this message translates to:
  /// **'Delete oldest logs first'**
  String get storageLimitDescription;

  /// No description provided for @unlimited.
  ///
  /// In en, this message translates to:
  /// **'Unlimited'**
  String get unlimited;

  /// No description provided for @megabytes.
  ///
  /// In en, this message translates to:
  /// **'{count} MB'**
  String megabytes(int count);

  /// No description provided for @unbound.
  ///
  /// In en, this message translates to:
  /// **'Unbound'**
  String get unbound;

  /// No description provided for @historyTruncationMessage.
  ///
  /// In en, this message translates to:
  /// **'Dropped {count} oldest history messages (about {tokens} tokens)'**
  String historyTruncationMessage(int count, String tokens);

  /// No description provided for @booleanTrue.
  ///
  /// In en, this message translates to:
  /// **'true'**
  String get booleanTrue;

  /// No description provided for @booleanFalse.
  ///
  /// In en, this message translates to:
  /// **'false'**
  String get booleanFalse;

  /// No description provided for @chatEmptyHint.
  ///
  /// In en, this message translates to:
  /// **'Send a message to start chatting.'**
  String get chatEmptyHint;

  /// No description provided for @appVersion.
  ///
  /// In en, this message translates to:
  /// **'v{version}'**
  String appVersion(String version);

  /// No description provided for @sceneSnapshotAnchor.
  ///
  /// In en, this message translates to:
  /// **'snapshot: {snapshotId} (anchor variant: {anchorMessageId})'**
  String sceneSnapshotAnchor(String snapshotId, String anchorMessageId);

  /// No description provided for @sceneSnapshotRoot.
  ///
  /// In en, this message translates to:
  /// **'snapshot: {snapshotId} (root)'**
  String sceneSnapshotRoot(String snapshotId);

  /// No description provided for @conversationPreviewGenerationInterrupted.
  ///
  /// In en, this message translates to:
  /// **'Generation interrupted'**
  String get conversationPreviewGenerationInterrupted;

  /// No description provided for @conversationPreviewGenerationCancelled.
  ///
  /// In en, this message translates to:
  /// **'Generation cancelled'**
  String get conversationPreviewGenerationCancelled;

  /// No description provided for @conversationPreviewImageCount.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{[Image]} other{[{count} images]}}'**
  String conversationPreviewImageCount(int count);

  /// No description provided for @contextSummary.
  ///
  /// In en, this message translates to:
  /// **'Context summary'**
  String get contextSummary;

  /// No description provided for @contextSummaryExplanation.
  ///
  /// In en, this message translates to:
  /// **'Summarize older text before the context budget drops history. Keeps the latest 3 complete turns and protects images. Original messages remain unchanged.'**
  String get contextSummaryExplanation;

  /// No description provided for @contextSummaryFailed.
  ///
  /// In en, this message translates to:
  /// **'Context summarization failed or protected context did not fit. Using the original history budget policy. Check the summary model and its token budget.'**
  String get contextSummaryFailed;

  /// No description provided for @contextSummaryPending.
  ///
  /// In en, this message translates to:
  /// **'Context summarization will be attempted before generation. This preview shows the fallback budget view.'**
  String get contextSummaryPending;

  /// No description provided for @backupInProgress.
  ///
  /// In en, this message translates to:
  /// **'Preparing and saving backup…'**
  String get backupInProgress;

  /// No description provided for @restoreInProgress.
  ///
  /// In en, this message translates to:
  /// **'Restoring backup…'**
  String get restoreInProgress;

  /// No description provided for @restoreApiKeysFailed.
  ///
  /// In en, this message translates to:
  /// **'Data restored, but API keys could not be fully saved. Restore this backup again or re-enter the keys.'**
  String get restoreApiKeysFailed;

  /// No description provided for @interopImportPreview.
  ///
  /// In en, this message translates to:
  /// **'Import preview'**
  String get interopImportPreview;

  /// No description provided for @interopContentCount.
  ///
  /// In en, this message translates to:
  /// **'Content entries: {count}'**
  String interopContentCount(int count);

  /// No description provided for @interopOrderCount.
  ///
  /// In en, this message translates to:
  /// **'Ordered entries: {ordered}; enabled: {enabled}'**
  String interopOrderCount(int ordered, int enabled);

  /// No description provided for @interopImportAsCopy.
  ///
  /// In en, this message translates to:
  /// **'Creates a separate copy, including for duplicate names. Current conversation bindings stay unchanged.'**
  String get interopImportAsCopy;

  /// No description provided for @interopSamplingParameters.
  ///
  /// In en, this message translates to:
  /// **'Available sampling parameters'**
  String get interopSamplingParameters;

  /// No description provided for @interopApplySampling.
  ///
  /// In en, this message translates to:
  /// **'Apply preset sampling parameters'**
  String get interopApplySampling;

  /// No description provided for @interopSamplingScope.
  ///
  /// In en, this message translates to:
  /// **'Supported for OpenAI Chat Completions only. Disable for other protocols. Model selection, provider, endpoint and credentials stay unchanged.'**
  String get interopSamplingScope;

  /// No description provided for @interopCompatibilityWarnings.
  ///
  /// In en, this message translates to:
  /// **'Compatibility notes'**
  String get interopCompatibilityWarnings;

  /// No description provided for @interopConfirmImport.
  ///
  /// In en, this message translates to:
  /// **'Confirm import'**
  String get interopConfirmImport;

  /// No description provided for @interopImportPreset.
  ///
  /// In en, this message translates to:
  /// **'Import SillyTavern preset'**
  String get interopImportPreset;

  /// No description provided for @interopExportPreset.
  ///
  /// In en, this message translates to:
  /// **'Export SillyTavern preset'**
  String get interopExportPreset;

  /// No description provided for @interopImportFailed.
  ///
  /// In en, this message translates to:
  /// **'Import failed. Check the file and compatibility notes.'**
  String get interopImportFailed;

  /// No description provided for @interopExportFailed.
  ///
  /// In en, this message translates to:
  /// **'Export failed.'**
  String get interopExportFailed;

  /// No description provided for @interopSaveFailed.
  ///
  /// In en, this message translates to:
  /// **'Save failed.'**
  String get interopSaveFailed;

  /// No description provided for @interopOrderUnresolved.
  ///
  /// In en, this message translates to:
  /// **'The global order is unresolved or references missing definitions; import is blocked.'**
  String get interopOrderUnresolved;

  /// No description provided for @interopMissingEnabled.
  ///
  /// In en, this message translates to:
  /// **'Missing enabled value; disabled according to upstream behavior.'**
  String get interopMissingEnabled;

  /// No description provided for @interopUnsupportedTrigger.
  ///
  /// In en, this message translates to:
  /// **'Unsupported generation type or invalid trigger format; original data is preserved.'**
  String get interopUnsupportedTrigger;

  /// No description provided for @interopInertData.
  ///
  /// In en, this message translates to:
  /// **'This runtime slot is preserved but is not executed.'**
  String get interopInertData;

  /// No description provided for @interopExtensionsPartial.
  ///
  /// In en, this message translates to:
  /// **'Extension data is preserved. Supported Tavern Helper scripts and regex rules can run; other extensions remain inactive.'**
  String get interopExtensionsPartial;

  /// No description provided for @interopCardWorldbookPreserved.
  ///
  /// In en, this message translates to:
  /// **'The embedded character book is preserved but is not automatically bound as an active world book.'**
  String get interopCardWorldbookPreserved;

  /// No description provided for @interopUnsupportedMacro.
  ///
  /// In en, this message translates to:
  /// **'This macro is preserved literally and is not evaluated during generation.'**
  String get interopUnsupportedMacro;

  /// No description provided for @interopKeywordWarning.
  ///
  /// In en, this message translates to:
  /// **'Keyword triggers cannot be represented as SillyTavern generation-type triggers.'**
  String get interopKeywordWarning;

  /// No description provided for @interopNativeCharacterWarning.
  ///
  /// In en, this message translates to:
  /// **'The native character definition slot exports as a description slot; SillyTavern personality and scenario need separate slots.'**
  String get interopNativeCharacterWarning;

  /// No description provided for @interopMarkerRelative.
  ///
  /// In en, this message translates to:
  /// **'History/example slots use relative order rather than single-message depth injection.'**
  String get interopMarkerRelative;

  /// No description provided for @interopContinueWarning.
  ///
  /// In en, this message translates to:
  /// **'Continue uses Kevera’s append lifecycle; SillyTavern assistant prefill is not reproduced.'**
  String get interopContinueWarning;

  /// No description provided for @interopPreservedOnly.
  ///
  /// In en, this message translates to:
  /// **'This parameter or capability is preserved without being applied.'**
  String get interopPreservedOnly;

  /// No description provided for @interopNoWarnings.
  ///
  /// In en, this message translates to:
  /// **'No compatibility warnings for this mapping.'**
  String get interopNoWarnings;

  /// No description provided for @interopDescription.
  ///
  /// In en, this message translates to:
  /// **'Character description'**
  String get interopDescription;

  /// No description provided for @interopPersonality.
  ///
  /// In en, this message translates to:
  /// **'Personality'**
  String get interopPersonality;

  /// No description provided for @interopPostHistory.
  ///
  /// In en, this message translates to:
  /// **'Post-history instructions'**
  String get interopPostHistory;

  /// No description provided for @interopFirstMessage.
  ///
  /// In en, this message translates to:
  /// **'First message'**
  String get interopFirstMessage;

  /// No description provided for @interopAlternateGreetings.
  ///
  /// In en, this message translates to:
  /// **'Alternate greetings'**
  String get interopAlternateGreetings;

  /// No description provided for @interopAddGreeting.
  ///
  /// In en, this message translates to:
  /// **'Add alternate greeting'**
  String get interopAddGreeting;

  /// No description provided for @interopUnassignedPrompts.
  ///
  /// In en, this message translates to:
  /// **'Prompts outside the active order'**
  String get interopUnassignedPrompts;

  /// No description provided for @interopInjectionOrder.
  ///
  /// In en, this message translates to:
  /// **'Order at the same depth (preserves imported values)'**
  String get interopInjectionOrder;

  /// No description provided for @interopGenerationTriggers.
  ///
  /// In en, this message translates to:
  /// **'Generation types (comma separated)'**
  String get interopGenerationTriggers;

  /// No description provided for @interopGenerationTriggersHelp.
  ///
  /// In en, this message translates to:
  /// **'Empty means all: normal, continue, regenerate, impersonate. There is no swipe or quiet generation entry point yet.'**
  String get interopGenerationTriggersHelp;

  /// No description provided for @interopForbidOverrides.
  ///
  /// In en, this message translates to:
  /// **'Forbid character card overrides'**
  String get interopForbidOverrides;

  /// No description provided for @interopRuntimeSlot.
  ///
  /// In en, this message translates to:
  /// **'Runtime slot: content comes from the bound character, persona or history.'**
  String get interopRuntimeSlot;

  /// No description provided for @interopExampleRoles.
  ///
  /// In en, this message translates to:
  /// **'Examples map to user/assistant messages, rather than SillyTavern’s named system messages.'**
  String get interopExampleRoles;

  /// No description provided for @interopMoreWarnings.
  ///
  /// In en, this message translates to:
  /// **'The compatibility-note limit was reached. Remaining original data is still preserved.'**
  String get interopMoreWarnings;

  /// No description provided for @interopSamplingInvalid.
  ///
  /// In en, this message translates to:
  /// **'Sampling parameters are outside the supported range and cannot be applied. Original values are preserved.'**
  String get interopSamplingInvalid;

  /// No description provided for @interopExpansionLimit.
  ///
  /// In en, this message translates to:
  /// **'Prompt macro expansion exceeds 10 MiB. Generation stopped; reduce repeated macros or character content.'**
  String get interopExpansionLimit;

  /// No description provided for @interopSamplingUnsupported.
  ///
  /// In en, this message translates to:
  /// **'This preset enables sampling parameters for OpenAI Chat Completions. Disable preset sampling in the editor before using this protocol.'**
  String get interopSamplingUnsupported;

  /// No description provided for @interopImplicitSlot.
  ///
  /// In en, this message translates to:
  /// **'Only explicitly ordered source slots are injected. SillyTavern may recreate this absent slot implicitly.'**
  String get interopImplicitSlot;

  /// No description provided for @noMatchingOptions.
  ///
  /// In en, this message translates to:
  /// **'No matching options'**
  String get noMatchingOptions;

  /// No description provided for @tavernCloseUnsaved.
  ///
  /// In en, this message translates to:
  /// **'Close and discard unsaved assistant changes'**
  String get tavernCloseUnsaved;

  /// No description provided for @refreshRateMode.
  ///
  /// In en, this message translates to:
  /// **'Refresh rate policy'**
  String get refreshRateMode;

  /// No description provided for @refreshRateAdaptive.
  ///
  /// In en, this message translates to:
  /// **'Adaptive'**
  String get refreshRateAdaptive;

  /// No description provided for @refreshRateBalanced.
  ///
  /// In en, this message translates to:
  /// **'Balanced'**
  String get refreshRateBalanced;

  /// No description provided for @refreshRateSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Adaptive requests high refresh during interaction. Balanced leaves it to the system.'**
  String get refreshRateSubtitle;
}

class _AppLocalizationsDelegate
    extends LocalizationsDelegate<AppLocalizations> {
  const _AppLocalizationsDelegate();

  @override
  Future<AppLocalizations> load(Locale locale) {
    return SynchronousFuture<AppLocalizations>(lookupAppLocalizations(locale));
  }

  @override
  bool isSupported(Locale locale) =>
      <String>['en', 'zh'].contains(locale.languageCode);

  @override
  bool shouldReload(_AppLocalizationsDelegate old) => false;
}

AppLocalizations lookupAppLocalizations(Locale locale) {
  // Lookup logic when only language code is specified.
  switch (locale.languageCode) {
    case 'en':
      return AppLocalizationsEn();
    case 'zh':
      return AppLocalizationsZh();
  }

  throw FlutterError(
    'AppLocalizations.delegate failed to load unsupported locale "$locale". This is likely '
    'an issue with the localizations generation tool. Please file an issue '
    'on GitHub with a reproducible sample app and the gen-l10n configuration '
    'that was used.',
  );
}
