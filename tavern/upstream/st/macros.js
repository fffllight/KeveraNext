// Adapted 2026-09-08 from SillyTavern public/scripts/{macros,variables}.js.
// Revision 8172dcd0ee672d3cd9a5e5f7af134f91a45cd2b8, AGPL-3.0; see LICENSE.
// Classic macro pass order is intentional. This is not the experimental engine.

// ST draws {{random}} from Math.random on every call. Kevera evaluates the same
// text more than once while a request is prepared, so the caller supplies a seed
// and every evaluation of that request sees the same draw. Without a seed the
// macro stays unsupported rather than silently diverging between evaluations.
function seededRoll(seed) {
  if (typeof seed !== 'string' || seed.length === 0) return null;
  let state = 2166136261;
  for (const char of seed) {
    state ^= char.codePointAt(0);
    state = Math.imul(state, 16777619);
  }
  return () => {
    state = (state + 0x6d2b79f5) | 0;
    let value = Math.imul(state ^ (state >>> 15), 1 | state);
    value = (value + Math.imul(value ^ (value >>> 7), 61 | value)) ^ value;
    return ((value ^ (value >>> 14)) >>> 0) / 4294967296;
  };
}

// ST splits the body on `::` when present and otherwise on unescaped commas,
// trimming only the comma form. Escaped commas stay part of the value.
function macroValues(body) {
  if (body.includes('::')) return body.split('::');
  const values = [];
  let value = '';
  for (let index = 0; index < body.length; index++) {
    if (body[index] === '\\' && body[index + 1] === ',') {
      value += ',';
      index++;
    } else if (body[index] === ',') {
      values.push(value.trim());
      value = '';
    } else value += body[index];
  }
  values.push(value.trim());
  return values;
}

function randomChoice(body, roll) {
  const values = macroValues(body);
  if (values.length === 0) return '';
  return values[Math.min(Math.floor(roll() * values.length), values.length - 1)] ?? '';
}

// ST seeds {{pick}} from the chat file, the substituted text and the macro's
// position, so the same chat keeps its pick across reloads. The hash here is
// ST's getStringHash; the index derivation is simpler than ST's seedrandom draw,
// so the chosen item is stable but not guaranteed to equal ST's.
function pickIndex(seedString, length) {
  let hash = 0;
  for (let index = 0; index < seedString.length; index++) {
    hash = ((hash << 5) - hash) + seedString.charCodeAt(index);
    hash |= 0;
  }
  return Math.abs(hash) % length;
}

function pickChoice(body, seedString) {
  const values = macroValues(body);
  if (values.length === 0) return '';
  return values[pickIndex(seedString, values.length)] ?? '';
}

// ST formats {{time}}/{{date}}/{{weekday}}/{{isotime}}/{{isodate}} with moment in
// the browser's locale. Core's QuickJS has no Intl and no browser locale, so the
// caller stamps one timestamp per request (`macro_time`, RFC 3339 UTC) and these
// macros read its device-local fields. `datetimeformat` keeps moment's token
// names; `time`/`date`/`weekday` use fixed numeric/English forms where ST would
// print the locale's short time, long date and weekday name.
const MONTH_NAMES = ['January', 'February', 'March', 'April', 'May', 'June',
  'July', 'August', 'September', 'October', 'November', 'December'];
const DAY_NAMES = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'];
const FORMAT_TOKENS = /(\[[^\]]*\]|YYYY|YY|MMMM|MMM|MM|M|DD|D|dddd|ddd|HH|H|hh|h|mm|m|ss|s|A|a)/g;

function pad(value, width = 2) { return String(value).padStart(width, '0'); }
function named(list, index) { return list[((index % list.length) + list.length) % list.length]; }

