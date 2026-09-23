import { eventSource, awaitHistoryGate, closeHistoryGate, openHistoryGate } from './host';
import type { HistoryGate } from './host';
import { createPromptHook } from './prompt_hook';
export const builtin_prompt_default_order = [
  'world_info_before', 'persona_description', 'char_description', 'char_personality',
  'scenario', 'world_info_after', 'dialogue_examples', 'chat_history', 'user_input',
];
let nextRunId = 0;
type Entry = {
  id: string; runId: string; text: string; stream: boolean; silence: boolean; stopped: boolean;
  coreRequested: boolean; coreAccepted: boolean; cancelSent: boolean; gate?: HistoryGate;
  resolve: (text: string) => void; reject: (error: Error) => void;
  finalText?: string;
};
export function createGenerations(
  send: (method: string, args?: any) => Promise<any>,
  flush: () => Promise<void>, epoch: string,
  report: (error: Error) => void,
  prepareInput: (input: string) => Promise<string>,
  prepareHistory: (input: string, order: any[], stopped: () => boolean, generate: (plan: any) => Promise<any>, preparation?: any) => Promise<void>,
  prepareOutput: (text: string, delta: string, final: boolean) => any,
) {
  const active = new Map<string, Entry>();
  let disconnectedError: Error | undefined;
  const completePrompt = createPromptHook(send, flush, epoch);
  // A generation ends when its terminal event arrives, which can happen while
  // its history preparation is still suspended in an awaited listener. The gate
  // then has no reader left and must stop being a barrier, or the prompt parked
  // on it waits for a listener that may never return while the host keeps
  // refreshing. The gate travels with the entry, so a generation that reuses
  // this id later owns a gate of its own. See `closeHistoryGate`.
  function end(entry: Entry) {
    if (active.get(entry.id) === entry) active.delete(entry.id);
    closeHistoryGate(entry.gate);
  }
  function cancel(entry: Entry) {
    if (entry.cancelSent) return;
    entry.cancelSent = true;
    send('stopGeneration', { generation_id: entry.id, run_id: entry.runId }).catch(report);
  }
  function stopGenerationById(id: string) {
    const entry = active.get(id);
    if (!entry || entry.stopped) return false;
    entry.stopped = true;
    entry.reject(new Error('generation_cancelled'));
    if (!entry.coreRequested) end(entry);
    else if (entry.coreAccepted) cancel(entry);
    void eventSource.emit('generation_stopped', id);
    return true;
  }
  function stopAllGeneration() {
    for (const id of active.keys()) stopGenerationById(id);
    return true;
  }
  function failOutput(entry: Entry, error: Error) {
    if (active.get(entry.id) !== entry) return;
    end(entry);
    if (!entry.stopped) send('output', {epoch, command:{operation:'fail', generation_id:entry.id,
      run_id:entry.runId, unsupported:error.message.startsWith('tavern_unsupported')}}).catch(report);
    entry.reject(entry.stopped ? new Error('generation_cancelled') : error);
  }
  function publishOutput(entry: Entry, delta: string, final: boolean) {
    const result = prepareOutput(entry.text, delta, final);
    result.committed.catch((error: Error) => failOutput(entry, error));
    if (result.error) return result.committed;
    if (final) entry.finalText = result.final_text;
    void eventSource.emit('js_stream_token_received_fully', entry.text, entry.id);
    if (!entry.stopped && active.get(entry.id) === entry) {
      void eventSource.emit('js_stream_token_received_incrementally', result.incremental, entry.id);
    }
    return result.committed;
  }
  async function generate(options: any = {}, raw = false): Promise<string> {
    if (disconnectedError) throw disconnectedError;
    if (!options || typeof options !== 'object' || Array.isArray(options)) {
      throw new Error('tavern_unsupported: generate options');
    }
    const allowed = ['generation_id', 'user_input', 'should_stream', 'should_silence', 'max_chat_history', 'overrides', ...(raw ? ['ordered_prompts'] : ['preset_name'])];
    for (const key of Object.keys(options)) {
      if (!allowed.includes(key)) throw new Error(`tavern_unsupported: generate.${key}`);
    }
    if ((options.user_input !== undefined && typeof options.user_input !== 'string') ||
        ['should_stream', 'should_silence'].some(key => options[key] !== undefined && typeof options[key] !== 'boolean')) {
      throw new Error('tavern_unsupported: invalid generate option type');
    }
    if (!raw && options.preset_name !== undefined && options.preset_name !== 'in_use') throw new Error('tavern_unsupported: named preset generation');
    if (raw && options.ordered_prompts !== undefined && !Array.isArray(options.ordered_prompts)) {
      throw new Error('tavern_unsupported: generateRaw ordered_prompts must be an array');
    }
    if (options.max_chat_history !== undefined && options.max_chat_history !== 'all' &&
        (typeof options.max_chat_history !== 'number' || !Number.isFinite(options.max_chat_history))) throw new Error('tavern_invalid_history_limit');
    const preparation = JSON.parse(JSON.stringify({
      max_chat_history: typeof options.max_chat_history === 'number' ? options.max_chat_history : undefined,
      overrides: options.overrides,
    }));
    if (options.overrides !== undefined) {
      const overrides = options.overrides;
      if (!overrides || typeof overrides !== 'object' || Array.isArray(overrides)) throw new Error('tavern_invalid_overrides');
      for (const key of Object.keys(overrides)) {
        if (!['char_description', 'char_personality', 'persona_description', 'scenario', 'dialogue_examples', 'chat_history', 'world_info_before', 'world_info_after'].includes(key)) throw new Error(`tavern_unsupported: override ${key}`);
        if (key !== 'chat_history' && typeof overrides[key] !== 'string') throw new Error('tavern_invalid_overrides');
      }
      const history = overrides.chat_history;
      if (history !== undefined) {
        if (!history || typeof history !== 'object' || Array.isArray(history)) throw new Error('tavern_invalid_history_override');
        for (const key of Object.keys(history)) if (!['prompts','with_depth_entries','author_note'].includes(key)) throw new Error(`tavern_unsupported: history override ${key}`);
        if (history.author_note !== undefined && history.author_note !== '') throw new Error('tavern_unsupported: author note override');
        if (history.with_depth_entries !== undefined && typeof history.with_depth_entries !== 'boolean') throw new Error('tavern_invalid_history_override');
        if (history.prompts !== undefined && (!Array.isArray(history.prompts) || history.prompts.some((message: any) =>
          !message || Object.keys(message).some(key => !['role','content'].includes(key)) ||
          !['system','user','assistant'].includes(message.role) || typeof message.content !== 'string'))) throw new Error('tavern_invalid_history_override');
      }
    }
    const order = raw ? JSON.parse(JSON.stringify(options.ordered_prompts ?? builtin_prompt_default_order)) : undefined;
    const input = options.user_input ?? '';
    const id = options.generation_id ?? crypto.randomUUID();
    if (typeof id !== 'string' || !id || active.has(id)) throw new Error('tavern_generation_id_conflict');
    return new Promise((resolve, reject) => {
      const entry: Entry = {
        id, runId: `${epoch}:${++nextRunId}:${globalThis.crypto?.randomUUID?.() ?? Math.random().toString(36).slice(2)}`,
        text: '', stream: options.should_stream ?? false,
        silence: options.should_silence ?? false, stopped: false, coreRequested: false, coreAccepted: false, cancelSent: false, resolve, reject,
      };
      active.set(id, entry);
      (async () => {
        try {
          const prepared = await prepareInput(input);
          if (disconnectedError) throw disconnectedError;
          await flush();
          if (disconnectedError) throw disconnectedError;
          if (entry.stopped) throw new Error('generation_cancelled');
          await eventSource.emit('GENERATION_AFTER_COMMANDS', 'normal', {}, false);
          if (disconnectedError) throw disconnectedError;
          await flush();
          if (disconnectedError) throw disconnectedError;
          if (entry.stopped) throw new Error('generation_cancelled');
          const dispatch = (history_plan?: any) => {
            if (disconnectedError) return Promise.reject(disconnectedError);
            if (entry.stopped || active.get(id) !== entry) return Promise.reject(new Error('generation_cancelled'));
            entry.coreRequested = true;
            return send('generate', {
              epoch, generation_id: id, run_id: entry.runId, user_input: prepared, should_silence: entry.silence, prompt_hook: true, input_prepared: true, preparation,
              output_hook: entry.stream,
              ...(raw ? { ordered_prompts: order } : {}),
              ...(history_plan ? { history_plan } : {}),
            });
          };
          entry.gate = openHistoryGate();
          try {
            await prepareHistory(prepared, order, () => entry.stopped, dispatch, preparation);
          } finally {
            // Element macros, the accepted variable effects and the awaited
            // WORLD_INFO_ACTIVATED listeners of this preparation are all done.
            closeHistoryGate(entry.gate);
          }
          if (active.get(id) === entry && !entry.coreAccepted) {
            entry.coreAccepted = true;
            if (entry.stopped) cancel(entry);
          }
        } catch (error) {
          if (active.get(id) === entry) end(entry);
          reject(error);
        }
      })();
    });
  }
  function onEvent(event: any) {
    const entry = active.get(event.generation_id);
    if (!entry) return;
    switch (event.type) {
      case 'history_prepared':
        entry.coreAccepted = true;
        if (entry.stopped) cancel(entry);
        break;
      case 'prompt':
        entry.coreAccepted = true;
        if (entry.stopped) { cancel(entry); return; }
        void (async () => {
          try {
            await awaitHistoryGate(entry.gate);
            await completePrompt(event, () => entry.stopped || active.get(entry.id) !== entry);
          } catch (error) {
            if (active.get(entry.id) !== entry) return;
            end(entry);
            cancel(entry);
            entry.reject(entry.stopped ? new Error('generation_cancelled') : error);
          }
        })();
        break;
      case 'started':
        entry.coreAccepted = true;
        if (entry.stopped) { cancel(entry); return; }
        void eventSource.emit('js_generation_started', entry.id);
        break;
      case 'delta':
        if (entry.stopped) return;
        entry.text += event.text;
        if (entry.stream) {
          try { publishOutput(entry, event.text, false); }
          catch (error) { failOutput(entry, error); }
        }
        break;
      case 'output_finished':
        if (entry.stopped) return;
        void (async () => {
          try {
            const delta = event.text.slice(entry.text.length);
            entry.text = event.text;
            await publishOutput(entry, delta, true);
            await flush();
            if (entry.stopped || active.get(entry.id) !== entry) return;
            await send('output', {epoch, command:{operation:'finish', generation_id:entry.id, request_id:event.request_id}});
          } catch (error) { failOutput(entry, error); }
        })();
        break;
      case 'completed': {
        end(entry);
        if (entry.stopped) { entry.reject(new Error('generation_cancelled')); return; }
        if (entry.stream && entry.finalText === undefined) {
          entry.reject(new Error('tavern_protocol_error: output cleanup was not acknowledged'));
          return;
        }
        const result = { message: entry.stream ? entry.finalText : event.text };
        // Upstream dispatch is intentionally not awaited: the first synchronous
        // before_end listener can change non-stream output; later async work cannot.
        void eventSource.emit('js_generation_before_end', result, entry.id);
        void eventSource.emit('js_generation_ended', entry.stream ? entry.finalText : result.message, entry.id);
        entry.resolve(entry.stream ? event.text : result.message);
        break;
      }
      case 'failed':
        end(entry);
        entry.reject(new Error(entry.stopped ? 'generation_cancelled' : event.message || event.code));
        break;
      default: throw new Error(`tavern_protocol_error: generation event ${event.type}`);
    }
  }
  return {
    api: { generate: (options?: any) => generate(options), generateRaw: (options?: any) => generate(options, true),
      stopGenerationById, stopAllGeneration }, onEvent,
    disconnect(error: Error) {
      disconnectedError = error;
      for (const entry of active.values()) {
        closeHistoryGate(entry.gate);
        entry.reject(error);
      }
      active.clear();
    },
    stopBound() { for (const entry of active.values()) if (!entry.silence) stopGenerationById(entry.id); },
  };
}
