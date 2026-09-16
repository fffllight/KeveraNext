(async () => {

const requests = new Map();
let variables;
let generations;
let slash;
let closing = false;
let refreshFromCore;
let updateDisplay;
let control = Promise.resolve();
const status = document.querySelector('#status');
let lastError;
function fail(error) {
  const message = error?.message ?? String(error);
  status.textContent = message;
  if (message !== lastError) void send('reportError', { message }).catch(() => {});
  lastError = message;
}

function send(method, args = {}) {
  const id = crypto.randomUUID();
  return new Promise((resolve, reject) => {
    const timeout = method === 'trigger' ? undefined : setTimeout(() => {
      requests.delete(id);
      reject(new Error('tavern_request_timeout'));
    }, 15000);
    requests.set(id, { resolve, reject, timeout });
    window.postMessage({ channel: 'kevera-request', payload: { id, method, args } }, '*');
  });
}

async function unloadFrames(frames) {
      const unloaded = frames.filter(frame => frame.contentDocument).map(frame => new Promise(resolve => {
        frame.contentWindow?.addEventListener('pagehide', resolve, { once: true });
      }));
      frames.forEach(frame => frame.remove());
      // Wait for real Gecko teardown callbacks before taking the final queue barrier.
      if (unloaded.length) {
        let timeout;
        try { await Promise.race([
          Promise.all(unloaded),
          new Promise((_, reject) => { timeout = setTimeout(() => reject(new Error('tavern_iframe_unload_timeout')), 3000); }),
        ]); } finally { clearTimeout(timeout); }
      }

}

window.addEventListener('message', async event => {
  if (event.source !== window) return;
  if (event.data?.channel === 'kevera-disconnected') {
    const error = new Error('tavern_disconnected');
    for (const request of requests.values()) {
      clearTimeout(request.timeout);
      request.reject(error);
    }
    requests.clear();
    generations?.disconnect(error);
    slash?.disconnect(error);
    fail(error);
  }
  if (event.data?.channel !== 'kevera-response') return;
  const payload = event.data.payload;
  if (payload.display) { updateDisplay?.(payload.display); return; }
  if (payload.event) { generations?.onEvent(payload.event); slash?.onEvent(payload.event); return; }
  if (payload.stopBound) { generations?.stopBound(); return; }
  if (payload.flush) {
    let error;
    try {
      control = control.then(async () => {
        if (payload.operation === 'refresh') await refreshFromCore?.();
        else {
          if (payload.operation !== 'checkpoint') {
            closing = true;
            await unloadFrames([...document.querySelectorAll('iframe')]);
          }
          await variables?.flush();
        }
      });
      const operation = control;
      control = operation.catch(() => {});
      await operation;
    } catch (cause) { error = cause.message; }
    const reply = { flushed: payload.flush };
    if (error) reply.error = error;
    window.postMessage({ channel: 'kevera-request', payload: reply }, '*');
    return;
  }
  const request = requests.get(payload.id);
  if (!request) return;
  clearTimeout(request.timeout);
  requests.delete(payload.id);
  if (payload.error) request.reject(new Error(payload.message || payload.error));
  else request.resolve(payload.result);
});
window.addEventListener('unhandledrejection', event => fail(event.reason));
window.addEventListener('error', event => fail(event.error ?? new Error(event.message)));

try {
  const bootstrap = await send('bootstrap');
  let chatScroll = 0;
  let chatFollowing = true;
  let following = !bootstrap.helper_visible;
  let userScrolling = false;
  let followNewMessages = false;
  const nearBottom = () => innerHeight + scrollY >= document.documentElement.scrollHeight - 80;
  const followLatest = () => {
    if (!bootstrap.helper_visible && following) {
      userScrolling = false;
      scrollTo(0, document.documentElement.scrollHeight);
    }
  };
  const userInteracted = () => { following = false; userScrolling = true; };
  function applyPresentation(doc) {
    for (const [name, value] of Object.entries(bootstrap.presentation ?? {})) {
      doc.documentElement.style.setProperty(name, value);
    }
  }
  updateDisplay = display => {
    if (display.presentation) {
      bootstrap.presentation = display.presentation;
      applyPresentation(document);
      for (const frame of document.querySelectorAll('#frontends iframe')) {
        if (frame.contentDocument) applyPresentation(frame.contentDocument);
      }
    }
    if (display.helper_visible !== undefined) {
      if (display.helper_visible && !bootstrap.helper_visible) {
        chatScroll = scrollY;
        chatFollowing = following;
      }
      bootstrap.helper_visible = display.helper_visible;
      following = !display.helper_visible && chatFollowing;
      userScrolling = false;
      document.body.classList.toggle('chat-display', !display.helper_visible);
      requestAnimationFrame(() => {
        if (display.helper_visible) scrollTo(0, 0);
        else if (following) followLatest();
        else scrollTo(0, chatScroll);
      });
    }
  };
  updateDisplay(bootstrap);
  window.toastr.options = {
    positionClass: 'toast-top-center', closeButton: false, progressBar: false,
    showDuration: 250, hideDuration: 250, timeOut: 4000, extendedTimeOut: 10000,
    showEasing: 'linear', hideEasing: 'linear', showMethod: 'fadeIn', hideMethod: 'fadeOut', escapeHtml: true,
  };
  variables = createTavernVariables(bootstrap.variables, bootstrap.messages, send, fail, window._);
  const stHost = KeveraRuntime.createStHost(bootstrap, variables, send, fail);
  window.SillyTavern = stHost.context;
  document.documentElement.lang = bootstrap.locale;
  document.querySelector('#script-settings > summary').textContent = bootstrap.labels.scriptSettings;
  const messagesApi = KeveraRuntime.createMessages(bootstrap, variables, send, refreshMessages, window._);
  const stChat = KeveraRuntime.createStChat(bootstrap, variables, messagesApi, send, window._);
  Object.defineProperty(stHost.context, 'chat', { enumerable: true, get: () => stChat.chat });
  stHost.context.saveChat = stChat.saveChat;
  // Rendering is a real MESSAGE_RENDERED listener, as in the helper. Script
  // eventMakeFirst callbacks must run before this handler builds a new iframe.
  KeveraRuntime.eventSource.on('user_message_rendered', renderMessage);
  KeveraRuntime.eventSource.on('character_message_rendered', renderMessage);
  const macroRuntime = KeveraRuntime.createMacros(bootstrap, variables, send);
  let regexRefreshTimer;
  const regexRuntime = KeveraRuntime.initializeRegexes(bootstrap, variables, send, macroRuntime.substitute, () => {
    clearTimeout(regexRefreshTimer);
    regexRefreshTimer = setTimeout(() => {
      const operation = control.then(refreshRegexes);
      control = operation.catch(fail);
    }, 1000);
  }, window._, window.$);
  let worldbookTimer, selectedWorldbook, worldbookRenderSequence = 0, worldbookProjection = null;
  const worldbookDrafts = createWorldbookDrafts();
  const worldbooks = KeveraRuntime.initializeWorldbooks(bootstrap, variables, send, (name, render) => {
    clearTimeout(worldbookTimer);
    // The store changed what it holds, so the next core refresh must rebuild.
    const refresh = () => { worldbookProjection = null; return renderWorldbooks().catch(fail); };
    if (render === 'immediate') refresh(); else worldbookTimer = setTimeout(refresh, 300);
  }, window._);
  stHost.context.loadWorldInfo = worldbooks.loadWorldInfo;
  generations = KeveraRuntime.createGenerations(send, variables.flush, bootstrap.epoch, fail,
    KeveraRuntime.createInputPreparation(bootstrap, variables, send, () => regexRuntime.stores()),
    KeveraRuntime.createHistoryPreparation(bootstrap.epoch, variables, send, KeveraRuntime.notifyWorldbookEntriesLoaded, KeveraRuntime.notifyWorldInfoActivated),
    KeveraRuntime.createOutputPreparation(bootstrap, variables, send, () => regexRuntime.stores()));
  // A `/trigger` task holds the variable queue while it prepares history, and a
  // refresh would wait on that same queue. The trigger task owns this signal, so
  // prompt receipts, cancellations and disconnect receipts cannot leak into it.
  const triggersPending = () => slash?.activeTriggers() ?? 0;
  slash = KeveraRuntime.createSlash(send, variables.flush, bootstrap.epoch, async assistantId => {
    await refreshFromCore(assistantId ? async () => {
      const index = bootstrap.messages.findIndex(message => message.id === assistantId);
      if (index < 0) throw new Error('tavern_conflict: triggered message disappeared');
      await KeveraRuntime.eventSource.emit('message_received', index, 'normal');
      await variables.flush();
    } : null);
  }, fail, KeveraRuntime.createHistoryPreparation(bootstrap.epoch, variables, send, KeveraRuntime.notifyWorldbookEntriesLoaded, KeveraRuntime.notifyWorldInfoActivated));
  const api = { ...stHost.api, ...slash.api, ...variables.api, ...generations.api, ...macroRuntime.api, ...regexRuntime.api, ...worldbooks.api, builtin_prompt_default_order: KeveraRuntime.builtin_prompt_default_order, getChatMessages: messagesApi.getChatMessages, setChatMessages: messagesApi.setChatMessages, createChatMessages: messagesApi.createChatMessages };
  const scriptFrames = new Map();
  let scripts;
  const refreshScripts = () => { queueMicrotask(() => { try { renderScripts(); } catch (error) { fail(error); } }); };
  scripts = KeveraRuntime.initializeScripts(bootstrap.scripts, variables, send, refreshScripts, window._);
  variables.attachScripts(scripts);
  KeveraRuntime.bindGlobalMessages(() => bootstrap.messages.map((_message, index) =>
    variables.api.getVariables({ type: 'message', message_id: index })));
  // A missing host API must fail explicitly, including removed extension installers.
  const wrapApi = target => new Proxy(target, {
    get(target, name) {
      if (name in target) return target[name];
      throw new Error(`tavern_unsupported: ${String(name)}`);
    },
  });
  window.TavernHelper = wrapApi({ ...api, ...KeveraRuntime.bind(window), ...KeveraRuntime.bindScripts(window), ...KeveraRuntime.bindMacroLike(window) });
  window.bindTavernFrame = frame => {
    applyPresentation(frame.document);
    const scriptId = frame.frameElement?.dataset.scriptId;
    const frameApi = { ...api, ...variables.bindFrame(scriptId, Number(frame.name.split('--')[1])),
      ...KeveraRuntime.bind(frame), ...KeveraRuntime.bindScripts(frame, scriptId), ...KeveraRuntime.bindMacroLike(frame) };
    if (scriptId) {
      // Upstream scripts use the parent's jQuery realm; message iframes use their own.
      frame.$ = frame.jQuery = window.$;
      frameApi.getScriptId = () => scriptId;
    }
    for (const [name, fn] of Object.entries(frameApi)) frame[name] = fn;
    frame.TavernHelper = wrapApi(frameApi);
    frame.addEventListener('error', event => fail(event.error ?? new Error(event.message)));
    frame.addEventListener('unhandledrejection', event => fail(event.reason));
    frame.SillyTavern = stHost.context;
    frame.iframe_events = KeveraRuntime.iframe_events;
    frame.tavern_events = KeveraRuntime.tavern_events;
    frame._ = window._;
    frame.z = KeveraRuntime.z;
    frame.YAML = KeveraRuntime.YAML;
    frame.toastr = window.toastr;
    frame.__VUE_PROD_DEVTOOLS__ = true;
    frame.__VUE_OPTIONS_API__ = true;
    frame.__VUE_PROD_HYDRATION_MISMATCH_DETAILS__ = false;
    frame.getCurrentMessageId = () => {
      if (scriptId) throw new Error('tavern_unsupported: script iframe has no message floor');
      return Number(frame.name.split('--')[1]);
    };
    frame.getIframeName = () => frame.name;
    frame.getLastMessageId = () => bootstrap.messages.length - 1;
    frame.errorCatched = fn => (...args) => {
      try {
        const result = fn(...args);
        if (result?.then) return result.catch(error => { fail(error); throw error; });
        return result;
      } catch (error) { fail(error); throw error; }
    };
  };
  function renderScripts() {
    if (closing) return;
    const active = scripts.enabledScripts();
    const identities = new Set();
    for (const script of active) {
      if (identities.has(script.id)) throw new Error('tavern_duplicate_script_identity');
      identities.add(script.id);
    }
    for (const [id, runtime] of scriptFrames) {
      const next = active.find(script => script.id === id);
      if (!next || next.content !== runtime.content || next.name !== runtime.name || next.scopeOwner !== runtime.scopeOwner) {
        runtime.frame.remove(); scriptFrames.delete(id);
      }
    }
    for (const script of active) {
      if (scriptFrames.has(script.id)) continue;
      const frame = document.createElement('iframe');
      frame.name = frame.id = `TH-script--${script.name}--${script.id}`;
      frame.dataset.scriptId = script.id;
      frame.srcdoc = KeveraRuntime.createScriptDocument(script.content, location.href);
      scriptFrames.set(script.id, { frame, content: script.content, name: script.name, scopeOwner: script.scopeOwner });
      document.querySelector('#script-runtimes').append(frame);
    }
    const buttons = document.querySelector('#script-buttons'); buttons.replaceChildren();
    for (const list of Object.values(window.TavernHelper.getAllEnabledScriptButtons())) {
      for (const button of list) {
        const element = document.createElement('button');
        element.textContent = button.button_name;
        element.onclick = () => { void KeveraRuntime.eventSource.emit(button.button_id).catch(fail); };
        buttons.append(element);
      }
    }
    renderScriptPanel();
  }
  function renderScriptPanel() {
    const panel = document.querySelector('#scripts');
    panel.querySelector('summary').textContent = bootstrap.labels.scripts;
    const container = document.querySelector('#script-list');
    container.replaceChildren();
    for (const [scope, store] of Object.entries(scripts.stores)) {
      const section = document.createElement('section');
      const scopeLabel = document.createElement('label');
      const enabled = document.createElement('input'); enabled.type = 'checkbox'; enabled.checked = store.enabled;
      enabled.onchange = () => { try { store.enabled = enabled.checked; } catch (error) { fail(error); } };
      scopeLabel.append(enabled, document.createTextNode(bootstrap.labels[scope])); section.append(scopeLabel);
      const trees = window.TavernHelper.getScriptTrees({ type: scope });
      function row(item, folderIndex, index) {
        const line = document.createElement('div');
        const label = document.createElement('label');
        const toggle = document.createElement('input'); toggle.type = 'checkbox'; toggle.checked = item.enabled;
        toggle.onchange = () => {
          try { window.TavernHelper.updateScriptTreesWith(trees => {
            const target = folderIndex === null ? trees[index] : trees[folderIndex].scripts[index];
            target.enabled = toggle.checked; return trees;
          }, { type: scope }); } catch (error) { fail(error); }
        };
        label.append(toggle, document.createTextNode(item.name));
        line.append(label);
        if (item.type === 'script') {
          line.dataset.scriptId = item.id;
          const edit = document.createElement('button'); edit.textContent = bootstrap.labels.edit;
          edit.onclick = () => openScriptEditor(scope, item.id);
          line.append(edit);
        }
        section.append(line);
      }
      trees.forEach((tree, index) => { row(tree, null, index); if (tree.type === 'folder') tree.scripts.forEach((item, child) => row(item, index, child)); });
      const add = document.createElement('button'); add.textContent = bootstrap.labels.newScript;
      add.onclick = () => { try { window.TavernHelper.updateScriptTreesWith(trees => [...trees,
        { type: 'script', name: bootstrap.labels.newScript }], { type: scope }); } catch (error) { fail(error); } };
      section.append(add); container.append(section);
    }
  }
  function openScriptEditor(scope, id) {
    const tree = window.TavernHelper.getScriptTrees({ type: scope });
    const script = tree.flatMap(item => item.type === 'folder' ? item.scripts : [item]).find(item => item.id === id);
    const container = document.querySelector('#script-editor'); container.replaceChildren();
    const name = document.createElement('input'); name.type = 'text'; name.value = script.name; name.setAttribute('aria-label', bootstrap.labels.scriptName);
    const source = document.createElement('textarea'); source.value = script.content; source.setAttribute('aria-label', bootstrap.labels.scriptSource);
    const save = document.createElement('button'); save.textContent = bootstrap.labels.save;
    save.onclick = async () => { try {
      window.TavernHelper.updateScriptTreesWith(trees => {
        const current = trees.flatMap(item => item.type === 'folder' ? item.scripts : [item]).find(item => item.id === id);
        if (!current) throw new Error('tavern_script_removed');
        current.name = name.value; current.content = source.value; return trees;
      }, { type: scope });
      await variables.flush(); container.replaceChildren(); renderScriptPanel();
    } catch (error) { fail(error); } };
    const cancel = document.createElement('button'); cancel.textContent = bootstrap.labels.cancel;
    cancel.onclick = () => { container.replaceChildren(); renderScriptPanel(); };
    container.append(name, source, save, cancel);
  }
  const panels = new Map();
  async function renderWorldbooks() {
    const sequence = ++worldbookRenderSequence;
    const panel = document.querySelector('#worldbooks');
    panel.querySelector('summary').textContent = bootstrap.labels.worldbooks;
    const names = worldbooks.api.getWorldbookNames();
    if (!names.includes(selectedWorldbook)) selectedWorldbook = names[0];
    const selected = selectedWorldbook;
    const entries = selected ? await worldbooks.api.getWorldbook(selected) : [];
    if (sequence !== worldbookRenderSequence) return;
    const container = panel.querySelector('div'); container.replaceChildren();
    const select = document.createElement('select'); select.setAttribute('aria-label', bootstrap.labels.worldbookName);
    for (const name of names) select.add(new Option(name,name,name === selected,name === selected));
    select.onchange = () => { selectedWorldbook = select.value; renderWorldbooks().catch(fail); };
    const name = document.createElement('input'); name.type = 'text'; name.setAttribute('aria-label', bootstrap.labels.worldbookName);
    const add = document.createElement('button'); add.textContent = bootstrap.labels.newWorldbook;
    add.onclick = async () => { try { await worldbooks.api.createWorldbook(name.value); selectedWorldbook = name.value; await renderWorldbooks(); } catch(error) { fail(error); } };
    container.append(select,name,add);
    if (!selected) return;
    const bind = document.createElement('button'); bind.textContent = bootstrap.labels.bindChatWorldbook;
    bind.disabled = worldbooks.api.getChatWorldbookName('current') === selected;
    bind.onclick = () => worldbooks.api.rebindChatWorldbook('current',selected).catch(fail);
    container.append(bind);
    for (const entry of entries) {
      const draft = worldbookDrafts.view(selected, entry);
      const row = document.createElement('details'), title = document.createElement('summary'); title.textContent = draft.name;
      const enabled = document.createElement('input'); enabled.type = 'checkbox'; enabled.checked = draft.enabled; enabled.setAttribute('aria-label', bootstrap.labels.enabled);
      const label = document.createElement('input'); label.type = 'text'; label.value = draft.name; label.setAttribute('aria-label', bootstrap.labels.worldbookEntryName);
      const content = document.createElement('textarea'); content.value = draft.content; content.setAttribute('aria-label', bootstrap.labels.worldbookContent);
      const capture = () => worldbookDrafts.edit(selected, entry.uid, { name: label.value, content: content.value, enabled: enabled.checked });
      for (const control of [enabled, label, content]) control.addEventListener('input', capture);
      const save = document.createElement('button'); save.textContent = bootstrap.labels.save;
      save.onclick = () => {
        const captured = capture();
        return worldbooks.api.updateWorldbookWith(selected, values => {
          const current = values.find(value => value.uid === entry.uid);
          if (!current) throw new Error('tavern_worldbook_entry_removed');
          current.name = captured.name; current.content = captured.content; current.enabled = captured.enabled; return values;
        }, {render:'immediate'}).then(() => worldbookDrafts.saved(selected, entry.uid, captured), fail);
      };
      const remove = document.createElement('button'); remove.textContent = bootstrap.labels.delete;
      remove.onclick = () => worldbooks.api.deleteWorldbookEntries(selected,value => value.uid === entry.uid,{render:'immediate'})
        .then(() => worldbookDrafts.drop(selected, entry.uid), fail);
      row.append(title,enabled,label,content,save,remove); container.append(row);
    }
    worldbookDrafts.keep(selected, entries.map(entry => entry.uid));
    const addEntry = document.createElement('button'); addEntry.textContent = bootstrap.labels.newWorldbookEntry;
    addEntry.onclick = () => worldbooks.api.createWorldbookEntries(selected,[{name:bootstrap.labels.newWorldbookEntry,
      position:{type:'before_character_definition'}}],{render:'immediate'}).catch(fail);
    container.append(addEntry);
  }
  function renderRegexPanel() {
    const panel = document.querySelector('#regexes');
    panel.querySelector('summary').textContent = bootstrap.labels.regexes;
    const container = panel.querySelector('div'); container.replaceChildren();
    for (const [scope, store] of Object.entries(regexRuntime.stores())) {
      const section = document.createElement('section');
      const label = document.createElement('label');
      const enabled = document.createElement('input'); enabled.type = 'checkbox'; enabled.checked = store.enabled;
      enabled.onchange = () => { void regexRuntime.setEnabled(scope, enabled.checked).catch(fail); };
      label.append(enabled, document.createTextNode(bootstrap.labels[scope === 'global' ? 'globalRegexes' : scope])); section.append(label);
      store.rules.forEach((rule, index) => {
        const row = document.createElement('label');
        const toggle = document.createElement('input'); toggle.type = 'checkbox'; toggle.checked = !rule.disabled;
        toggle.onchange = () => { void regexRuntime.setRuleEnabled(scope, index, toggle.checked).catch(fail); };
        row.append(toggle, document.createTextNode(rule.scriptName)); section.append(row);
      });
      container.append(section);
    }
  }
  async function refreshRegexes() {
    if (closing) return;
    await unloadFrames([...document.querySelectorAll('#frontends iframe')]);
    await variables.flush();
    bootstrap.regexes = regexRuntime.stores();
    renderRegexPanel();
    await publishDisplayEnabled();
    await refreshMessages([], 'all');
    await KeveraRuntime.eventSource.emit('chat_id_changed', bootstrap.conversation_id);
  }
  // The snapshot fields the Web macro projection reads. Boot takes the whole
  // payload, so a refresh that republishes a hand-copied subset is how a rebound
  // or unbound character leaves stale card metadata in {{charversion}} /
  // {{greeting}} / {{charcreatornotes}} while {{char}} already shows the new one.
  const projectionFields = ['labels', 'macro_environment', 'send_if_empty', 'regexes',
    'depth_prompt', 'creator_notes', 'character_version', 'greetings'];
  const applyProjection = snapshot => { for (const field of projectionFields) bootstrap[field] = snapshot[field]; };
  refreshFromCore = async (beforeRender = null) => {
    if (closing || (triggersPending() && !beforeRender)) return;
    for (let attempt = 0; attempt < 8; attempt++) {
      await variables.flush();
      const sequence = variables.sequence();
      const settingsSequence = stHost.sequence();
      const incoming = await send('bootstrap');
      if (triggersPending() && !beforeRender) return;
      if (incoming.epoch !== bootstrap.epoch) throw new Error('tavern_conflict: runtime epoch changed');
      if (sequence !== variables.sequence() || settingsSequence !== stHost.sequence() || stChat.hasPendingWrites()) continue;
      followNewMessages = !bootstrap.helper_visible && incoming.messages.slice(bootstrap.messages.length).some(message => message.role === 'user');
      const regexChanged = JSON.stringify(incoming.regexes) !== JSON.stringify(bootstrap.regexes);
      const changed = incoming.messages.flatMap((message, index) =>
        !regexChanged && ['id', 'text', 'status', 'name', 'role', 'swipe_id'].every(key => bootstrap.messages[index]?.[key] === message[key]) ? [] : [index]);
      const frames = [];
      for (const [index, panel] of panels) {
        if (index >= incoming.messages.length || changed.includes(index)) {
          frames.push(...panel.querySelectorAll('iframe'));
          if (index >= incoming.messages.length) { panels.delete(index); panel.hidden = true; }
        }
      }
      const desired = Object.values(incoming.scripts).flatMap(scope => scope.enabled ? scope.trees
        .filter(tree => tree.enabled).flatMap(tree => tree.type === 'script' ? [tree] : tree.scripts.filter(script => script.enabled))
        .map(script => ({ ...script, scopeOwner: scope.owner })) : []);
      for (const [id, runtime] of scriptFrames) {
        const next = desired.find(script => script.id === id);
        if (!next || next.content !== runtime.content || next.name !== runtime.name || next.scopeOwner !== runtime.scopeOwner) {
          frames.push(runtime.frame); scriptFrames.delete(id);
        }
      }
      // pagehide may enqueue writes; fetch again after those commits before replacing the projection.
      if (frames.length) await unloadFrames(frames);
      document.querySelectorAll('#frontends > section[hidden]').forEach(panel => panel.remove());
      if (sequence !== variables.sequence() || settingsSequence !== stHost.sequence() || stChat.hasPendingWrites()) continue;
      stHost.replaceSnapshot(incoming.host_settings);
      variables.replaceSnapshots(incoming.variables);
      messagesApi.replaceSnapshot(incoming);
      applyProjection(incoming);
      updateDisplay({ presentation: incoming.presentation });
      regexRuntime.replaceSnapshots(incoming.regexes);
      worldbooks.replaceSnapshot(incoming.worldbooks);
      // A rebuild replaces the editor controls, so it only happens when the
      // world book projection actually changed; an unrelated message refresh
      // must not cost an editor rebuild or its RPC.
      const worldbookProjectionNow = JSON.stringify(incoming.worldbooks);
      if (worldbookProjection !== worldbookProjectionNow) {
        await renderWorldbooks();
        worldbookProjection = worldbookProjectionNow;
      }
      renderRegexPanel();
      await publishDisplayEnabled();
      scripts = KeveraRuntime.initializeScripts(incoming.scripts, variables, send, refreshScripts, window._);
      variables.attachScripts(scripts);
      renderScripts();
      if (beforeRender) await beforeRender();
      await refreshMessages(changed, 'affected', !!beforeRender, beforeRender ? 'normal' : undefined);
      if (followNewMessages) {
        following = true;
        followLatest();
        followNewMessages = false;
      }
      return;
    }
    throw new Error('tavern_snapshot_busy');
  };
  async function publishDisplayEnabled() {
    const enabled = Object.values(regexRuntime.stores()).some(store => store.enabled &&
      store.rules.some(rule => !rule.disabled && rule.markdownOnly &&
        rule.placement?.some(placement => placement === 1 || placement === 2)));
    await send('displayEnabled', { enabled });
  }
  async function renderMessage(messageId) {
    const message = bootstrap.messages[messageId];
    let panel = panels.get(messageId);
    if (!panel) {
      panel = document.createElement('section');
      panels.set(messageId, panel);
      document.querySelector('#frontends').append(panel);
    }
    if (followNewMessages) following = true;
    const displayed = regexRuntime.render(message.text, message.role === 'user' ? 'user_input' : 'ai_output', bootstrap.messages.length - messageId - 1);
    panel.replaceChildren();
    panel.dataset.role = message.role;
    const contentPanel = document.createElement('div');
    contentPanel.className = 'message-content';
    const heading = document.createElement('header');
    const name = document.createElement('strong'); name.textContent = message.name;
    const details = document.createElement('button');
    details.textContent = '⋯';
    details.title = bootstrap.labels.messageDetails;
    details.setAttribute('aria-label', bootstrap.labels.messageDetails);
    details.onclick = () => send('messageDetails', { id: message.id }).catch(fail);
    heading.append(name, details); panel.append(heading, contentPanel);
    if (message.status === 'generating') {
      const pending = document.createElement('p'); pending.textContent = bootstrap.labels.generating;
      contentPanel.append(pending);
      followLatest();
      return;
    }
    const revision = Symbol(); panel.renderRevision = revision;
    const { blocks } = await send('renderMarkdown', { text: displayed });
    if (closing || panel.renderRevision !== revision || bootstrap.messages[messageId] !== message || !panel.isConnected) return;
    for (const [blockId, block] of blocks.entries()) {
      const frame = document.createElement('iframe');
      frame.id = frame.name = `TH-message--${messageId}--${blockId}`;
      frame.style.height = block.isDocument ? '150px' : '1px';
      frame.setAttribute('scrolling', 'no');
      frame.addEventListener('load', () => {
        if (!frame.isConnected) return;
        const doc = frame.contentDocument;
        const body = doc?.body;
        if (!body) { fail(new Error('tavern_iframe_origin_changed')); return; }
        applyPresentation(doc);
        const content = block.isDocument ? body : doc.getElementById('ke-message-content');
        if (!content) return;
        let resizeFrame = 0;
        const measure = () => {
          if (resizeFrame) return;
          resizeFrame = requestAnimationFrame(() => {
            resizeFrame = 0;
            if (!frame.isConnected) return;
            // A fragment's flow-root contains margins without including the
            // iframe viewport floor. Full documents keep their own body sizing.
            let height = content.getBoundingClientRect().height;
            if (block.isDocument) {
              const rect = body.getBoundingClientRect();
              const style = frame.contentWindow.getComputedStyle(body);
              height = Math.max(rect.bottom, ...[...body.children].map(child => child.getBoundingClientRect().bottom))
                + (parseFloat(style.marginBottom) || 0);
            }
            const pixels = `${Math.max(1, Math.ceil(height))}px`;
            if (frame.style.height !== pixels) frame.style.height = pixels;
            followLatest();
            // Helper changes the viewport and padding. Keep the saved chat
            // offset through those asynchronous measurements until a gesture.
            if (!bootstrap.helper_visible && !following && !userScrolling) scrollTo(0, chatScroll);
          });
        };
        const updateViewport = () => {
          doc.documentElement.style.setProperty('--TH-viewport-height', `${innerHeight}px`);
          measure();
        };
        updateViewport();
        window.addEventListener('resize', updateViewport);
        const observer = new ResizeObserver(measure);
        observer.observe(content);
        const mutations = new MutationObserver(measure);
        mutations.observe(content, { childList: true, subtree: true, attributes: true, attributeFilter: ['open', 'style', 'class', 'hidden'] });
        doc.fonts.addEventListener('loadingdone', measure);
        for (const event of ['touchstart', 'wheel', 'keydown']) doc.addEventListener(event, userInteracted, { passive: true });
        frame.contentWindow.addEventListener('pagehide', () => {
          window.removeEventListener('resize', updateViewport);
          observer.disconnect();
          mutations.disconnect();
          doc.fonts.removeEventListener('loadingdone', measure);
          for (const event of ['touchstart', 'wheel', 'keydown']) doc.removeEventListener(event, userInteracted);
          if (resizeFrame) cancelAnimationFrame(resizeFrame);
        }, { once: true });
        void KeveraRuntime.eventSource.emit('message_iframe_render_ended', frame.name).catch(fail);
      }, { once: true });
      const content = block.isDocument ? block.html
        : `<div id="ke-message-content" data-role="${message.role}">${block.html}</div>`;
      const head = `<meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
        <link rel="stylesheet" href="${new URL('fonts.css', location.href)}">
        ${block.isDocument ? '' : `<link rel="stylesheet" href="${new URL('message.css', location.href)}">`}
        <script src="${new URL('jquery.min.js', location.href)}"></script>
        <script src="${new URL('vue.runtime.global.prod.js', location.href)}"></script>
        <script src="${new URL('vue-router.global.prod.js', location.href)}"></script>
        <script>parent.bindTavernFrame(window);document.documentElement.style.setProperty('--TH-viewport-height', parent.innerHeight + 'px');</script>`;
      // Let Gecko parse full documents as documents; nested html/head/body tags
      // inside a host body change their layout and style cascade.
      frame.srcdoc = block.isDocument
        ? KeveraRuntime.replaceVhInContent(/<head\b[^>]*>/i.test(content)
            ? content.replace(/<head\b[^>]*>/i, match => match + head)
            : head + content)
        : `<!doctype html><html><head>${head}</head><body>${KeveraRuntime.replaceVhInContent(content)}</body></html>`;
      contentPanel.append(frame);
      void KeveraRuntime.eventSource.emit('message_iframe_render_started', frame.name).catch(fail);
    }
  }

  async function refreshMessages(indices, mode, awaitListeners = true, source) {
    if (closing) return;
    if (mode === 'none') return;
    const targets = mode === 'all' ? bootstrap.messages.map((_, index) => index) : indices;
    for (const index of targets) {
      if (bootstrap.messages[index].status === 'generating') { await renderMessage(index); continue; }
      const emitted = KeveraRuntime.eventSource.emit(bootstrap.messages[index].role === 'user' ? 'user_message_rendered' : 'character_message_rendered', index, ...(source ? [source] : []));
      if (awaitListeners) await emitted; else void emitted.catch(fail);
    }
    if (!lastError) status.textContent = document.querySelector('#frontends iframe') ? '' : bootstrap.labels.noFrontend;
  }
  for (const event of ['touchstart', 'wheel', 'keydown']) addEventListener(event, userInteracted, { passive: true });
  addEventListener('scroll', () => {
    if (!bootstrap.helper_visible && userScrolling) {
      following = nearBottom();
      chatScroll = scrollY;
    }
  }, { passive: true });
  renderScripts();
  renderRegexPanel();
  await publishDisplayEnabled();
  await renderWorldbooks();
  followNewMessages = !bootstrap.helper_visible;
  await refreshMessages([], 'all');
  followNewMessages = false;
  await KeveraRuntime.eventSource.emit('chat_id_changed', bootstrap.conversation_id);

} catch (error) { fail(error); }

})();
