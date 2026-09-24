import { eventSource, awaitHistoryGate, closeHistoryGate, openHistoryGate } from './host';
import type { HistoryGate } from './host';
import { createPromptHook } from './prompt_hook';

// Normal generation remains owned by the native Core session. Only prompt
// preparation receipts, the shared prompt callback and the terminal result
// cross this Web boundary.
export function createSlash(send: Function, flush: Function, epoch: string, refresh: Function, report: Function, prepareHistory: Function) {
  // `failure` is a prompt callback that failed before Core could answer; it is
  // the real cause of the cancellation it forced on the native generation.
  const active = new Map<string, { resolve: (receipt: any) => void; settled: boolean; disconnected?: boolean; gate?: HistoryGate; failure?: Error }>();
  let disconnectedError: Error | undefined;
  // A shared pending promise would retain each completed trigger's race reaction until disconnect.
  const disconnectWaiters = new Set<(error: Error) => void>();
  const ensureConnected = () => { if (disconnectedError) throw disconnectedError; };
  // Logical `/trigger` tasks. A task holds the variable queue from the moment
  // its history preparation starts until its final refresh has read the Core
  // snapshot, and every host refresh in that window would wait on that same
  // queue. Prompt receipts, cancellations and disconnect receipts travel over
  // this boundary too, but they are not tasks and must not delay a refresh.
  const tasks = new Set<string>();
  // A task can end — terminal receipt, cancellation, disconnect — while its
  // history preparation is still suspended in an awaited listener. Nothing is
  // left to read that preparation's effects, so the terminal releases what the
  // preparation would otherwise release much later: the gate a prompt callback
  // is parked on, and the host's refresh guard. The preparation itself keeps
  // running; its continuation can no longer start a prompt callback, and the
  // guard it still thinks it holds is already gone.
  //
  // Cleanup is idempotent because every one of those paths runs it, and the
  // command's own wait is raced against the terminal rather than chained after
  // the preparation. A promise that is already running cannot be abandoned, but
  // the caller of `/trigger await=true` must still learn that the task is over
  // while the listener the preparation is parked on never returns; what remains
  // of the preparation afterwards is only a continuation with nothing to do.
  const endTask = (trigger_id: string, pending: { gate?: HistoryGate }) => {
    closeHistoryGate(pending.gate);
    tasks.delete(trigger_id);
  };
  // The render of the message a terminal receipt names, for the case where the
  // task ended before its preparation returned. The command cannot await it:
  // every read in the host starts by flushing the variable queue, and the dead
  // preparation may still hold that queue. Its failure is reported like any
  // other background work of this command.
  const deferReceiptRender = (receipt: any) => {
    if (!receipt.assistant_message_id) return;
    void Promise.resolve(refresh(receipt.assistant_message_id)).catch(report);
  };
  const completePrompt = createPromptHook(send, flush, epoch);
  const triggerSlash = async (command: string): Promise<string> => {
    if (typeof command !== 'string') throw new TypeError('tavern_unsupported: slash command must be text');
    const match = /^\s*\/trigger(?:\s+await=(true|false|on|off|yes|no|1|0))?\s*$/i.exec(command);
    if (!match) throw new Error('tavern_unsupported: slash command');
    const execute = async () => {
      await new Promise(resolve => setTimeout(resolve, 1));
      ensureConnected();
      await flush();
      ensureConnected();
      await eventSource.emit('generation_started', 'normal', {
        automatic_trigger:undefined,force_name2:undefined,quiet_prompt:undefined,quietToLoud:undefined,
        skipWIAN:undefined,force_chid:undefined,signal:undefined,quietImage:undefined,
      }, false);
      ensureConnected();
      await flush();
      ensureConnected();
      await eventSource.emit('GENERATION_AFTER_COMMANDS', 'normal', {}, false);
      ensureConnected();
      await flush();
      ensureConnected();
      const trigger_id = crypto.randomUUID();
      const pending = { resolve: (_receipt: any) => {}, settled: false, disconnected: false, gate: undefined as HistoryGate | undefined, failure: undefined as Error | undefined };
      const terminal = new Promise<any>(resolve => { pending.resolve = resolve; active.set(trigger_id, pending); });
      let accepted = false;
      // The terminal receipt, a disconnect and the preparation's own failure all
      // answer the same question, so they settle through one check.
      const settle = (receipt: any): string => {
        if (pending.failure) throw pending.failure;
        if (receipt.code) throw new Error(`${receipt.code}: ${receipt.message ?? receipt.code}`);
        return '';
      };
      let ended = false;
      let skipRefresh = false;
      try {
        tasks.add(trigger_id);
        pending.gate = openHistoryGate();
        let preparationError: unknown;
        let prepared = false;
        const preparation = (async () => {
          try {
            await prepareHistory('', undefined, () => false,
              async (history_plan: any) => {
                // A preparation that outlived its task must not start a native
                // generation no one is watching. The `() => false` stop check
                // above is unchanged: it keeps this transaction committing the
                // variable effects the preparation had already applied.
                if (pending.settled) throw new Error('generation_cancelled');
                const receipt = await send('trigger', { epoch, trigger_id, history_plan });
                accepted = true;
                return receipt;
              });
            prepared = true;
          } catch (error) {
            // Recorded, not rethrown: by the time a late preparation fails, the
            // terminal has already answered the caller, so there is no reader
            // left for this failure (a send on a disconnected bridge, or the
            // dispatch guard above when the task was already over).
            preparationError = error;
          } finally {
            // Element macros, the accepted variable effects and the awaited
            // WORLD_INFO_ACTIVATED listeners of this preparation are all done.
            closeHistoryGate(pending.gate);
          }
        })();
        const outcome = await Promise.race([
          preparation.then(() => ({ ended: false as const })),
          terminal.then(receipt => ({ ended: true as const, receipt })),
        ]);
        if (outcome.ended) {
          // The task ended while its preparation was still suspended. The
          // terminal already released the refresh guard, and the command must
          // not wait on anything the dead task still holds — a preparation
          // parked inside the variable queue would pin this answer through the
          // flush that every read starts with. It answers now.
          ended = true;
          // The one read that still belongs to this task is the render of the
          // message the receipt names: the trigger's own message is the only
          // copy in the Web realm. It is not awaited here, and a receipt that
          // names no message — a plain cancellation, a disconnect — reads
          // nothing at all.
          if (!pending.disconnected) deferReceiptRender(outcome.receipt);
          return settle(outcome.receipt);
        }
        if (!prepared) throw preparationError;
        const receipt = await terminal;
        if (receipt.code && !receipt.assistant_message_id) {
          // There is no message to render; a failing snapshot read must not
          // replace the native terminal error or delay the waiting caller.
          skipRefresh = true;
          return settle(receipt);
        }
        // The task renders its own message while it still owns the guard, and a
        // disconnected host has no bridge left to answer that read.
        if (!pending.disconnected) await refresh(receipt.assistant_message_id);
        return settle(receipt);
      } finally {
        active.delete(trigger_id);
        tasks.delete(trigger_id);
        // The read in the finally is the ordinary snapshot read; a task ended by
        // a terminal or a disconnect owns no read at all.
        if (accepted && !ended && !pending.disconnected && !skipRefresh) await refresh();
      }
    };
    let rejectOnDisconnect!: (error: Error) => void;
    const disconnected = new Promise<never>((_, reject) => {
      rejectOnDisconnect = reject;
      if (disconnectedError) reject(disconnectedError);
      else disconnectWaiters.add(reject);
    });
    const running = Promise.race([execute(), disconnected]).finally(() => disconnectWaiters.delete(rejectOnDisconnect));
    if (['true', 'on', 'yes', '1'].includes(match[1]?.toLowerCase())) return running;
    void running.catch(report);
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
        endTask(event.trigger_id, pending);
        pending.resolve(event);
        return;
      }
      if (event.type !== 'prompt') return;
      const pending = active.get(event.trigger_id);
      if (!pending || pending.settled) return;
      void (async () => {
        try {
          await awaitHistoryGate(pending.gate);
          await completePrompt(event, () => pending.settled);
        } catch (error) {
          if (pending.settled) return;
          pending.failure = error as Error;
          // Core is parked on this callback: cancelling the native generation is
          // what releases its wait.
          const releaseFailedCancellation = () => {
            if (pending.settled) return;
            // The bridge could not confirm cancellation. Release the Web task
            // with the original prompt failure instead of waiting indefinitely.
            pending.settled = true;
            endTask(event.trigger_id, pending);
            pending.resolve({ code: 'generation_cancelled' });
          };
          try {
            const receipt = await send('cancelTrigger', { generation_id: event.generation_id });
            if (receipt?.cancelled === false) releaseFailedCancellation();
          } catch (cancelError) {
            releaseFailedCancellation();
            report(cancelError);
          }
        }
      })();
    },
    disconnect(error: Error) {
      if (!disconnectedError) {
        disconnectedError = new Error('tavern_disconnected');
        for (const reject of disconnectWaiters) reject(disconnectedError);
        disconnectWaiters.clear();
      }
      for (const [trigger_id, pending] of active) {
        pending.settled = true;
        // A disconnected host is not asked to render or to read a snapshot.
        pending.disconnected = true;
        endTask(trigger_id, pending);
        pending.resolve({ code: 'tavern_disconnected', message: error.message });
      }
      active.clear();
    },
  };
}
