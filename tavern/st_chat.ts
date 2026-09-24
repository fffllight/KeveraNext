// This is a view of the existing transcript/variable projection, not ST storage.
export function createStChat(bootstrap: any, variables: any, messagesApi: any, send: Function, lodash: any) {
  const rows = new Map<string, any>();
  const reject = () => { throw new Error('tavern_unsupported: direct chat structure or message edits'); };
  const readOnly = (value: any) => new Proxy(value, { set: reject, deleteProperty: reject,
    defineProperty: reject, setPrototypeOf: reject, preventExtensions: reject });
  function current(id: string) {
    variables.ensureReady();
    const message = bootstrap.messages.find((value: any) => value.id === id);
    if (!message) throw new Error('tavern_conflict: chat message disappeared');
    return message;
  }
  function row(id: string) {
    if (rows.has(id)) return rows.get(id);
    const ids = () => current(id).swipe_ids;
    const data = () => {
      const variants = [...ids()];
      const values = variants.map((variant: string) => variables.mutableMessageVariables(variant));
      if (values.every((value: any) => value === undefined)) return undefined;
      const array = new Array(values.length);
      for (let index = 0; index < values.length; index++) {
        Object.defineProperty(array, index, {
          enumerable: true,
          get: () => variables.mutableMessageVariables(variants[index]),
          set: value => variables.replaceMutableMessageVariables(variants[index], value),
        });
      }
      Object.seal(array);
      return new Proxy(array, {
        set(target, key, value) {
          if (typeof key !== 'string' || !/^(0|[1-9][0-9]*)$/.test(key) || Number(key) >= target.length) return reject();
          return Reflect.set(target, key, value);
        },
        deleteProperty: reject, defineProperty: reject,
      });
    };
    const value = {
      get mes() { return current(id).text; },
      get name() { return current(id).name; },
      get is_user() { return current(id).role === 'user'; },
      get is_system() { return current(id).is_hidden; },
      get swipe_id() { return current(id).swipe_id; },
      get swipes() {
        const message = current(id);
        const swipes = [...message.swipes]; swipes[message.swipe_id] = message.text;
        return readOnly(swipes);
      },
      get variables() { return data(); },
      set variables(values: any) {
        const variants = ids();
        if (!Array.isArray(values) || values.length !== variants.length ||
            Array.from(values).some(value => !lodash.isPlainObject(value))) {
          throw new Error('tavern_unsupported: variables must contain one object per swipe');
        }
        // Validate the complete assignment before changing any projection.
        const captured = Array.from(values, value => {
          const projection = JSON.parse(JSON.stringify(value));
          if (!lodash.isPlainObject(projection)) throw new TypeError('tavern_variables_must_be_object');
          return projection;
        });
        variants.forEach((variant: string) => variables.mutableMessageVariables(variant));
        variants.forEach((variant: string, index: number) => variables.replaceMutableMessageVariables(variant, captured[index]));
      },
    };
    const projected = new Proxy(value, {
      set(target, key, value) {
        if (key !== 'variables') return reject();
        target.variables = value;
        return true;
      },
      deleteProperty: reject, defineProperty: reject,
    });
    rows.set(id, projected);
    return projected;
  }
  const indexOf = (key: PropertyKey) => typeof key === 'string' && /^(0|[1-9][0-9]*)$/.test(key) ? Number(key) : undefined;
  // Keep the public Array identity live without copying canonical message state.
  const chat = readOnly(new Proxy(bootstrap.messages, {
    get(target, key, receiver) {
      variables.ensureReady();
      const index = indexOf(key);
      if (index !== undefined) {
        const message = bootstrap.messages[index];
        return message ? row(message.id) : undefined;
      }
      return Reflect.get(target, key, receiver);
    },
    getOwnPropertyDescriptor(target, key) {
      const index = indexOf(key);
      if (index !== undefined && index < bootstrap.messages.length) {
        return { value: row(bootstrap.messages[index].id), enumerable: true, configurable: true, writable: false };
      }
      return Reflect.getOwnPropertyDescriptor(target, key);
    },
  }));
  function persist() {
    const writes = variables.prepareMutableMessageWrites();
    if (!writes.length) return false;
    const active = new Map<string, string>();
    bootstrap.messages.forEach((message: any) => message.swipe_ids.forEach((id: string) => active.set(id, message.id)));
    for (const write of writes) {
      if (!active.has(write.id)) throw new Error('tavern_conflict: swipe left the transcript');
    }
    const changesForCore = (forSize = false) => writes.map((write: any) => ({
      active_id: active.get(write.id), write: write[forSize ? 'sizeCommand' : 'command'](),
    }));
    if (new TextEncoder().encode(JSON.stringify(changesForCore(true))).length > 10 * 1024 * 1024) {
      throw new Error('prompt_expansion_limit');
    }
    writes.forEach((write: any) => write.apply());
    variables.enqueue(async () => {
      const saved = await send('saveChat', {
        epoch: bootstrap.epoch, expected_transcript: messagesApi.transcript(),
        changes: changesForCore(),
      });
      writes.forEach((write: any) => write.accept(saved[write.id]));
    });
    return true;
  }
  const flush = variables.flush;
  variables.flush = async () => {
    persist();
    do { await flush(); } while (persist());
  };
  return {
    get chat() {
      variables.ensureReady();
      return chat;
    },
    saveChat: () => variables.flush(),
    hasPendingWrites: () => variables.prepareMutableMessageWrites().length > 0,
  };
}
