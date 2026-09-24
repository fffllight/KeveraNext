import { eventSource } from './host';

const sampling_keys = ['temperature', 'top_p', 'frequency_penalty', 'presence_penalty', 'max_tokens'];
const settings_keys = ['model', 'stream', 'tools', ...sampling_keys];
let nextSourceKey = 0;

// A helper `generate`/`generateRaw` request and a native `/trigger` session both
// hand their assembled prompt to the same GENERATE_AFTER_DATA listeners (the
// built-in macro-like expansion registers itself there) followed by the real
// request data through CHAT_COMPLETION_SETTINGS_READY. Rust remains the owner of
// the request: this only runs the Web callbacks and returns what they changed,
// which Core revalidates before the provider call.
export function createPromptHook(send: (method: string, args?: any) => Promise<any>, flush: () => Promise<void>, epoch: string) {
  return async function completePrompt(event: any, stopped: () => boolean): Promise<void> {
    // A callback whose task ended while it waited for the history gate must not
    // run the listeners at all: their macro expansion and variable writes would
    // be attributed to a generation that is already over, and Core is no longer
    // waiting for this answer. Checked before the listeners rather than only
    // before the reply, because the listeners are the side effect.
    if (stopped()) return;
    const sources = new WeakMap<object, number>();
    // The enumerable token follows messages through common JSON/spread cloning
    // in listener scripts. Its key is unique to this callback and is removed
    // before the prompt crosses back into Core.
    const sourceKey = `__kevera_prompt_source_${++nextSourceKey}`;
    const originalMessages: any[] = [];
    event.data.prompt.forEach((message: any, index: number) => {
      if (message && typeof message === 'object') {
        sources.set(message, index);
        message[sourceKey] = index;
        originalMessages.push(message);
      }
    });
    try {
      await eventSource.emit('generate_after_data', event.data, false);
      // A listener of this stage can hold the callback past the end of its task:
      // the terminal or the disconnect that ends the task releases Core's wait
      // without waiting for that listener to return. Entering the next stage would
      // run user listeners — and commit the variable writes they make — for a
      // generation that is already over.
      if (stopped()) return;
      const settings = event.settings ?? {};
      // The generate_data shape listeners expect, limited to values Core owns.
      // Provider wire fields Core cannot honour are absent rather than faked.
      const generate_data: any = {
        messages: event.data.prompt, model: settings.model, stream: settings.stream,
        // The tools Core's runtime resolved for this request, in the ST wire shape.
        tools: settings.tools ?? [],
      };
      for (const key of sampling_keys) generate_data[key] = settings.sampling?.[key] ?? null;
      await eventSource.emit('chat_completion_settings_ready', generate_data);
      // Same rule for the flush that commits these listeners' writes and for the
      // reply to Core: both are work of a task that may already be over.
      if (stopped()) return;
      const validate = () => {
        for (const key of Object.keys(generate_data)) {
          if (key !== 'messages' && !settings_keys.includes(key)) {
            throw new Error(`tavern_unsupported: chat completion setting ${key}`);
          }
        }
        if (generate_data.model !== settings.model || generate_data.stream !== settings.stream) {
          throw new Error('tavern_unsupported: chat completion model or stream override');
        }
        if (!Array.isArray(generate_data.messages)) throw new Error('tavern_invalid_prompt_messages');
        if (!Array.isArray(generate_data.tools)) throw new Error('tavern_unsupported: chat completion tools must be an array');
        for (const key of sampling_keys) {
          const value = generate_data[key];
          if (value != null && (typeof value !== 'number' || !Number.isFinite(value))) {
            throw new Error('tavern_invalid_prompt_sampling');
          }
        }
      };
      validate();
      await flush();
      if (stopped()) return;
      // A listener can retain this object and change it while the flush yields.
      validate();
      const seenSources = new Set<number>();
      const source_indices = generate_data.messages.map((message: any) => {
        const index = message && typeof message === 'object'
          ? sources.get(message) ?? message[sourceKey] : undefined;
        if (!Number.isInteger(index) || index < 0 || index >= originalMessages.length || seenSources.has(index)) return null;
        seenSources.add(index);
        return index;
      });
      const prompt = generate_data.messages.map((message: any) => {
        if (!message || typeof message !== 'object') return message;
        const clean = { ...message };
        delete clean[sourceKey];
        return clean;
      });
      await send('completePrompt', {
        epoch, generation_id: event.generation_id, request_id: event.request_id,
        data: {
          prompt,
          source_indices,
          sampling: Object.fromEntries(sampling_keys.map(key => [key, generate_data[key] ?? null])),
          tools: generate_data.tools,
        },
      });
    } finally {
      for (const message of originalMessages) delete message[sourceKey];
    }
  };
}
