// `extensionSettings` is handed to scripts as a live object, and scripts hold
// references into it: `const config = extensionSettings.MyScript` followed by
// `config.enabled = true; saveSettingsDebounced()`. Replacing a nested object on
// every snapshot refresh orphans that reference, and the save then serializes
// the new object without the change. A refresh therefore adopts the incoming
// values into the objects that are already published, and an unchanged revision
// — the ordinary case, since this host acknowledges its own writes — is a no-op.
function isPlainObject(value: any): boolean {
  if (!value || typeof value !== 'object') return false;
  const prototype = Object.getPrototypeOf(value);
  return prototype === null || Object.getPrototypeOf(prototype) === null;
}

function adopt(target: any, source: any): any {
  if (Array.isArray(target) && Array.isArray(source)) {
    // A script holds `config.rules[0]` the same way it holds `config`, so a
    // snapshot refresh that leaves an element's content alone must adopt it in
    // place instead of replacing every element. Identity follows the position,
    // as it follows the key for objects: a reorder or a removal is a different
    // value, and no element can keep a reference to an entry the store no
    // longer holds.
    const length = target.length;
    target.length = source.length;
    for (let index = 0; index < source.length; index++) {
      target[index] = index < length ? adopt(target[index], source[index]) : adopt(undefined, source[index]);
    }
    return target;
  }
  if (isPlainObject(target) && isPlainObject(source)) {
    for (const key of Object.keys(target)) if (!Object.hasOwn(source, key)) delete target[key];
    for (const [key, value] of Object.entries(source)) {
      const adopted = Object.hasOwn(target, key) ? adopt(target[key], value) : adopt(undefined, value);
      if (key === '__proto__') Object.defineProperty(target, key, {
        value: adopted, enumerable: true, configurable: true, writable: true,
      });
      else target[key] = adopted;
    }
    return target;
  }
  return structuredClone(source);
}

// Supported ST host properties live here; Rust remains their persistence owner.
export function createStHost(bootstrap: any, variables: any, send: Function, reportError: Function) {
  const settings = structuredClone(bootstrap.host_settings.settings);
  let revision = bootstrap.host_settings.revision;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let dirty = false;
  let sequence = 0;
  const flushQueue = variables.flush;

  function persist() {
    clearTimeout(timer);
    timer = undefined;
    if (!dirty) return;
    const settings_json = JSON.stringify(settings);
    if (new TextEncoder().encode(settings_json).length > 10 * 1024 * 1024) {
      throw new Error('prompt_expansion_limit');
    }
    // Scripts retain nested settings objects; reflect JSON's normalization in
    // those objects before the save, just as variable writes do.
    adopt(settings, JSON.parse(settings_json));
    dirty = false;
    variables.enqueue(async () => {
      const saved = await send('replaceHostSettings', {
        epoch: bootstrap.epoch, expected_revision: revision, settings_json,
      });
      // A later local edit must survive acknowledgment of an earlier save.
      revision = saved.revision;
    });
  }

  function saveSettingsDebounced() {
    variables.ensureReady();
    dirty = true;
    sequence++;
    clearTimeout(timer);
    timer = setTimeout(() => {
      try { persist(); } catch (error) { reportError(error); }
    }, 1000);
  }

  variables.flush = async () => {
    do {
      persist();
      await flushQueue();
    } while (dirty);
  };

  return {
    api: { getTavernHelperVersion: async () => '4.9.5-kevera.1' },
    context: {
      extensionSettings: settings,
      saveSettingsDebounced,
      getCurrentChatId: () => bootstrap.conversation_id,
      getCurrentLocale: () => bootstrap.locale,
      // SillyTavern exposes these names to card scripts; derive them from the
      // canonical Core macro environment so the Web host has one source of truth.
      get name1() { return bootstrap.macro_environment?.user ?? 'User'; },
      get name2() { return bootstrap.macro_environment?.char ?? 'Assistant'; },
    },
    sequence: () => sequence,
    replaceSnapshot(incoming: any) {
      if (dirty) throw new Error('tavern_conflict: unsaved host settings');
      if (incoming.revision === revision) return;
      adopt(settings, structuredClone(incoming.settings));
      revision = incoming.revision;
    },
  };
}