function momentFormat(at, format, useUtc = false) {
  const year = useUtc ? at.getUTCFullYear() : at.getFullYear();
  const month = useUtc ? at.getUTCMonth() : at.getMonth();
  const day = useUtc ? at.getUTCDate() : at.getDate();
  return format.replace(FORMAT_TOKENS, token => {
    if (token.startsWith('[')) return token.slice(1, -1);
    const hours = useUtc ? at.getUTCHours() : at.getHours();
    switch (token) {
      case 'YYYY': return String(year);
      case 'YY': return pad(year % 100);
      case 'MMMM': return named(MONTH_NAMES, month);
      case 'MMM': return named(MONTH_NAMES, month).slice(0, 3);
      case 'MM': return pad(month + 1);
      case 'M': return String(month + 1);
      case 'DD': return pad(day);
      case 'D': return String(day);
      case 'dddd': return named(DAY_NAMES, useUtc ? at.getUTCDay() : at.getDay());
      case 'ddd': return named(DAY_NAMES, useUtc ? at.getUTCDay() : at.getDay()).slice(0, 3);
      case 'HH': return pad(hours);
      case 'H': return String(hours);
      case 'hh': return pad((hours % 12) || 12);
      case 'h': return String((hours % 12) || 12);
      case 'mm': return pad(useUtc ? at.getUTCMinutes() : at.getMinutes());
      case 'm': return String(useUtc ? at.getUTCMinutes() : at.getMinutes());
      case 'ss': return pad(useUtc ? at.getUTCSeconds() : at.getSeconds());
      case 's': return String(useUtc ? at.getUTCSeconds() : at.getSeconds());
      case 'A': return hours < 12 ? 'AM' : 'PM';
      default: return hours < 12 ? 'am' : 'pm';
    }
  });
}

function macroClock(environment) {
  if (typeof environment.macro_time !== 'string' || environment.macro_time.length === 0) return null;
  const at = new Date(environment.macro_time);
  return Number.isNaN(at.getTime()) ? null : at;
}

