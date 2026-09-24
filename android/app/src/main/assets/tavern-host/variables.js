// Kevera projection of Tavern Helper's synchronous variable API.
// The browser owns neither durable state nor generation. Rust acknowledges every write.
function adoptJson(target, source) {
  if (Array.isArray(target) && Array.isArray(source)) {
    target.length = source.length;
    for (let index = 0; index < source.length; index++) target[index] = adoptJson(target[index], source[index]);
    return target;
  }
  if (target && source && typeof target === 'object' && typeof source === 'object' &&
      !Array.isArray(target) && !Array.isArray(source) &&
      (Object.getPrototypeOf(target) === Object.prototype || Object.getPrototypeOf(target) === null)) {
    for (const key of Object.keys(target)) if (!Object.hasOwn(source, key)) delete target[key];
    for (const [key, value] of Object.entries(source)) {
      const adopted = Object.hasOwn(target, key) ? adoptJson(target[key], value) : value;
      if (key === '__proto__') Object.defineProperty(target, key, {
        value: adopted, enumerable: true, configurable: true, writable: true,
      });
      else target[key] = adopted;
    }
    return target;
  }
  return source;
}

globalThis.createTavernVariables = function(snapshots, messages, send, reportError, lodash) {
  const slots = new Map(Object.entries(snapshots).map(([key, snapshot]) => [key, {
    version: snapshot.version,
    value: JSON.parse(snapshot.variables_json),
    initialized: snapshot.version.revision !== '',
    queuedJson: JSON.stringify(JSON.parse(snapshot.variables_json)),
    queuedInitialized: snapshot.version.revision !== '',
  }]));
  let pending = Promise.resolve();
  let failure;
  let scriptRuntime;
  let sequence = 0;
  const allowDisabledScript = Symbol('bound pagehide script');
  function scriptId(option) {
    if (!scriptRuntime || !option.script_id) throw new Error('tavern_script_id_required');
    return option.script_id;
  }

  function slot(option = { type: 'chat' }) {
    if (failure) throw failure;
    let key = option.type;
    if (key === 'message') {
      let index = option.message_id ?? 'latest';
      if (index === 'latest') index = messages.findLastIndex(message => !message.is_hidden);
      else if (Number.isInteger(index) && index < 0) index += messages.length;
      if (!Number.isInteger(index) || index < 0 || index >= messages.length) {
        throw new RangeError('tavern_message_out_of_range');
      }
      key = `message:${messages[index].id}`;
    }
    const result = slots.get(key);
    if (!result) throw new Error(`tavern_unsupported: variables.${option.type}`);
    return result;
  }

  function getVariables(option) {
    if (failure) throw failure;
    if (option?.type === 'script') { const id = scriptId(option); return scriptRuntime.getScriptData(id, option[allowDisabledScript] === true); }
    return lodash.cloneDeep(slot(option).value);
  }

  function prepareWrite(value, option) {
    return prepareTargetWrite(slot(option), value);
  }
  function sizeCommand(target, variables_json) {
    // A queued predecessor can turn an empty revision into a Core UUID.
    return { expected: { ...target.version, revision: target.version.revision.padEnd(36, '0') }, variables_json };
  }
  function prepareTargetWrite(target, value) {
    if (!lodash.isPlainObject(value)) throw new TypeError('tavern_variables_must_be_object');
    // Capture each write now. Later caller mutation must not change an enqueued transaction.
    const variables_json = JSON.stringify(value);
    // Core caps this JSON at 10 MiB. Reject before the optimistic value and
    // queued write can block all later Tavern writes on a size error.
    if (new TextEncoder().encode(variables_json).length > 10 * 1024 * 1024) {
      throw new Error('prompt_expansion_limit');
    }
    const projection = JSON.parse(variables_json);
    if (!lodash.isPlainObject(projection)) throw new TypeError('tavern_variables_must_be_object');
    return {
      apply: () => { target.value = adoptJson(target.value, projection); target.initialized = true; target.queuedJson = variables_json; target.queuedInitialized = true; },
      command: () => ({ expected: target.version, variables_json }),
      sizeCommand: () => sizeCommand(target, variables_json),
      accept: saved => { target.version = saved.version; },
    };
  }

  function enqueue(operation) {
    if (failure) throw failure;
    sequence++;
    pending = pending.then(operation);
    pending.catch(error => {
      if (!failure) {
        failure = error;
        reportError(error);
      }
    });
    return pending;
  }

  function replaceVariables(value, option) {
    if (failure) throw failure;
    if (option?.type === 'script') { const id = scriptId(option); scriptRuntime.replaceScriptData(id, value, option[allowDisabledScript] === true); return; }
    const write = prepareWrite(value, option);
    write.apply();
    enqueue(async () => write.accept(await send('replaceVariables', write.command())));
  }

  function updateVariablesWith(updater, option, validate = () => {}) {
    const selected = lodash.cloneDeep(option);
    const current = getVariables(selected);
    const original = lodash.cloneDeep(current);
    const identity = () => selected?.type === 'script' ? scriptRuntime.scriptIdentity(scriptId(selected), selected[allowDisabledScript] === true) : slot(selected).version;
    const expectedIdentity = lodash.cloneDeep(identity());
    const result = updater(current);
    const replaceAndRead = value => {
      validate();
      if (!lodash.isEqual(identity(), expectedIdentity) ||
          !lodash.isEqual(getVariables(selected), original)) throw new Error('tavern_conflict: variables changed during update');
      replaceVariables(value, selected);
      return getVariables(selected);
    };
    if (result && typeof result.then === 'function') {
      return result.then(replaceAndRead);
    }
    return replaceAndRead(result);
  }

  const api = {
      getVariables,
      replaceVariables,
      updateVariablesWith,
      insertOrAssignVariables: (value, option) => updateVariablesWith(
        old => lodash.mergeWith(old, value, (_left, right) => Array.isArray(right) ? right : undefined), option,
      ),
      insertVariables: (value, option) => updateVariablesWith(
        old => lodash.mergeWith({}, value, old, (_left, right) => Array.isArray(right) ? right : undefined), option,
      ),
      deleteVariable: (path, option) => {
        const value = getVariables(option);
        const deleted = lodash.has(value, path);
        if (deleted) {
          lodash.unset(value, path);
          replaceVariables(value, option);
        }
        return { variables: value, delete_occurred: deleted };
      },
  };

  return {
    api,
    bindFrame: (scriptId, messageId, isFrameCurrent) => {
      const bound = { ...api };
      const assertScriptCurrent = () => {
        if (isFrameCurrent && !isFrameCurrent()) throw new Error('tavern_conflict: script is no longer active');
      };
      if (scriptId) {
        for (const name of Object.keys(api)) {
          const optionIndex = name === 'getVariables' ? 0 : 1;
          bound[name] = (...args) => {
            if (args[optionIndex]?.type === 'script') {
              assertScriptCurrent();
              args[optionIndex] = { type: 'script', script_id: scriptId, [allowDisabledScript]: !!isFrameCurrent };
            }
            // Async updaters can finish after this iframe changes owner even
            // when the target is a shared chat or global variable.
            if (name === 'updateVariablesWith') return updateVariablesWith(args[0], args[1], assertScriptCurrent);
            return api[name](...args);
          };
        }
      } else if (isFrameCurrent) {
        bound.updateVariablesWith = (updater, option) => updateVariablesWith(updater, option, () => {
          if (!isFrameCurrent()) throw new Error('tavern_conflict: message iframe is no longer current');
        });
      }
      bound.getAllVariables = () => {
        if (failure) throw failure;
        // Upstream uses shallow assign, deliberately omits preset, and only includes
        // message data up to this iframe's floor (not the most recent message).
        const result = lodash.assign({}, slots.get('global')?.value, slots.get('character')?.value);
        if (scriptId) {
          assertScriptCurrent();
          lodash.assign(result, bound.getVariables({ type: 'script' }));
        } else if (!Number.isInteger(messageId) || messageId < 0 || messageId >= messages.length) {
          throw new Error('tavern_message_out_of_range');
        }
        lodash.assign(result, slot({ type: 'chat' }).value);
        if (!scriptId) {
          for (let index = 0; index <= messageId; index++) {
            lodash.assign(result, slot({ type: 'message', message_id: index }).value);
          }
        }
        return lodash.cloneDeep(result);
      };
      return bound;
    },
    flush: async () => {
      while (true) { const barrier = pending; await barrier; if (barrier === pending) return; }
    },
    prepareWrite,
    prepareMessageWrite: (id, value) => {
      if (failure) throw failure;
      const target = slots.get(`message:${id}`);
      if (!target) throw new Error('tavern_conflict: swipe variables disappeared');
      return prepareTargetWrite(target, value);
    },
    version: option => lodash.cloneDeep(slot(option).version),
    enqueue,
    ensureReady: () => { if (failure) throw failure; },
    mutableMessageVariables: id => {
      if (failure) throw failure;
      const target = slots.get(`message:${id}`);
      if (!target) throw new Error('tavern_conflict: swipe variables disappeared');
      return target.initialized ? target.value : undefined;
    },
    replaceMutableMessageVariables: (id, value) => {
      if (failure) throw failure;
      if (!lodash.isPlainObject(value)) throw new TypeError('tavern_variables_must_be_object');
      const projection = JSON.parse(JSON.stringify(value));
      if (!lodash.isPlainObject(projection)) throw new TypeError('tavern_variables_must_be_object');
      const target = slots.get(`message:${id}`);
      if (!target) throw new Error('tavern_conflict: swipe variables disappeared');
      target.value = projection;
      target.initialized = true;
    },
    prepareMutableMessageWrites: () => {
      if (failure) throw failure;
      const writes = [];
      for (const [key, target] of slots) {
        if (!key.startsWith('message:')) continue;
        const variables_json = JSON.stringify(target.value);
        if (variables_json === target.queuedJson && target.initialized === target.queuedInitialized) continue;
        if (!lodash.isPlainObject(target.value)) throw new TypeError('tavern_variables_must_be_object');
        const projection = JSON.parse(variables_json);
        if (!lodash.isPlainObject(projection)) throw new TypeError('tavern_variables_must_be_object');
        writes.push({
          id: key.slice('message:'.length),
          apply: () => { target.value = adoptJson(target.value, projection); target.queuedJson = variables_json; target.queuedInitialized = target.initialized; },
          command: () => ({ expected: target.version, variables_json }),
          sizeCommand: () => sizeCommand(target, variables_json),
          accept: saved => { target.version = saved.version; },
        });
      }
      return writes;
    },
    attachScripts: value => { scriptRuntime = value; },
    sequence: () => sequence,
    hasMessageVariables: index => slot({ type: 'message', message_id: index }).initialized,
    appendSnapshots: incoming => {
      if (failure) throw failure;
      for (const key of Object.keys(incoming)) {
        if (slots.has(key) || !key.startsWith('message:')) throw new Error('tavern_conflict: duplicate message identity');
      }
      for (const [key, snapshot] of Object.entries(incoming)) {
        slots.set(key, { version: snapshot.version, value: JSON.parse(snapshot.variables_json), initialized: snapshot.version.revision !== '', queuedJson: JSON.stringify(JSON.parse(snapshot.variables_json)), queuedInitialized: snapshot.version.revision !== '' });
      }
    },
    replaceSnapshots: incoming => {
      if (failure) throw failure;
      const next = new Map();
      for (const [key, snapshot] of Object.entries(incoming)) {
        const value = JSON.parse(snapshot.variables_json);
        const initialized = snapshot.version.revision !== '';
        const old = slots.get(key);
        if (old && old.version.owner === snapshot.version.owner && old.version.epoch === snapshot.version.epoch &&
            lodash.isEqual(old.version.scope, snapshot.version.scope) &&
            old.initialized === initialized && old.queuedInitialized === initialized &&
            JSON.stringify(old.value) === old.queuedJson) {
          // A script may still hold chat[message].variables[swipe] or a child of it.
          // Adopt a settled external change into that value before publishing the
          // new revision, so a later saveChat observes writes through the reference.
          old.value = adoptJson(old.value, value);
          old.version = snapshot.version;
          old.queuedJson = JSON.stringify(value);
          next.set(key, old);
        } else {
          next.set(key, { version: snapshot.version, value, initialized,
            queuedJson: JSON.stringify(value), queuedInitialized: initialized });
        }
      }
      slots.clear();
      for (const [key, value] of next) slots.set(key, value);
    },
  };
}
