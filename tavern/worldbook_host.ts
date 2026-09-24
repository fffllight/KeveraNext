import { toWorldbookEntry, fromWorldbookEntry, handleWorldbookEntriesCollision } from './upstream/worldbook';
import { toLorebookEntry } from './upstream/lorebook_entry';
import { worldbookEntryKey } from './upstream/st/worldbook.js';
import { eventSource } from './host';
export let _: any;

// ST getSortedEntries hands the loaded lore groups to WORLDINFO_ENTRIES_LOADED
// listeners before activation; the helper MVU removes entries it must not send.
// The groups are derived from the real Core bindings with ST's cross-scope
// deduplication (chat excluded when globally selected, character excluded when
// global or chat). Persona lore has no Kevera binding, so its group stays empty.
export function loadedWorldbookLores(store: any) {
  const bindings = store?.bindings ?? {};
  const names = (value: any) => (Array.isArray(value) ? value.filter((name: any) => typeof name === 'string') : []);
  const global = new Set<string>(names(bindings.global?.data?.names));
  const chat: string | null = typeof bindings.chat?.data?.name === 'string' ? bindings.chat.data.name : null;
  const chatWorld = chat && !global.has(chat) ? chat : null;
  const selected = new Set<string>([...global, ...(chatWorld ? [chatWorld] : [])]);
  const character = [bindings.character?.data?.primary ?? null, ...names(bindings.character?.data?.additional)]
    .filter((name: any): name is string => typeof name === 'string' && name !== '' && !selected.has(name));
  const lores: any = { globalLore: [], characterLore: [], chatLore: [], personaLore: [] };
  for (const entry of store?.entries ?? []) {
    if (chatWorld === entry.world) lores.chatLore.push(entry);
    else if (character.includes(entry.world)) lores.characterLore.push(entry);
    else if (global.has(entry.world)) lores.globalLore.push(entry);
  }
  return lores;
}

/// Publishes what the scan actually activated, exactly as ST does from prompt
/// assembly: only when at least one entry survived activation. The payload is
/// the real activated entries, not a reconstruction, so a listener that records
/// activations sees the same objects the scan used.
export async function notifyWorldInfoActivated(entries: any[]) {
  if (!Array.isArray(entries) || entries.length === 0) return;
  await eventSource.emit('world_info_activated', entries);
}

/// Emits the real loaded entries and reports the ones the listeners removed, so
/// Core can apply the same decision to its own scan. Only entries that were
/// actually projected can be removed; anything outside the bound groups is not
/// part of the event.
export async function notifyWorldbookEntriesLoaded(store: any) {
  const lores = loadedWorldbookLores(store);
  const originalEntries = JSON.stringify(store?.entries ?? []);
  const original = Object.fromEntries(Object.entries(lores).map(([name, group]: any) =>
    [name, [...group]]));
  const shown = new Set<string>();
  for (const group of Object.values(original) as any[][]) {
    for (const entry of group) shown.add(worldbookEntryKey(entry.world, entry.uid));
  }
  await eventSource.emit('worldinfo_entries_loaded', lores);
  if (JSON.stringify(store?.entries ?? []) !== originalEntries) throw new Error('tavern_unsupported: worldbook entry mutation');
  const kept = new Set<string>();
  for (const [name, before] of Object.entries(original) as [string, any[]][]) {
    const after = lores[name];
    if (!Array.isArray(after)) throw new Error('tavern_unsupported: worldbook entry mutation');
    let index = 0;
    for (const entry of after) {
      while (index < before.length && before[index] !== entry) index++;
      if (index === before.length) throw new Error('tavern_unsupported: worldbook entry mutation');
      index++;
      kept.add(worldbookEntryKey(entry.world, entry.uid));
    }
  }
  return (store?.entries ?? [])
    .filter((entry: any) => {
      const key = worldbookEntryKey(entry.world, entry.uid);
      return shown.has(key) && !kept.has(key);
    })
    .map((entry: any) => ({ world: entry.world, uid: entry.uid }));
}

