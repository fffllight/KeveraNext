import { eventSource } from './host';

function assertCorePayloadSize(value: any) {
  if (new TextEncoder().encode(JSON.stringify(value)).length > 10 * 1024 * 1024) {
    throw new Error('prompt_expansion_limit');
  }
}

export function createMessages(snapshot: any, variables: any, send: (method: string, args: any) => Promise<any>, refresh: (indices: number[], mode: string) => Promise<void>, lodash: any) {
  const messages = snapshot.messages;
  let transcript = snapshot.transcript;
  function getChatMessages(range: string | number, options: any = {}) {
    variables.ensureReady();
    for (const key of Object.keys(options)) {
      if (!['role', 'hide_state', 'include_swipes'].includes(key)) throw new Error(`tavern_unsupported: getChatMessages.${key}`);
    }
    if ((options.role !== undefined && !['all', 'user', 'assistant', 'system'].includes(options.role)) ||
        (options.hide_state !== undefined && !['all', 'hidden', 'unhidden'].includes(options.hide_state)) ||
        (options.include_swipes !== undefined && typeof options.include_swipes !== 'boolean')) {
      throw new Error('tavern_invalid_message_query');
    }
    const expression = String(range).replaceAll('{{lastMessageId}}', String(messages.length - 1));
    if (expression.includes('{{')) throw new Error('tavern_unsupported: message range macro');
    const matched = /^(-?\d+)(?:-(-?\d+))?$/.exec(expression);
    if (!matched || !messages.length) return [];
    const normalize = (value: number) => value < 0 ? messages.length + value : value;
    const ends = [normalize(Number(matched[1])), normalize(Number(matched[2] ?? matched[1]))].sort((a,b) => a-b);
    const first = Math.max(0, ends[0]);
    const last = Math.min(messages.length - 1, ends[1]);
    const output = [];
    for (let index = first; index <= last; index++) {
      const message = messages[index];
      if (options.role && options.role !== 'all' && options.role !== message.role) continue;
      if (options.hide_state && options.hide_state !== 'all' && (options.hide_state === 'hidden') !== message.is_hidden) continue;
      const data = variables.api.getVariables({ type: 'message', message_id: index });
      const swipes = [...message.swipes]; swipes[message.swipe_id] = message.text;
      const swipes_data = message.swipe_ids.map((id: string) => variables.mutableMessageVariables(id) ?? {});
      const common = { message_id: index, name: message.name, role: message.role,
        is_hidden: message.is_hidden, swipe_id: message.swipe_id, swipes, swipes_data };
      output.push(options.include_swipes ? {
        ...common, swipes_info: swipes.map(() => ({})),
      } : { ...common, message: message.text, data, extra: message.extra });
    }
    return lodash.cloneDeep(output);
  }
  async function setChatMessages(changes: any[], options: any = {}) {
    variables.ensureReady();
    for (const key of Object.keys(options)) {
      if (key !== 'refresh') throw new Error(`tavern_unsupported: setChatMessages.${key}`);
    }
    const { refresh: mode = 'affected' } = options;
    if (!Array.isArray(changes) || !['none', 'affected', 'all'].includes(mode)) throw new Error('tavern_unsupported: setChatMessages options');
    const merged = new Map<number, any>();
    for (const change of changes) {
      const messageId = change?.message_id;
      if (!Number.isInteger(messageId)) throw new TypeError('tavern_message_out_of_range');
      for (const key of Object.keys(change)) {
        if (!['message_id', 'message', 'data', 'swipes_data'].includes(key)) throw new Error(`tavern_unsupported: setChatMessages.${key}`);
      }
      const index = messageId < 0 ? messages.length + messageId : messageId;
      if (index < 0 || index >= messages.length) continue; // Upstream ignores absent targets.
      const captured = { ...merged.get(index), ...change, message_id: messageId };
      if (captured.message !== undefined && typeof captured.message !== 'string') throw new TypeError('tavern_message_must_be_string');
      merged.set(index, captured);
    }
    // Validate every variable object before any local change; persist the batch atomically.
    const prepared = [...merged].sort(([a], [b]) => a-b).map(([index, change]) => {
      const message = messages[index];
      // Upstream uses the ordinary branch whenever message or data is present.
      const swiped = !Object.hasOwn(change, 'message') && !Object.hasOwn(change, 'data') && change.swipes_data !== undefined;
      if (swiped && (!Array.isArray(change.swipes_data) || change.swipes_data.length !== message.swipe_ids.length)) {
        throw new Error('tavern_unsupported: setChatMessages swipe count change');
      }
      return {
        index, message, text: change.message,
        write: change.data !== undefined ? variables.prepareWrite(change.data, { type: 'message', message_id: index }) : undefined,
        swipes: swiped ? message.swipe_ids.map((id: string, i: number) => ({id, write:variables.prepareMessageWrite(id, change.swipes_data[i])})) : [],
      };
    });
    const changesForCore = (forSize = false) => prepared.map(item => ({
      id: item.message.id, text: item.text,
      variables: item.write?.[forSize ? 'sizeCommand' : 'command'](),
      swipe_variables:item.swipes.length ? item.swipes.map((swipe: any) => swipe.write[forSize ? 'sizeCommand' : 'command']()) : undefined,
    }));
    // Core caps the serialized batch. Check before the optimistic message and
    // variable writes; a rejected queued request would block later writes.
    assertCorePayloadSize(changesForCore(true));
    for (const item of prepared) {
      if (item.text !== undefined) item.message.text = item.text;
      item.write?.apply();
      for (const swipe of item.swipes) swipe.write.apply();
    }
    await variables.enqueue(async () => {
      const result = await send('setMessages', {
        epoch: snapshot.epoch, expected_transcript: transcript,
        changes: changesForCore(),
      });
      transcript = result.transcript;
      for (const item of prepared) {
        item.write?.accept(result.updated_variables[item.message.id]);
        for (const swipe of item.swipes) swipe.write.accept(result.updated_variables[swipe.id]);
      }
    });
    await refresh(prepared.filter(item => messages[item.index]?.id === item.message.id).map(item => item.index), mode);
  }
  async function createChatMessages(creating: any[], options: any = {}) {
    variables.ensureReady();
    const { refresh: mode = 'affected', insert_at, insert_before = 'end' } = options;
    for (const key of Object.keys(options)) {
      if (!['refresh', 'insert_at', 'insert_before'].includes(key)) throw new Error(`tavern_unsupported: createChatMessages.${key}`);
    }
    if ((insert_at !== undefined && insert_at !== 'end') || insert_before !== 'end') {
      throw new Error('tavern_unsupported: createChatMessages insertion position');
    }
    if (!Array.isArray(creating) || !['none', 'affected', 'all'].includes(mode)) throw new TypeError('tavern_invalid_message_creation');
    const captured = creating.map(item => {
      if (!item || !['user', 'assistant', 'system'].includes(item.role) || typeof item.message !== 'string') throw new TypeError('tavern_invalid_message_creation');
      for (const key of Object.keys(item)) {
        if (!['role', 'message', 'data', 'is_hidden'].includes(key)) throw new Error(`tavern_unsupported: createChatMessages.${key}`);
      }
      if (item.is_hidden !== undefined && item.is_hidden !== false) throw new Error('tavern_unsupported: hidden messages');
      const data = item.data;
      if (data !== undefined && !lodash.isPlainObject(data)) throw new TypeError('tavern_variables_must_be_object');
      const projected = JSON.parse(JSON.stringify({ role: item.role, message: item.message, data }));
      if (!['user', 'assistant', 'system'].includes(projected.role) || typeof projected.message !== 'string') {
        throw new TypeError('tavern_invalid_message_creation');
      }
      if (data !== undefined && !lodash.isPlainObject(projected.data)) throw new TypeError('tavern_variables_must_be_object');
      return projected;
    });
    assertCorePayloadSize(captured);
    let first = 0;
    let createdIds: string[] = [];
    await variables.enqueue(async () => {
      const saved = await send('createMessages', { epoch: snapshot.epoch, expected_transcript: transcript, messages: captured });
      first = messages.length;
      createdIds = saved.messages.map((message: any) => message.id);
      // Merge only new UUIDs: a receipt must not overwrite later optimistic writes
      // to existing message/chat variables or text.
      variables.appendSnapshots(saved.variables);
      messages.push(...saved.messages);
      transcript = saved.transcript;
    });
    const indices = createdIds.map((_, index: number) => first + index);
    if (mode === 'affected') {
      for (const [offset, originalIndex] of indices.entries()) {
        const id = createdIds[offset];
        const currentIndex = () => messages[originalIndex]?.id === id ? originalIndex :
          messages.findIndex((message: any) => message.id === id);
        let index = currentIndex();
        if (index < 0) continue;
        await eventSource.emit(messages[index].role === 'user' ? 'message_sent' : 'message_received', index, 'extension');
        index = currentIndex();
        if (index < 0) continue;
        await refresh([index], 'affected');
      }
    } else {
      await refresh(indices, mode);
    }
  }
  return { getChatMessages, setChatMessages, createChatMessages, transcript: () => transcript,
    replaceSnapshot: (incoming: any) => {
      if (snapshot.epoch !== incoming.epoch) throw new Error('tavern_conflict: runtime epoch changed');
      messages.splice(0, messages.length, ...incoming.messages);
      transcript = incoming.transcript;
    },
  };
}
