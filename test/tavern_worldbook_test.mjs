import assert from 'node:assert/strict';
import { test } from 'node:test';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';
import { createRequire } from 'node:module';
import { scanWorldbooks as scan } from '../tavern/upstream/st/worldbook.js';
import { evaluateClassicMacros } from '../tavern/upstream/st/macros.js';
import { prepareHistoryPreview, previewTextTokens } from '../tavern/input.js';
import '../android/app/src/main/assets/tavern-host/variables.js';
const defaultSettings = JSON.parse(readFileSync(new URL('../rust/src/storage/tavern/worldbooks/settings.json', import.meta.url), 'utf8'));
const scanWorldbooks = (store, ...args) => scan({settings:{data:defaultSettings}, ...store}, ...args);
// Gecko has ErrorEvent; the host reports swallowed listener errors through it.
class HostErrorEvent extends Event { constructor(type, init = {}) { super(type); this.error = init.error; this.message = init.message ?? ''; } }
const entry = values => ({world:'Book',uid:1,disable:false,position:0,constant:false,selective:true,key:['KEY'],keysecondary:[],selectiveLogic:0,scanDepth:null,
  order:100,content:'content',triggers:[],useProbability:true,probability:100,...values});

test('outlet entries stay out of every injection slot and serve the outlet macro', () => {
  const variables = {chat:{},global:{}};
  const sub = text => evaluateClassicMacros(text,{},variables).text;
  const result = scanWorldbooks({entries:[
    entry({uid:1,constant:true,position:7,outletName:'main',order:100,content:'OUTLET_ONE'}),
    entry({uid:2,constant:true,position:7,outletName:'main',order:50,content:'OUTLET_TWO'}),
    entry({uid:3,constant:true,position:7,outletName:'',order:10,content:'UNNAMED'}),
    entry({uid:4,constant:true,position:0,order:1,content:'BEFORE'}),
  ]},[],'input',4000,sub,[],previewTextTokens);
  // ST keeps outlets out of before/after/depth; an unnamed outlet is unreachable.
  assert.equal(result.before,'BEFORE');
  assert.equal(result.after,'');
  assert.deepEqual(result.depth,[]);
  assert.deepEqual(result.outlets,{main:'OUTLET_ONE\nOUTLET_TWO'});
  assert.deepEqual(result.activated.map(entry => entry.uid),[1,2,3,4]);
  const outlets = {macro_outlets:result.outlets};
  assert.equal(evaluateClassicMacros('A{{outlet::main}}B',outlets,variables).text,'AOUTLET_ONE\nOUTLET_TWOB');
  assert.equal(evaluateClassicMacros('{{outlet::absent}}',outlets,variables).text,'');
  assert.equal(evaluateClassicMacros('{{outlet::toString}}|{{outlet::__proto__}}',outlets,variables).text,'|');
  // A position Kevera does not implement still fails instead of guessing.
  assert.throws(() => scanWorldbooks({entries:[entry({position:8})]},[],'input',4000,sub,[],previewTextTokens), /tavern_unsupported/);
});

test('outlet names matching object prototype properties remain addressable', () => {
  const variables = {chat:{},global:{}};
  const result = scanWorldbooks({entries:[
    entry({uid:1,constant:true,position:7,outletName:'__proto__',content:'SPECIAL'}),
    entry({uid:2,constant:true,position:7,outletName:'__proto__',content:'SECOND'}),
  ]},[],'input',4000,text => text,[],previewTextTokens);
  assert.equal(Object.hasOwn(result.outlets,'__proto__'),true);
  assert.equal(result.outlets.__proto__,'SPECIAL\nSECOND');
  const outlets = JSON.parse(JSON.stringify(result.outlets));
  assert.equal(evaluateClassicMacros('{{outlet::__proto__}}',{macro_outlets:outlets},variables).text,'SPECIAL\nSECOND');
});

test('worldbook selective matching and overflow preserve macro order and explicit limits', () => {
  const variables = {chat:{},global:{}};
  const sub = text => evaluateClassicMacros(text,{},variables).text;
  const history = [{role:'user',scan:'User: KEY other'}, {role:'assistant',scan:'Assistant: late'}];
  const scan = (entries, context=4000) => scanWorldbooks({entries},history,'input',context,sub,[],previewTextTokens);
  const result = scan([
    entry({uid:1,selectiveLogic:0,keysecondary:['other','{{incvar::unused}}'],content:'first'}),
    entry({uid:2,selectiveLogic:1,keysecondary:['absent','{{incvar::unused}}'],content:'second'}),
    entry({uid:3,selectiveLogic:2,keysecondary:['absent'],content:'third'}),
    entry({uid:4,selectiveLogic:3,keysecondary:['KEY','other'],content:'fourth'}),
    entry({uid:5,key:['/K.Y/'],keysecondary:[],content:'regex'}),
  ]);
  assert.equal(result.before,'regex\nfourth\nthird\nsecond\nfirst');
  assert.equal(variables.chat.unused,undefined);
  assert.equal(scan([entry({scanDepth:0,key:['input'],content:'wrong'})]).before,'');
  assert.equal(scan([entry({scanDepth:1,key:['late'],content:'wrong'})]).before,''); // Actual pinned helper scans oldest first.
  assert.equal(scan([entry({scanDepth:1,key:['input'],content:'injected'})]).before,'injected');
  assert.equal(scan([entry({key:['KE'],matchWholeWords:true})]).before,'');
  const overflow = scan([
    entry({constant:true,content:'{{incvar::overflow}}'+ 'x'.repeat(64)}),
    entry({uid:2,constant:true,content:'{{incvar::skipped}}'}),
    entry({uid:3,constant:true,ignoreBudget:true,content:'{{incvar::ignored}}'})
  ],32);
  assert.equal(overflow.before,'1');
  assert.equal(variables.chat.overflow,1);
  assert.equal(variables.chat.skipped,undefined);
  assert.equal(variables.chat.ignored,1);
  assert.throws(() => scan([entry({position:5})]),/tavern_unsupported/);
  assert.throws(() => scan([entry({probability:50})]),/tavern_unsupported/);
  assert.throws(() => scan([entry({constant:true})],null),/tavern_unsupported/);
  assert.equal(scan([entry({disable:true,position:4})],null).before,'');
  const snapshot = {messages:[],macro_environment:{},regexes:{},variables:{global:{variables_json:'{}'},chat:{variables_json:'{}'}},
    worldbooks:{settings:{data:defaultSettings},entries:[entry({constant:true,content:'{{incvar::committed}}'+'x'.repeat(64)})]}};
  const prepared = JSON.parse(prepareHistoryPreview(JSON.stringify({snapshot,history:[],settings:{},user_input:'',include_history:false,
    history_budget:100,worldbook_context:32,worldbook_slots:['before']})));
  assert.equal(prepared.variables.chat.committed,1);
  assert.equal(prepared.worldbook.before,'');
  const overridden=JSON.parse(prepareHistoryPreview(JSON.stringify({snapshot,history:[],settings:{},user_input:'',include_history:false,
    history_budget:100,worldbook_context:4096,worldbook_slots:['before'],options:{overrides:{world_info_before:'REPLACED'}}})));
  assert.equal(overridden.worldbook.before,'REPLACED');
  assert.equal(overridden.variables.chat.committed,1);
});

