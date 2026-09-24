// This built-in bridge has no general extension installation or update capability.
const port = browser.runtime.connectNative('kevera');
let disconnected = false;
function notifyDisconnected() {
  if (disconnected) return;
  disconnected = true;
  window.postMessage({ channel: 'kevera-disconnected' }, '*');
}
window.addEventListener('message', event => {
  if (event.source !== window || event.data?.channel !== 'kevera-request') return;
  // GeckoBundle arrays must be homogeneous. Carry arbitrary assistant JSON as text.
  try { port.postMessage({ json: JSON.stringify(event.data.payload) }); }
  catch (error) {
    window.postMessage({ channel: 'kevera-response', payload: {
      id: event.data.payload?.id, error: 'tavern_protocol_error', message: error.message,
    } }, '*');
  }
});
port.onMessage.addListener(payload => {
  try {
    const value = JSON.parse(payload.json);
    if (!value || typeof value !== 'object' || Array.isArray(value) || !(
      (typeof value.id === 'string' && value.id && (Object.hasOwn(value, 'result') || typeof value.error === 'string')) ||
      (value.event && typeof value.event === 'object' && typeof value.event.type === 'string') ||
      (value.display && typeof value.display === 'object' && !Array.isArray(value.display)) ||
      (typeof value.flush === 'string' && value.flush) || value.stopBound === true
    )) throw new Error('tavern_protocol_error');
    window.postMessage({ channel: 'kevera-response', payload: value }, '*');
  }
  catch {
    // Local disconnect does not reliably invoke onDisconnect in GeckoView.
    notifyDisconnected();
    port.disconnect();
  }
});
port.onDisconnect.addListener(notifyDisconnected);
