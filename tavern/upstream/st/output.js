// Adapted 2026-09-08 from ST script.js cleanUpMessage, power-user.js
// fixMarkdown and utils.js countOccurrences at 8172dcd0ee672d3cd9a5e5f7af134f91a45cd2b8.
// This is the helper's Chat Completion path (not impersonation/continue), with
// the pinned host defaults: trim_spaces/fix_markdown on, name display off;
// no prompt bias, custom stops, sentence trimming, instruct or group-chat state.
// ST portions: AGPL-3.0, see LICENSE. Increment balancing follows Helper 4.9.5
// StreamingProcessor (AFPL v9, see ../LICENSE). The caller supplies actual regexes.
export function cleanUpMessage(text, environment, regex) {
  if (!text) return '';
  text = regex(text);
  text = text.replace(/[^\S\r\n]+$/gm, '');
  const user = environment.user;
  if (user) {
    if (text.indexOf(`${user}:`) === 0) text = '';
    const index = text.indexOf(`\n${user}:`);
    if (index >= 0) text = text.substring(0, index);
  }
  const end = text.indexOf('<|endoftext|>');
  if (end !== -1) text = text.substring(0, end);
  const char = (environment.char ?? '').replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  text = text.replace(new RegExp(`(^|\n)${char}:\\s*`, 'g'), '$1');
  text = fixGeneratedMarkdown(text);
  const name = environment.char;
  if (name && text.startsWith(name + ':')) text = text.replace(name + ':', '').trimStart();
  return text.trim();
}

// The non-display branch of the pinned fixMarkdown function. Incremental
// quote/asterisk balancing belongs to the helper, after this cleanup.
function fixGeneratedMarkdown(text) {
  const format = /([*_]{1,2})([\s\S]*?)\1/gm;
  const matches = [];
  let match;
  while ((match = format.exec(text)) !== null) matches.push(match);
  let newText = text;
  for (let i = matches.length - 1; i >= 0; i--) {
    const matchText = matches[i][0];
    const replacementText = matchText.replace(/(\*|_)([\t \u00a0\u1680\u2000-\u200a\u202f\u205f\u3000\ufeff]+)|([\t \u00a0\u1680\u2000-\u200a\u202f\u205f\u3000\ufeff]+)(\*|_)/g, '$1$4');
    newText = newText.slice(0, matches[i].index) + replacementText + newText.slice(matches[i].index + matchText.length);
  }
  return newText;
}

// Adapted from helper StreamingProcessor.onProgressStreaming. Count overlapping
// occurrences like ST countOccurrences, including runs longer than three ticks.
export function balanceIncrement(text) {
  for (const char of ['*', '"', '```']) {
    let count = 0;
    for (let i = 0; i < text.length; i++) if (text.substring(i, i + char.length) === char) count++;
    if (count % 2) text = text.trimEnd() + (char.length > 1 ? '\n' : '') + char;
  }
  return text;
}