test('worldbook key regexes reject patterns that can block the Web scan', () => {
  const scanKey = values => scanWorldbooks({ entries: [entry(values)] }, [], 'short input', 4000,
    text => text, [], previewTextTokens);
  assert.throws(() => scanKey({ key: ['/^(a+)+$/'] }), /tavern_unsafe_regex: worldbook key/);
  assert.throws(() => scanKey({ key: ['/^(.|a)+b$/'] }), /tavern_unsafe_regex: worldbook key/);
  assert.throws(() => scanKey({ key: [String.raw`/^(?:\d|[0-9])+b$/`] }), /tavern_unsafe_regex: worldbook key/);
  assert.throws(() => scanKey({ key: [String.raw`/^(?:\w|[A-Za-z0-9_])+b$/`] }), /tavern_unsafe_regex: worldbook key/);
  assert.throws(() => scanKey({ key: [String.raw`/^(?:[\w]|[A-Za-z0-9_])+b$/`] }), /tavern_unsafe_regex: worldbook key/);
  assert.throws(() => scanKey({ key: [String.raw`/^(?:a|[\x61])+b$/`] }), /tavern_unsafe_regex: worldbook key/);
  assert.throws(() => scanKey({ key: ['/^(?:[^a]|b)+z$/'] }), /tavern_unsafe_regex: worldbook key/);
  assert.throws(() => scanKey({ key: ['/^(?:[^a]|b)+z$/i'] }), /tavern_unsafe_regex: worldbook key/);
  assert.throws(() => scanKey({ key: [String.raw`/^(?:-|[\-])+z$/`] }), /tavern_unsafe_regex: worldbook key/);
  assert.throws(() => scanKey({ key: ['input'], keysecondary: ['/^(a+)+$/'] }),
    /tavern_unsafe_regex: worldbook key/);
  assert.equal(scanKey({ key: ['/input/'] }).before, 'content');
});

test('blank worldbook keys do not activate an entry', () => {
  const substitute = text => text;
  const entries = [entry({ key: ['   '], content: 'WRONG' }),
    entry({ uid: 2, key: ['KEY'], keysecondary: ['   '], content: 'ALSO WRONG' })];
  const result = scanWorldbooks({ entries }, [{ role: 'user', scan: 'User: unrelated' }],
    'KEY input', 4000, substitute, [], previewTextTokens);
  assert.equal(result.before, '');
  assert.deepEqual(result.activated, []);
});

test('worldbook name matching follows the include_names setting', () => {
  const snapshot = { messages: [], macro_environment: { user: 'User', char: 'Character' }, regexes: {},
    variables: { global: { variables_json: '{}' }, chat: { variables_json: '{}' } },
    worldbooks: { settings: { data: { ...defaultSettings, include_names: false } },
      entries: [entry({ key: ['User'], content: 'NAME_MATCH' })] } };
  const context = { snapshot, history: [{ id: 'old', role: 'user', name: 'User', content: 'ordinary' }],
    settings: {}, user_input: 'unrelated', include_history: false, history_budget: 400,
    worldbook_context: 4096, worldbook_slots: [] };
  const prepare = () => JSON.parse(prepareHistoryPreview(JSON.stringify(context)));
  assert.equal(prepare().worldbook.before, '');
  snapshot.worldbooks.settings.data.include_names = true;
  assert.equal(prepare().worldbook.before, 'NAME_MATCH');
  context.options = { overrides: { chat_history: { prompts: [{ role: 'user', content: 'ordinary' }] } } };
  snapshot.worldbooks.settings.data.include_names = false;
  assert.equal(prepare().worldbook.before, '');
  snapshot.worldbooks.settings.data.include_names = true;
  assert.equal(prepare().worldbook.before, 'NAME_MATCH');
});

test('actual helper conversion and CRUD use ordered revisions and refresh a real editor callback', async () => {
  const context = {window:new EventTarget(),Event,EventTarget,console,setTimeout,clearTimeout};
  runInNewContext(readFileSync(new URL('../android/app/src/main/assets/tavern-host/runtime.js',import.meta.url),'utf8'),context);
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const books = new Map(); let revision=0, refreshed=0;
  const metadata = () => ({settings:{revision:'s0',data:defaultSettings},names:[...books.keys()],bindings:{global:{revision:'g',data:{names:[]}},chat:{revision:'c',data:{name:null}}}});
  const send = async (method,args) => {
    assert.equal(method,'worldbook'); const cmd=JSON.parse(JSON.stringify(args.command)); let result;
    if (cmd.type === 'get') { if (!books.has(cmd.name)) throw new Error('not_found'); result=books.get(cmd.name); }
    if (cmd.type === 'save') {
      assert.equal(cmd.expected,books.get(cmd.name)?.revision ?? null);
      result={created:!books.has(cmd.name),book:{name:cmd.name,revision:String(++revision),data:cmd.data}};
      books.set(cmd.name,result.book);
    }
    return JSON.parse(JSON.stringify({result,metadata:metadata()}));
  };
  const queue = createTavernVariables({},[],send,assert.fail,lodash);
  const host = context.KeveraRuntime.initializeWorldbooks({epoch:'e',worldbooks:metadata()},queue,send,() => refreshed++,lodash);
  const api = host.api;
  const savedEvents = [];
  let listenerFailure;
  context.KeveraRuntime.eventSource.on('worldinfo_updated', async (name, data) => {
    try {
      // A listener must be able to await another queued read after the save.
      assert.equal((await api.getWorldbook(name)).length,Object.keys(data.entries).length);
      assert.equal(JSON.stringify(data),JSON.stringify(books.get(name).data));
      savedEvents.push(name);
    } catch (error) { listenerFailure = error; }
  });
  assert.equal(await api.createWorldbook('Book',[{uid:7,name:'One',strategy:{type:'selective',keys:[/K.Y/i]},content:'first'},{uid:7,content:'second'}]),true);
  assert.equal(await api.createWorldbook('Book'),false);
  const imported = books.get('Book').data.entries[7];
  imported.futureField = { keep: true };
  imported.useProbability = false;
  imported.probability = 37;
  imported.delayUntilRecursion = true;
  imported.sticky = 0;
  imported.role = null;
  const read = await api.getWorldbook('Book');
  assert.equal(read[0].strategy.keys[0].toString(),'/K.Y/i');
  const legacy = await api.getLorebookEntries('Book', {filter:{comment:'On',keys:['/K.Y/i']}});
  assert.equal(legacy.length,1);
  assert.equal(legacy[0].comment,'One');
  assert.equal(legacy[0].keys[0],'/K.Y/i');
  assert.equal(legacy[0].scan_depth,'same_as_global');
  const raw = await host.loadWorldInfo('Book');
  assert.equal(raw.entries[read[0].uid].comment,'One');
  raw.entries[read[0].uid].content = 'caller edit';
  assert.equal((await host.loadWorldInfo('Book')).entries[read[0].uid].content,'first');
  assert.equal(await host.loadWorldInfo('missing'),null);
  assert.equal(await host.loadWorldInfo(''),undefined);
  legacy[0].keys.push('caller edit');
  assert.equal((await api.getLorebookEntries('Book'))[0].keys.length,1);
  assert.equal(api.getCharLorebooks().primary,null);
  assert.equal(api.getCurrentCharPrimaryLorebook(),null);
  assert.notEqual(read[0].uid,read[1].uid);
  assert.equal(read[1].strategy.type,'constant');
  await api.updateWorldbookWith('Book',async entries => {entries[0].content='edited';return entries;},{render:'immediate'});
  const savedEntry = books.get('Book').data.entries[7];
  assert.deepEqual(savedEntry.futureField, { keep: true });
  assert.equal(savedEntry.useProbability, false);
  assert.equal(savedEntry.probability, 37);
  assert.equal(savedEntry.delayUntilRecursion, true);
  assert.equal(savedEntry.sticky, 0);
  assert.equal(savedEntry.role, null);
  const appended = await api.createWorldbookEntries('Book',[{content:'added'}]);
  assert.equal(appended.new_entries[0].content,'added');
  const removed = await api.deleteWorldbookEntries('Book',entry => entry.content === 'second');
  assert.equal(removed.deleted_entries.length,1);
  assert.equal((await api.getWorldbook('Book'))[0].content,'edited');
  await assert.rejects(api.getWorldbook('missing'),/not_found/);
  assert.equal((await api.getWorldbook('Book')).length,2); // Read failure doesn't poison variable writes.
  assert.throws(() => api.getCharWorldbookNames('other'),/tavern_unsupported/);
  assert.equal(refreshed,4);
  assert.ifError(listenerFailure);
  assert.deepEqual(savedEvents,['Book','Book','Book','Book']);
});

