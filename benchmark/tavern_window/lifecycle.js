// Lifecycle harness: runs the real tavern host.js against a fabricated native
// bridge in a browser DOM and asserts the reclaim/remount behaviour that the
// host-side unit tests cannot observe (real iframes, real layout, real unload).
// Standalone diagnostic; the shipping app never loads it. See README.md.
//
// Chromium does not fire `pagehide` when an iframe is removed from the document,
// while Gecko does -- and the host relies on that: the reclaim barrier exists so
// the writes a frontend enqueues in its pagehide handler are in before a flush
// answers. This harness therefore synthesizes the callback the way Gecko
// delivers it, and records whether the frame was still connected when it
// arrived. Without the shim every reclaim in this browser can only time out.
(() => {
  const params = new URLSearchParams(location.search);
  const MESSAGE_COUNT = Number(params.get('messages') ?? 30);
  const errors = [];
  const checks = [];
  function check(name, ok, detail) {
    checks.push({ name, ok: !!ok, detail: detail === undefined ? null : detail });
  }

  // The body carries a supported macro, so every conversion runs the macro
  // substitution inside the display projection. The conversion count is the
  // observable: a message converted twice is a message whose macros were
  // evaluated twice. (The engine rejects {{random}}/{{pick}} as unsupported, so
  // they cannot be the fixture's non-deterministic macro.)
  const text = index => `Message ${index} body {{user}} marker-${index}`;
  const messages = Array.from({ length: MESSAGE_COUNT }, (_value, index) => {
    const body = text(index);
    return {
      id: `m${index}`,
      role: index % 2 === 0 ? 'user' : 'assistant',
      status: 'complete',
      name: index % 2 === 0 ? 'You' : 'Assistant',
      swipe_id: 0,
      swipes: [body],
      swipe_ids: [`m${index}:0`],
      is_hidden: false,
      text: body,
    };
  });

  const labels = {
    messageDetails: 'Details', generating: 'Generating…', scriptSettings: 'Scripts',
    worldbooks: 'World books', worldbookEntryName: 'Name', enabled: 'Enabled',
    newWorldbook: 'New world book', newWorldbookEntry: 'New entry', worldbookName: 'Name',
    worldbookContent: 'Content', bindChatWorldbook: 'Bind', delete: 'Delete',
    regexes: 'Regexes', globalRegexes: 'Global regexes', unnamedRegex: 'Unnamed',
    noFrontend: 'No frontend', scripts: 'Scripts', global: 'Global', preset: 'Preset',
    character: 'Character', newScript: 'New script', scriptName: 'Name',
    scriptSource: 'Source', edit: 'Edit', save: 'Save', cancel: 'Cancel',
  };

  // Counts display conversions. Each conversion evaluates {{random}} through the
  // enabled display regex, so a message converted twice shows the macro being
  // re-evaluated twice.
  let conversions = 0;
  const convertedTexts = [];
  let sequence = 0;
  const pagehideWrites = [];
  const pagehideConnected = [];
  const flushReplies = [];
  let lastFlushOperation = null;

  // Each frontend writes to the parent from its pagehide handler, the way a real
  // card's variable flush does. The iframe also counts pagehide registrations on
  // its own window, because the host's listener is registered in the iframe's
  // realm: only from inside can the harness tell whether the listener existed
  // when the frame was detached, which is what Gecko's one-shot callback needs.
  const keepAliveIndex = params.get('keepAlive') === null ? null : Number(params.get('keepAlive'));
  const bodyHtml = index =>
    `<div data-message="${index}"><script>`
    + (index === keepAliveIndex ? `keepMessageAlive();` : '')
    + `window.__kePagehideRegistered = 0;`
    + `const realAdd = window.addEventListener.bind(window);`
    + `window.addEventListener = (type, listener, options) => {`
    + `  if (type === 'pagehide') window.__kePagehideRegistered++;`
    + `  return realAdd(type, listener, options);`
    + `};`
    + `window.addEventListener('pagehide', () => { parent.__pagehideWrite(${index}); });`
    + `</script><span>body ${index}</span></div>`;
  window.__pagehideWrite = index => { pagehideWrites.push(index); pagehidePending--; };

  // A real bridge serializes the snapshot, so each refresh hands the host fresh
  // objects for unchanged content. Rebuilding the projection here reproduces
  // that: only the fields the harness actually mutates differ between calls.
  const bootstrap = () => JSON.parse(JSON.stringify({
    epoch: 'e1',
    conversation_id: 'c1',
    locale: 'en-US',
    helper_visible: false,
    presentation: {},
    labels,
    messages,
    transcript: messages.map(message => message.id).join(','),
    macro_environment: { user: 'You', char: 'Assistant' },
    send_if_empty: '',
    depth_prompt: { prompt: '' },
    creator_notes: '',
    character_version: '',
    greetings: { first_mes: '', alternate_greetings: [] },
    host_settings: { settings: {}, revision: 'r1' },
    scripts: { global: { owner: 'global', revision: 'r1', enabled: false, trees: [] } },
    // One enabled display rule, so the host's display projection exists and a
    // conversion means the regex ran.
    regexes: {
      global: {
        owner: 'global', revision: 'r1', enabled: true,
        rules: [{
          id: 'random-marker', scriptName: 'random marker', disabled: false,
          runOnEdit: false,
          findRegex: '/(?:)/g',
          trimStrings: [],
          replaceString: '',
          placement: [1, 2], markdownOnly: true, promptOnly: false,
          substituteRegex: 0, minDepth: null, maxDepth: null,
        }],
      },
    },
    worldbooks: {
      names: [],
      settings: { revision: 'r1', data: {} },
      bindings: { global: { revision: 'r1', data: { names: [] } } },
    },
    variables: Object.fromEntries([
      ['global', { version: { owner: 'global', revision: 'r1', epoch: 'e1' }, variables_json: '{}' }],
      ['chat', { version: { owner: 'chat', revision: 'r1', epoch: 'e1' }, variables_json: '{}' }],
      ...messages.map(message => [`message:${message.id}`, {
        version: { owner: message.id, revision: 'r1', epoch: 'e1' }, variables_json: '{}',
      }]),
    ]),
  }));

  const blocksFor = index => [{ isDocument: false, html: bodyHtml(index) }];
  const reply = (id, result, error) => {
    window.postMessage({ channel: 'kevera-response', payload: { id, result, error, message: error } }, '*');
  };

  window.addEventListener('message', event => {
    if (event.source !== window) return;
    const payload = event.data?.payload;
    if (event.data?.channel === 'kevera-request') {
      // A reply the host posts back for a flush carries no method.
      if (!payload || typeof payload.method !== 'string') {
        if (payload && payload.flushed) {
          flushReplies.push({
            operation: lastFlushOperation,
            writes: pagehideWrites.length,
            pending: pagehidePending,
          });
        }
        return;
      }
      try {
        if (payload.method === 'bootstrap') return reply(payload.id, bootstrap());
        if (payload.method === 'renderMarkdown') {
          // The converted text carries the message's marker, so a conversion of
          // the same message is identifiable.
          const marker = /marker-(\d+)/.exec(payload.args.text);
          const index = marker ? Number(marker[1]) : -1;
          conversions++;
          convertedTexts.push(index);
          return reply(payload.id, { blocks: blocksFor(index) });
        }
        if (payload.method === 'reportError') {
          errors.push(String(payload.args?.message ?? ''));
          return reply(payload.id, '{}');
        }
        if (payload.method === 'replaceVariables') {
          sequence++;
          pagehideWrites.push(`variables:${sequence}`);
          return reply(payload.id, {
            variables_json: payload.args.variables_json,
            version: { ...payload.args.expected, revision: `r${sequence}` },
          });
        }
        if (payload.method === 'flush' || payload.method === 'checkpoint') {
          lastFlushOperation = payload.method;
          // Answered after the host took its barrier: every pagehide write the
          // fixture performed must already be counted here.
          return reply(payload.id, '{}');
        }
        return reply(payload.id, '{}');
      } catch (error) {
        reply(payload.id, null, String(error));
      }
      return;
    }
  });

  // Gecko delivers pagehide once, at teardown, and asynchronously: the
  // frontend's flush and the host's teardown signal arrive after the element is
  // already gone. Chromium detaches silently and keeps delivering events to a
  // detached window, so the callback is synthesized here with that same delay --
  // and the ordering is read from listener state at the detach instant rather
  // than from event delivery, which this browser cannot distinguish.
  // Pagehide listeners on a message iframe's window, counted at the instant the
  // frame leaves the document. Two are baseline: the fixture's own write
  // listener and the host's observer cleanup. A reclaim that registers its
  // teardown listener before detaching brings this to 3; one that registers
  // after leaves it at 2. The host detaches by clearing the content container,
  // so both `remove()` and `replaceChildren()` are covered.
  const listenersAtDetach = [];
  const PAGEHIDE_DELAY_MS = 150;
  // Frames detached whose pagehide has not arrived yet: a correct barrier must
  // never answer while this is non-zero.
  let pagehidePending = 0;
  let detaching = false;
  function pagehideFor(frame) {
    if (!frame.isConnected) return;
    pagehideConnected.push(frame.name);
    pagehidePending++;
    const target = frame.contentWindow;
    listenersAtDetach.push(target ? target.__kePagehideRegistered : null);
    // Captured before detach: the window becomes unreachable once it is gone.
    setTimeout(() => {
      try {
        if (target) target.dispatchEvent(new Event('pagehide'));
      } catch (error) {
        errors.push(`deferred pagehide: ${error}`);
      }
    }, PAGEHIDE_DELAY_MS);
  }
  function detachingFrame(frame, run) {
    if (detaching || !frame) return run();
    detaching = true;
    try { pagehideFor(frame); } finally { detaching = false; }
    return run();
  }
  const realRemove = HTMLIFrameElement.prototype.remove;
  HTMLIFrameElement.prototype.remove = function remove() {
    return detachingFrame(this, () => realRemove.call(this));
  };
  const realReplaceChildren = Element.prototype.replaceChildren;
  Element.prototype.replaceChildren = function replaceChildren(...nodes) {
    const removed = [...this.children]
      .filter(child => child instanceof HTMLIFrameElement && !nodes.includes(child));
    return detachingFrame(removed[0], () => realReplaceChildren.call(this, ...nodes));
  };

  const frames = () => [...document.querySelectorAll('#frontends iframe')];
  const sections = () => [...document.querySelectorAll('#frontends > section')];
  const liveIndices = () => sections()
    .map((section, index) => (section.querySelector('iframe') ? index : -1))
    .filter(index => index >= 0);
  const settle = (ms = 500) => new Promise(resolve => setTimeout(resolve, ms));
  // Headless virtual time can stop servicing rAF, which would freeze the host's
  // per-frame scheduler for reasons unrelated to it.
  let rafTicks = 0;
  const tick = () => { rafTicks++; requestAnimationFrame(tick); };
  requestAnimationFrame(tick);
  const scrollToIndex = index => {
    const section = sections()[index];
    if (section) scrollTo(0, Math.max(0, section.getBoundingClientRect().top + scrollY - 20));
  };

  async function waitForFrames(ms = 8000) {
    const deadline = Date.now() + ms;
    while (Date.now() < deadline && frames().length === 0) await settle(100);
  }

  // Scrolls and waits for the message window to actually move, because the
  // document height is still converging while placeholders become real heights.
  async function scrollUntil(target, predicate, ms = 6000) {
    const deadline = Date.now() + ms;
    while (Date.now() < deadline) {
      scrollTo(0, target === 'bottom' ? document.documentElement.scrollHeight : target);
      if (predicate()) return true;
      await settle(200);
    }
    return predicate();
  }

  async function run() {
    // The host boots asynchronously after its script load event, and its boot
    // re-pins the view to the latest message. Wait for the first window, then
    // announce a reader gesture: before that the gesture would be overwritten.
    await waitForFrames();
    await settle(1200);
    dispatchEvent(new WheelEvent('wheel', { bubbles: true, deltaY: -120 }));
    await settle(300);

    const startupLive = liveIndices();
    check('the window is materialized at startup', startupLive.length > 0, startupLive.join(','));
    const bottom = MESSAGE_COUNT - 1;

    // 1. Reclaim then immediately reactivate.
    await scrollUntil(0, () => !liveIndices().includes(bottom));
    await settle(600);
    const afterTop = liveIndices();
    check('scrolling to the top reclaims the tail', !afterTop.includes(bottom), `scrollY ${Math.round(scrollY)}; live ${afterTop.join(',')}`);
    check(
      'every reclaimed frame reported pagehide while still attached',
      pagehideConnected.length > 0 && pagehideWrites.length > 0,
      `frames ${pagehideConnected.length}, writes ${pagehideWrites.length}`,
    );
    check(
      'the teardown listener was registered before the frame was detached',
      listenersAtDetach.length > 0 && listenersAtDetach.every(value => value >= 3),
      `listeners at detach: ${[...new Set(listenersAtDetach)].join(',')} (min ${Math.min(...listenersAtDetach)})`,
    );
    const beforeRemount = conversions;
    await scrollUntil('bottom', () => liveIndices().includes(bottom));
    await settle(600);
    check('scrolling back remounts the tail', liveIndices().includes(bottom), `scrollY ${Math.round(scrollY)}; live ${liveIndices().join(',')}`);
    check(
      'a remount does not re-derive the display markup',
      conversions === beforeRemount,
      `conversions ${beforeRemount} -> ${conversions}`,
    );
    check(
      'the remounted message has live frames again',
      frames().some(frame => frame.name.startsWith(`TH-message--${bottom}--`)),
    );

    // 2. A write barrier must not answer while a reclaim is still unloading.
    //    The teardown callback is synthesized with a delay, and the barrier is
    //    requested as soon as the reclaim is observed, so a host that registered
    //    its listener after detaching answers with the write still missing.
    lastFlushOperation = null;
    const nextFrame = () => new Promise(resolve => requestAnimationFrame(resolve));
    // Scrolling to the bottom re-enabled follow-the-latest; announce a reader
    // gesture again so the window may leave the tail.
    dispatchEvent(new WheelEvent('wheel', { bubbles: true, deltaY: -120 }));
    await nextFrame();
    // Observe the reclaim on the frame boundary and ask for the barrier in the
    // same frame, so the request genuinely races the delayed teardown callback.
    let barrierRequested = false;
    for (let frame = 0; frame < 400; frame++) {
      scrollTo(0, 0);
      const reclaimed = !liveIndices().includes(bottom);
      if (reclaimed) {
        window.postMessage({ channel: 'kevera-response', payload: { flush: 'flush', operation: 'checkpoint' } }, '*');
        barrierRequested = true;
        break;
      }
      await nextFrame();
    }
    check('the reclaim was observed before the barrier request', barrierRequested, `scrollY ${Math.round(scrollY)}`);
    await settle(1200);
    const barrier = flushReplies.at(-1);
    check(
      'the checkpoint barrier waited for a reclaim that was still unloading',
      !!barrier && barrier.pending === 0,
      barrier ? JSON.stringify(barrier) : 'no barrier reply',
    );

    // 3. A logical update re-derives exactly the message that changed. The
    //    target is a message the window currently holds, so the check does not
    //    depend on reaching a particular scroll offset.
    await scrollUntil('bottom', () => liveIndices().length > 0);
    await settle(600);
    const updating = liveIndices().at(-1);
    const beforeUpdate = conversions;
    convertedTexts.length = 0;
    messages[updating].text = `Message ${updating} rewritten {{user}} marker-${updating}`;
    messages[updating].swipes[0] = messages[updating].text;
    window.postMessage({ channel: 'kevera-response', payload: { flush: 'refresh', operation: 'refresh' } }, '*');
    await settle(1400);
    check(
      'a logical update re-derives the changed message once',
      conversions === beforeUpdate + 1 && convertedTexts.join(',') === String(updating),
      `conversions ${beforeUpdate} -> ${conversions}, messages ${convertedTexts.join(',')}`,
    );
    check(
      'the updated message is rendered from the new text',
      frames().some(frame => frame.name.startsWith(`TH-message--${updating}--`)),
      liveIndices().join(','),
    );

    // 4. Repeated scrolling must not re-derive anything.
    const beforeLoop = conversions;
    for (let round = 0; round < 4; round++) {
      scrollTo(0, 0);
      await settle(900);
      scrollTo(0, document.documentElement.scrollHeight);
      await settle(900);
    }
    check(
      'repeated scrolling re-derives nothing',
      conversions === beforeLoop,
      `extra conversions: ${conversions - beforeLoop}`,
    );
    // 5. The explicit keep-alive escape hatch: a frontend that cannot be
    //    reclaimed stays materialized while the window moves away from it.
    if (keepAliveIndex !== null) {
      scrollUntil('bottom', () => liveIndices().includes(keepAliveIndex));
      await settle(800);
      check('the keep-alive message materialized', liveIndices().includes(keepAliveIndex), liveIndices().join(','));
      scrollUntil(0, () => !liveIndices().includes(bottom));
      await settle(800);
      check(
        'a keep-alive message survives leaving the window',
        liveIndices().includes(keepAliveIndex),
        `scrollY ${Math.round(scrollY)}; live ${liveIndices().join(',')}`,
      );
    }
    check('no host errors', errors.length === 0, errors.join(' | '));

    const report = {
      messages: MESSAGE_COUNT,
      conversions,
      rafTicks,
      pagehideFrames: pagehideConnected.length,
      pagehideWrites: pagehideWrites.length,
      listenersAtDetach,
      liveAtEnd: liveIndices(),
      checks,
      errors,
      status: document.querySelector('#status').textContent,
    };
    const result = document.createElement('pre');
    result.id = 'lifecycle-result';
    result.textContent = JSON.stringify(report, null, 2);
    document.body.append(result);
    window.__lifecycleResult = report;
  }

  const script = document.createElement('script');
  script.src = params.get('host') === 'before' ? 'host-before-lifecycle.js' : 'host.js';
  script.defer = true;
  script.addEventListener('load', () => { void run(); });
  document.head.append(script);
})();
