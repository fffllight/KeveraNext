// Adapted 2026-09-08 from SillyTavern public/scripts/extensions/regex/engine.js
// and public/scripts/utils.js, revision 8172dcd0ee672d3cd9a5e5f7af134f91a45cd2b8.
// AGPL-3.0, see LICENSE. Rule selection is supplied by the Kevera Core snapshot.
export function regexFromString(input) {
  const match = input.match(/(\/?)(.+)\1([a-z]*)/i);
  if (!match) throw new Error('tavern_invalid_regex');
  // Preserve ST's legacy slash/flag parser, including its literal fallback.
  if (match[3] && !/^(?!.*?(.).*?\1)[gmixXsuUAJ]+$/.test(match[3])) return new RegExp(input);
  return new RegExp(match[2], match[3]);
}

export function sanitizeRegexMacro(value) {
  return value && typeof value === 'string' ? value.replaceAll(/[\n\r\t\v\f\0.^$*+?{}[\]\\/|()]/gs, char => ({
    '\n': '\\n', '\r': '\\r', '\t': '\\t', '\v': '\\v', '\f': '\\f', '\0': '\\0',
  }[char] ?? '\\' + char)) : value;
}

export function getRegexedString(text, rules, placement, params = {}, substitute) {
  if (typeof text !== 'string') throw new TypeError('tavern_regex_text_required');
  if (!text || placement === undefined) return text;
  const { isMarkdown, isPrompt, isEdit, depth, characterOverride } = params;
  const overrides = characterOverride === undefined ? {} : { char: characterOverride };
  for (const rule of rules) {
    if (!(rule.markdownOnly && isMarkdown || rule.promptOnly && isPrompt ||
      !rule.markdownOnly && !rule.promptOnly && !isMarkdown && !isPrompt)) continue;
    if (isEdit && !rule.runOnEdit) continue;
    if (typeof depth === 'number') {
      if (!isNaN(rule.minDepth) && rule.minDepth !== null && rule.minDepth >= -1 && depth < rule.minDepth) continue;
      if (!isNaN(rule.maxDepth) && rule.maxDepth !== null && rule.maxDepth >= 0 && depth > rule.maxDepth) continue;
    }
    if (!rule.placement.includes(placement) || rule.disabled || !rule.findRegex || !text) continue;
    let find = rule.findRegex;
    switch (Number(rule.substituteRegex)) {
      case 0: break;
      case 1: find = substitute(find); break;
      case 2: find = substitute(find, {}, sanitizeRegexMacro); break;
      default: throw new Error('tavern_unsupported: regex substitution mode');
    }
    let regex;
    try { regex = regexFromString(find); }
    catch { throw new Error(`tavern_invalid_regex: ${rule.id}`); }
    text = text.replace(regex, (...args) => {
      const replacement = rule.replaceString.replace(/{{match}}/gi, '$0');
      const captured = replacement.replaceAll(/\$(\d+)|\$<([^>]+)>/g, (_match, num, groupName) => {
        const groups = args.at(-1);
        let match = num ? args[Number(num)] : groups && typeof groups === 'object' && groups[groupName];
        if (!match) return '';
        for (const trim of rule.trimStrings) match = match.replaceAll(substitute(trim, overrides), '');
        return match;
      });
      return substitute(captured);
    });
    if (text.length > 10 * 1024 * 1024) throw new Error('tavern_regex_expansion_limit');
  }
  return text;
}