export function evaluateClassicMacros(content, environment, variables, postProcess = value => value) {
  if (typeof content !== 'string') throw new TypeError('tavern_macro_text_required');
  const changed = new Set();
  const get = (scope, name) => {
    const value = Object.hasOwn(variables[scope], name) ? variables[scope][name] : undefined;
    return (value?.trim?.() === '' || isNaN(Number(value))) ? (value || '') : Number(value);
  };
  const set = (scope, name, value) => {
    if (!name) throw new Error('tavern_macro_variable_name_required');
    if (typeof value === 'number' && !Number.isFinite(value)) throw new Error('tavern_macro_nonfinite_value');
    // A variable called __proto__ is ordinary data, never an object prototype setter.
    Object.defineProperty(variables[scope], name, { value, writable: true, enumerable: true, configurable: true });
    changed.add(scope);
    return value;
  };
  const add = (scope, name, value) => {
    const current = get(scope, name) || 0;
    try {
      const parsed = JSON.parse(current);
      if (Array.isArray(parsed)) {
        parsed.push(value);
        set(scope, name, JSON.stringify(parsed));
        return parsed;
      }
    } catch { /* ST adds non-array values numerically or by string concatenation. */ }
    const increment = Number(value);
    if (isNaN(increment) || isNaN(Number(current))) return set(scope, name, String(current || '') + value);
    const result = Number(current) + increment;
    return isNaN(result) ? '' : set(scope, name, result);
  };
  const passes = [
    { regex: /<USER>/gi, replace: () => environment.user },
    { regex: /<(?:BOT|CHAR|CHARIFNOTGROUP|GROUP)>/gi, replace: () => environment.char },
  ];
  for (const [scope, suffix] of [['chat', 'var'], ['global', 'globalvar']]) {
    passes.push(
      { regex: new RegExp(`{{set${suffix}::([^:]+)::([^}]*)}}`, 'gi'), replace: (_, name, value) => { set(scope, name.trim(), value); return ''; } },
      { regex: new RegExp(`{{add${suffix}::([^:]+)::([^}]+)}}`, 'gi'), replace: (_, name, value) => { add(scope, name.trim(), value); return ''; } },
      { regex: new RegExp(`{{inc${suffix}::([^}]+)}}`, 'gi'), replace: (_, name) => add(scope, name.trim(), 1) },
      { regex: new RegExp(`{{dec${suffix}::([^}]+)}}`, 'gi'), replace: (_, name) => add(scope, name.trim(), -1) },
      { regex: new RegExp(`{{get${suffix}::([^}]+)}}`, 'gi'), replace: (_, name) => get(scope, name.trim()) },
    );
  }
  passes.push(
    { regex: /{{newline}}/gi, replace: () => '\n' },
    { regex: /(?:\r?\n)*{{trim}}(?:\r?\n)*/gi, replace: () => '' },
    { regex: /{{noop}}/gi, replace: () => '' },
  );
  // JSON object key order is not the macro order (Rust maps are sorted). Card
  // fields must expand before names so {{description}} can contain {{char}}.
  const order = ['charprompt', 'charinstruction', 'charjailbreak', 'description', 'personality',
    'scenario', 'persona', 'mesexamplesraw', 'user', 'char', 'group', 'charifnotgroup',
    'groupnotmuted', 'notchar', 'lastmessage', 'lastmessageid', 'lastusermessage',
    'lastcharmessage', 'lastswipeid', 'currentswipeid', 'allchatrange'];
  for (const name of order.filter(name => Object.hasOwn(environment, name))) {
    if (!/^[a-z][a-z0-9]*$/i.test(name)) throw new Error('tavern_macro_environment_invalid');
    passes.push({ regex: new RegExp(`{{${name}}}`, 'gi'), replace: () => environment[name] ?? '' });
  }
  passes.push(
    { regex: /{{reverse:(.+?)}}/gi, replace: (_, text) => Array.from(text).reverse().join('') },
    { regex: /\{\{\/\/([\s\S]*?)\}\}/gm, replace: () => '' },
  );
  // Registering the pass also makes the supported-dependency check below accept
  // the token, so an unseeded {{random}} keeps failing visibly.
  const roll = seededRoll(environment.macro_seed);
  if (roll) passes.push({ regex: /{{random\s?::?([^}]+)}}/gi, replace: (_, body) => randomChoice(body, roll) });
  // {{pick}} needs no seed: its seed is the chat identity, so every evaluation of
  // the same chat and text repeats the same choice.
  const chat = environment.macro_chat;
  if (typeof chat === 'string' && chat.length > 0) {
    passes.push({
      regex: /{{pick\s?::?([^}]+)}}/gi,
      replace: (_, body, offset) => pickChoice(body, `${chat}\u0000${rawContent}\u0000${offset}`),
    });
  }
  // ST exposes outlet entries as extension prompts and only this macro reads
  // them; an unknown key renders empty, exactly like a missing outlet there.
  if (environment.macro_outlets && typeof environment.macro_outlets === 'object') {
    const outlets = environment.macro_outlets;
    passes.push({ regex: /{{outlet::(.+?)}}/gi, replace: (_, key) => {
      const name = key.trim();
      return Object.hasOwn(outlets, name) ? outlets[name] : '';
    } });
  }
  // Card runtime fields. ST reads these from its character card state; Kevera
  // forwards the same values in the snapshot, and a missing field stays
  // unsupported rather than rendering an empty string.
  const card = environment.macro_card;
  if (card && typeof card === 'object') {
    if (typeof card.depth_prompt === 'string') {
      passes.push({ regex: /{{chardepthprompt}}/gi, replace: () => card.depth_prompt });
    }
    if (typeof card.creator_notes === 'string') {
      passes.push({ regex: /{{creatornotes}}/gi, replace: () => card.creator_notes });
    }
    if (typeof card.version === 'string') {
      passes.push({ regex: /{{charversion}}|{{char_version}}/gi, replace: () => card.version });
    }
    // ST indexes first_mes at 0 and the alternate greetings from 1, so a card
    // without first_mes still resolves {{greeting::N}} from its alternates.
    const alternates = Array.isArray(card.alternate) ? card.alternate : [];
    if (typeof card.greeting === 'string' || alternates.length > 0) {
      passes.push({
        regex: /{{greeting(?:::\d+)?}}|{{charfirstmessage(?:::\d+)?}}/gi,
        replace: match => {
          const index = Number(match.match(/::(\d+)/)?.[1] ?? 0);
          return index === 0 ? (card.greeting ?? '') : (alternates[index - 1] ?? '');
        },
      });
    }
  }
  // ST: getMaxPromptTokens() = maxContext - maxResponse.
  const budget = environment.macro_budget;
  if (budget && Number.isFinite(budget.max_context)) {
    passes.push(
      { regex: /{{maxPrompt(?:Tokens)?}}/gi, replace: () => String(budget.max_prompt) },
      { regex: /{{maxContext(?:Tokens)?}}/gi, replace: () => String(budget.max_context) },
      { regex: /{{maxResponse(?:Tokens)?}}/gi, replace: () => String(budget.max_response) },
    );
  }
  const clock = macroClock(environment);
  if (clock) {
    passes.push(
      { regex: /{{time}}/gi, replace: () => momentFormat(clock, 'HH:mm') },
      { regex: /{{date}}/gi, replace: () => momentFormat(clock, 'YYYY-MM-DD') },
      { regex: /{{weekday}}/gi, replace: () => momentFormat(clock, 'dddd') },
      { regex: /{{isotime}}/gi, replace: () => momentFormat(clock, 'HH:mm') },
      { regex: /{{isodate}}/gi, replace: () => momentFormat(clock, 'YYYY-MM-DD') },
      { regex: /{{datetimeformat +([^}]*)}}/gi, replace: (_, format) => momentFormat(clock, format.trim()) },
      {
        regex: /{{time_UTC([-+]\d+)}}/gi,
        // ST prints the wall clock at that offset, not the device's.
        replace: (_, offset) => {
          const shifted = new Date(clock.getTime() + Number(offset) * 3600000);
          if (Number.isNaN(shifted.getTime())) throw new Error('tavern_invalid_time_offset');
          return momentFormat(shifted, 'HH:mm', true);
        },
      },
    );
  }
  // Unregistered expressions are literal text in ST (including Vue templates).
  // Known host dependencies and nested macros must not silently pretend to work.
  const unsupported = /^(?:setvar|addvar|incvar|decvar|getvar|setglobalvar|addglobalvar|incglobalvar|decglobalvar|getglobalvar|random|pick|roll|time|date|weekday|isotime|isodate|datetimeformat|idle_duration|time_utc(?:[-+]\d+)?|timediff|outlet|banned|maxprompt(?:tokens)?|maxcontext(?:tokens)?|maxresponse(?:tokens)?|firstincludedmessageid|firstdisplayedmessageid|input|model|mesexamples|charversion|char_version|chardepthprompt|creatornotes|original|lastgenerationtype|if|else|greeting|charfirstmessage|instruct[a-z_]*)(?=[:\s]|$)/i;
  const rawContent = content;
  const source = content.replace(/\{\{\/\/([\s\S]*?)\}\}/gm, '');
  for (const match of source.matchAll(/{{([\s\S]*?)}}/g)) {
    if (match[1].includes('{{') || ((unsupported.test(match[1]) || /^[!?~#.$/]/.test(match[1])) && !passes.some(({ regex }) => {
      regex.lastIndex = 0;
      const found = regex.exec(match[0]);
      return found?.[0] === match[0];
    }))) throw new Error('tavern_unsupported: macro syntax or dependency');
  }
  const limit = 10 * 1024 * 1024;
  if (content.length > limit) throw new Error('tavern_macro_expansion_limit');
  for (const { regex, replace } of passes) {
    regex.lastIndex = 0;
    content = content.replace(regex, (...args) => postProcess(replace(...args)));
    if (content.length > limit) throw new Error('tavern_macro_expansion_limit');
  }
  return { text: content, changed: [...changed] };
}
