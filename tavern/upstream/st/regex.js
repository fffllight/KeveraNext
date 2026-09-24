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

function repeatedAt(source, index) {
  if (source[index] === '*' || source[index] === '+') return true;
  if (source[index] !== '{') return false;
  // `(\d*)?` would let the optional wrap win with the group unmatched, leaving
  // match[2] undefined for `{1,}`/`{0,}` and reading the open upper bound as a
  // fixed count — the exact shape this guard exists to catch.
  const match = /^\{(\d+)(?:,(\d*))?\}/.exec(source.slice(index));
  if (!match) return false;
  const maximum = match[2] === undefined ? Number(match[1]) : match[2] === '' ? Infinity : Number(match[2]);
  return maximum > 1;
}

function unboundedAt(source, index) {
  return source[index] === '*' || source[index] === '+' ||
    source[index] === '{' && /^\{\d+,\}/.test(source.slice(index));
}

const wordRanges = [[48, 57], [65, 90], [95, 95], [97, 122]];
const spaceRanges = [[9, 13], [32, 32], [160, 160], [5760, 5760], [8192, 8202],
  [8232, 8233], [8239, 8239], [8287, 8287], [12288, 12288], [65279, 65279]];
function complementRanges(ranges) {
  const complement = [];
  let next = 0;
  for (const [start, end] of [...ranges].sort((left, right) => left[0] - right[0])) {
    if (end < next) continue;
    if (next < start) complement.push([next, start - 1]);
    next = end + 1;
  }
  if (next <= 0x10ffff) complement.push([next, 0x10ffff]);
  return complement;
}

function shorthandRanges(escaped, ignoreCase, unicode) {
  if (escaped === 'd') return [[48, 57]];
  if (escaped === 'D') return [[0, 47], [58, 0x10ffff]];
  if (escaped === 'w' || escaped === 'W') {
    // With both Unicode and ignoreCase, these two code points fold to ASCII word characters.
    const word = ignoreCase && unicode ? [...wordRanges, [383, 383], [8490, 8490]] : wordRanges;
    return escaped === 'w' ? word : complementRanges(word);
  }
  if (escaped === 's' || escaped === 'S') {
    return escaped === 's' ? spaceRanges : complementRanges(spaceRanges);
  }
  return null;
}

function caseFoldedAsciiClassRanges(choices, unicode) {
  const ranges = [];
  for (const choice of choices) {
    if (choice.ranges) { ranges.push(...choice.ranges); continue; }
    const [start, end] = typeof choice === 'string'
      ? [choice.codePointAt(0), choice.codePointAt(0)] : choice;
    if (end > 127) return null;
    for (let codePoint = start; codePoint <= end; codePoint++) {
      const character = String.fromCharCode(codePoint);
      const lower = character.toLowerCase().codePointAt(0);
      const upper = character.toUpperCase().codePointAt(0);
      ranges.push([codePoint, codePoint], [lower, lower], [upper, upper]);
      if (unicode && lower === 107) ranges.push([8490, 8490]);
      if (unicode && lower === 115) ranges.push([383, 383]);
    }
  }
  return ranges;
}