test('replacing a worldbook retains raw fields for an existing entry UID', async () => {
  const context = { window: new EventTarget(), Event, EventTarget, console, setTimeout, clearTimeout };
  runInNewContext(readFileSync(new URL('../android/app/src/main/assets/tavern-host/runtime.js', import.meta.url), 'utf8'), context);
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const books = new Map(); let revision = 0;
  const metadata = () => ({ settings: { revision: 's', data: defaultSettings }, names: [...books.keys()], bindings: {} });
  const send = async (_method, { command }) => {
    const previous = books.get(command.name);
    if (command.type === 'get') return { result: previous, metadata: metadata() };
    const book = { name: command.name, revision: String(++revision), data: command.data };
    books.set(command.name, book);
    return { result: { created: !previous, book }, metadata: metadata() };
  };
  const api = context.KeveraRuntime.initializeWorldbooks({ epoch: 'e', worldbooks: metadata() },
    { ensureReady() {}, enqueue: work => work() }, send, () => {}, lodash).api;
  await api.createWorldbook('Book', [{ uid: 1, content: 'old' }]);
  const raw = books.get('Book').data.entries[1];
  raw.futureField = { keep: true };
  raw.useProbability = false;
  raw.probability = 37;
  raw.delayUntilRecursion = true;
  const edited = await api.getWorldbook('Book');
  edited[0].content = 'updated';
  await api.replaceWorldbook('Book', edited);
  assert.deepEqual(books.get('Book').data.entries[1].futureField, { keep: true });
  assert.equal(books.get('Book').data.entries[1].useProbability, false);
  assert.equal(books.get('Book').data.entries[1].probability, 37);
  assert.equal(books.get('Book').data.entries[1].delayUntilRecursion, true);
  edited[0].content = 'newer';
  await api.createOrReplaceWorldbook('Book', edited);
  assert.equal(books.get('Book').data.entries[1].content, 'newer');
  assert.deepEqual(books.get('Book').data.entries[1].futureField, { keep: true });
  assert.equal(books.get('Book').data.entries[1].useProbability, false);
  assert.equal(books.get('Book').data.entries[1].probability, 37);
  assert.equal(books.get('Book').data.entries[1].delayUntilRecursion, true);
  edited[0].probability = 68;
  edited[0].recursion.delay_until = 3;
  await api.replaceWorldbook('Book', edited);
  assert.equal(books.get('Book').data.entries[1].useProbability, true);
  assert.equal(books.get('Book').data.entries[1].probability, 68);
  assert.equal(books.get('Book').data.entries[1].delayUntilRecursion, 3);
});

test('a duplicate worldbook UID does not take a later entry’s unique UID', async () => {
  const context = { window: new EventTarget(), Event, EventTarget, console, setTimeout, clearTimeout };
  runInNewContext(readFileSync(new URL('../android/app/src/main/assets/tavern-host/runtime.js', import.meta.url), 'utf8'), context);
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const metadata = { settings: { revision: 's0', data: defaultSettings }, names: [], bindings: {} };
  const queue = { ensureReady() {}, enqueue: work => work() };
  let saved;
  const send = async (_method, { command }) => {
    saved = Object.values(command.data.entries);
    return { result: { created: true, book: { data: command.data } }, metadata };
  };
  const api = context.KeveraRuntime.initializeWorldbooks({ epoch: 'e', worldbooks: metadata }, queue, send, () => {}, lodash).api;
  await api.createWorldbook('Book', [
    { uid: 1, name: 'First' }, { uid: 1, name: 'Duplicate' }, { uid: 2, name: 'Later' },
  ]);
  assert.equal(saved.find(value => value.comment === 'Later').uid, 2);
  assert.equal(new Set(saved.map(value => value.uid)).size, 3);
});

test('worldbook entry creation captures caller values before its pending read', async () => {
  const context = { window: new EventTarget(), Event, EventTarget, console, setTimeout, clearTimeout };
  runInNewContext(readFileSync(new URL('../android/app/src/main/assets/tavern-host/runtime.js', import.meta.url), 'utf8'), context);
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  let book = { name: 'Book', revision: 'r0', data: { entries: {} } };
  const metadata = () => ({ settings: { revision: 's0', data: defaultSettings }, names: ['Book'], bindings: {} });
  let startRead, releaseRead;
  const reading = new Promise(resolve => { startRead = resolve; });
  const gate = new Promise(resolve => { releaseRead = resolve; });
  let firstRead = true;
  const send = async (_method, { command }) => {
    if (command.type === 'get' && firstRead) { firstRead = false; startRead(); await gate; }
    if (command.type === 'save') book = { name: 'Book', revision: 'r1', data: command.data };
    return { result: command.type === 'save' ? { book, created: false } : book, metadata: metadata() };
  };
  const queue = createTavernVariables({}, [], send, assert.fail, lodash);
  const api = context.KeveraRuntime.initializeWorldbooks({ epoch: 'e', worldbooks: metadata() }, queue, send, () => {}, lodash).api;
  const values = [{ content: 'original' }];
  const creating = api.createWorldbookEntries('Book', values);
  await reading;
  values[0].content = 'later'; values.push({ content: 'extra' });
  releaseRead();
  const created = await creating;
  assert.deepEqual(Array.from(created.new_entries, entry => entry.content), ['original']);
  assert.deepEqual(Object.values(book.data.entries).map(entry => entry.content), ['original']);
});

