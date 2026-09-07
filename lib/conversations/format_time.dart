import 'package:kevera_next/l10n/app_localizations.dart';

String formatActivityTime(int timestampMs, AppLocalizations l10n) {
  if (timestampMs <= 0) return '';
  final now = DateTime.now();
  final date = DateTime.fromMillisecondsSinceEpoch(timestampMs);
  final isToday =
      now.year == date.year && now.month == date.month && now.day == date.day;
  final yesterday = now.subtract(const Duration(days: 1));
  final isYesterday =
      yesterday.year == date.year &&
      yesterday.month == date.month &&
      yesterday.day == date.day;

  final hh = date.hour.toString().padLeft(2, '0');
  final mm = date.minute.toString().padLeft(2, '0');

  if (isToday) {
    return '$hh:$mm';
  } else if (isYesterday) {
    return l10n.yesterday;
  } else if (now.year == date.year) {
    return '${date.month}/${date.day}';
  } else {
    return '${date.year}/${date.month}/${date.day}';
  }
}
