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

function randomChoice(body, roll) {
  // ST splits the macro body into arguments first and the single argument into
  // comma-separated values, so {{random::a::b}} and {{random::a,b}} are the same.
  const args = body.split('::').map(value => value.trim()).filter(value => value.length > 0);
  const values = args.length > 1 ? args : (args[0] ?? '').split(',').map(value => value.trim());
  if (values.length === 1) {
    const range = /^(-?\d+)-(-?\d+)$/.exec(values[0]);
    if (range) {
      const low = Math.min(Number(range[1]), Number(range[2]));
      const high = Math.max(Number(range[1]), Number(range[2]));
      return String(low + Math.floor(roll() * (high - low + 1)));
    }
  }
  const index = Math.floor(roll() * values.length);
  return values[Math.min(index, values.length - 1)] ?? '';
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
const FORMAT_TOKENS = /(YYYY|YY|MMMM|MMM|MM|M|DD|D|dddd|ddd|HH|H|hh|h|mm|m|ss|s|A|a)/g;

function pad(value, width = 2) { return String(value).padStart(width, '0'); }
function named(list, index) { return list[((index % list.length) + list.length) % list.length]; }

function momentFormat(at, format, useUtc = false) {
  const year = useUtc ? at.getUTCFullYear() : at.getFullYear();
  const month = useUtc ? at.getUTCMonth() : at.getMonth();
  const day = useUtc ? at.getUTCDate() : at.getDate();
  return format.replace(FORMAT_TOKENS, token => {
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
  if (roll) passes.push({ regex: /{{random::([^}]*)}}/gi, replace: (_, body) => randomChoice(body, roll) });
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
        replace: (_, offset) => momentFormat(new Date(clock.getTime() + Number(offset) * 3600000), 'HH:mm', true),
      },
    );
  }
  // Unregistered expressions are literal text in ST (including Vue templates).
  // Known host dependencies and nested macros must not silently pretend to work.
  const unsupported = /^(?:setvar|addvar|incvar|decvar|getvar|setglobalvar|addglobalvar|incglobalvar|decglobalvar|getglobalvar|random|pick|roll|time|date|weekday|isotime|isodate|datetimeformat|idle_duration|time_utc|timediff|outlet|banned|maxprompt(?:tokens)?|maxcontext(?:tokens)?|maxresponse(?:tokens)?|firstincludedmessageid|firstdisplayedmessageid|input|model|mesexamples|charversion|char_version|chardepthprompt|creatornotes|original|lastgenerationtype|if|else|greeting|charfirstmessage|instruct[a-z_]*)(?=[:\s]|$)/i;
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
