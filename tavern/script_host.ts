import { ScriptTree, flattenScriptTree } from './upstream/scripts';

export let _: any;
export const klona = (value: any) => _.cloneDeep(value);
export const uuidv4 = () => crypto.randomUUID();
export const getSmartThemeQuoteColor = () => 'currentColor';
export const isPromise = (value: any) => value != null && typeof value.then === 'function';
function jsonValue(value: any) {
  const json = JSON.stringify(value);
  if (json === undefined) throw new TypeError('tavern_invalid_script_tree_value');
  return JSON.parse(json);
}

type Scope = 'global' | 'preset' | 'character';
type Snapshot = { scope: Scope; owner: string; revision: string; epoch: string; enabled: boolean; trees: ScriptTree[] };
let stores: Record<string, any> = {};
const frameIds = new WeakMap<Window, string>();
type ScriptBinding = { id: string; owner: string; name: string; content: string };
const frameBindings = new WeakMap<Window, ScriptBinding | null>();
const unloadingFrames = new WeakSet<Window>();

function activeScripts(): { script: any; owner: string; revision: string }[] {
  return Object.values(stores).flatMap(store => store.enabled
    ? store.script_trees.filter((tree: any) => tree.enabled).flatMap((tree: any) =>
      tree.type === 'script' ? [tree] : tree.scripts.filter((script: any) => script.enabled))
      .map((script: any) => ({ script, owner: store.owner, revision: store.revision }))
    : []);
}

function currentScripts(): any[] { return activeScripts().map(({ script }) => script); }

function activeScriptBinding(id: string): ScriptBinding | null {
  const active = activeScripts().find(({ script }) => script.id === id) ??
    Object.values(stores).flatMap(store => store.script_trees.flatMap(flattenScriptTree)
      .map((script: any) => ({ script, owner: store.owner }))).find(({ script }) => script.id === id);
  return active ? { id, owner: active.owner, name: active.script.name, content: active.script.content } : null;
}

export function _getScriptId(this: Window) {
  const id = frameIds.get(this);
  if (!id) throw new Error('tavern_unsupported: script API requires a script iframe');
  return id;
}
export function bindScriptIdentity(frame: Window, id: string) {
  frameIds.set(frame, id);
  const bound = activeScriptBinding(id);
  unloadingFrames.delete(frame);
  frameBindings.set(frame, bound);
  frame.addEventListener('pagehide', () => {
    // A disabled script may make its final synchronous save from pagehide.
    // Afterwards this realm must not regain authority on a later reenable.
    unloadingFrames.add(frame);
    setTimeout(() => {
      if (frameBindings.get(frame) !== bound) return;
      unloadingFrames.delete(frame);
      frameBindings.set(frame, null);
    }, 0);
  }, { once: true });
}

export function isBoundScriptCurrent(frame: Window): boolean {
  const bound = frameBindings.get(frame);
  if (!bound) return false;
  const current = unloadingFrames.has(frame) ? activeScriptBinding(bound.id) :
    activeScripts().find(({ script }) => script.id === bound.id);
  return !!current && current.owner === bound.owner &&
    ('script' in current ? current.script.name === bound.name && current.script.content === bound.content :
      current.name === bound.name && current.content === bound.content);
}

// cyrb53, bryc 2018, public domain. Same button identity algorithm used by ST.
export function getButtonId(id: string, name: string) {
  let first = 0xdeadbeef, second = 0x41c6ce57;
  for (let index = 0; index < name.length; index++) {
    const code = name.charCodeAt(index);
    first = Math.imul(first ^ code, 2654435761);
    second = Math.imul(second ^ code, 1597334677);
  }
  first = Math.imul(first ^ (first >>> 16), 2246822507) ^ Math.imul(second ^ (second >>> 13), 3266489909);
  second = Math.imul(second ^ (second >>> 16), 2246822507) ^ Math.imul(first ^ (first >>> 13), 3266489909);
  return `${id}_${4294967296 * (2097151 & second) + (first >>> 0)}`;
}

export function getScriptsStoreByType(type: Scope) {
  if (!Object.hasOwn(stores, type)) throw new Error(`tavern_unsupported: scripts.${type}`);
  return stores[type];
}

