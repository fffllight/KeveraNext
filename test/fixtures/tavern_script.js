// Synthetic script-runtime fixture; not a community-card compatibility claim.
const scope = { type: 'script' };
replaceScriptButtons([{ name: 'Increment script counter', visible: true }]);
eventOn(getButtonEvent('Increment script counter'), () => {
  const data = getVariables(scope);
  data.count = (data.count ?? 0) + 1;
  replaceVariables(data, scope);
  replaceVariables({ scriptCounter: data.count }, { type: 'chat' });
});
window.addEventListener('pagehide', () => {
  replaceVariables({ scriptUnloaded: true }, { type: 'chat' });
});