export function initializeWorldbooks(bootstrap: any, queue: any, send: Function, refresh: Function, lodash: any) {
  _ = lodash;
  let metadata = _.cloneDeep(bootstrap.worldbooks);
  let pendingSettings = 0, pendingGlobals = 0;
  const pendingUpdates = new Map<string, Promise<void>>();
  const snapshotBindingVersions: Record<string, number> = {};
  function trackBindingChanges(incoming: any, localScope?: string) {
    const scopes = new Set([...Object.keys(metadata.bindings ?? {}), ...Object.keys(incoming.bindings ?? {})]);
    for (const scope of scopes) {
      if (scope === localScope) continue;
      const previous = metadata.bindings?.[scope], next = incoming.bindings?.[scope];
      if (previous?.owner !== next?.owner || previous?.revision !== next?.revision) {
        snapshotBindingVersions[scope] = (snapshotBindingVersions[scope] ?? 0) + 1;
      }
    }
  }
  function acceptMetadata(incoming: any, settingsAck = false, globalAck = false) {
    if (pendingSettings) incoming.settings = {
      ...incoming.settings, data:metadata.settings.data,
      revision:settingsAck ? incoming.settings.revision : metadata.settings.revision,
    };
    if (pendingGlobals) incoming.bindings.global = {
      ...incoming.bindings.global, data:metadata.bindings.global.data,
      revision:globalAck ? incoming.bindings.global.revision : metadata.bindings.global.revision,
    };
    metadata = incoming;
  }
  function current(name: string) { if (name !== 'current') throw new Error('tavern_unsupported: worldbook noncurrent binding'); }
  function binding(scope: string) {
    queue.ensureReady();
    if (!metadata.bindings[scope]) throw new Error('tavern_unsupported: worldbook binding unavailable');
    return metadata.bindings[scope];
  }
  async function command(value: any) {
    const response = await send('worldbook', {epoch:bootstrap.epoch, command:value});
    // A read can observe an external rebind while another local rebind waits
    // behind it. Do not let that queued write borrow the foreign revision.
    const localScope = value.type === 'bind' ? value.scope :
      value.type === 'settings' && value.global_revision != null ? 'global' : undefined;
    trackBindingChanges(response.metadata, localScope);
    acceptMetadata(response.metadata, false, value.type === 'bind' && value.scope === 'global');
    return response.result;
  }
  async function ordered(operation: Function) {
    queue.ensureReady();
    let result: any, rejected: any;
    // There is no optimistic worldbook value to invalidate on a rejected write.
    await queue.enqueue(async () => { try { result = await operation(); } catch (error) { rejected = error; } });
    if (rejected) throw rejected;
    return result;
  }
  function options(value: any = {}) {
    if (Object.keys(value).some(key => key !== 'render') || !['debounced', 'immediate'].includes(value.render ?? 'debounced')) {
      throw new Error('tavern_invalid_worldbook_options');
    }
    return value.render ?? 'debounced';
  }
  const read = (name: string) => ordered(() => command({type:'get', name}));
  const entries = (book: any) => _.cloneDeep(_.sortBy(Object.values(book.data.entries), 'displayIndex').map(toWorldbookEntry));
  function convert(values: any[], previousEntries: Record<string, any> = {}) {
    if (!Array.isArray(values)) throw new TypeError('tavern_worldbook_must_be_array');
    const result = Object.fromEntries(handleWorldbookEntriesCollision(values).map((value: any, index: number) => {
      const entry = fromWorldbookEntry(value, index);
      const previous = Object.hasOwn(previousEntries, entry.uid) ? previousEntries[entry.uid] : undefined;
      if (!previous) return [entry.uid, entry];
      const merged = { ...previous, ...entry };
      const before = toWorldbookEntry(previous);
      // Conversion can collapse distinct stored values into one public value.
      // Editing another field must leave those stored values intact.
      for (const [publicPath, rawFields] of [
        ['strategy.type', ['constant', 'selective', 'vectorized']],
        ['strategy.keys', ['key']],
        ['strategy.keys_secondary', ['selectiveLogic', 'keysecondary']],
        ['strategy.scan_depth', ['scanDepth']],
        ['position.type', ['position']],
        ['position.role', ['role']],
        ['position.depth', ['depth']],
        ['position.order', ['order']],
        ['probability', ['useProbability', 'probability']],
        ['recursion.delay_until', ['delayUntilRecursion']],
        ['effect.sticky', ['sticky']],
        ['effect.cooldown', ['cooldown']],
        ['effect.delay', ['delay']],
      ] as [string, string[]][]) {
        if (!_.isEqual(_.get(value, publicPath), _.get(before, publicPath))) continue;
        for (const field of rawFields) if (Object.hasOwn(previous, field)) merged[field] = previous[field];
      }
      return [entry.uid, merged];
    }));
    JSON.stringify(result, (_key, value) => {
      if (typeof value === 'number' && !Number.isFinite(value)) throw new Error('tavern_invalid_worldbook_number');
      return value;
    });
    return result;
  }
  async function persist(name: string, values: any[], previous: any, validate: () => void = () => {}) {
    const data = {...previous?.data, entries:convert(values, previous?.data?.entries)};
    return ordered(() => { validate(); return command({type:'save', name, expected:previous?.revision ?? null, data}); });
  }
  async function publish(name: string, result: any, render: string) {
    await eventSource.emit('worldinfo_updated', name, _.cloneDeep(result.book.data));
    refresh(name, render);
  }
  async function save(name: string, values: any[], previous: any, render: string, validate: () => void = () => {}) {
    const result = await persist(name, values, previous, validate);
    await publish(name, result, render);
    return result;
  }
  async function replace(name: string, values: any[], option?: any, validate: () => void = () => {}) {
    const render = options(option), captured = _.cloneDeep(values);
    const previous = await read(name);
    validate();
    await save(name, captured, previous, render, validate);
  }
  async function createOrReplace(name: string, values: any[] = [], option?: any, validate: () => void = () => {}) {
    const render = options(option), captured = _.cloneDeep(values);
    const result = await ordered(async () => {
      const previous = metadata.names.includes(name) ? await command({type:'get', name}) : null;
      validate();
      return command({type:'save', name, expected:previous?.revision ?? null,
        data:{...previous?.data,entries:convert(captured, previous?.data?.entries)}});
    });
    await eventSource.emit('worldinfo_updated', name, _.cloneDeep(result.book.data));
    refresh(name, render);
    return result.created;
  }
  async function update(name: string, updater: Function, option?: any, validate: () => void = () => {}) {
    const render = options(option);
    const preceding = pendingUpdates.get(name);
    let release!: () => void;
    const completed = new Promise<void>(resolve => { release = resolve; });
    pendingUpdates.set(name, completed);
    let unlocked = false;
    const unlock = () => {
      if (unlocked) return;
      unlocked = true;
      if (pendingUpdates.get(name) === completed) pendingUpdates.delete(name);
      release();
    };
    let saved: any;
    try {
      if (preceding) await preceding;
      const previous = await read(name);
      validate();
      const pendingValues = updater(entries(previous));
      // An async updater may call this API again; let it finish without holding
      // the per-book turn. The Core revision still rejects a stale outer save.
      if (pendingValues && typeof pendingValues.then === 'function') unlock();
      const values = await pendingValues;
      validate();
      saved = await persist(name, values, previous, validate);
    } finally {
      unlock();
    }
    await publish(name, saved, render);
    return entries(saved.book);
  }
  async function rebind(scope: string, data: any) {
    const captured = _.cloneDeep(data);
    const owner = binding(scope).owner;
    const snapshotVersion = snapshotBindingVersions[scope] ?? 0;
    await ordered(() => {
      const selected = binding(scope);
      if (selected.owner !== owner || (snapshotBindingVersions[scope] ?? 0) !== snapshotVersion) {
        throw new Error('tavern_conflict: worldbook binding changed');
      }
      return command({type:'bind',scope,revision:selected.revision,data:captured});
    });
    refresh(null, 'immediate');
  }
  function getLorebookSettings() {
    queue.ensureReady();
    return _.cloneDeep({...metadata.settings.data, selected_global_lorebooks:binding('global').data.names});
  }
  function setLorebookSettings(patch: any) {
    queue.ensureReady();
    if (!_.isPlainObject(patch)) throw new TypeError('tavern_invalid_worldbook_settings');
    const original = getLorebookSettings();
    for (const key of Object.keys(patch)) if (!Object.hasOwn(original, key)) throw new Error(`tavern_unsupported: worldbook setting ${key}`);
    const {selected_global_lorebooks:names, ...data} = _.cloneDeep({...original,...patch});
    for (const [key, max] of Object.entries({scan_depth:1000,context_percentage:100,budget_cap:4294967295,min_activations:0,max_depth:0,max_recursion_steps:10000})) {
      if (!Number.isInteger(data[key]) || data[key] < 0 || data[key] > max) throw new Error(`tavern_unsupported: worldbook setting ${key}`);
    }
    for (const key of ['include_names','recursive','case_sensitive','match_whole_words','use_group_scoring','overflow_alert']) {
      if (typeof data[key] !== 'boolean') throw new TypeError(`tavern_invalid_worldbook_setting: ${key}`);
    }
    if (['include_names','use_group_scoring','overflow_alert'].some(key => data[key])) throw new Error('tavern_unsupported: worldbook activation setting');
    if (!['evenly','character_first','global_first'].includes(data.insertion_strategy)) throw new Error('tavern_invalid_worldbook_strategy');
    if (!Array.isArray(names) || names.some(name => typeof name !== 'string' || !metadata.names.includes(name))) throw new Error('tavern_worldbook_not_found');
    if (new Set(names).size !== names.length) throw new Error('tavern_invalid_worldbook_binding: duplicate global worldbook');
    if (_.isEqual({...data,selected_global_lorebooks:names},original)) return;
    const setGlobals = Object.hasOwn(patch,'selected_global_lorebooks');
    const settingsCommand = (revision: string, globalRevision: string | null) => ({
      type:'settings',revision,data,global_revision:globalRevision,global_names:setGlobals ? names : null,
    });
    // Pending saves replace empty revisions with UUIDs before this command runs.
    const anticipated = settingsCommand(metadata.settings.revision.padEnd(36, '0'),
      setGlobals ? binding('global').revision.padEnd(36, '0') : null);
    if (new TextEncoder().encode(JSON.stringify(anticipated)).length > 10 * 1024 * 1024) {
      throw new Error('prompt_expansion_limit');
    }
    metadata.settings.data = _.cloneDeep(data);
    pendingSettings++;
    if (setGlobals) { metadata.bindings.global.data.names = _.cloneDeep(names); pendingGlobals++; }
    queue.enqueue(async () => {
      const response = await send('worldbook', {epoch:bootstrap.epoch,
        command:settingsCommand(metadata.settings.revision, setGlobals ? binding('global').revision : null)});
      pendingSettings--;
      if (setGlobals) pendingGlobals--;
      trackBindingChanges(response.metadata, setGlobals ? 'global' : undefined);
      acceptMetadata(response.metadata, true, setGlobals);
      refresh(null,'immediate');
    });
  }
  function getCharLorebooks({name = 'current'}: any = {}) {
    current(name); queue.ensureReady();
    return _.cloneDeep(metadata.bindings.character?.data ?? {primary:null,additional:[]});
  }
  async function getLorebookEntries(name: string, {filter = 'none'}: any = {}) {
    const captured = _.cloneDeep(filter);
    const book = await read(name);
    let values = Object.values(book.data.entries).map(toLorebookEntry);
    if (captured !== 'none') values = values.filter(entry => Object.entries(captured).every(([field,expected]: any) => {
      const value = entry[field];
      if (Array.isArray(value)) return expected.every((item: any) => value.includes(item));
      if (typeof value === 'string') return value.includes(expected);
      return value === expected;
    }));
    return _.cloneDeep(values);
  }
  return {
    loadWorldInfo: async (name: string) => {
      queue.ensureReady();
      if (!name) return undefined;
      return ordered(async () => {
        if (!metadata.names.includes(name)) return null;
        return _.cloneDeep((await command({type:'get',name})).data);
      });
    },
    api: {
      getLorebookSettings, setLorebookSettings, getCharLorebooks, getLorebookEntries,
      getLorebooks: () => { queue.ensureReady(); return _.cloneDeep(metadata.names); },
      getCurrentCharPrimaryLorebook: () => getCharLorebooks().primary,
      getWorldbookNames: () => { queue.ensureReady(); return _.cloneDeep(metadata.names); },
      getGlobalWorldbookNames: () => _.cloneDeep(binding('global').data.names),
      getCharWorldbookNames: (name: string) => { current(name); return _.cloneDeep(binding('character').data); },
      getChatWorldbookName: (name: string) => { current(name); return binding('chat').data.name; },
      rebindGlobalWorldbooks: (names: string[]) => rebind('global', {names}),
      rebindCharWorldbooks: (name: string, data: any) => { current(name); return rebind('character', data); },
      rebindChatWorldbook: (name: string, worldbook: string | null) => { current(name); return rebind('chat', {name:worldbook}); },
      getOrCreateChatWorldbook: async (chat: string, name?: string) => {
        current(chat);
        const result = await ordered(() => command({type:'get_or_create_chat', name:name ?? null}));
        refresh(result, 'immediate');
        return result;
      },
      getWorldbook: async (name: string) => entries(await read(name)),
      createWorldbook: async (name: string, values: any[] = []) => {
        const data = convert(_.cloneDeep(values));
        const result = await ordered(async () => {
          if (metadata.names.includes(name)) return null;
          return command({type:'save',name,expected:null,data:{entries:data}});
        });
        const created = result?.created ?? false;
        if (created) await eventSource.emit('worldinfo_updated', name, _.cloneDeep(result.book.data));
        if (created) refresh(name, 'debounced');
        return created;
      },
      createOrReplaceWorldbook: createOrReplace, replaceWorldbook: replace, updateWorldbookWith: update,
      deleteWorldbook: async (name: string, validate: () => void = () => {}) => {
        const result = await ordered(async () => {
          const previous = metadata.names.includes(name) ? await command({type:'get',name}) : null;
          validate();
          return command({type:'delete',name,expected:previous?.revision ?? null});
        });
        refresh(name, 'immediate');
        return result.deleted;
      },
      createWorldbookEntries: async (name: string, values: any[], option?: any, validate: () => void = () => {}) => {
        const captured = _.cloneDeep(values);
        let start = 0;
        const worldbook = await update(name, (old: any[]) => { start = old.length; return [...old,...captured]; }, option, validate);
        return {worldbook,new_entries:worldbook.slice(start)};
      },
      deleteWorldbookEntries: async (name: string, predicate: Function, option?: any, validate: () => void = () => {}) => {
        let deleted_entries: any[] = [];
        const worldbook = await update(name, (old: any[]) => { deleted_entries = _.remove(old,predicate); return old; }, option, validate);
        return {worldbook,deleted_entries};
      },
    },
    replaceSnapshot: (incoming: any) => {
      queue.ensureReady();
      trackBindingChanges(incoming);
      acceptMetadata(_.cloneDeep(incoming));
    },
  };
}