export function useScriptIframeRuntimesStore() {
  return {
    get: (id: string, frame?: Window) => currentScripts().find(script => script.id === id) ??
      (frame && unloadingFrames.has(frame) && frameIds.get(frame) === id && isBoundScriptCurrent(frame)
        ? Object.values(stores).flatMap(store => store.script_trees.flatMap(flattenScriptTree))
          .find((script: any) => script.id === id)
        : undefined),
    get button_map() {
      return Object.fromEntries(currentScripts().filter(script => script.button.enabled).map(script => [script.id,
        script.button.buttons.filter((button: any) => button.visible).map((button: any) => ({
          button_id: getButtonId(script.id, button.name), button_name: button.name,
        })),
      ]).filter(([, buttons]) => (buttons as any[]).length));
    },
  };
}

export function initializeScripts(snapshots: Record<string, Snapshot>, queue: any, send: Function, onChanged: Function, lodash: any) {
  _ = lodash;
  stores = {};
  function treeIds(items: any[]): any[] {
    return items.flatMap(item => item.type === 'folder' ?
      [item.id, ...(item.scripts ?? []).map((script: any) => script.id)] : [item.id]);
  }
  for (const [scope, original] of Object.entries(snapshots)) {
    const snapshot = klona(original);
    snapshot.trees = snapshot.trees.map((tree: any) => ScriptTree.parse(tree));
    let trees = snapshot.trees;
    let enabled = snapshot.enabled;
    const object = (value: any) => value !== null && typeof value === 'object' && !Array.isArray(value);
    function assertValidShape(item: any, allowFolder: boolean): boolean {
      const invalid = () => { throw new Error('tavern_invalid_script_tree'); };
      const field = (value: any, name: string, type: string) => !Object.hasOwn(value, name) || typeof value[name] === type;
      if (!object(item) || (item.type !== 'script' && !(allowFolder && item.type === 'folder')) ||
          !field(item, 'enabled', 'boolean') || !field(item, 'name', 'string')) invalid();
      let missing = (item.type === 'folder'
        ? ['enabled', 'name', 'icon', 'color', 'scripts']
        : ['enabled', 'name', 'content', 'info', 'data', 'button', 'export_with'])
        .some(key => !Object.hasOwn(item, key));
      if (item.type === 'folder') {
        if (!field(item, 'icon', 'string') || !field(item, 'color', 'string') ||
            (item.scripts !== undefined && !Array.isArray(item.scripts))) invalid();
        for (const child of item.scripts ?? []) missing = assertValidShape(child, false) || missing;
      } else {
        if (!field(item, 'content', 'string') || !field(item, 'info', 'string') ||
            (item.data !== undefined && !object(item.data)) ||
            (item.button !== undefined && (!object(item.button) || !field(item.button, 'enabled', 'boolean') ||
              (item.button.buttons !== undefined && (!Array.isArray(item.button.buttons) ||
                item.button.buttons.some((button: any) => !object(button) ||
                  typeof button.name !== 'string' || typeof button.visible !== 'boolean'))))) ||
            (item.export_with !== undefined && (!object(item.export_with) ||
              !field(item.export_with, 'data', 'boolean') || !field(item.export_with, 'button', 'boolean')))) invalid();
        if (item.button) missing ||= ['enabled', 'buttons'].some(key => !Object.hasOwn(item.button, key));
        if (item.export_with) missing ||= ['data', 'button'].some(key => !Object.hasOwn(item.export_with, key));
      }
      return missing;
    }
    function fillMissing(target: any, source: any) {
      if (Array.isArray(target) && Array.isArray(source)) {
        for (let index = 0; index < target.length; index++) fillMissing(target[index], source[index]);
        return;
      }
      if (!object(target) || !object(source)) return;
      for (const [key, value] of Object.entries(source)) {
        if (Object.hasOwn(target, key)) fillMissing(target[key], value);
        else if (key === '__proto__') Object.defineProperty(target, key, {
          value, writable: true, enumerable: true, configurable: true,
        });
        else target[key] = value;
      }
    }
    function assertChangeSize(nextEnabled: boolean) {
      const json = JSON.stringify({ scope, owner: snapshot.owner, revision: snapshot.revision,
        enabled: nextEnabled, trees });
      // Core caps the serialized change at 10 MiB. A rejected queued write
      // would stop all later variable and script writes.
      if (new TextEncoder().encode(json).length > 10 * 1024 * 1024) {
        throw new Error('tavern_invalid_script_tree');
      }
    }
    function assertValidIdentities() {
      const defaults = trees.map((tree: any) => assertValidShape(tree, true));
      const ids = treeIds(trees);
      const otherIds = Object.entries(stores).filter(([other]) => other !== scope)
        .flatMap(([, store]) => treeIds(store.script_trees));
      if (ids.some(id => typeof id !== 'string' || !id) ||
          new Set([...ids, ...otherIds]).size !== ids.length + otherIds.length) {
        throw new Error('tavern_invalid_script_tree_identity');
      }
      trees.forEach((tree: any, index: number) => {
        if (defaults[index]) fillMissing(tree, ScriptTree.parse(tree));
      });
      assertChangeSize(enabled);
    }
    function restoreArray(target: any[], previous: any[]) {
      target.length = 0;
      for (let index = 0; index < previous.length; index++) {
        if (Object.hasOwn(previous, index)) target[index] = previous[index];
      }
      target.length = previous.length;
    }
    function persist() {
      queue.ensureReady();
      const captured = klona(trees);
      const capturedEnabled = enabled;
      queue.enqueue(async () => {
        const saved = await send('replaceScripts', { epoch: snapshot.epoch, change: {
          scope, owner: snapshot.owner, revision: snapshot.revision, enabled: capturedEnabled, trees: captured,
        } });
        snapshot.revision = saved.revision;
        await onChanged();
      });
    }
    // A retained child proxy must stop writing when its parent slot is replaced.
    function observe(value: any, attached: () => boolean): any {
      if (!value || typeof value !== 'object') return value;
      return new Proxy(value, {
        get(target, key, receiver) {
          if (!attached()) throw new Error('tavern_conflict: script tree changed');
          const child = Reflect.get(target, key);
          if (Array.isArray(target) && typeof key === 'string' &&
              ['copyWithin', 'fill', 'pop', 'push', 'reverse', 'shift', 'sort', 'splice', 'unshift'].includes(key) &&
              child === Reflect.get(Object.getPrototypeOf(target), key)) {
            return (...args: any[]) => {
              queue.ensureReady();
              if (!attached()) throw new Error('tavern_conflict: script tree changed');
              const values = key === 'push' || key === 'unshift' ? args.map(value => value === undefined ? null : jsonValue(value)) :
                key === 'splice' ? [...args.slice(0, 2), ...args.slice(2).map(value => value === undefined ? null : jsonValue(value))] :
                key === 'fill' ? [args[0] === undefined ? null : jsonValue(args[0]), ...args.slice(1)] :
                key === 'sort' && typeof args[0] === 'function' ? [
                  // Native sort reads the raw target; keep comparator entries behind the same validation proxy.
                  (left: any, right: any) => args[0](
                    observe(left, () => attached() && target.includes(left)),
                    observe(right, () => attached() && target.includes(right))),
                ] : args;
              // Native array methods move elements through intermediate states that may
              // violate Core's identity checks. Persist only their completed mutation.
              const previous = target.slice();
              let result;
              try {
                result = Reflect.apply(child, target, values);
                assertValidIdentities();
              } catch (error) {
                restoreArray(target, previous);
                throw error;
              }
              persist();
              // A removed element may still be aliased by another array slot.
              // Returning the raw value would let callers edit that slot without a save.
              return result === target ? receiver :
                ['pop', 'shift', 'splice'].includes(key) && result !== undefined ? jsonValue(result) : result;
            };
          }
          return observe(child, () => attached() && Reflect.get(target, key) === child);
        },
        getOwnPropertyDescriptor(target, key) {
          if (!attached()) throw new Error('tavern_conflict: script tree changed');
          const descriptor = Reflect.getOwnPropertyDescriptor(target, key);
          if (!descriptor || !descriptor.configurable || !('value' in descriptor)) return descriptor;
          const child = descriptor.value;
          return { ...descriptor, value: observe(child, () => attached() &&
            Reflect.getOwnPropertyDescriptor(target, key)?.value === child) };
        },
        set(target, key, value) {
          queue.ensureReady();
          if (!attached()) throw new Error('tavern_conflict: script tree changed');
          if (typeof key === 'symbol') throw new TypeError('tavern_invalid_script_tree_value');
          const previous = Array.isArray(target) ? target.slice() : Object.getOwnPropertyDescriptor(target, key);
          const arrayIndex = Array.isArray(target) && /^(0|[1-9][0-9]*)$/.test(key);
          const oldLength = Array.isArray(target) ? target.length : null;
          if (value === undefined) {
            if (arrayIndex) Reflect.set(target, key, null);
            else Reflect.deleteProperty(target, key);
          } else if (key === '__proto__') {
            Object.defineProperty(target, key, { value: jsonValue(value), writable: true, enumerable: true, configurable: true });
          } else {
            Reflect.set(target, key, jsonValue(value));
          }
          if (oldLength !== null) {
            for (let index = oldLength; index < target.length; index++) {
              if (!Object.hasOwn(target, index)) target[index] = null;
            }
          }
          try { assertValidIdentities(); }
          catch (error) {
            if (Array.isArray(target)) restoreArray(target, previous as any[]);
            else if (previous) Object.defineProperty(target, key, previous);
            else Reflect.deleteProperty(target, key);
            throw error;
          }
          persist();
          return true;
        },
        deleteProperty(target, key) {
          queue.ensureReady();
          if (!attached()) throw new Error('tavern_conflict: script tree changed');
          const previous = Object.getOwnPropertyDescriptor(target, key);
          if (Array.isArray(target) && typeof key === 'string' && /^(0|[1-9][0-9]*)$/.test(key) && Number(key) < target.length) {
            Reflect.set(target, key, null);
          } else Reflect.deleteProperty(target, key);
          try { assertValidIdentities(); }
          catch (error) {
            if (previous) Object.defineProperty(target, key, previous);
            throw error;
          }
          persist();
          return true;
        },
        defineProperty() { throw new Error('tavern_unsupported: script tree property descriptor'); },
        setPrototypeOf() { throw new Error('tavern_unsupported: script tree prototype'); },
        preventExtensions() { throw new Error('tavern_unsupported: script tree extensibility'); },
      });
    }
    stores[scope] = {
      owner: snapshot.owner,
      get revision() { return snapshot.revision; },
      get script_trees() {
        queue.ensureReady();
        const current = trees;
        return observe(current, () => trees === current);
      },
      set script_trees(value: ScriptTree[]) {
        queue.ensureReady();
        const next = jsonValue(value);
        if (!Array.isArray(next)) throw new TypeError('tavern_invalid_script_tree_identity');
        const previous = trees;
        trees = next;
        try { assertValidIdentities(); }
        catch (error) { trees = previous; throw error; }
        persist();
      },
      get enabled() { return enabled; },
      set enabled(value: boolean) {
        queue.ensureReady();
        if (typeof value !== 'boolean') throw new Error('tavern_invalid_script_tree');
        assertChangeSize(value);
        enabled = value;
        persist();
      },
    };
  }
  const activeScript = (id: string, allowDisabled = false) => {
    const script = useScriptIframeRuntimesStore().get(id) ??
      (allowDisabled ? Object.values(stores).flatMap(store => store.script_trees.flatMap(flattenScriptTree))
        .find((candidate: any) => candidate.id === id) : undefined);
    if (!script) throw new Error('tavern_conflict: script is no longer active');
    return script;
  };
  return {
    stores,
    scriptIdentity: (id: string, allowDisabled = false) => {
      const active = activeScripts().find(({ script }) => script.id === id) ??
        (allowDisabled ? Object.values(stores).flatMap(store => store.script_trees.flatMap(flattenScriptTree)
          .map((script: any) => ({ script, owner: store.owner, revision: store.revision })))
          .find(({ script }) => script.id === id) : undefined);
      if (!active) throw new Error('tavern_conflict: script is no longer active');
      return { owner: active.owner, revision: active.revision, name: active.script.name, content: active.script.content };
    },
    enabledScripts: () => activeScripts().map(({ script, owner }) => ({ ...script, scopeOwner: owner }))
      .sort((left: any, right: any) => left.id.localeCompare(right.id)),
    getScriptData: (id: string, allowDisabled = false) => klona(activeScript(id, allowDisabled).data ?? {}),
    replaceScriptData: (id: string, value: any, allowDisabled = false) => {
      if (!_.isPlainObject(value)) throw new TypeError('tavern_variables_must_be_object');
      const data = jsonValue(value);
      if (!_.isPlainObject(data)) throw new TypeError('tavern_variables_must_be_object');
      activeScript(id, allowDisabled).data = data;
    },
    allScripts: () => Object.values(stores).flatMap(store => store.script_trees.flatMap(flattenScriptTree)),
  };
}
