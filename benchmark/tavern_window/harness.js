// Diagnostic harness: runs the real tavern host.js against a fabricated native
// bridge in a browser, then reports how many message iframes stay alive and how
// the scroll geometry behaves. Not part of the app; see README.md.
(() => {
  const params = new URLSearchParams(location.search);
  const MESSAGE_COUNT = Number(params.get('messages') ?? 60);
  const VARIANT = params.get('host') === 'before' ? 'before' : 'after';
  const errors = [];
  const log = [];

  const text = index =>
    `Message ${index}: ` +
    `lorem ipsum dolor sit amet consectetur adipiscing elit sed do eiusmod tempor. `.repeat(1 + (index % 7)) +
    `End of message ${index}.`;

  const messages = Array.from({ length: MESSAGE_COUNT }, (_value, index) => {
    const body = text(index);
    return {
      id: `m${index}`,
      role: index % 2 === 0 ? 'user' : 'assistant',
      status: 'complete',
      name: index % 2 === 0 ? 'You' : 'Assistant',
      swipe_id: 0,
      swipes: [body],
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

  const bootstrap = () => ({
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
    regexes: { global: { owner: 'global', revision: 'r1', enabled: false, rules: [] } },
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
  });

  // Deterministic block height per message, so both variants lay out the same
  // transcript and the difference is only which messages hold an iframe.
  const blocksFor = message => [{
    isDocument: false,
    html: `<div style="height:${80 + (message.text.length % 260)}px">${message.text.slice(0, 40)}</div>`,
  }];

  const reply = (id, result, error) => {
    window.postMessage({ channel: 'kevera-response', payload: { id, result, error, message: error } }, '*');
  };

  window.addEventListener('message', event => {
    if (event.source !== window) return;
    if (event.data?.channel !== 'kevera-request') return;
    const payload = event.data.payload;
    if (!payload || typeof payload.method !== 'string') return;
    try {
      if (payload.method === 'bootstrap') return reply(payload.id, bootstrap());
      if (payload.method === 'renderMarkdown') {
        const message = messages.find(entry => entry.text === payload.args.text) ?? messages[0];
        return reply(payload.id, { blocks: blocksFor(message) });
      }
      if (payload.method === 'reportError') {
        errors.push(String(payload.args?.message ?? ''));
        return reply(payload.id, '{}');
      }
      return reply(payload.id, '{}');
    } catch (error) {
      reply(payload.id, null, String(error));
    }
  });

  const frameCount = () => document.querySelectorAll('#frontends iframe').length;
  const sectionCount = () => document.querySelectorAll('#frontends > section').length;
  // Which messages currently hold a live frontend, by message index.
  const liveIndices = () => [...document.querySelectorAll('#frontends > section')]
    .map((section, index) => (section.querySelector('iframe') ? index : -1))
    .filter(index => index >= 0);
  const settle = (ms = 700) => new Promise(resolve => setTimeout(resolve, ms));
  // Distributed view of what the placeholder heights actually are.
  const panelHeightStats = () => {
    const heights = [...document.querySelectorAll('#frontends > section')]
      .map(section => section.offsetHeight).sort((a, b) => a - b);
    if (!heights.length) return null;
    return {
      count: heights.length,
      min: heights[0],
      median: heights[Math.floor(heights.length / 2)],
      max: heights.at(-1),
      sum: heights.reduce((total, value) => total + value, 0),
    };
  };
  // Harness-side counters: headless virtual time can stop servicing rAF, which
  // would freeze the host's per-frame scheduler for reasons unrelated to it.
  let rafTicks = 0;
  const tick = () => { rafTicks++; requestAnimationFrame(tick); };
  requestAnimationFrame(tick);
  let scrollEvents = 0;
  window.addEventListener('scroll', () => { scrollEvents++; }, { passive: true });

  async function run() {
    const started = performance.now();
    let firstFrame = 0;
    // Wait for the first iframe, then for the window to stop changing.
    for (let attempt = 0; attempt < 120; attempt++) {
      await settle(50);
      if (frameCount() > 0) { firstFrame = performance.now() - started; break; }
    }
    await settle(900);
    const positions = [];
    const record = async label => {
      await settle(700);
      positions.push({
        label,
        scrollY: Math.round(scrollY),
        iframes: frameCount(),
        sections: sectionCount(),
        live: liveIndices(),
        rafTicks,
        scrollEvents,
        panelHeights: panelHeightStats(),
        scrollHeight: document.documentElement.scrollHeight,
      });
    };
    await record('startup');
    // The chat opens pinned to the latest message. Announce a user gesture so
    // the host stops following and lets the harness scroll like a reader does.
    dispatchEvent(new Event('wheel', { bubbles: true }));
    const total = document.documentElement.scrollHeight;
    for (let step = 0; step <= 12; step++) {
      scrollTo(0, Math.round((total - innerHeight) * (step / 12)));
      await record(`scroll ${step}/12`);
    }
    // Back to the bottom: the reclaimed placeholders must still add up.
    scrollTo(0, document.documentElement.scrollHeight);
    await record('bottom again');
    // The last section should end at the viewport bottom once settled: that is
    // the placeholder geometry agreeing with the rendered heights.
    await settle(1200);
    const lastSection = document.querySelector('#frontends > section:last-of-type');
    const lastBottomGap = lastSection
      ? Math.round(innerHeight - lastSection.getBoundingClientRect().bottom) : null;
    // Re-read after another measurement round: a stable reader position means
    // the visible messages stay where they were while heights were refined.
    const beforeRects = liveIndices().map(index =>
      document.querySelectorAll('#frontends > section')[index].getBoundingClientRect().top);
    const heightBefore = document.documentElement.scrollHeight;
    await settle(1500);
    const heightAfter = document.documentElement.scrollHeight;
    const afterRects = liveIndices().map(index =>
      document.querySelectorAll('#frontends > section')[index].getBoundingClientRect().top);
    const settleDrift = afterRects.length === beforeRects.length
      ? Math.round(Math.max(...afterRects.map((value, index) => Math.abs(value - beforeRects[index]))))
      : null;
    const report = {
      variant: VARIANT,
      messages: MESSAGE_COUNT,
      viewport: { width: innerWidth, height: innerHeight },
      msToFirstIframe: Math.round(firstFrame),
      msToSettle: Math.round(performance.now() - started),
      lastBottomGapPx: lastBottomGap,
      settleDriftPx: settleDrift,
      heightBeforeRefinement: heightBefore,
      heightAfterRefinement: heightAfter,
      status: document.querySelector('#status').textContent,
      positions,
      errors,
      log,
    };
    const result = document.createElement('pre');
    result.id = 'harness-result';
    result.textContent = JSON.stringify(report, null, 2);
    document.body.append(result);
    window.__harnessResult = report;
  }

  const script = document.createElement('script');
  script.src = VARIANT === 'before' ? 'host-before.js' : 'host.js';
  script.defer = true;
  script.addEventListener('load', () => { void run(); });
  document.head.append(script);
})();