test('worldbook entry creation reports only entries saved by its own request', async () => {
  const context = { window: new EventTarget(), Event, EventTarget, console, setTimeout, clearTimeout };
  runInNewContext(readFileSync(new URL('../android/app/src/main/assets/tavern-host/runtime.js', import.meta.url), 'utf8'), context);
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  let book = { name: 'Book', revision: 'r0', data: { entries: {} } };
  let revision = 0;
  const metadata = () => ({ settings: { revision: 's0', data: defaultSettings }, names: ['Book'], bindings: {} });
  const send = async (_method, { command }) => {
    if (command.type === 'save') book = { name: 'Book', revision: `r${++revision}`, data: command.data };
    return { result: command.type === 'save' ? { book, created: false } : book, metadata: metadata() };
  };
  const queue = createTavernVariables({}, [], send, assert.fail, lodash);
  const runtime = context.KeveraRuntime;
  const api = runtime.initializeWorldbooks({ epoch: 'e', worldbooks: metadata() }, queue, send, () => {}, lodash).api;
  let nested = false;
  runtime.eventSource.on('worldinfo_updated', async () => {
    if (nested) return;
    nested = true;
    await api.createWorldbookEntries('Book', [{ content: 'listener' }]);
  });
  const created = await api.createWorldbookEntries('Book', [{ content: 'requested' }]);
  assert.deepEqual(Array.from(created.new_entries, value => value.content), ['requested']);
  assert.deepEqual((await api.getWorldbook('Book')).map(value => value.content), ['requested', 'listener']);
});

test('same-worldbook updates retain concurrent additions and settle nested async calls', async () => {
  const context = { window: new EventTarget(), Event, EventTarget, console, setTimeout, clearTimeout };
  runInNewContext(readFileSync(new URL('../android/app/src/main/assets/tavern-host/runtime.js', import.meta.url), 'utf8'), context);
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  let book = { name: 'Book', revision: 'r0', data: { entries: {} } };
  let revision = 0;
  const metadata = () => ({ settings: { revision: 's0', data: defaultSettings }, names: ['Book'], bindings: {} });
  const send = async (_method, { command }) => {
    if (command.type === 'get') return { result: structuredClone(book), metadata: metadata() };
    assert.equal(command.type, 'save');
    if (command.expected !== book.revision) throw new Error('tavern_conflict: stale worldbook revision');
    book = { name: 'Book', revision: `r${++revision}`, data: command.data };
    return { result: { book: structuredClone(book), created: false }, metadata: metadata() };
  };
  const queue = createTavernVariables({}, [], send, assert.fail, lodash);
  const api = context.KeveraRuntime.initializeWorldbooks({ epoch: 'e', worldbooks: metadata() }, queue, send, () => {}, lodash).api;
  const results = await Promise.all([
    api.createWorldbookEntries('Book', [{ content: 'first' }]),
    api.createWorldbookEntries('Book', [{ content: 'second' }]),
  ]);
  assert.deepEqual(results.map(result => result.new_entries[0].content), ['first', 'second']);
  assert.deepEqual((await api.getWorldbook('Book')).map(value => value.content), ['first', 'second']);
  const rejected = api.updateWorldbookWith('Book', () => { throw new Error('updater failed'); });
  const resumed = api.createWorldbookEntries('Book', [{ content: 'third' }]);
  await assert.rejects(rejected, /updater failed/);
  assert.deepEqual(Array.from((await resumed).new_entries, value => value.content), ['third']);
  let timeout;
  try {
    await assert.rejects(Promise.race([
      api.updateWorldbookWith('Book', async values => {
        await api.createWorldbookEntries('Book', [{ content: 'nested' }]);
        return values;
      }),
      new Promise((_, reject) => { timeout = setTimeout(() => reject(new Error('nested update stalled')), 300); }),
    ]), /stale worldbook revision/);
  } finally { clearTimeout(timeout); }
  assert.deepEqual((await api.getWorldbook('Book')).map(value => value.content), ['first', 'second', 'third', 'nested']);
});

test('legacy lorebook read uses the filter supplied before its pending read', async () => {
  const context = { window: new EventTarget(), Event, EventTarget, console, setTimeout, clearTimeout };
  runInNewContext(readFileSync(new URL('../android/app/src/main/assets/tavern-host/runtime.js', import.meta.url), 'utf8'), context);
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const metadata = { settings: { revision: 's0', data: defaultSettings }, names: ['Book'], bindings: {} };
  const book = { name: 'Book', revision: 'r0', data: { entries: {
    1: entry({ uid: 1, comment: 'One' }), 2: entry({ uid: 2, comment: 'Two' }),
  } } };
  let started, release;
  const reading = new Promise(resolve => { started = resolve; });
  const gate = new Promise(resolve => { release = resolve; });
  const send = async () => { started(); await gate; return { result: book, metadata }; };
  const queue = createTavernVariables({}, [], send, assert.fail, lodash);
  const api = context.KeveraRuntime.initializeWorldbooks({ epoch: 'e', worldbooks: metadata }, queue, send, () => {}, lodash).api;
  const filter = { comment: 'One' };
  const pending = api.getLorebookEntries('Book', { filter });
  await reading;
  filter.comment = 'Two';
  release();
  assert.deepEqual(Array.from(await pending, value => value.comment), ['One']);
});

test('loadWorldInfo observes a worldbook created earlier in the shared queue', async () => {
  const context = { window: new EventTarget(), Event, EventTarget, console, setTimeout, clearTimeout };
  runInNewContext(readFileSync(new URL('../android/app/src/main/assets/tavern-host/runtime.js', import.meta.url), 'utf8'), context);
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const books = new Map();
  const metadata = () => ({ settings: { revision: 's0', data: defaultSettings }, names: [...books.keys()], bindings: {} });
  const send = async (_method, { command }) => {
    if (command.type === 'save') {
      const book = { name: command.name, revision: 'r1', data: command.data };
      books.set(command.name, book);
      return { result: { created: true, book }, metadata: metadata() };
    }
    assert.equal(command.type, 'get');
    return { result: books.get(command.name), metadata: metadata() };
  };
  const queue = createTavernVariables({}, [], send, assert.fail, lodash);
  const host = context.KeveraRuntime.initializeWorldbooks({ epoch: 'e', worldbooks: metadata() },
    queue, send, () => {}, lodash);
  const creating = host.api.createWorldbook('New');
  const loading = host.loadWorldInfo('New');
  assert.equal(await creating, true);
  const loaded = await loading;
  assert.ok(loaded);
  assert.deepEqual(Object.keys(loaded.entries), []);
});

