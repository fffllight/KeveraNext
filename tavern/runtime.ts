import * as helper from './upstream/event';
import * as script from './upstream/script';
import * as global from './upstream/global';
import { bindScriptIdentity, isBoundScriptCurrent } from './script_host';
import { eventSource, setReservedEvents } from './host';
setReservedEvents([...Object.values(helper.iframe_events), ...Object.values(helper.tavern_events)]);
export { eventSource };
export { isBoundScriptCurrent };
export const iframe_events = helper.iframe_events;
export const tavern_events = helper.tavern_events;
export function bind(frame: Window) {
  const functions: Record<string, Function> = {};
  for (const [name, value] of Object.entries({ ...helper, ...global })) {
    if (name.startsWith('_') && typeof value === 'function') {
      functions[name.slice(1)] = value.bind(frame);
    }
  }
  frame.addEventListener('pagehide', () => helper._eventClearAll.call(frame), { once: true });
  return functions;
}

export { createGenerations, builtin_prompt_default_order } from './generation';
export { createInputPreparation, createHistoryPreparation, createOutputPreparation } from './input.js';
export { replaceVhInContent } from './upstream/iframe';
export { createMacros } from './macros';
export { messageMacroState } from './macro_environment.js';
export { initializeRegexes, bindMacroLike } from './regex_host';
export * as YAML from 'yaml';
export { bindGlobalMessages } from './upstream/global';
export { createMessages } from './messages';
export { initializeScripts } from './script_host';
export { ScriptTree } from './upstream/scripts';
export { createScriptDocument } from './upstream/script_iframe';
export * as z from 'zod';
export function bindScripts(frame: Window, scriptId?: string) {
  if (scriptId) bindScriptIdentity(frame, scriptId);
  return Object.fromEntries(Object.entries(script).filter(([, value]) => typeof value === 'function')
    .map(([name, value]) => {
      const publicName = name.startsWith('_') ? name.slice(1) : name;
      if (scriptId && (publicName === 'replaceScriptTrees' || publicName === 'updateScriptTreesWith')) {
        const validate = () => {
          if (!isBoundScriptCurrent(frame)) throw new Error('tavern_conflict: script is no longer active');
        };
        return [publicName, (...args: any[]) => {
          validate();
          return publicName === 'updateScriptTreesWith'
            ? script.updateScriptTreesWith(args[0], args[1], validate)
            : script.replaceScriptTrees(args[0], args[1]);
        }];
      }
      return [publicName, name.startsWith('_') ? value.bind(frame) : value];
    }));
}

export { initializeWorldbooks, notifyWorldbookEntriesLoaded, notifyWorldInfoActivated, loadedWorldbookLores } from './worldbook_host';

export { createSlash } from './slash';
export { createStHost } from './st_host';
export { createStChat } from './st_chat';
