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
  try { window.postMessage({ channel: 'kevera-response', payload: JSON.parse(payload.json) }, '*'); }
  catch {
    // Local disconnect does not reliably invoke onDisconnect in GeckoView.
    notifyDisconnected();
    port.disconnect();
  }
});
port.onDisconnect.addListener(notifyDisconnected);
