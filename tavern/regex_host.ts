import { from_tavern_regex, to_tavern_regex } from './upstream/tavern_regex';
import { assertWebRegexSourceSafe, getRegexedString } from './upstream/st/regex.js';
import { macros, _registerMacroLike, _unregisterMacroLike, demacroOnPrompt } from './upstream/macro_like';
import { eventSource } from './host';

export const regex_placement = { USER_INPUT: 1, AI_OUTPUT: 2, SLASH_COMMAND: 3, WORLD_INFO: 5, REASONING: 6 };
export let _: any;
export let $: any;
let queue: any;
let snapshot: any;
export const get_variables_without_clone = (option: any) => queue.api.getVariables(option);
export const getMacroMessages = () => snapshot.messages.map((message: any, index: number) => ({
  swipe_id: 0, variables: queue.hasMessageVariables(index) ? [queue.api.getVariables({ type: 'message', message_id: index })] : undefined,
}));

export function bindMacroLike(frame: Window) {
  return { registerMacroLike: _registerMacroLike.bind(frame), unregisterMacroLike: _unregisterMacroLike.bind(frame) };
}

export function initializeRegexes(bootstrap: any, variables: any, send: Function, substitute: Function, refresh: Function, lodash: any, jquery: any) {
  _ = lodash; $ = jquery; queue = variables; snapshot = bootstrap;
  eventSource.on('generate_after_data', demacroOnPrompt);
  let stores = _.cloneDeep(bootstrap.regexes);
  const scopeOrder = ['global', 'preset', 'character'];
  function store(scope: string) {
    queue.ensureReady();
    if (!scopeOrder.includes(scope) || !stores[scope]) throw new Error(`tavern_unsupported: regex scope ${scope}`);
    return stores[scope];
  }
  function namedScope(option: any) {
    const scope = option.type;
    store(scope);
    if (option.name !== undefined && option.name !== (scope === 'character' ? 'current' : 'in_use')) {
      throw new Error('tavern_unsupported: regex name lookup outside current binding');
    }
    return scope;
  }
  function getTavernRegexes(option: any = {}) {
    queue.ensureReady();
    if (option.type !== undefined) return _.cloneDeep(store(namedScope(option)).rules.map(to_tavern_regex));
    const scope = option.scope ?? 'all'; const enabled = option.enable_state ?? 'all';
    if (!['all', 'global', 'character'].includes(scope) || !['all', 'enabled', 'disabled'].includes(enabled)) {
      throw new Error('tavern_invalid_regex_options');
    }
    return _.cloneDeep(['global', 'character'].filter(key => stores[key] && (scope === 'all' || scope === key))
      .flatMap(key => stores[key].rules.map((rule: any) => ({ ...to_tavern_regex(rule), scope: key })))
      .filter(rule => enabled === 'all' || rule.enabled === (enabled === 'enabled')));
  }
  async function save(changes: any[]) {
    queue.ensureReady();
    const captured = changes.map(change => ({ target: store(change.scope), scope: change.scope, enabled: change.enabled, rules: _.cloneDeep(change.rules) }));
    for (const change of captured) {
      if (typeof change.enabled !== 'boolean' || !Array.isArray(change.rules) || change.rules.length > 2000) {
        throw new Error('tavern_invalid_regex_options');
      }
      const ids = new Set<string>();
      for (const rule of change.rules) {
        if (!rule || typeof rule !== 'object' || Array.isArray(rule) ||
            typeof rule.id !== 'string' || ids.has(rule.id) ||
            !['scriptName', 'findRegex', 'replaceString'].every(key =>
              rule[key] === undefined || typeof rule[key] === 'string') ||
            !['disabled', 'markdownOnly', 'promptOnly', 'runOnEdit'].every(key =>
              rule[key] === undefined || typeof rule[key] === 'boolean') ||
            !['minDepth', 'maxDepth'].every(key =>
              rule[key] === undefined || rule[key] === null || typeof rule[key] === 'number') ||
            (rule.substituteRegex !== undefined &&
              (!Number.isInteger(rule.substituteRegex) || rule.substituteRegex < 0 || rule.substituteRegex > 2)) ||
            (rule.placement !== undefined && (!Array.isArray(rule.placement) ||
              !rule.placement.every((value: any) => Number.isSafeInteger(value) && value >= 0))) ||
            (rule.trimStrings !== undefined && (!Array.isArray(rule.trimStrings) ||
              !rule.trimStrings.every((value: any) => typeof value === 'string')))) {
          throw new Error('tavern_invalid_regex_options');
        }
        ids.add(rule.id);
      }
    }
    const json = JSON.stringify(captured.map(change => ({
      scope: change.scope, owner: change.target.owner, revision: change.target.revision,
      enabled: change.enabled, rules: change.rules,
    })), (_key, value) => {
      if (typeof value === 'number' && !Number.isFinite(value)) throw new Error('tavern_invalid_regex_number');
      return value;
    });
    // Core caps the whole changes JSON at 10 MiB. Reject before publishing
    // optimistic rules; a rejected queued write would stop later writes too.
    if (new TextEncoder().encode(json).length > 10 * 1024 * 1024) throw new Error('tavern_invalid_regex_options');
    for (const change of captured) {
      if (!change.enabled) continue;
      for (const rule of change.rules) {
        if (!rule.disabled && rule.findRegex) assertWebRegexSourceSafe(rule.findRegex, rule.id);
      }
    }
    // Persistence is ordered, but render/listeners run after the queue operation:
    // pagehide and CHAT_CHANGED listeners may enqueue more variable writes.
    for (const change of captured) { change.target.enabled = change.enabled; change.target.rules = _.cloneDeep(change.rules); }
    await queue.enqueue(async () => {
      const saved = await send('replaceRegexes', { epoch: bootstrap.epoch, changes: captured.map(change => ({
        scope: change.scope, owner: change.target.owner, revision: change.target.revision,
        enabled: change.enabled, rules: change.rules,
      })) });
      for (const change of captured) change.target.revision = saved[change.scope].revision;
    });
    await refresh();
  }
  async function replaceTavernRegexes(rules: any[], option: any = {}) {
    queue.ensureReady();
    if (!Array.isArray(rules)) throw new TypeError('tavern_regexes_must_be_array');
    if (option.type === undefined && rules.some(rule => rule?.scope !== undefined &&
        !['global', 'character'].includes(rule.scope))) throw new Error('tavern_invalid_regex_options');
    rules = rules.map(rule => rule.script_name === ''
      ? { ...rule, script_name: `${bootstrap.labels.unnamedRegex}-${rule.id}` } : rule);
    const convert = (items: any[], scope: string, allowMove = false) => {
      const stored = new Map(store(scope).rules.map((rule: any) => [rule.id, rule]));
      const other = allowMove ? new Map((stores[scope === 'global' ? 'character' : 'global']?.rules ?? [])
        .map((rule: any) => [rule.id, rule])) : undefined;
      const knownPlacements = new Set(Object.values(regex_placement));
      return items.map(item => {
        const previous: any = stored.get(item.id) ?? other?.get(item.id);
        const edited = from_tavern_regex(item);
        return {
          ...previous, ...edited,
          substituteRegex: previous?.substituteRegex ?? 0,
          placement: [...edited.placement, ...(previous?.placement ?? [])
            .filter((value: number) => !knownPlacements.has(value))],
        };
      });
    };
    if (option.type !== undefined) {
      const scope = namedScope(option);
      return save([{ scope, enabled: store(scope).enabled, rules: convert(rules, scope) }]);
    }
    const scope = option.scope ?? 'all';
    if (!['all', 'global', 'character'].includes(scope)) throw new Error('tavern_invalid_regex_options');
    const scopes = ['global', 'character'].filter(key => stores[key] && (scope === 'all' || scope === key));
    if (!scopes.length) return;
    return save(scopes.map(key => ({ scope: key, enabled: stores[key].enabled,
      rules: convert(rules.filter(rule => (rule.scope ?? (scope === 'all' ? 'character' : scope)) === key), key, scope === 'all') })));
  }
  function apply(text: string, source: string, destination: string, options: any = {}) {
    queue.ensureReady();
    const placements: Record<string, number> = { user_input: 1, ai_output: 2, slash_command: 3, world_info: 5, reasoning: 6 };
    const placement = Object.hasOwn(placements, source) ? placements[source] : undefined;
    if (!placement || !['display', 'prompt'].includes(destination)) throw new Error('tavern_invalid_regex_options');
    for (const key of Object.keys(options)) if (!['depth', 'character_name'].includes(key)) throw new Error(`tavern_unsupported: regex option ${key}`);
    const rules = scopeOrder.filter(key => stores[key]?.enabled).flatMap(key => stores[key].rules);
    let result = getRegexedString(text, rules, placement, {
      isMarkdown: destination === 'display', isPrompt: destination === 'prompt',
      depth: options.depth, characterOverride: options.character_name,
    }, substitute);
    result = substitute(result, options.character_name === undefined ? {} : { char: options.character_name });
    for (const macro of [...macros]) {
      macro.regex.lastIndex = 0;
      result = result.replace(macro.regex, (substring: string, ...args: any[]) => macro.replace({
        role: source === 'user_input' ? 'user' : source === 'ai_output' ? 'assistant' : 'system',
        message_id: options.depth !== undefined ? bootstrap.messages.length - options.depth - 1 : undefined,
      }, substring, ...args));
    }
    return result;
  }
  return {
    api: {
      getTavernRegexes, replaceTavernRegexes,
      updateTavernRegexesWith: async (updater: Function, option?: any, validate: () => void = () => {}) => {
        const selected = _.cloneDeep(option);
        const original = getTavernRegexes(selected);
        const scopes = selected?.type !== undefined ? [selected.type] :
          ['global', 'character'].filter(scope => selected?.scope === undefined || selected.scope === 'all' || selected.scope === scope);
        const bindings = scopes.map(scope => ({ scope, owner: stores[scope]?.owner,
          revision: stores[scope]?.revision, enabled: stores[scope]?.enabled }));
        const result = await updater(_.cloneDeep(original));
        validate();
        if (bindings.some(binding => stores[binding.scope]?.owner !== binding.owner ||
          stores[binding.scope]?.revision !== binding.revision || stores[binding.scope]?.enabled !== binding.enabled) ||
          !_.isEqual(getTavernRegexes(selected), original)) throw new Error('tavern_conflict: regex state changed during update');
        await replaceTavernRegexes(result, selected);
        return getTavernRegexes(selected);
      },
      isCharacterTavernRegexesEnabled: () => { queue.ensureReady(); return stores.character?.enabled ?? false; },
      formatAsTavernRegexedString: (text: string, source: string, destination: string, options?: any) => {
        if (!['display', 'prompt'].includes(destination)) throw new Error('tavern_invalid_regex_options');
        return apply(text, source, destination, options);
      },
    },
    stores: () => { queue.ensureReady(); return _.cloneDeep(stores); },
    setEnabled: async (scope: string, enabled: boolean, owner: string, revision?: string) => {
      const selected = store(scope);
      if (selected.owner !== owner || (revision !== undefined && selected.revision !== revision)) {
        throw new Error('tavern_conflict: regex binding changed');
      }
      await save([{ scope, enabled, rules: selected.rules }]);
      return selected.revision;
    },
    setRuleEnabled: async (scope: string, id: string, enabled: boolean, owner: string, revision?: string) => {
      const selected = store(scope);
      if (selected.owner !== owner || (revision !== undefined && selected.revision !== revision)) {
        throw new Error('tavern_conflict: regex binding changed');
      }
      const rules = _.cloneDeep(selected.rules);
      const target = rules.find((rule: any) => rule.id === id);
      if (!target) throw new Error('tavern_conflict: regex rule removed');
      target.disabled = !enabled;
      await save([{ scope, enabled: selected.enabled, rules }]);
      return selected.revision;
    },
    replaceSnapshots: (incoming: any) => { queue.ensureReady(); stores = _.cloneDeep(incoming); },
    render: (text: string, source: string, depth: number) => apply(text, source, 'display', { depth }),
  };
}
