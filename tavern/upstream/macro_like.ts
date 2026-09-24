// Adapted 2026-09-08: Kevera canonical projection and real iframe lifecycle.
import { get_variables_without_clone, getMacroMessages, _ } from '../regex_host';
import { omitDeepBy } from 'lodash-omitdeep';
import YAML from 'yaml';

export interface MacroLike {
  regex: RegExp;
  replace: (context: MacroLikeContext, substring: string, ...args: any[]) => string;
}

export interface MacroLikeContext {
  message_id?: number;
  role?: 'user' | 'assistant' | 'system';
}

function getVariableOption(context: MacroLikeContext, type: 'message' | 'chat' | 'character' | 'preset' | 'global') {
  return type !== 'message'
    ? { type }
    : {
        type,
        message_id:
          context.message_id ?? getMacroMessages().findLastIndex(message => _.isObject(message.variables?.[message.swipe_id ?? 0])),
      };
}
function getWithout$(variables: Record<string, any>, path: string) {
  return omitDeepBy(_.get(variables, _.unescape(path), null), (_, key) => key.startsWith('$'));
}

const format_variable_regex = /^(.*)\{\{format_(message|chat|character|preset|global)_variable::(.*?)\}\}/im;
function applyFormatVariable(
  context: MacroLikeContext,
  _substring: string,
  prefix: string,
  type: 'message' | 'chat' | 'character' | 'preset' | 'global',
  path: string,
) {
  const match = prefix.match(format_variable_regex);
  if (match) {
    prefix =
      applyFormatVariable(
        context,
        '',
        match[1],
        match[2] as 'message' | 'chat' | 'character' | 'preset' | 'global',
        match[3],
      ) + prefix.slice(match[0].length);
  }

  const variables = get_variables_without_clone(getVariableOption(context, type));
  const value = getWithout$(variables, path);
  return (
    prefix +
    (typeof value === 'string' ? value : YAML.stringify(value, { blockQuote: 'literal' }).trimEnd()).replaceAll(
      '\n',
      '\n' + ' '.repeat(prefix.length),
    )
  );
}

export const macros: MacroLike[] = [
  {
    regex: /\{\{get_(message|chat|character|preset|global)_variable::(.*?)\}\}/gi,
    replace: (
      context: MacroLikeContext,
      _substring: string,
      type: 'message' | 'chat' | 'character' | 'preset' | 'global',
      path: string,
    ) => {
      const variables = get_variables_without_clone(getVariableOption(context, type));
      const value = getWithout$(variables, path);
      return typeof value === 'string' ? value : JSON.stringify(value);
    },
  },
  {
    regex: /^(.*)\{\{format_(message|chat|character|preset|global)_variable::(.*?)\}\}/gim,
    replace: applyFormatVariable,
  },
];
const waitingMacros = new Map<string, MacroLike[]>();
const frameMacros = new WeakMap<Window, Map<string, Array<() => void>>>();

function removeMacro(macro: MacroLike) {
  const index = macros.indexOf(macro);
  const waiting = waitingMacros.get(macro.regex.source);
  if (index !== -1) {
    const next = waiting?.shift();
    if (next) macros.splice(index, 1, next);
    else macros.splice(index, 1);
  } else if (waiting) {
    const pendingIndex = waiting.indexOf(macro);
    if (pendingIndex !== -1) waiting.splice(pendingIndex, 1);
  }
  if (waiting?.length === 0) waitingMacros.delete(macro.regex.source);
}

// Adapted from panel/render/macro_like.ts: actual GENERATE_AFTER_DATA listener.
export function demacroOnPrompt(event_data: { prompt: any[] }, dry_run: boolean) {
  if (dry_run) return;
  for (const message of event_data.prompt) {
    if (!message.content) continue;
    for (const macro of [...macros]) {
      const replace = (text: string) => {
        macro.regex.lastIndex = 0;
        return text.replace(macro.regex, (substring: string, ...args: any[]) =>
          macro.replace({ role: message.role }, substring, ...args));
      };
      if (typeof message.content === 'string') message.content = replace(message.content);
      else if (Array.isArray(message.content)) {
        message.content.filter(item => item.type === 'text').forEach(item => { item.text = replace(item.text); });
      }
    }
  }
}

export function registerMacroLike(
  regex: RegExp,
  replace: (context: MacroLikeContext, substring: string, ...args: any[]) => string,
): { unregister: () => void } {
  const registered = { regex, replace };
  if (macros.some(macro => macro.regex.source === regex.source)) {
    const waiting = waitingMacros.get(regex.source) ?? [];
    waiting.push(registered);
    waitingMacros.set(regex.source, waiting);
  } else macros.push(registered);
  return { unregister: () => removeMacro(registered) };
}
export function _registerMacroLike(
  this: Window,
  regex: RegExp,
  replace: (context: MacroLikeContext, substring: string, ...args: any[]) => string,
): { unregister: () => void } {
  const registration = registerMacroLike(regex, replace);
  let owned = frameMacros.get(this);
  if (!owned) {
    owned = new Map();
    frameMacros.set(this, owned);
  }
  const registrations = owned.get(regex.source) ?? [];
  const unregister = () => {
    const index = registrations.indexOf(unregister);
    if (index === -1) return;
    registrations.splice(index, 1);
    if (!registrations.length) owned!.delete(regex.source);
    registration.unregister();
    this.removeEventListener('pagehide', unregister);
  };
  registrations.push(unregister);
  owned.set(regex.source, registrations);
  this.addEventListener('pagehide', unregister);
  return { unregister };
}

export function _unregisterMacroLike(this: Window, regex: RegExp) {
  frameMacros.get(this)?.get(regex.source)?.[0]?.();
}