test('worldbook depth groups preserve helper reverse insertion and macro phases with character notes', () => {
  const snapshot = {messages:[],macro_environment:{char:'Character',user:'User'},regexes:{},
    variables:{global:{variables_json:'{}'},chat:{variables_json:JSON.stringify({deferred:'{{incvar::stage}}'})}},
    depth_prompt:{prompt:'{{getvar::deferred}}',depth:1,role:'system'},
    worldbooks:{settings:{data:defaultSettings},entries:[
      entry({uid:1,constant:true,position:4,depth:1,role:0,order:100,content:'{{getvar::deferred}}'}),
      entry({uid:2,constant:true,position:4,depth:0,role:2,order:90,content:'{{getvar::deferred}}'}),
      entry({uid:3,constant:true,position:4,depth:1,role:0,order:80,content:'same'}),
    ]}};
  const context={snapshot,history:[{id:'old',role:'assistant',name:'Character',content:'OLD'}],settings:{},user_input:'INPUT',
    include_history:true,input_inside_history:true,history_budget:400,worldbook_context:4096,worldbook_slots:[]};
  const run = changes => JSON.parse(prepareHistoryPreview(JSON.stringify({...context,...changes})));
  const result=run({});
  assert.deepEqual(result.messages.map(message=>[message.role,message.content]),[
    ['assistant','OLD'],['system','same\n1\n3'],['user','INPUT'],['assistant','2'],
  ]);
  assert.equal(result.variables.chat.stage,3);
  const withoutWorldDepth=run({options:{overrides:{chat_history:{with_depth_entries:false}}}});
  assert.deepEqual(withoutWorldDepth.messages.map(message=>message.content),['OLD','1','INPUT']);
  assert.equal(withoutWorldDepth.variables.chat.stage,1);
  assert.equal(snapshot.variables.chat.variables_json,JSON.stringify({deferred:'{{incvar::stage}}'}));
  assert.deepEqual(run({include_history:false}).variables,{});
  const tight=run({history_budget:15});
  assert.deepEqual(tight.messages.map(message=>message.content),['same\n1\n3','INPUT','2']);
  assert.equal(tight.variables.chat.stage,3);
  // Role messages are inserted into reverse history as system/user/assistant.
  snapshot.depth_prompt=null;
  snapshot.worldbooks.entries=[0,1,2].map(role=>entry({uid:role,constant:true,position:4,depth:0,role,content:String(role)}));
  assert.deepEqual(run({}).messages.slice(-3).map(message=>message.role),['assistant','user','system']);
  snapshot.regexes={global:{enabled:true,rules:[{id:'depth-only',promptOnly:true,markdownOnly:false,placement:[5],findRegex:'/0/g',
    replaceString:'AT_DEPTH',substituteRegex:0,trimStrings:[],minDepth:0,maxDepth:0}]}};
  assert.equal(run({}).messages.at(-1).content,'AT_DEPTH');
});


test('recursive scanning honors budget, max steps and recursion flags from real settings', () => {
  const values = [
    entry({uid:0,constant:true,order:300,content:'NEXT'}),
    entry({uid:1,key:['next'],order:200,content:'LAST',preventRecursion:true}),
    entry({uid:2,key:['LAST'],order:100,content:'unreachable'}),
    entry({uid:3,key:['NEXT'],order:50,content:'excluded',excludeRecursion:true}),
  ];
  const scan = settings => scanWorldbooks({entries:values,settings:{data:{...defaultSettings,...settings}}},[], '',4096,text=>text,[],previewTextTokens);
  assert.equal(scan({}).before,'NEXT');
  assert.equal(scan({recursive:true}).before,'LAST\nNEXT');
  assert.equal(scan({recursive:true,max_recursion_steps:1}).before,'NEXT');
  assert.equal(scan({recursive:true,case_sensitive:true}).before,'NEXT');
  assert.equal(scan({recursive:true,budget_cap:1}).before,'');
  assert.equal(values[1].content,'LAST');
});

test('scan depth zero still scans content activated by recursion', () => {
  const values = [
    entry({ uid: 1, constant: true, order: 100, content: 'CHAIN' }),
    entry({ uid: 2, key: ['CHAIN'], scanDepth: 0, order: 50, content: 'LINKED' }),
    entry({ uid: 3, key: ['INPUT'], scanDepth: 0, order: 10, content: 'UNEXPECTED' }),
    entry({ uid: 4, key: ['INPUT'], order: 5, content: 'DIRECT' }),
  ];
  const history = [{ role: 'user', scan: 'INPUT' }];
  const run = scanDepth => scanWorldbooks({ entries: values,
    settings: { data: { ...defaultSettings, recursive: true, scan_depth: scanDepth } } },
  history, 'INPUT', 4096, text => text, [], previewTextTokens);
  assert.equal(run(0).before, 'LINKED\nCHAIN');
  assert.equal(run(2).before, 'DIRECT\nLINKED\nCHAIN');
  const snapshot = { messages: [], macro_environment: { user: 'User', char: 'Character' }, regexes: {},
    variables: { global: { variables_json: '{}' }, chat: { variables_json: '{}' } },
    worldbooks: { settings: { data: { ...defaultSettings, recursive: true, scan_depth: 0 } }, entries: values } };
  const prepared = JSON.parse(prepareHistoryPreview(JSON.stringify({ snapshot, history: [], settings: {},
    user_input: 'INPUT', include_history: false, history_budget: 100, worldbook_context: 4096,
    worldbook_slots: ['before'] })));
  assert.equal(prepared.worldbook.before, 'LINKED\nCHAIN');
});

test('legacy settings are synchronous while ordered receipts preserve later edits and binding revisions', async () => {
  const context={window:new EventTarget(),Event,EventTarget,console,TextEncoder,setTimeout,clearTimeout};
  runInNewContext(readFileSync(new URL('../android/app/src/main/assets/tavern-host/runtime.js',import.meta.url),'utf8'),context);
  const lodash=createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const state={settings:{revision:'s0',data:structuredClone(defaultSettings)},names:['Book'],bindings:{global:{revision:'g0',data:{names:[]}}}};
  let started,release;const first=new Promise(resolve=>started=resolve);const gate=new Promise(resolve=>release=resolve);const calls=[];
  const queue=createTavernVariables({},[],assert.fail,assert.fail,lodash);
  const host=context.KeveraRuntime.initializeWorldbooks({epoch:'e',worldbooks:state},queue,async (_method,args)=>{
    const cmd=structuredClone(args.command);calls.push(cmd);
    if(calls.length===1){started();await gate;}
    assert.equal(cmd.revision,state.settings.revision);
    state.settings={revision:`s${calls.length}`,data:cmd.data};
    if(cmd.global_names){assert.equal(cmd.global_revision,state.bindings.global.revision);state.bindings.global={revision:'g1',data:{names:cmd.global_names}};}
    return {result:{},metadata:structuredClone(state)};
  },()=>{},lodash);
  host.api.setLorebookSettings({recursive:true,selected_global_lorebooks:['Book']});
  assert.equal(host.api.getLorebookSettings().recursive,true);
  assert.equal(host.api.getLorebookSettings().selected_global_lorebooks[0],'Book');
  await first;host.api.setLorebookSettings({context_percentage:100});release();await queue.flush();
  assert.equal(calls.length,2);assert.equal(calls[1].revision,'s1');
  assert.equal(host.api.getLorebookSettings().context_percentage,100);
  assert.throws(()=>host.api.setLorebookSettings({include_names:true}),/tavern_unsupported/);
  assert.equal(host.api.getLorebookSettings().include_names,false);
  assert.throws(()=>host.api.setLorebookSettings({toString:'invalid'}),/tavern_unsupported/);
  await queue.flush();
  assert.equal(calls.length,2);
});

