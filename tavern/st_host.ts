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
      for (const key of Object.keys(settings)) delete settings[key];
      Object.assign(settings, structuredClone(incoming.settings));
      revision = incoming.revision;
    },
  };
}