function literalAlternatives(source, ignoreCase, unicode, dotAll) {
  const alternatives = [[]];
  const append = (choices, fold = true) => alternatives.at(-1).push(choices.flatMap(choice => {
    if (choice.ranges) return choice.ranges;
    const [start, end] = typeof choice === 'string'
      ? [choice.codePointAt(0), choice.codePointAt(0)] : choice;
    if (!ignoreCase || !fold) return [[start, end]];
    const foldedStart = String.fromCodePoint(start).toLowerCase().codePointAt(0);
    const foldedEnd = String.fromCodePoint(end).toLowerCase().codePointAt(0);
    // Legacy ignoreCase does not fold a non-ASCII singleton into an ASCII word character.
    if (!unicode && start === end && start >= 128 && foldedStart < 128) return [[start, end]];
    return foldedStart <= foldedEnd ? [[start, end], [foldedStart, foldedEnd]] : [[start, end]];
  }));
  let depth = 0;
  for (let index = 0; index < source.length; index++) {
    const character = source[index];
    if (character === '\\') {
      const escaped = source[++index];
      if (escaped === undefined || /[bBpPkK1-9]/.test(escaped)) return null;
      const rest = source.slice(index + 1);
      const hex = escaped === 'x' ? /^[0-9a-f]{2}/i.exec(rest)?.[0]
        : escaped === 'u' ? /^[0-9a-f]{4}/i.exec(rest)?.[0] : null;
      const codePoint = escaped === 'u' && unicode && !hex
        ? /^\{([0-9a-f]{1,6})\}/i.exec(rest) : null;
      const shorthand = shorthandRanges(escaped, ignoreCase, unicode);
      if (shorthand) {
        append(shorthand, false);
      } else if (hex) {
        append([String.fromCharCode(parseInt(hex, 16))]);
        index += hex.length;
      } else if (codePoint) {
        append([String.fromCodePoint(parseInt(codePoint[1], 16))]);
        index += codePoint[0].length;
      } else if (escaped === 'c') {
        const letter = source[index + 1];
        if (!letter || !/[a-z]/i.test(letter)) return null;
        append([String.fromCharCode(letter.toUpperCase().charCodeAt(0) % 32)]);
        index++;
      } else if (escaped === '0') {
        if (/^[0-9]/.test(rest)) return null;
        append(['\0']);
      } else {
        append([{n:'\n',r:'\r',t:'\t',v:'\v',f:'\f'}[escaped] ?? escaped]);
      }
    } else if (character === '.') {
      // Dot excludes the four ECMAScript line terminators unless the s flag is set.
      append(dotAll ? [[0, 0x10ffff]] : [[0, 9], [11, 12], [14, 0x2027], [0x202a, 0x10ffff]], false);
    } else if (character === '[') {
      let closing = index + 1;
      for (; closing < source.length; closing++) {
        if (source[closing] === '\\') closing++;
        else if (source[closing] === ']') break;
      }
      const body = source.slice(index + 1, closing);
      const negated = body.startsWith('^');
      if (closing >= source.length || !body) return null;
      const characters = [...(negated ? body.slice(1) : body)];
      if (!characters.length) return null;
      const choices = [];
      for (let position = 0; position < characters.length; position++) {
        if (characters[position] === '\\') {
          const escaped = characters[position + 1];
          const rest = characters.slice(position + 2, position + 10).join('');
          const shorthand = shorthandRanges(escaped, ignoreCase, unicode);
          const hex = escaped === 'x' ? /^[0-9a-f]{2}/i.exec(rest)?.[0]
            : escaped === 'u' ? /^[0-9a-f]{4}/i.exec(rest)?.[0] : null;
          const codePoint = escaped === 'u' && unicode && !hex
            ? /^\{([0-9a-f]{1,6})\}/i.exec(rest) : null;
          let consumed = 1;
          let choice;
          if (shorthand) choice = { ranges: shorthand };
          else if (hex) { choice = String.fromCharCode(parseInt(hex, 16)); consumed += hex.length; }
          else if (codePoint) { choice = String.fromCodePoint(parseInt(codePoint[1], 16)); consumed += codePoint[0].length; }
          else if (escaped === 'c' && /^[a-z]/i.test(rest)) {
            choice = String.fromCharCode(rest[0].toUpperCase().charCodeAt(0) % 32);
            consumed++;
          } else if (escaped === '0' && !/^[0-9]/.test(rest)) choice = '\0';
          else choice = { b: '\b', n: '\n', r: '\r', t: '\t', v: '\v', f: '\f' }[escaped];
          if (!choice && '\\^$.*+?()[]{}|/-'.includes(escaped)) choice = escaped;
          if (!choice || characters[position - 1] === '-' || characters[position + consumed + 1] === '-') return null;
          choices.push(choice);
          position += consumed;
        } else if (characters[position] === '[') return null;
        else if (characters[position + 1] === '-' && position + 2 < characters.length) {
          if (characters[position + 2] === '\\') return null;
          const start = characters[position].codePointAt(0);
          const end = characters[position + 2].codePointAt(0);
          if (start > end) return null;
          choices.push([start, end]);
          position += 2;
        } else choices.push(characters[position]);
      }
      if (negated && ignoreCase) {
        const excluded = caseFoldedAsciiClassRanges(choices, unicode);
        if (!excluded) return null;
        append([{ ranges: complementRanges(excluded) }]);
      } else {
        append(choices);
      }
      if (negated && !ignoreCase) {
        const alternative = alternatives.at(-1);
        alternative[alternative.length - 1] = complementRanges(alternative.at(-1));
      }
      index = closing;
    } else if (character === '(') {
      depth++;
      return null;
    } else if (character === ')') {
      depth--;
      return null;
    } else if (character === '|' && depth === 0) {
      alternatives.push([]);
    } else if (character === '{') {
      const identity = /^\{1(?:,1)?\}/.exec(source.slice(index));
      if (!identity) return null;
      index += identity[0].length - 1;
    } else if ('.^$*+?{}'.includes(character)) {
      return null;
    } else {
      append([character]);
    }
  }
  return alternatives.length > 1 ? alternatives : null;
}