test('duplicate global lorebooks reject before poisoning the shared settings queue', async () => {
  const context = { window: new EventTarget(), Event, EventTarget, console, TextEncoder, setTimeout, clearTimeout };
  runInNewContext(readFileSync(new URL('../android/app/src/main/assets/tavern-host/runtime.js', import.meta.url), 'utf8'), context);
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const state = { settings: { revision: 's0', data: structuredClone(defaultSettings) }, names: ['Book'],
    bindings: { global: { revision: 'g0', data: { names: [] } } } };
  const calls = [];
  const queue = createTavernVariables({}, [], assert.fail, assert.fail, lodash);
  const host = context.KeveraRuntime.initializeWorldbooks({ epoch: 'e', worldbooks: state }, queue,
    async (_method, { command }) => {
      calls.push(command);
      if (new Set(command.global_names).size !== command.global_names.length) throw new Error('duplicate binding');
      state.settings = { revision: 's1', data: command.data };
      state.bindings.global = { revision: 'g1', data: { names: command.global_names } };
      return { result: {}, metadata: structuredClone(state) };
    }, () => {}, lodash);
  assert.throws(() => host.api.setLorebookSettings({ selected_global_lorebooks: ['Book', 'Book'] }), /duplicate/i);
  assert.deepEqual(host.api.getLorebookSettings().selected_global_lorebooks, []);
  host.api.setLorebookSettings({ selected_global_lorebooks: ['Book'] });
  await queue.flush();
  assert.equal(calls.length, 1);
  assert.deepEqual(host.api.getLorebookSettings().selected_global_lorebooks, ['Book']);
});

test('oversized global lorebook settings reject before poisoning the shared queue', async () => {
  const context = { window: new EventTarget(), Event, EventTarget, console, TextEncoder, setTimeout, clearTimeout };
  runInNewContext(readFileSync(new URL('../android/app/src/main/assets/tavern-host/runtime.js', import.meta.url), 'utf8'), context);
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const names = Array.from({ length: 25000 }, (_, index) => `Book-${index}-${'界'.repeat(140)}`);
  const state = { settings: { revision: 's0', data: structuredClone(defaultSettings) }, names,
    bindings: { global: { revision: 'g0', data: { names: [] } } } };
  const calls = []; const errors = [];
  const queue = createTavernVariables({}, [], assert.fail, error => errors.push(error), lodash);
  const host = context.KeveraRuntime.initializeWorldbooks({ epoch: 'e', worldbooks: state }, queue,
    async (_method, { command }) => {
      calls.push(command);
      if (Buffer.byteLength(JSON.stringify(command)) > 10 * 1024 * 1024) throw new Error('prompt_expansion_limit');
      state.settings = { revision: 's1', data: command.data };
      return { result: {}, metadata: structuredClone(state) };
    }, () => {}, lodash);
  assert.throws(() => host.api.setLorebookSettings({ selected_global_lorebooks: names }), /prompt_expansion_limit/);
  assert.equal(calls.length, 0);
  assert.deepEqual(host.api.getLorebookSettings().selected_global_lorebooks, []);
  host.api.setLorebookSettings({ recursive: true });
  await queue.flush();
  assert.equal(calls.length, 1);
  assert.deepEqual(errors, []);
});


test('a queued legacy settings edit cannot borrow a foreign revision from a preceding read', async () => {
  const context={window:new EventTarget(),Event,EventTarget,console,TextEncoder,setTimeout,clearTimeout};
  runInNewContext(readFileSync(new URL('../android/app/src/main/assets/tavern-host/runtime.js',import.meta.url),'utf8'),context);
  const lodash=createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const state={settings:{revision:'s0',data:structuredClone(defaultSettings)},names:['Book'],bindings:{global:{revision:'g0',data:{names:[]}}}};
  const errors=[];const queue=createTavernVariables({},[],assert.fail,error=>errors.push(error),lodash);
  const host=context.KeveraRuntime.initializeWorldbooks({epoch:'e',worldbooks:state},queue,async (_method,args)=>{
    if(args.command.type==='get') {
      state.settings.revision='foreign';state.settings.data.context_percentage=50;
      return {result:{data:{entries:{}}},metadata:structuredClone(state)};
    }
    assert.equal(args.command.revision,'s0');
    throw new Error('tavern_conflict');
  },()=>{},lodash);
  const read=host.api.getWorldbook('Book');
  host.api.setLorebookSettings({recursive:true});
  await read;
  await assert.rejects(queue.flush(),/tavern_conflict/);
  assert.equal(state.settings.data.context_percentage,50);
  assert.equal(state.settings.data.recursive,false);
  assert.equal(errors.length,1);
});

test('a queued character lorebook rebind cannot target a newly selected character', async () => {
  const context={window:new EventTarget(),Event,EventTarget,console,setTimeout,clearTimeout};
  runInNewContext(readFileSync(new URL('../android/app/src/main/assets/tavern-host/runtime.js',import.meta.url),'utf8'),context);
  const lodash=createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const metadata=owner=>({settings:{revision:'s0',data:defaultSettings},names:['Book'],bindings:{
    global:{owner:'global',revision:'g0',data:{names:[]}},
    chat:{owner:'chat',revision:'c0',data:{name:null}},
    character:{owner,revision:'r0',data:{primary:null,additional:[]}},
  }});
  const calls=[];let release;const gate=new Promise(resolve=>release=resolve);
  const queue=createTavernVariables({},[],assert.fail,assert.fail,lodash);
  const host=context.KeveraRuntime.initializeWorldbooks({epoch:'e',worldbooks:metadata('character:old')},queue,
    async (_method,args)=>{calls.push(structuredClone(args.command));return {result:{},metadata:metadata('character:new')};},()=>{},lodash);
  queue.enqueue(()=>gate);
  const stale=host.api.rebindCharWorldbooks('current',{primary:'Book',additional:[]});
  host.replaceSnapshot(metadata('character:new'));
  release();
  await assert.rejects(stale,/tavern_conflict/);
  assert.equal(calls.length,0);
  await host.api.rebindCharWorldbooks('current',{primary:'Book',additional:[]});
  assert.equal(calls.length,1);
});

