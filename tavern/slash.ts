import { eventSource, awaitHistoryGate, closeHistoryGate, openHistoryGate } from './host';
import { createPromptHook } from './prompt_hook';

// Normal generation remains owned by the native Core session. Only prompt
// preparation receipts, the shared prompt callback and the terminal result
// cross this Web boundary.
export function createSlash(send: Function, flush: Function, epoch: string, refresh: Function, report: Function, prepareHistory: Function) {
  // `failure` is a prompt callback that failed before Core could answer; it is
  // the real cause of the cancellation it forced on the native generation.
  const active = new Map<string, { resolve: (receipt: any) => void; settled: boolean; failure?: Error }>();
  // Logical `/trigger` tasks. A task holds the variable queue from the moment
  // its history preparation starts until its final refresh has read the Core
  // snapshot, and every host refresh in that window would wait on that same
  // queue. Prompt receipts, cancellations and disconnect receipts travel over
  // this boundary too, but they are not tasks and must not delay a refresh.
  const tasks = new Set<string>();
  const completePrompt = createPromptHook(send, flush, epoch);
  const triggerSlash = async (command: string): Promise<string> => {
    if (typeof command !== 'string') throw new TypeError('tavern_unsupported: slash command must be text');
    const match = /^\s*\/trigger(?:\s+await=(true|false|on|off|yes|no|1|0))?\s*$/i.exec(command);
    if (!match) throw new Error('tavern_unsupported: slash command');
    const execute = async () => {
      await new Promise(resolve => setTimeout(resolve, 1));
      await flush();
      await eventSource.emit('generation_started', 'normal', {
        automatic_trigger:undefined,force_name2:undefined,quiet_prompt:undefined,quietToLoud:undefined,
        skipWIAN:undefined,force_chid:undefined,signal:undefined,quietImage:undefined,
      }, false);
      await flush();
      await eventSource.emit('GENERATION_AFTER_COMMANDS', 'normal', {}, false);
      await flush();
      const trigger_id = crypto.randomUUID();
      const pending = { resolve: (_receipt: any) => {}, settled: false, failure: undefined as Error | undefined };
      const terminal = new Promise<any>(resolve => { pending.resolve = resolve; active.set(trigger_id, pending); });
      let accepted = false;
      try {
        tasks.add(trigger_id);
        openHistoryGate(trigger_id);
        try {
          await prepareHistory('', undefined, () => false,
            async (history_plan: any) => {
              const receipt = await send('trigger', { epoch, trigger_id, history_plan });
              accepted = true;
              return receipt;
            });
        } finally {
          // Element macros, the accepted variable effects and the awaited
          // WORLD_INFO_ACTIVATED listeners of this preparation are all done.
          closeHistoryGate(trigger_id);
        }
        const receipt = await terminal;
        // Rendered while the task still owns the guard, so its own message is
        // not skipped; the read after `tasks.delete` is an ordinary refresh.
        await refresh(receipt.assistant_message_id);
        if (pending.failure) throw pending.failure;
        if (receipt.code) throw new Error(`${receipt.code}: ${receipt.message ?? receipt.code}`);
        return '';
      } finally {
        active.delete(trigger_id);
        tasks.delete(trigger_id);
        closeHistoryGate(trigger_id);
        if (accepted) await refresh();
      }
    };
    if (['true', 'on', 'yes', '1'].includes(match[1]?.toLowerCase())) return execute();
    void execute().catch(report);
    return '';
  };
  return {
    api: { triggerSlash, triggerSlashWithResult: triggerSlash },
    // The host skips its own refreshes while a trigger task is live.
    activeTriggers: () => tasks.size,
    onEvent(event: any) {
      if (event.type === 'trigger_result') {
        const pending = active.get(event.trigger_id);
        if (!pending) return;
        pending.settled = true;
        pending.resolve(event);
        return;
      }
      if (event.type !== 'prompt') return;
      const pending = active.get(event.trigger_id);
      if (!pending || pending.settled) return;
      void (async () => {
        try {
          await awaitHistoryGate(event.trigger_id);
          await completePrompt(event, () => pending.settled);
        } catch (error) {
          if (pending.settled) return;
          pending.failure = error as Error;
          // Core is parked on this callback: cancelling the native generation is
          // what releases its wait.
          await send('cancelTrigger', { generation_id: event.generation_id }).catch(report);
        }
      })();
    },
    disconnect(error: Error) {
      for (const pending of active.values()) {
        pending.settled = true;
        pending.resolve({ code: 'tavern_disconnected', message: error.message });
      }
      active.clear();
    },
  };
}