function overlappingPrefix(left, right) {
  const length = Math.min(left.length, right.length);
  for (let index = 0; index < length; index++) {
    if (!left[index].some(([start, end]) => right[index].some(([otherStart, otherEnd]) =>
      start <= otherEnd && otherStart <= end))) return false;
  }
  return true;
}

function overlappingSimpleAtoms(left, right, ignoreCase, unicode, dotAll) {
  if (!left || !right) return false;
  const alternatives = literalAlternatives(`${left}|${right}`, ignoreCase, unicode, dotAll);
  return alternatives?.length === 2 && alternatives.every(value => value.length === 1) &&
    overlappingPrefix(alternatives[0], alternatives[1]);
}

// JavaScript does not expose a regexp execution budget. Reject known
// backtracking shapes before they can block Gecko's display or worldbook scan:
// nested repetition, prefix-overlapping repeated alternatives, and adjacent
// unbounded repeats of the same simple atom. Rust's prompt path has an interrupt
// handler, but the Web path cannot recover once synchronous RegExp starts.
export function assertWebRegexSafe(regex, ruleId) {
  const source = regex.source;
  const stack = [{ start: 0, contentStart: 0, repeated: false }];
  let lastAtom = null;
  let previousAtom = null;
  for (let index = 0; index < source.length; index++) {
    const character = source[index];
    if (character === '\\') {
      const start = index;
      const escaped = source[++index];
      const rest = source.slice(index + 1);
      const hex = escaped === 'x' ? /^[0-9a-f]{2}/i.exec(rest)?.[0]
        : escaped === 'u' ? /^[0-9a-f]{4}/i.exec(rest)?.[0] : null;
      const codePoint = escaped === 'u' && (regex.unicode || regex.unicodeSets) && !hex
        ? /^\{[0-9a-f]{1,6}\}/i.exec(rest)?.[0] : null;
      const controlLetter = escaped === 'c' ? /^[a-z]/i.exec(rest)?.[0] : null;
      index += (hex ?? codePoint ?? controlLetter ?? '').length;
      previousAtom = lastAtom;
      const atom = source.slice(start, index + 1);
      lastAtom = { repeated: false, atom: regex.ignoreCase ? atom.toLowerCase() : atom, raw: atom };
      continue;
    }
    if (character === '[') {
      const start = index;
      while (++index < source.length) {
        if (source[index] === '\\') index++;
        else if (source[index] === ']') break;
      }
      previousAtom = lastAtom;
      const atom = source.slice(start, index + 1);
      lastAtom = { repeated: false, atom: regex.ignoreCase ? atom.toLowerCase() : atom, raw: atom };
      continue;
    }
    if (character === '(') {
      const opening = index;
      let contentStart = index + 1;
      if (source[contentStart] === '?') {
        contentStart += source.startsWith('?<=', contentStart) || source.startsWith('?<!', contentStart) ? 3 : 2;
        index = contentStart - 1;
      }
      stack.push({ start: opening, contentStart, repeated: false, parentAtom: lastAtom,
        simpleGroup: !source.startsWith('?', opening + 1) || source.startsWith('?:', opening + 1) });
      previousAtom = null;
      lastAtom = null;
      continue;
    }
    if (character === ')' && stack.length > 1) {
      const group = stack.pop();
      const child = lastAtom;
      group.end = index;
      group.raw = source.slice(group.start, index + 1);
      stack.at(-1).repeated ||= group.repeated;
      const content = source.slice(group.contentStart, index);
      if (group.simpleGroup && content && [...content].every(atom => !'\\/.^$*+?{}()[]|'.includes(atom))) {
        group.atom = regex.ignoreCase ? content.toLowerCase() : content;
      } else if (group.simpleGroup && child?.atom && !child.repeated && content === child.raw) {
        group.atom = child.atom;
      }
      previousAtom = group.parentAtom;
      lastAtom = group;
      continue;
    }
    if ('*+?{'.includes(character)) {
      const repeats = repeatedAt(source, index);
      const unbounded = unboundedAt(source, index);
      const identity = character === '{' && /^\{1(?:,1)?\}/.test(source.slice(index));
      if (unbounded && lastAtom?.atom && previousAtom?.unbounded &&
          (lastAtom.atom === previousAtom.atom || overlappingSimpleAtoms(lastAtom.atom, previousAtom.atom,
            regex.ignoreCase, regex.unicode || regex.unicodeSets, regex.dotAll))) throw new Error(`tavern_unsafe_regex: ${ruleId}`);
      if (repeats && lastAtom?.end !== undefined) {
        const alternatives = literalAlternatives(source.slice(lastAtom.contentStart, lastAtom.end),
          regex.ignoreCase, regex.unicode || regex.unicodeSets, regex.dotAll);
        const ambiguous = alternatives?.some((value, left) => alternatives.some((other, right) =>
          left !== right && overlappingPrefix(value, other)));
        if (lastAtom.repeated || ambiguous) throw new Error(`tavern_unsafe_regex: ${ruleId}`);
      }
      if (lastAtom) { lastAtom.repeated ||= !identity; lastAtom.unbounded = unbounded; }
      stack.at(-1).repeated ||= !identity;
      let quantified = character !== '{';
      if (character === '{') {
        const quantifier = /^\{\d+(?:,\d*)?\}/.exec(source.slice(index));
        if (quantifier) { index += quantifier[0].length - 1; quantified = true; }
      }
      // The trailing `?` only changes greediness; it must not clear the
      // preceding atom's repetition state before the next adjacent atom.
      if (quantified && source[index + 1] === '?') index++;
      continue;
    }
    if (character === '|') { previousAtom = null; lastAtom = null; }
    else {
      const atom = String.fromCodePoint(source.codePointAt(index));
      index += atom.length - 1;
      previousAtom = lastAtom;
      lastAtom = { repeated: false, atom: atom === '.' || !'\\/.^$*+?{}()[]|'.includes(atom)
        ? (regex.ignoreCase ? atom.toLowerCase() : atom) : null, raw: atom };
    }
  }
}