test('a queued lorebook rebind cannot borrow an external revision of the same binding', async () => {
  const context = { window: new EventTarget(), Event, EventTarget, console, setTimeout, clearTimeout };
  runInNewContext(readFileSync(new URL('../android/app/src/main/assets/tavern-host/runtime.js', import.meta.url), 'utf8'), context);
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const metadata = revision => ({ settings: { revision: 's0', data: defaultSettings }, names: ['Book'], bindings: {
    character: { owner: 'character:c', revision, data: { primary: null, additional: [] } },
  } });
  const calls = []; let release;
  const gate = new Promise(resolve => { release = resolve; });
  const queue = createTavernVariables({}, [], assert.fail, assert.fail, lodash);
  const host = context.KeveraRuntime.initializeWorldbooks({ epoch: 'e', worldbooks: metadata('r0') }, queue,
    async (_method, args) => { calls.push(structuredClone(args.command)); return { result: {}, metadata: metadata('r2') }; },
    () => {}, lodash);
  queue.enqueue(() => gate);
  const stale = host.api.rebindCharWorldbooks('current', { primary: 'Book', additional: [] });
  host.replaceSnapshot(metadata('r1'));
  release();
  await assert.rejects(stale, /tavern_conflict/);
  assert.equal(calls.length, 0);
});

test('a queued lorebook rebind cannot borrow an external revision from a preceding read', async () => {
  const context = { window: new EventTarget(), Event, EventTarget, console, setTimeout, clearTimeout };
  runInNewContext(readFileSync(new URL('../android/app/src/main/assets/tavern-host/runtime.js', import.meta.url), 'utf8'), context);
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const metadata = revision => ({ settings: { revision: 's0', data: defaultSettings }, names: ['Book'], bindings: {
    character: { owner: 'character:c', revision, data: { primary: null, additional: [] } },
  } });
  const calls = [];
  let releaseRead;
  const readGate = new Promise(resolve => { releaseRead = resolve; });
  const queue = createTavernVariables({}, [], assert.fail, assert.fail, lodash);
  const host = context.KeveraRuntime.initializeWorldbooks({ epoch: 'e', worldbooks: metadata('r0') }, queue,
    async (_method, args) => {
      calls.push(args.command.type);
      if (args.command.type === 'get') {
        await readGate;
        return { result: { data: { entries: {} } }, metadata: metadata('foreign') };
      }
      return { result: {}, metadata: metadata('r2') };
    }, () => {}, lodash);
  const reading = host.api.getWorldbook('Book');
  const stale = host.api.rebindCharWorldbooks('current', { primary: 'Book', additional: [] });
  releaseRead();
  await reading;
  await assert.rejects(stale, /tavern_conflict/);
  assert.deepEqual(calls, ['get']);
});

test('a queued lorebook rebind cannot borrow a foreign revision from a settings receipt', async () => {
  const context = { window: new EventTarget(), Event, EventTarget, console, TextEncoder, setTimeout, clearTimeout };
  runInNewContext(readFileSync(new URL('../android/app/src/main/assets/tavern-host/runtime.js', import.meta.url), 'utf8'), context);
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const metadata = (revision, settingRevision = 's0', recursive = false) => ({
    settings: { revision: settingRevision, data: { ...defaultSettings, recursive } }, names: ['Book'], bindings: {
      global: { owner: 'global', revision: 'g0', data: { names: [] } },
      character: { owner: 'character:c', revision, data: { primary: null, additional: [] } },
    },
  });
  const calls = [];
  let releaseSettings;
  const settingsGate = new Promise(resolve => { releaseSettings = resolve; });
  const queue = createTavernVariables({}, [], assert.fail, assert.fail, lodash);
  const host = context.KeveraRuntime.initializeWorldbooks({ epoch: 'e', worldbooks: metadata('r0') }, queue,
    async (_method, args) => {
      calls.push(args.command.type);
      if (args.command.type === 'settings') {
        await settingsGate;
        return { result: {}, metadata: metadata('foreign', 's1', true) };
      }
      return { result: {}, metadata: metadata('r2', 's1', true) };
    }, () => {}, lodash);
  host.api.setLorebookSettings({ recursive: true });
  const stale = host.api.rebindCharWorldbooks('current', { primary: 'Book', additional: [] });
  releaseSettings();
  await assert.rejects(stale, /tavern_conflict/);
  assert.deepEqual(calls, ['settings']);
});

test('queued local lorebook rebinds use their own preceding receipt', async () => {
  const context = { window: new EventTarget(), Event, EventTarget, console, setTimeout, clearTimeout };
  runInNewContext(readFileSync(new URL('../android/app/src/main/assets/tavern-host/runtime.js', import.meta.url), 'utf8'), context);
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const metadata = revision => ({ settings: { revision: 's0', data: defaultSettings }, names: ['Book'], bindings: {
    character: { owner: 'character:c', revision, data: { primary: null, additional: [] } },
  } });
  const revisions = [];
  const queue = createTavernVariables({}, [], assert.fail, assert.fail, lodash);
  const host = context.KeveraRuntime.initializeWorldbooks({ epoch: 'e', worldbooks: metadata('r0') }, queue,
    async (_method, args) => {
      revisions.push(args.command.revision);
      return { result: {}, metadata: metadata(`r${revisions.length}`) };
    }, () => {}, lodash);
  await Promise.all([
    host.api.rebindCharWorldbooks('current', { primary: 'Book', additional: [] }),
    host.api.rebindCharWorldbooks('current', { primary: null, additional: ['Book'] }),
  ]);
  assert.deepEqual(revisions, ['r0', 'r1']);
});


