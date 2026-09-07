import 'package:flutter/widgets.dart';
import 'package:kevera_next/l10n/app_localizations.dart';

export 'package:kevera_next/l10n/app_localizations.dart';

extension AppLocalizationsBuildContext on BuildContext {
  AppLocalizations get l10n {
    final localizations = Localizations.of<AppLocalizations>(
      this,
      AppLocalizations,
    );
    return localizations ??
        lookupAppLocalizations(Localizations.localeOf(this));
  }
}

AppLocalizations appLocalizationsFor(Locale locale) => lookupAppLocalizations(
  basicLocaleListResolution([locale], AppLocalizations.supportedLocales),
);
