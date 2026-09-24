(async () => {

const requests = new Map();
let disconnected = false;
let variables;
let generations;
let slash;
let closing = false;
let refreshFromCore;
let updateDisplay;
let pendingLocaleRefresh = false;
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
  if (disconnected) return Promise.reject(new Error('tavern_disconnected'));
  const id = crypto.randomUUID();
  return new Promise((resolve, reject) => {
    const timeout = method === 'trigger' ? undefined : setTimeout(() => {
      requests.delete(id);
      reject(new Error('tavern_request_timeout'));
    }, 15000);
    requests.set(id, { resolve, reject, timeout });
    try {
      window.postMessage({ channel: 'kevera-request', payload: { id, method, args } }, '*');
    } catch (error) {
      clearTimeout(timeout);
      requests.delete(id);
      reject(error);
    }
  });
}

// Message iframes are reclaimed by scrolling them out of the window, and a
// reclaim has to preserve two things: the pagehide callbacks that enqueue the
// frame's final script writes, and the barrier that decides those writes are in.
// The listener is therefore registered before the frame leaves the document; a
// frame removed first may never fire pagehide, and the barrier would then only
// wait for its own timeout.
const unloading = new Map(); // frame -> promise of its Gecko teardown
const reclaims = new Set(); // in-flight teardowns, observed by every barrier
const reclaimingByIndex = new Map(); // message index -> promise of its teardown
let unloadFailure;

function beginUnload(frames) {
  const pending = [];
  for (const frame of frames) {
    const existing = unloading.get(frame);
    if (existing) {
      // Already being torn down: waiting on the same teardown twice must not
      // register a second listener or miss the real callback.
      pending.push(existing);
      continue;
    }
    // A frame that never got a document has nothing to unload.
    if (!frame.contentDocument || !frame.contentWindow) continue;
    const done = new Promise(resolve => {
      frame.contentWindow.addEventListener('pagehide', resolve, { once: true });
    });
    unloading.set(frame, done);
    pending.push(done);
  }
  return pending;
}

/// Waits for the teardowns [pending] (from [beginUnload] for [frames]) and drops
/// their registry entries. A frame that never reports pagehide must not hold a
/// barrier forever, so the wait is bounded.
function settleUnload(frames, pending) {
  if (!pending.length) return Promise.resolve();
  let timeout;
  return Promise.race([
    Promise.all(pending),
    new Promise((_, reject) => {
      timeout = setTimeout(
        () => reject(new Error('tavern_iframe_unload_timeout')), 3000);
    }),
  ]).finally(() => {
    clearTimeout(timeout);
    for (const frame of frames) unloading.delete(frame);
  });
}

/// Registers the teardown of [frames] and removes them from the document. The
/// promise settles when Gecko reports them gone, so a caller that awaits it can
/// treat the writes their pagehide callbacks enqueue as enqueued.
function detachFrames(frames) {
  if (!frames.length) return Promise.resolve();
  const pending = beginUnload(frames);
  for (const frame of frames) frame.remove();
  return settleUnload(frames, pending);
}

async function unloadFrames(frames) {
  await detachFrames(frames);
}

/// Reclaims [frames], whose teardown [pending] was already registered by
/// [beginUnload] before the caller detached them. The wait is observed by every
/// write barrier instead of blocking the scroll path.
function trackReclaim(index, frames, pending) {
  const tracked = trackUnload(frames, pending);
  if (!tracked) return;
  const release = () => {
    if (reclaimingByIndex.get(index) === tracked) reclaimingByIndex.delete(index);
  };
  tracked.then(release, release);
  reclaimingByIndex.set(index, tracked);
}

function trackUnload(frames, pending) {
  if (!pending.length) return;
  const tracked = settleUnload(frames, pending).catch(error => {
    unloadFailure ??= error;
    fail(error);
  });
  reclaims.add(tracked);
  const release = () => reclaims.delete(tracked);
  tracked.then(release, release);
  return tracked;
}

/// Whether the iframes just reclaimed for [index] have finished unloading. A
/// remount that ran before them could read variables the old instance was still
/// writing, so it waits for this first.
async function awaitReclaim(index) {
  const reclaim = reclaimingByIndex.get(index);
  if (reclaim) await reclaim;
  if (unloadFailure) throw unloadFailure;
}

/// Resolves once no iframe teardown is outstanding, so a flush, checkpoint or
/// close sees the writes those pagehide callbacks enqueue.
async function awaitReclaims() {
  while (reclaims.size) await Promise.all([...reclaims]);
  if (unloadFailure) throw unloadFailure;
}

window.addEventListener('message', async event => {
  if (event.source !== window) return;
  if (event.data?.channel === 'kevera-disconnected') {
    disconnected = true;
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
  if (payload.display) {
    if (updateDisplay) updateDisplay(payload.display);
    else if (payload.display.locale_changed) pendingLocaleRefresh = true;
    return;
  }
  if (payload.event) { generations?.onEvent(payload.event); slash?.onEvent(payload.event); return; }
  if (payload.stopBound) { generations?.stopBound(); return; }
  if (payload.flush) {
    let error;
    try {
      control = control.then(async () => {
        if (payload.operation === 'refresh') { await refreshFromCore?.(); return; }
        // Closing unloads every remaining frontend; a checkpoint keeps them
        // mounted, but both must observe the reclaims already in flight.
        if (payload.operation !== 'checkpoint') {
          closing = true;
          await unloadFrames([...document.querySelectorAll('iframe')]);
        }
        await awaitReclaims();
        await variables?.flush();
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
    doc.documentElement.lang = bootstrap.locale;
    for (const [name, value] of Object.entries(bootstrap.presentation ?? {})) {
      doc.documentElement.style.setProperty(name, value);
    }
  }
  updateDisplay = display => {
    if (display.locale_changed) {
      const operation = control.then(() => refreshFromCore());
      control = operation.catch(fail);
    }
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
        // Switching between the helper panels and the chat moves the whole
        // frontend list in and out of the viewport.
        scheduleLayoutSync();
      });
    }
  };
  updateDisplay(bootstrap);
  if (pendingLocaleRefresh) {
    pendingLocaleRefresh = false;
    updateDisplay({ locale_changed: true });
  }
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
  let scriptTeardown = Promise.resolve();
  const refreshScripts = () => { queueMicrotask(() => { void renderScripts().catch(fail); }); };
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
    const messageFrame = scriptId ? null : frame.frameElement;
    const messageIndex = scriptId ? null : Number(frame.name.split('--')[1]);
    const messageId = scriptId ? null : bootstrap.messages[messageIndex]?.id;
    const assertMessageCurrent = () => {
      // Pagehide may enqueue final writes after removal; the unload barrier
      // keeps that frame current only until its teardown settles.
      if (!scriptId && (!messageId || bootstrap.messages[messageIndex]?.id !== messageId ||
          (messageFrame?.isConnected === false && !unloading.has(messageFrame)))) {
        throw new Error('tavern_conflict: message iframe is no longer current');
      }
    };
    const assertFrameCurrent = () => {
      if (scriptId) {
        if (!KeveraRuntime.isBoundScriptCurrent(frame)) throw new Error('tavern_conflict: script is no longer active');
      } else assertMessageCurrent();
    };
    const frameApi = { ...api, ...variables.bindFrame(scriptId, Number(frame.name.split('--')[1]), () => {
      if (scriptId) return KeveraRuntime.isBoundScriptCurrent(frame);
      assertMessageCurrent(); return true;
    }),
      updateWorldbookWith: (name, updater, option) => worldbooks.api.updateWorldbookWith(name, updater, option, assertFrameCurrent),
      replaceWorldbook: (name, values, option) => worldbooks.api.replaceWorldbook(name, values, option, assertFrameCurrent),
      createOrReplaceWorldbook: (name, values, option) => worldbooks.api.createOrReplaceWorldbook(name, values, option, assertFrameCurrent),
      deleteWorldbook: name => worldbooks.api.deleteWorldbook(name, assertFrameCurrent),
      createWorldbookEntries: (name, values, option) => worldbooks.api.createWorldbookEntries(name, values, option, assertFrameCurrent),
      deleteWorldbookEntries: (name, predicate, option) => worldbooks.api.deleteWorldbookEntries(name, predicate, option, assertFrameCurrent),
      updateTavernRegexesWith: (updater, option) => regexRuntime.api.updateTavernRegexesWith(updater, option, assertFrameCurrent),
      ...KeveraRuntime.bind(frame), ...KeveraRuntime.bindScripts(frame, scriptId), ...KeveraRuntime.bindMacroLike(frame) };
    if (scriptId) {
      // Upstream scripts use the parent's jQuery realm; message iframes use their own.
      frame.$ = frame.jQuery = window.$;
      frameApi.getScriptId = () => scriptId;
    }
    const boundApi = Object.fromEntries(Object.entries(frameApi).map(([name, value]) =>
      [name, typeof value === 'function' ? (...args) => { assertFrameCurrent(); return value(...args); } : value]));
    for (const [name, fn] of Object.entries(boundApi)) frame[name] = fn;
    frame.TavernHelper = wrapApi(boundApi);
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
      assertMessageCurrent();
      return messageIndex;
    };
    frame.getIframeName = () => frame.name;
    frame.getLastMessageId = () => bootstrap.messages.length - 1;
    // A frontend that keeps state an iframe reclaim would destroy (an open
    // editor, a live widget) asks to stay materialized. Saving the HTML cannot
    // restore JavaScript state, so this is the explicit compatibility path
    // instead of the host guessing or disabling the window for every message.
    frame.keepMessageAlive = () => {
      if (scriptId) throw new Error('tavern_unsupported: script iframe has no message floor');
      assertMessageCurrent();
      const panel = panels.get(messageIndex);
      if (panel) panel.dataset.keKeepAlive = '';
    };
    frame.errorCatched = fn => (...args) => {
      try {
        const result = fn(...args);
        if (result?.then) return result.catch(error => { fail(error); throw error; });
        return result;
      } catch (error) { fail(error); throw error; }
    };
  };
  async function renderScripts() {
    if (closing) return;
    const active = scripts.enabledScripts();
    const identities = new Set();
    for (const script of active) {
      if (identities.has(script.id)) throw new Error('tavern_duplicate_script_identity');
      identities.add(script.id);
    }
    const removed = [];
    for (const [id, runtime] of scriptFrames) {
      const next = active.find(script => script.id === id);
      if (!next || next.content !== runtime.content || next.name !== runtime.name || next.scopeOwner !== runtime.scopeOwner) {
        removed.push(runtime.frame); scriptFrames.delete(id);
      }
    }
    if (removed.length) {
      const pending = beginUnload(removed);
      for (const frame of removed) frame.remove();
      const teardown = trackUnload(removed, pending);
      if (teardown) scriptTeardown = Promise.all([scriptTeardown, teardown]).then(() => variables.flush());
    }
    let waiting;
    do { waiting = scriptTeardown; await waiting; } while (waiting !== scriptTeardown);
    if (unloadFailure) throw unloadFailure;
    if (closing) return;
    const current = scripts.enabledScripts();
    if (new Set(current.map(script => script.id)).size !== current.length) throw new Error('tavern_duplicate_script_identity');
    for (const script of current) {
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
    const editor = document.querySelector('#script-editor');
    if (editor.children.length === 4) {
      const [name, source, save, cancel] = editor.children;
      name.setAttribute('aria-label', bootstrap.labels.scriptName);
      source.setAttribute('aria-label', bootstrap.labels.scriptSource);
      save.textContent = bootstrap.labels.save;
      cancel.textContent = bootstrap.labels.cancel;
    }
    const container = document.querySelector('#script-list');
    container.replaceChildren();
    for (const [scope, store] of Object.entries(scripts.stores)) {
      const ensureCurrent = () => {
        if (scripts.stores[scope] !== store) throw new Error('tavern_conflict: script binding changed');
      };
      const section = document.createElement('section');
      const scopeLabel = document.createElement('label');
      const enabled = document.createElement('input'); enabled.type = 'checkbox'; enabled.checked = store.enabled;
      enabled.onchange = () => { try { ensureCurrent(); store.enabled = enabled.checked; } catch (error) { fail(error); } };
      scopeLabel.append(enabled, document.createTextNode(bootstrap.labels[scope])); section.append(scopeLabel);
      const trees = window.TavernHelper.getScriptTrees({ type: scope });
      function row(item) {
        const line = document.createElement('div');
        const label = document.createElement('label');
        const toggle = document.createElement('input'); toggle.type = 'checkbox'; toggle.checked = item.enabled;
        toggle.onchange = () => {
          try {
            ensureCurrent();
            window.TavernHelper.updateScriptTreesWith(trees => {
              const target = trees.flatMap(tree => tree.type === 'folder' ? [tree, ...tree.scripts] : [tree])
                .find(node => node.id === item.id);
              if (!target || target.type !== item.type || target.name !== item.name ||
                  (item.type === 'script' && target.content !== item.content)) {
                throw new Error('tavern_conflict: script node changed');
              }
              target.enabled = toggle.checked; return trees;
            }, { type: scope });
          } catch (error) { fail(error); }
        };
        label.append(toggle, document.createTextNode(item.name));
        line.append(label);
        if (item.type === 'script') {
          line.dataset.scriptId = item.id;
          const edit = document.createElement('button'); edit.textContent = bootstrap.labels.edit;
          edit.onclick = () => { try { ensureCurrent(); openScriptEditor(scope, item.id); } catch (error) { fail(error); } };
          line.append(edit);
        }
        section.append(line);
      }
      trees.forEach(tree => { row(tree); if (tree.type === 'folder') tree.scripts.forEach(item => row(item)); });
      const add = document.createElement('button'); add.textContent = bootstrap.labels.newScript;
      add.onclick = () => { try { ensureCurrent(); window.TavernHelper.updateScriptTreesWith(trees => [...trees,
        { type: 'script', name: bootstrap.labels.newScript }], { type: scope }); } catch (error) { fail(error); } };
      section.append(add); container.append(section);
    }
  }
  function openScriptEditor(scope, id) {
    const owner = scripts.stores[scope]?.owner;
    const tree = window.TavernHelper.getScriptTrees({ type: scope });
    const script = tree.flatMap(item => item.type === 'folder' ? item.scripts : [item]).find(item => item.id === id);
    let baselineName = script.name, baselineContent = script.content;
    const container = document.querySelector('#script-editor'); container.replaceChildren();
    const name = document.createElement('input'); name.type = 'text'; name.value = script.name; name.setAttribute('aria-label', bootstrap.labels.scriptName);
    const source = document.createElement('textarea'); source.value = script.content; source.setAttribute('aria-label', bootstrap.labels.scriptSource);
    const save = document.createElement('button'); save.textContent = bootstrap.labels.save;
    save.onclick = async () => { try {
      const savedName = name.value, savedSource = source.value;
      if (scripts.stores[scope]?.owner !== owner) throw new Error('tavern_conflict: script binding changed');
      window.TavernHelper.updateScriptTreesWith(trees => {
        const current = trees.flatMap(item => item.type === 'folder' ? item.scripts : [item]).find(item => item.id === id);
        if (!current) throw new Error('tavern_script_removed');
        if (current.name !== baselineName || current.content !== baselineContent) {
          throw new Error('tavern_conflict: script changed during edit');
        }
        current.name = savedName; current.content = savedSource; return trees;
      }, { type: scope });
      baselineName = savedName; baselineContent = savedSource;
      await variables.flush();
      if (!container.contains(save) || name.value !== savedName || source.value !== savedSource) return;
      container.replaceChildren(); renderScriptPanel();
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
    worldbookDrafts.keepWorlds(names);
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
    add.onclick = async () => {
      try {
        const created = name.value;
        await worldbooks.api.createWorldbook(created);
        selectedWorldbook = created;
        await renderWorldbooks();
      } catch (error) { fail(error); }
    };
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
      const capture = () => worldbookDrafts.edit(selected, entry.uid, { name: label.value, content: content.value, enabled: enabled.checked }, entry);
      for (const control of [enabled, label, content]) control.addEventListener('input', capture);
      const save = document.createElement('button'); save.textContent = bootstrap.labels.save;
      save.onclick = () => {
        const captured = worldbookDrafts.pending(selected, entry.uid);
        if (!captured) return;
        const dirty = [...captured.dirty];
        if (!dirty.length) { worldbookDrafts.saved(selected, entry.uid, captured); return; }
        return worldbooks.api.updateWorldbookWith(selected, values => {
          const current = values.find(value => value.uid === entry.uid);
          if (!current) throw new Error('tavern_worldbook_entry_removed');
          for (const field of dirty) {
            if (current[field] !== captured.base[field] && current[field] !== captured.values[field]) {
              throw new Error('tavern_conflict: worldbook entry changed');
            }
          }
          for (const field of dirty) current[field] = captured.values[field];
          return values;
        }, {render:'immediate'}).then(async () => {
          if (worldbookDrafts.saved(selected, entry.uid, captured)) await renderWorldbooks();
        }).catch(fail);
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
      enabled.onchange = () => {
        const wanted = enabled.checked;
        void regexRuntime.setEnabled(scope, wanted, store.owner, store.revision)
          .then(revision => { store.enabled = wanted; store.revision = revision; }, error => {
            if (enabled.checked === wanted) enabled.checked = store.enabled;
            fail(error);
          });
      };
      label.append(enabled, document.createTextNode(bootstrap.labels[scope === 'global' ? 'globalRegexes' : scope])); section.append(label);
      store.rules.forEach(rule => {
        const row = document.createElement('label');
        const toggle = document.createElement('input'); toggle.type = 'checkbox'; toggle.checked = !rule.disabled;
        toggle.onchange = () => {
          const wanted = toggle.checked;
          void regexRuntime.setRuleEnabled(scope, rule.id, wanted, store.owner, store.revision)
            .then(revision => { rule.disabled = !wanted; store.revision = revision; }, error => {
              if (toggle.checked === wanted) toggle.checked = !rule.disabled;
              fail(error);
            });
        };
        row.append(toggle, document.createTextNode(rule.scriptName)); section.append(row);
      });
      container.append(section);
    }
  }
  async function refreshRegexes() {
    if (closing) return;
    // The regex result decides the rendered height of every message, so the
    // measured placeholders go back to estimates and the window re-renders.
    for (const index of [...materialized]) deactivate(index);
    await awaitReclaims();
    planner.invalidate();
    rendered.clear();
    await variables.flush();
    bootstrap.regexes = regexRuntime.stores();
    renderRegexPanel();
    await publishDisplayEnabled();
    await refreshMessages([], 'all');
    syncWindow();
    await KeveraRuntime.eventSource.emit('chat_id_changed', bootstrap.conversation_id);
  }
  // The snapshot fields the Web macro projection reads. Boot takes the whole
  // payload, so a refresh that republishes a hand-copied subset is how a rebound
  // or unbound character leaves stale card metadata in {{charversion}} /
  // {{greeting}} / {{charcreatornotes}} while {{char}} already shows the new one.
  const projectionFields = ['locale', 'labels', 'macro_environment', 'send_if_empty', 'host_budget', 'regexes',
    'depth_prompt', 'creator_notes', 'character_version', 'greetings'];
  const applyProjection = snapshot => { for (const field of projectionFields) bootstrap[field] = snapshot[field]; };
  let refreshReady = Promise.resolve(), projectionVersion = 0;
  const pendingMessageRefresh = new Set();
  const runRefreshFromCore = async (beforeRender, release) => {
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
      const variablesChanged = Object.keys(incoming.variables).length !== Object.keys(bootstrap.variables).length ||
        Object.entries(incoming.variables).some(([key, value]) =>
          bootstrap.variables[key]?.variables_json !== value.variables_json ||
          !!bootstrap.variables[key]?.version.revision !== !!value.version.revision);
      // Display regex depth is measured from the final floor, so adding or
      // removing a message changes the render of every earlier floor.
      const depthChanged = incoming.messages.length !== bootstrap.messages.length;
      const messageMacrosChanged = JSON.stringify(KeveraRuntime.messageMacroState(incoming.messages)) !==
        JSON.stringify(KeveraRuntime.messageMacroState(bootstrap.messages));
      // A core refresh hands back fresh objects for unchanged content, so the
      // comparison is on the fields display rendering reads, not identity.
      const projectionChanged = depthChanged || messageMacrosChanged || regexChanged || variablesChanged || projectionFields.some(
        field => JSON.stringify(incoming[field]) !== JSON.stringify(bootstrap[field]));
      const changed = incoming.messages.flatMap((message, index) => {
        // A replaced snapshot object aborts a render already in flight. Restart
        // it even when the message contents did not change.
        const unfinished = materialized.has(index) && !panels.get(index)?.__keRendered;
        return !pendingMessageRefresh.has(index) && !projectionChanged && !unfinished &&
          ['id', 'text', 'status', 'name', 'role', 'swipe_id'].every(key => bootstrap.messages[index]?.[key] === message[key]) &&
          bootstrap.messages[index]?.swipes?.length === message.swipes?.length ? [] : [index];
      });
      const frames = [];
      for (const [index, panel] of panels) {
        if (index >= incoming.messages.length || changed.includes(index)) {
          // Keep the height this message already had while its frames go away;
          // the re-render below restores it.
          if (materialized.has(index)) preserveHeight(index);
          frames.push(...panel.querySelectorAll('iframe'));
          if (index >= incoming.messages.length) {
            panels.delete(index); materialized.delete(index); panel.hidden = true;
            rendered.delete(panel.dataset.messageId);
          }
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
      // Scroll-driven reclaims are not awaited where they start, so the retry
      // below must observe them too: a pagehide write still in flight would
      // otherwise let this pass treat the projection it just read as settled.
      await awaitReclaims();
      document.querySelectorAll('#frontends > section[hidden]').forEach(panel => panel.remove());
      if (sequence !== variables.sequence() || settingsSequence !== stHost.sequence() || stChat.hasPendingWrites()) continue;
      stHost.replaceSnapshot(incoming.host_settings);
      variables.replaceSnapshots(incoming.variables);
      bootstrap.variables = incoming.variables;
      messagesApi.replaceSnapshot(incoming);
      for (const index of changed) pendingMessageRefresh.add(index);
      applyProjection(incoming);
      document.documentElement.lang = bootstrap.locale;
      document.querySelector('#script-settings > summary').textContent = bootstrap.labels.scriptSettings;
      updateDisplay({ presentation: incoming.presentation });
      regexRuntime.replaceSnapshots(incoming.regexes);
      // Only a projection that display rendering actually reads supersedes the
      // cached markup; an unrelated refresh must not force every visible message
      // to re-derive its macros and display regexes.
      if (regexChanged || projectionChanged) rendered.clear();
      worldbooks.replaceSnapshot(incoming.worldbooks);
      scripts = KeveraRuntime.initializeScripts(incoming.scripts, variables, send, refreshScripts, window._);
      variables.attachScripts(scripts);
      // A rebuild replaces the editor controls, so it only happens when the
      // world book projection actually changed; an unrelated message refresh
      // must not cost an editor rebuild or its RPC.
      const worldbookProjectionNow = JSON.stringify([incoming.worldbooks, incoming.labels]);
      if (worldbookProjection !== worldbookProjectionNow) {
        await renderWorldbooks();
        worldbookProjection = worldbookProjectionNow;
      }
      renderRegexPanel();
      await publishDisplayEnabled();
      await renderScripts();
      // Measured heights belong to the previous snapshot: a regex change moves
      // every height, and a changed message moves its own.
      if (regexChanged) planner.invalidate();
      planner.reset(incoming.messages.map(message => message.id), index => estimatePanelHeight(index));
      for (const index of changed) planner.invalidate(index);
      const version = ++projectionVersion;
      // A message listener may start another refresh; its callback must run outside this lock.
      release();
      let beforeRenderFailed = false, beforeRenderError;
      try { if (beforeRender) await beforeRender(); }
      catch (error) { beforeRenderFailed = true; beforeRenderError = error; }
      if (version !== projectionVersion) {
        if (beforeRenderFailed) throw beforeRenderError;
        return;
      }
      await refreshMessages(changed, 'affected', !!beforeRender && !beforeRenderFailed,
        beforeRender ? 'normal' : undefined);
      if (version !== projectionVersion) return;
      if (followNewMessages) {
        following = true;
        followLatest();
        followNewMessages = false;
      }
      syncWindow();
      scheduleLayoutSync();
      pendingMessageRefresh.clear();
      if (beforeRenderFailed) throw beforeRenderError;
      return;
    }
    throw new Error('tavern_snapshot_busy');
  };
  refreshFromCore = (beforeRender = null) => {
    const previous = refreshReady;
    let release;
    refreshReady = new Promise(resolve => { release = resolve; });
    return previous.then(() => runRefreshFromCore(beforeRender, release)).finally(release);
  };
  async function publishDisplayEnabled() {
    const enabled = Object.values(regexRuntime.stores()).some(store => store.enabled &&
      store.rules.some(rule => !rule.disabled && rule.markdownOnly &&
        rule.placement?.some(placement => placement === 1 || placement === 2)));
    await send('displayEnabled', { enabled });
  }
  // Message frontends are windowed: an iframe is a whole Gecko realm, so only
  // the visible band plus one buffer stays materialized. Everything else keeps
  // a placeholder height, which is why the scan of the chat, the message
  // indices and every TavernHelper API still see the complete transcript.
  const frontends = document.querySelector('#frontends');
  const planner = createMessageWindowPlanner();
  const materialized = new Set();
  const pendingMeasures = new Set();
  // Display markup per message, keyed by message id so deleting a message
  // cannot hand an entry to its successor. The entry records the message object
  // and the variable write sequence it was derived from; while both still match,
  // a message that scrolls back into the window is remounted from this markup
  // instead of being re-derived. That is what keeps {{random}}/{{roll}} and a
  // display regex from re-running just because an iframe was reclaimed.
  const rendered = new Map();
  // Everything a panel draws around its render: header, padding and margin.
  // It depends on the role (a user header is positioned out of flow), so it is
  // measured once per role instead of guessed per message.
  const chromeByRole = new Map();
  let layoutFrame = 0;
  const ESTIMATE_LINE = 24;
  const ESTIMATE_CHARS = 34;
  const ESTIMATE_MIN = 48;

  function estimateContent(message) {
    const text = message?.text ?? '';
    if (!text) return ESTIMATE_MIN;
    return Math.max(ESTIMATE_MIN, Math.ceil(text.length / ESTIMATE_CHARS) * ESTIMATE_LINE + ESTIMATE_MIN);
  }

  function panelContent(panel) {
    return panel.querySelector('.message-content');
  }

  function chromeFor(role) {
    return chromeByRole.get(role) ?? 88;
  }

  function estimatePanelHeight(index) {
    const message = bootstrap.messages[index];
    return estimateContent(message) + chromeFor(message?.role);
  }

  function measureChrome(panel, role) {
    if (chromeByRole.has(role)) return;
    const content = panelContent(panel);
    const margin = parseFloat(getComputedStyle(panel).marginBottom) || 0;
    chromeByRole.set(role, Math.max(0, panel.offsetHeight + margin - content.offsetHeight));
  }

  /// The height a panel occupies, which is what the window geometry adds up.
  function panelHeight(index) {
    const panel = panels.get(index);
    if (!panel) return estimatePanelHeight(index);
    return panelContent(panel).offsetHeight + chromeFor(panel.dataset.role);
  }

  function applyPlaceholder(panel, height) {
    const content = panelContent(panel);
    const role = panel.dataset.role;
    const pixels = `${Math.max(0, Math.round(height - chromeFor(role)))}px`;
    if (content.style.height !== pixels) content.style.height = pixels;
  }

  function ensurePanel(index) {
    let panel = panels.get(index);
    if (panel) return panel;
    const message = bootstrap.messages[index];
    panel = document.createElement('section');
    panel.dataset.role = message.role;
    // A stable hook for scripts, and the attribute the keep-alive escape hatch
    // sets on a message that cannot be reclaimed.
    panel.dataset.messageId = message.id;
    const heading = document.createElement('header');
    const name = document.createElement('strong');
    name.textContent = message.name;
    const details = document.createElement('button');
    details.textContent = '⋯';
    details.title = bootstrap.labels.messageDetails;
    details.setAttribute('aria-label', bootstrap.labels.messageDetails);
    // A snapshot can change the index before this panel is repainted. Follow
    // the message it currently shows, then let refreshPanel update that id.
    details.onclick = () => {
      const id = panel.dataset.messageId;
      if (!bootstrap.messages.some(message => message.id === id)) return;
      return send('messageDetails', { id }).catch(fail);
    };
    heading.append(name, details);
    const content = document.createElement('div');
    content.className = 'message-content';
    // Border box so the placeholder height and the measured render height of
    // this element are the same number.
    content.style.boxSizing = 'border-box';
    content.style.height = `${estimateContent(message)}px`;
    panel.append(heading, content);
    panels.set(index, panel);
    let successor = null;
    for (let probe = index + 1; probe < bootstrap.messages.length && !successor; probe++) {
      successor = panels.get(probe) ?? null;
    }
    if (successor) successor.before(panel); else frontends.append(panel);
    measureChrome(panel, message.role);
    return panel;
  }

  function refreshPanel(index) {
    const message = bootstrap.messages[index];
    const panel = ensurePanel(index);
    if (panel.dataset.messageId !== message.id) {
      panel.dataset.messageId = message.id;
      delete panel.dataset.keKeepAlive;
    }
    if (panel.dataset.role !== message.role) panel.dataset.role = message.role;
    const name = panel.querySelector('strong');
    if (name.textContent !== message.name) name.textContent = message.name;
    const details = panel.querySelector('button');
    if (details.title !== bootstrap.labels.messageDetails) {
      details.title = bootstrap.labels.messageDetails;
      details.setAttribute('aria-label', bootstrap.labels.messageDetails);
    }
    if (materialized.has(index)) return;
    const estimate = estimatePanelHeight(index);
    planner.setEstimate(index, estimate);
    applyPlaceholder(panel, estimate);
  }

  /// Keeps the panel's height while its frames are gone, so unloading a
  /// changed message cannot move the rest of the chat.
  function preserveHeight(index) {
    const panel = panels.get(index);
    if (!panel || !panelSettled(panel)) return;
    const content = panelContent(panel);
    if (content.offsetHeight <= 0) return;
    const height = content.offsetHeight + chromeFor(panel.dataset.role);
    planner.setHeight(index, height);
    applyPlaceholder(panel, height);
  }

  /// The event is the render trigger, as in the helper, so a script listener
  /// registered with `eventMakeFirst` runs before this panel builds its iframes.
  /// Emitting it is an explicit request to render again, which upstream cards
  /// and the host's own update path both rely on, so it always re-derives the
  /// markup rather than reusing it.
  async function renderMessage(messageId) {
    const message = bootstrap.messages[messageId];
    if (!message || !materialized.has(messageId)) return;
    const panel = panels.get(messageId);
    if (!panel || panel.dataset.messageId !== message.id) return;
    rendered.delete(message.id);
    const revision = panel.renderRevision ?? (panel.renderRevision = Symbol());
    await mountMessage(messageId, panel, revision);
  }

  /// Whether the cached display markup still describes what message [index]
  /// would render now. A core refresh replaces the message projections with new
  /// objects while their contents stay the same, so the comparison is on the
  /// fields the render reads, not on object identity.
  function renderCached(message, index) {
    const cached = rendered.get(message.id);
    if (!cached || cached.sequence !== variables.sequence()) return null;
    if (cached.text !== message.text || cached.role !== message.role
      || cached.status !== message.status || cached.swipe_id !== message.swipe_id
      || cached.swipe_count !== message.swipes.length) return null;
    if (cached.depth !== bootstrap.messages.length - index - 1) return null;
    return cached;
  }

  function activate(index) {
    if (closing || materialized.has(index) || !bootstrap.messages[index]) return;
    materialized.add(index);
    // The placeholder height stays until this render's blocks have loaded and
    // been measured: releasing it earlier would collapse the panel, and the
    // window geometry with it, while the frames are still 1px tall.
    const panel = ensurePanel(index);
    panel.renderRevision = Symbol();
    // Scrolling a message out and back is a window decision, not a message
    // change. While the cached markup is current the panel is rebuilt from it,
    // so the display regex and its macros do not run again for a reclaim.
    if (renderCached(bootstrap.messages[index], index)) {
      void remountMessage(index, panel, panel.renderRevision).catch(fail);
    } else {
      void emitRendered(index)?.catch(fail);
    }
  }

  /// Rebuilds a reclaimed panel from its cached markup without re-deriving it.
  async function remountMessage(messageId, panel, revision) {
    const message = bootstrap.messages[messageId];
    if (!message) return;
    const cached = renderCached(message, messageId);
    if (!cached) {
      // The projection moved while this panel was reclaimed, so it is a real
      // render after all.
      await emitRendered(messageId);
      return;
    }
    // A reclaim still unloading may be about to enqueue variable writes; it
    // settles before this render re-enters the window.
    await awaitReclaim(messageId);
    if (closing || panel.renderRevision !== revision || bootstrap.messages[messageId] !== message ||
        panel.dataset.messageId !== message.id || !panel.isConnected) return;
    if (!materialized.has(messageId)) return;
    const contentPanel = panelContent(panel);
    contentPanel.style.height = '';
    contentPanel.replaceChildren();
    panel.__keRendered = false;
    contentPanel.append(...renderBlocks(messageId, message, cached.blocks, revision));
    panel.__keRendered = true;
    scheduleLayoutSync();
    updateStatus();
  }

  /// Whether this panel shows a finished render: the render must have been
  /// built, and every block it produced must have reported a height. Until then
  /// the panel still carries its placeholder rather than its rendered height.
  function panelSettled(panel) {
    if (panel.__keRendered !== true) return false;
    return [...panel.querySelectorAll('iframe')].every(frame => frame.__keMeasured === true);
  }

  /// An explicit compatibility escape hatch for a frontend that keeps state an
  /// iframe reclaim would destroy: a script sets this attribute on the message
  /// panel and the message then stays materialized outside the window. Saving
  /// the HTML cannot restore JavaScript state, so a card that needs it says so
  /// instead of having the host guess or disable scripts for everyone.
  function keepAlive(panel) {
    return panel.dataset.keKeepAlive !== undefined;
  }

  function deactivate(index) {
    const panel = panels.get(index);
    if (!panel || !materialized.has(index)) return;
    if (keepAlive(panel)) return;
    const content = panelContent(panel);
    const role = panel.dataset.role;
    const settled = panelSettled(panel);
    const height = settled ? content.offsetHeight + chromeFor(role) : 0;
    const frames = [...content.querySelectorAll('iframe')];
    // The teardown listener is registered while the frames are still attached,
    // before the detach below; a frame removed first may never report pagehide,
    // and the barrier that guards its final writes would then only time out.
    const pending = beginUnload(frames);
    materialized.delete(index);
    // An in-flight render belongs to the message that just left the window.
    panel.renderRevision = Symbol();
    content.replaceChildren();
    panel.__keRendered = false;
    // Reclaimed before it rendered: put the placeholder back, because a render
    // that was still waiting for its blocks had already released it.
    if (settled && height > chromeFor(role)) {
      planner.setHeight(index, height);
    }
    applyPlaceholder(panel, planner.height(index));
    // A reclaim is a window decision, not a logical message update: the cached
    // markup stays, so coming back into the window remounts it instead of
    // re-deriving it. The teardown itself stays off the scroll path.
    trackReclaim(index, frames, pending);
    updateStatus();
  }

  function emitRendered(index, source) {
    const message = bootstrap.messages[index];
    if (!message) return null;
    return KeveraRuntime.eventSource.emit(
      message.role === 'user' ? 'user_message_rendered' : 'character_message_rendered',
      index, ...(source ? [source] : []));
  }

  function syncWindow() {
    if (closing) return;
    const anchor = frontends.querySelector('section:not([hidden])');
    if (!anchor) return;
    // Panel coordinates: 0 is the top of the first panel, so the container's
    // own padding and anything above it cancel out.
    const scrollTop = anchor.getBoundingClientRect().top;
    const buffer = Math.max(240, Math.round(innerHeight / 2));
    const range = planner.window(-scrollTop, innerHeight, buffer);
    for (const index of [...materialized]) {
      if (!range || index < range.first || index > range.last) deactivate(index);
    }
    if (!range) return;
    for (let index = range.first; index <= range.last && index < bootstrap.messages.length; index++) activate(index);
  }

  function measureFrame(frame) {
    const record = frame.__keMeasure;
    if (!record || !frame.isConnected) return;
    let height = record.target.getBoundingClientRect().height;
    if (record.block.isDocument) {
      const body = frame.contentDocument?.body;
      if (!body) return;
      const rect = body.getBoundingClientRect();
      const style = frame.contentWindow.getComputedStyle(body);
      height = Math.max(rect.bottom, ...[...body.children].map(child => child.getBoundingClientRect().bottom))
        + (parseFloat(style.marginBottom) || 0);
    }
    const pixels = `${Math.max(1, Math.ceil(height))}px`;
    if (frame.style.height !== pixels) frame.style.height = pixels;
    frame.__keMeasured = true;
  }

  function updateStatus() {
    if (lastError) return;
    // Only the chat surface reports on message frontends; while the helper is
    // open the messages are legitimately not materialized.
    const text = materialized.size > 0 || bootstrap.helper_visible ? '' : bootstrap.labels.noFrontend;
    if (status.textContent !== text) status.textContent = text;
  }

  /// One frame for every pending measurement, then one follow-scroll and one
  /// window update. Each active iframe used to schedule its own frame and
  /// scroll, which multiplied both by the number of visible messages.
  function scheduleLayoutSync() {
    if (layoutFrame) return;
    layoutFrame = requestAnimationFrame(() => {
      layoutFrame = 0;
      for (const frame of pendingMeasures) measureFrame(frame);
      pendingMeasures.clear();
      if (frontends.isConnected) {
        for (const index of materialized) {
          const panel = panels.get(index);
          if (!panel) continue;
          // Frames that have not reported a height yet still stand at 1px, so
          // the panel keeps the placeholder its estimate came from until then.
          if (!panelSettled(panel)) {
            applyPlaceholder(panel, planner.height(index));
            continue;
          }
          const content = panelContent(panel);
          if (content.style.height !== '') content.style.height = '';
          planner.setHeight(index, panelHeight(index));
        }
      }
      followLatest();
      // Helper changes the viewport and padding. Keep the saved chat offset
      // through those asynchronous measurements until a gesture.
      if (!bootstrap.helper_visible && !following && !userScrolling) scrollTo(0, chatScroll);
      syncWindow();
    });
  }

  function scheduleMeasure(frame) {
    pendingMeasures.add(frame);
    scheduleLayoutSync();
  }

  /// A logical message update: the stored text or status changed, or the
  /// projection it renders through did. The rendered markup is re-derived, and
  /// only a materialized panel is actually re-rendered.
  async function updateMessage(messageId, source) {
    if (closing) return;
    const message = bootstrap.messages[messageId];
    if (!message) return;
    rendered.delete(message.id);
    if (!materialized.has(messageId)) return;
    const panel = panels.get(messageId);
    if (panel) panel.renderRevision = Symbol();
    await emitRendered(messageId, source);
  }

  /// The initial render of a message: built once when it enters the window, and
  /// reused on later entries while the cached markup is still current.
  async function mountMessage(messageId, panel, revision) {
    const message = bootstrap.messages[messageId];
    if (!message) return;
    // One mount per revision at a time. A queued event that lost the race must
    // not render over the newer revision that already owns the panel, and an
    // aborted mount must not block a later retry of the same revision.
    if (panel.__keMounting === revision) return;
    panel.__keMounting = revision;
    try {
      await mountRevision(messageId, panel, revision, message);
    } finally {
      if (panel.__keMounting === revision) delete panel.__keMounting;
    }
  }

  async function mountRevision(messageId, panel, revision, message) {
    const contentPanel = panelContent(panel);
    if (panel.dataset.role !== message.role) panel.dataset.role = message.role;
    if (followNewMessages) following = true;
    // The frames of the render this one replaces are part of this update: their
    // pagehide writes are registered and observed like a window reclaim, and
    // their teardown settles before this render reads variables.
    const previous = [...contentPanel.querySelectorAll('iframe')];
    if (previous.length) {
      const pending = beginUnload(previous);
      contentPanel.replaceChildren();
      panel.__keRendered = false;
      trackReclaim(messageId, previous, pending);
      await awaitReclaim(messageId);
    }
    if (closing || panel.renderRevision !== revision || bootstrap.messages[messageId] !== message || !panel.isConnected) return;
    if (!materialized.has(messageId)) return;
    contentPanel.style.height = '';
    contentPanel.replaceChildren();
    panel.__keRendered = false;
    if (message.status === 'generating') {
      const pending = document.createElement('p'); pending.textContent = bootstrap.labels.generating;
      contentPanel.append(pending);
      // Waiting text is this message's whole render until it completes.
      panel.__keRendered = true;
      scheduleLayoutSync();
      return;
    }
    const displayed = regexRuntime.render(message.text, message.role === 'user' ? 'user_input' : 'ai_output', bootstrap.messages.length - messageId - 1);
    const { blocks } = await send('renderMarkdown', { text: displayed });
    if (closing || panel.renderRevision !== revision || bootstrap.messages[messageId] !== message || !panel.isConnected) return;
    if (!materialized.has(messageId)) return;
    rendered.set(message.id, { sequence: variables.sequence(), text: message.text,
      role: message.role, status: message.status, swipe_id: message.swipe_id,
      swipe_count: message.swipes.length,
      depth: bootstrap.messages.length - messageId - 1, displayed, blocks });
    contentPanel.append(...renderBlocks(messageId, message, blocks, revision));
    // A message whose blocks are all empty still rendered; it just has no frame
    // to measure, so the placeholder has to give way to its real height.
    panel.__keRendered = true;
    scheduleLayoutSync();
    updateStatus();
  }

  /// Builds the iframes for [blocks]. Every teardown callback checks [revision],
  /// so a block from a render that has since been replaced cannot mutate the
  /// panel the newer render owns.
  function renderBlocks(messageId, message, blocks, revision) {
    const frames = [];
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
        frame.__keMeasure = { block, target: content };
        // A fragment's flow-root contains margins without including the
        // iframe viewport floor. Full documents keep their own body sizing.
        const updateViewport = () => {
          doc.documentElement.style.setProperty('--TH-viewport-height', `${innerHeight}px`);
          scheduleMeasure(frame);
        };
        frame.__keViewport = updateViewport;
        updateViewport();
        const observer = new ResizeObserver(() => scheduleMeasure(frame));
        observer.observe(content);
        const mutations = new MutationObserver(() => scheduleMeasure(frame));
        mutations.observe(content, { childList: true, subtree: true, attributes: true, attributeFilter: ['open', 'style', 'class', 'hidden'] });
        const fonts = () => scheduleMeasure(frame);
        doc.fonts.addEventListener('loadingdone', fonts);
        for (const event of ['touchstart', 'wheel', 'keydown']) doc.addEventListener(event, userInteracted, { passive: true });
        frame.contentWindow.addEventListener('pagehide', () => {
          observer.disconnect();
          mutations.disconnect();
          doc.fonts.removeEventListener('loadingdone', fonts);
          for (const event of ['touchstart', 'wheel', 'keydown']) doc.removeEventListener(event, userInteracted);
          pendingMeasures.delete(frame);
          frame.__keViewport = null;
          // A newer revision owns this panel now; this block may not touch it.
          if (panelLive(messageId, revision)) scheduleLayoutSync();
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
      let documentHtml = content;
      if (block.isDocument) {
        // In a headless document, insert before the body but after the doctype
        // and html opener so the browser keeps its document mode and attributes.
        let opening, htmlOpening, doctype;
        for (const candidate of content.matchAll(/<!--[\s\S]*?(?:-->|$)|<!doctype\b(?:"[^"]*"|'[^']*'|[^'"<>])*>|<(?:head|html|body)\b(?:"[^"]*"|'[^']*'|[^'"<>])*>/gi)) {
          const tag = candidate[0].toLowerCase();
          if (tag.startsWith('<!--')) continue;
          if (tag.startsWith('<head')) { opening = candidate; break; }
          if (tag.startsWith('<body')) break;
          if (tag.startsWith('<html') && !htmlOpening) htmlOpening = candidate;
          if (tag.startsWith('<!doctype') && !doctype) doctype = candidate;
        }
        const insertion = opening ?? htmlOpening ?? doctype;
        const offset = insertion ? insertion.index + insertion[0].length : 0;
        documentHtml = content.slice(0, offset) + (opening ? head : `<head>${head}</head>`) + content.slice(offset);
      }
      frame.srcdoc = block.isDocument
        ? KeveraRuntime.replaceVhInContent(documentHtml)
        : `<!doctype html><html><head>${head}</head><body>${KeveraRuntime.replaceVhInContent(content)}</body></html>`;
      frames.push(frame);
      void KeveraRuntime.eventSource.emit('message_iframe_render_started', frame.name).catch(fail);
    }
    return frames;
  }

  function panelLive(messageId, revision) {
    const panel = panels.get(messageId);
    return !!panel && panel.renderRevision === revision && panel.isConnected;
  }

  async function refreshMessages(indices, mode, awaitListeners = true, source) {
    if (closing) return;
    if (mode === 'none') return;
    // A full pass re-establishes the window: every message keeps the height it
    // was measured with, while new and changed ones fall back to an estimate.
    if (mode === 'all') {
      planner.reset(bootstrap.messages.map(message => message.id), index => estimatePanelHeight(index));
    }
    const targets = (mode === 'all' ? bootstrap.messages.map((_, index) => index) : indices)
      .map(index => ({ index, id: bootstrap.messages[index]?.id }));
    for (const { index, id } of targets) {
      if (!id || bootstrap.messages[index]?.id !== id) continue;
      refreshPanel(index);
      // Windowed out: only its placeholder and estimate are refreshed, and the
      // render happens when it comes back into view.
      if (!materialized.has(index)) continue;
      // A logical update re-derives the markup; the waiting text for a message
      // that is still generating is an update, not a remount.
      const emitted = updateMessage(index, source);
      if (awaitListeners) await emitted; else void emitted.catch(fail);
    }
    updateStatus();
  }

  for (const event of ['touchstart', 'wheel', 'keydown']) addEventListener(event, userInteracted, { passive: true });
  addEventListener('scroll', () => {
    if (!bootstrap.helper_visible && userScrolling) {
      following = nearBottom();
      chatScroll = scrollY;
    }
    // Windowing follows the scroll, one update per frame.
    scheduleLayoutSync();
  }, { passive: true });
  // One listener for every materialized frame instead of one per iframe.
  addEventListener('resize', () => {
    for (const index of materialized) {
      for (const frame of panels.get(index)?.querySelectorAll('iframe') ?? []) frame.__keViewport?.();
    }
    scheduleLayoutSync();
  }, { passive: true });
  await renderScripts();
  renderRegexPanel();
  await publishDisplayEnabled();
  await renderWorldbooks();
  followNewMessages = !bootstrap.helper_visible;
  await refreshMessages([], 'all');
  followNewMessages = false;
  // Placeholders exist now, so the first window can be measured and rendered.
  syncWindow();
  scheduleLayoutSync();
  await KeveraRuntime.eventSource.emit('chat_id_changed', bootstrap.conversation_id);

} catch (error) { fail(error); }

})();