test('loaded lore groups expose real bound entries and listener removals reach the scan', async () => {
  const context = {window:new EventTarget(),Event,EventTarget,ErrorEvent:HostErrorEvent,console,setTimeout,clearTimeout};
  runInNewContext(readFileSync(new URL('../android/app/src/main/assets/tavern-host/runtime.js',import.meta.url),'utf8'),context);
  const host = context.KeveraRuntime;
  const store = {settings:{data:defaultSettings},
    entries:[entry({world:'Global',uid:1,constant:true,content:'GLOBAL'}),entry({world:'Char',uid:2,constant:true,content:'CHAR'}),
      entry({world:'Chat',uid:3,constant:true,content:'CHAT'}),entry({world:'Selected',uid:4,constant:true,content:'SELECTED'})],
    bindings:{global:{data:{names:['Global','Selected']}},chat:{data:{name:'Chat'}},character:{data:{primary:'Char',additional:[]}}}};
  const groups = [];
  host.eventSource.on('worldinfo_entries_loaded', lores => {
    groups.push(Object.entries(lores).map(([name, entries]) => `${name}:${entries.map(value => `${value.world}.${value.uid}`).join(',')}`));
    // A real filter listener (MVU filterEntries) drops entries in place.
    lores.globalLore.splice(lores.globalLore.findIndex(value => value.uid === 1), 1);
  });
  const removed = await host.notifyWorldbookEntriesLoaded(store);
  assert.deepEqual(groups, [['globalLore:Global.1,Selected.4', 'characterLore:Char.2', 'chatLore:Chat.3', 'personaLore:']]);
  assert.deepEqual(JSON.parse(JSON.stringify(removed)), [{world:'Global',uid:1}]);
  // A globally selected book is not repeated as a chat book, as in ST getChatLore.
  const shared = JSON.parse(JSON.stringify(host.loadedWorldbookLores({...store,
    bindings:{global:{data:{names:['Chat']}},chat:{data:{name:'Chat'}},character:{data:{primary:'Chat',additional:[]}}}})));
  assert.deepEqual([shared.globalLore.length, shared.chatLore.length, shared.characterLore.length, shared.personaLore.length], [1, 0, 0, 0]);
  const variables = {chat:{},global:{}};
  const sub = text => evaluateClassicMacros(text,{},variables).text;
  const dropped = scanWorldbooks({entries:store.entries},[],'',4000,sub,[],previewTextTokens,removed);
  assert.equal(dropped.before,'SELECTED\nCHAT\nCHAR');
  assert.equal(scanWorldbooks({entries:store.entries},[],'',4000,sub,[],previewTextTokens).before,'SELECTED\nCHAT\nCHAR\nGLOBAL');
  const snapshot = {messages:[],macro_environment:{},regexes:{},variables:{global:{variables_json:'{}'},chat:{variables_json:'{}'}},worldbooks:store};
  const prepared = JSON.parse(prepareHistoryPreview(JSON.stringify({snapshot,history:[],settings:{},user_input:'',include_history:false,
    history_budget:100,worldbook_context:4000,worldbook_slots:['before'],worldbook_removed:removed})));
  assert.equal(prepared.worldbook.before,'SELECTED\nCHAT\nCHAR');
});

test('loaded lore listeners cannot silently change entry data or ordering', async () => {
  for (const edit of [
    lores => { lores.globalLore[0].content = 'CHANGED'; },
    lores => { lores.globalLore[0] = { ...lores.globalLore[0], content: 'CHANGED' }; },
    lores => { lores.globalLore.reverse(); },
    lores => { lores.globalLore.push({ ...lores.globalLore[0], uid: 3 }); },
  ]) {
    const context = { window: new EventTarget(), Event, EventTarget, ErrorEvent: HostErrorEvent, console, setTimeout, clearTimeout };
    runInNewContext(readFileSync(new URL('../android/app/src/main/assets/tavern-host/runtime.js', import.meta.url), 'utf8'), context);
    const host = context.KeveraRuntime;
    const store = { entries: [entry({ uid: 1 }), entry({ uid: 2 })],
      bindings: { global: { data: { names: ['Book'] } } } };
    host.eventSource.on('worldinfo_entries_loaded', edit);
    await assert.rejects(host.notifyWorldbookEntriesLoaded(store), /tavern_unsupported: worldbook entry mutation/);
  }
});

test('the scan reports its real activation and the host publishes it before the provider', async () => {
  const context = {window:new EventTarget(),Event,EventTarget,ErrorEvent:HostErrorEvent,console,setTimeout,clearTimeout};
  runInNewContext(readFileSync(new URL('../android/app/src/main/assets/tavern-host/runtime.js',import.meta.url),'utf8'),context);
  const host = context.KeveraRuntime;
  const store = {settings:{data:defaultSettings},
    entries:[entry({world:'Book',uid:1,constant:true,content:'KEPT'}),entry({world:'Book',uid:2,key:['absent'],content:'IDLE'})],
    bindings:{global:{data:{names:['Book']}},chat:{data:{name:null}},character:{data:{primary:null,additional:[]}}}};
  const variables = {chat:{},global:{}};
  const sub = text => evaluateClassicMacros(text,{},variables).text;
  const scan = scanWorldbooks({entries:store.entries},[],'',4000,sub,[],previewTextTokens);
  assert.deepEqual(scan.activated.map(value => `${value.world}.${value.uid}`), ['Book.1']);
  assert.equal(scan.before,'KEPT');

  const events = [];
  host.eventSource.on('world_info_activated', entries => {
    events.push(entries.map(value => `${value.world}.${value.uid}`));
  });
  const snapshot = {epoch:'epoch',messages:[],macro_environment:{char:'Character',user:'User'},regexes:{},
    variables:{global:{variables_json:'{}'},chat:{variables_json:'{}'}},worldbooks:store};
  const send = async (method, args) => {
    assert.equal(method, 'historyContext');
    return {snapshot, transcript:'t', user_input:args.user_input, history:[], settings:{}, include_history:false,
      history_budget:100, worldbook_context:4000, worldbook_slots:['before']};
  };
  const calls = [];
  const variablesApi = {ensureReady(){}, api:{getVariables:() => ({})}, version:() => ({}),
    prepareWrite:() => ({apply(){},accept(){}}), enqueue:async work => { calls.push('transaction'); await work(); }};
  const preparation = host.createHistoryPreparation('epoch', variablesApi, send,
    async () => [], host.notifyWorldInfoActivated);
  await preparation('input', [], () => false, async plan => {
    // The event must not fire before Core accepted the plan.
    assert.equal(events.length, 0);
    calls.push('generate');
    assert.equal(plan.result.activated, undefined);
    return {variables:{global:{},chat:{}}};
  });
  assert.deepEqual(calls, ['transaction', 'generate']);
  // The payload is built in the bundled realm, so compare primitives.
  assert.equal(events.length, 1);
  assert.equal(events[0].join(','), 'Book.1');
});

test('an unsupported entry a listener drops never blocks activation', async () => {
  const context = {window:new EventTarget(),Event,EventTarget,ErrorEvent:HostErrorEvent,console,setTimeout,clearTimeout};
  runInNewContext(readFileSync(new URL('../android/app/src/main/assets/tavern-host/runtime.js',import.meta.url),'utf8'),context);
  const host = context.KeveraRuntime;
  const store = {settings:{data:defaultSettings},
    entries:[entry({world:'Book',uid:1,constant:true,content:'UPDATE'}),entry({world:'Book',uid:2,constant:true,content:'PLOT',probability:50,useProbability:true})],
    bindings:{global:{data:{names:['Book']}},chat:{data:{name:null}},character:{data:{primary:null,additional:[]}}}};
  host.eventSource.on('worldinfo_entries_loaded', lores => {
    lores.globalLore.splice(lores.globalLore.findIndex(value => value.uid === 2), 1);
  });
  const removed = await host.notifyWorldbookEntriesLoaded(store);
  const variables = {chat:{},global:{}};
  const sub = text => evaluateClassicMacros(text,{},variables).text;
  assert.equal(scanWorldbooks({entries:store.entries},[],'',4000,sub,[],previewTextTokens,removed).before,'UPDATE');
  assert.throws(() => scanWorldbooks({entries:store.entries},[],'',4000,sub,[],previewTextTokens),/tavern_unsupported: worldbook activation dependency/);
});
