import { eventSource } from './host';

// Normal generation remains owned by the native Core session. Only prompt
// preparation receipts and its terminal result cross this Web boundary.
export function createSlash(send: Function, flush: Function, epoch: string, refresh: Function, report: Function, prepareHistory: Function) {
  const active = new Map<string, (receipt: any) => void>();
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
      const terminal = new Promise<any>(resolve => active.set(trigger_id, resolve));
      let accepted = false;
      let refreshed = false;
      try {
        await prepareHistory('', undefined, () => false,
          async (history_plan: any) => {
            const receipt = await send('trigger', { epoch, trigger_id, history_plan });
            accepted = true;
            return receipt;
          });
        const receipt = await terminal;
        refreshed = true;
        await refresh(receipt.assistant_message_id);
        if (receipt.code) throw new Error(`${receipt.code}: ${receipt.message ?? receipt.code}`);
        return '';
      } finally {
        active.delete(trigger_id);
        if (accepted && !refreshed) await refresh();
      }
    };
    if (['true', 'on', 'yes', '1'].includes(match[1]?.toLowerCase())) return execute();
    void execute().catch(report);
    return '';
  };
  return {
    api: { triggerSlash, triggerSlashWithResult: triggerSlash },
    onEvent(event: any) {
      if (event.type === 'trigger_result') active.get(event.trigger_id)?.(event);
    },
    disconnect(error: Error) {
      for (const resolve of active.values()) resolve({code:'tavern_disconnected', message:error.message});
      active.clear();
    },
  };
}
