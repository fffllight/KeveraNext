// The Web-side ST boundary. Canonical data and generation remain in Rust.
// Event dispatch follows ST's awaited emit / synchronous emitAndWait distinction.
type Listener = ((...args: any[]) => any) & { original?: Listener };
import { _getScriptId, getButtonId } from './script_host';
const listeners = new Map<string, Listener[]>();
let reserved = new Set<string>();
const supported = new Set([
  'message_iframe_render_started', 'message_iframe_render_ended',
  'js_generation_started', 'js_stream_token_received_fully',
  'js_stream_token_received_incrementally', 'js_generation_before_end',
  'js_generation_ended', 'generation_stopped', 'user_message_rendered', 'character_message_rendered',
  'chat_id_changed', 'GENERATION_AFTER_COMMANDS', 'generate_after_data',
  'message_sent', 'message_received', 'worldinfo_updated', 'generation_started',
  'worldinfo_entries_loaded', 'world_info_activated', 'chat_completion_settings_ready',
]);
export function setReservedEvents(names: string[]) { reserved = new Set(names); }
function check(event: string) {
  if (typeof event !== 'string' || !event || (reserved.has(event) && !supported.has(event))) {
    throw new Error(`tavern_unsupported: event ${String(event)}`);
  }
}
function reorder(event: string, listener: Listener, first: boolean) {
  check(event);
  const current = (listeners.get(event) ?? []).filter(value => value !== listener);
  if (first) current.unshift(listener); else current.push(listener);
  listeners.set(event, current);
}
function report(error: unknown) { window.dispatchEvent(new ErrorEvent('error', { error })); }
export const eventSource = {
  on(event: string, listener: Listener) {
    check(event);
    const current = listeners.get(event) ?? [];
    current.push(listener); listeners.set(event, current);
  },
  removeListener(event: string, listener: Listener) {
    const current = listeners.get(event);
    const index = current?.findIndex(value => value === listener || value.original === listener) ?? -1;
    if (index >= 0) current!.splice(index, 1);
  },
  once(event: string, listener: Listener) {
    const once = (...args: any[]) => {
      this.removeListener(event, once);
      listener(...args);
    };
    once.original = listener;
    this.on(event, once);
  },
  makeFirst(event: string, listener: Listener) { reorder(event, listener, true); },
  makeLast(event: string, listener: Listener) { reorder(event, listener, false); },
  async emit(event: string, ...args: any[]) {
    check(event);
    for (const listener of [...(listeners.get(event) ?? [])]) {
      try { await listener(...args); } catch (error) { report(error); }
    }
  },
  emitAndWait(event: string, ...args: any[]) {
    check(event);
    for (const listener of [...(listeners.get(event) ?? [])]) {
      try { listener(...args); } catch (error) { report(error); }
    }
  },
};
export function getOrSet<K, V>(map: Map<K, V>, key: K, create: () => V): V {
  if (!map.has(key)) map.set(key, create());
  return map.get(key)!;
}
export function _getIframeName(this: Window) { return this.name || 'kevera-host'; }
export function _getButtonEvent(this: Window, name: string): string {
  return getButtonId(_getScriptId.call(this), name);
}