export function assertWebRegexSourceSafe(source, ruleId) {
  let regex;
  try { regex = regexFromString(source); }
  catch { return; }
  assertWebRegexSafe(regex, ruleId);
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
      case 1: find = substitute(find, overrides); break;
      case 2: find = substitute(find, overrides, sanitizeRegexMacro); break;
      default: throw new Error('tavern_unsupported: regex substitution mode');
    }
    let regex;
    try { regex = regexFromString(find); }
    catch { throw new Error(`tavern_invalid_regex: ${rule.id}`); }
    assertWebRegexSafe(regex, rule.id);
    text = text.replace(regex, (...args) => {
      const replacement = rule.replaceString.replace(/{{match}}/gi, '$0');
      const captured = replacement.replaceAll(/\$(\d+)|\$<([^>]+)>/g, (_match, num, groupName) => {
        const groups = args.at(-1);
        let match = num ? args[Number(num)] : groups && typeof groups === 'object' && groups[groupName];
        if (!match) return '';
        for (const trim of rule.trimStrings) match = match.replaceAll(substitute(trim, overrides), '');
        return match;
      });
      return substitute(captured, overrides);
    });
    if (text.length > 10 * 1024 * 1024) throw new Error('tavern_regex_expansion_limit');
  }
  return text;
}
