import assert from 'node:assert/strict';
import { test } from 'node:test';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';
import { createRequire } from 'node:module';
import '../android/app/src/main/assets/tavern-host/variables.js';
const defaultWorldbookSettings = JSON.parse(readFileSync(new URL('../rust/src/storage/tavern/worldbooks/settings.json', import.meta.url), 'utf8'));

function setup(send, report = assert.fail) {
  const context = { window: new EventTarget(), console, Event, EventTarget, setTimeout, clearTimeout };
  runInNewContext(readFileSync(new URL('../android/app/src/main/assets/tavern-host/runtime.js', import.meta.url), 'utf8'), context);
  const runtime = context.KeveraRuntime;
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const snapshot = {epoch:'epoch', macro_environment:{char:'Character',user:'User'},messages:[],regexes:{},variables:{}};
  for (const scope of ['global','chat']) snapshot.variables[scope] = {
    version:{scope:{type:scope},owner:scope,revision:'0',epoch:'epoch'},variables_json:'{}',
  };
  const variables = createTavernVariables(snapshot.variables, snapshot.messages, send, report, lodash);
  const prepare = runtime.createInputPreparation(snapshot, variables, send, () => snapshot.regexes);
  return {variables, snapshot, runtime, engine:runtime.createGenerations(send, variables.flush, 'epoch', report, prepare,
    runtime.createHistoryPreparation('epoch', variables, send, runtime.notifyWorldbookEntriesLoaded, runtime.notifyWorldInfoActivated),
    runtime.createOutputPreparation(snapshot, variables, send, () => snapshot.regexes))};
}

test('raw and preset input macros are synchronous and commit once each even when generation is stopped', async () => {
  let release;
  const gate = new Promise(resolve => { release = resolve; });
  const calls = [];
  const {variables, engine} = setup(async (method, value) => {
    assert.equal(method, 'prepareInput');
    const plan = JSON.parse(JSON.stringify(value.plan)); calls.push(plan);
    await gate;
    const count = calls.length;
    assert.equal(plan.expected[1].revision, String(count - 1));
    assert.equal(plan.result.variables.chat.count, count);
    return {user_input:plan.result.text,variables:{chat:{version:{...plan.expected[1],revision:String(count)}}}};
  });
  const first = engine.api.generateRaw({generation_id:'first',ordered_prompts:[],user_input:'{{incvar::count}}'});
  assert.equal(variables.api.getVariables({type:'chat'}).count, 1);
  const second = engine.api.generate({generation_id:'second',user_input:'{{incvar::count}}'});
  assert.equal(variables.api.getVariables({type:'chat'}).count, 2);
  const rejected = Promise.all([assert.rejects(first,/generation_cancelled/),assert.rejects(second,/generation_cancelled/)]);
  engine.api.stopAllGeneration(); release(); await rejected; await variables.flush();
  assert.equal(calls.length, 2);
  assert.equal(variables.version({type:'chat'}).revision, '2');
  assert.equal(variables.api.getVariables({type:'chat'}).count, 2);
});

test('stopping while loaded world book listeners run prevents native generation', async () => {
  let release, entered, engine;
  const gate = new Promise(resolve => { release = resolve; });
  const reached = new Promise(resolve => { entered = resolve; });
  const calls = [];
  const send = async (method, args) => {
    calls.push(method);
    if (method === 'historyContext') return {
      snapshot: structuredClone(snapshot), transcript: 't', preset: true, history: [], settings: {},
      user_input: args.user_input, worldbook_context: 4096, history_budget: null,
    };
    if (method === 'generate') {
      queueMicrotask(() => engine.onEvent({type:'failed',generation_id:args.generation_id,code:'cancelled'}));
      return {variables:{}};
    }
    assert.fail(method);
  };
  const {variables, snapshot, runtime} = setup(send);
  snapshot.worldbooks = {settings:{data:defaultWorldbookSettings},bindings:{},entries:[]};
  engine = runtime.createGenerations(send, variables.flush, 'epoch', assert.fail,
    async input => input,
    runtime.createHistoryPreparation('epoch', variables, send, async () => { entered(); await gate; return []; }, async () => {}),
    () => assert.fail('output hook was not requested'));
  const request = engine.api.generate({generation_id:'stopped-loading'});
  await reached;
  assert.equal(engine.api.stopGenerationById('stopped-loading'), true);
  release();
  await assert.rejects(request, /generation_cancelled/);
  assert.deepEqual(calls, ['historyContext']);
});

test('input macros use the same chat and card projection as Core', async () => {
  const {prepare} = await import('../tavern/input.js');
  const send = async (method, args) => {
    assert.equal(method, 'prepareInput');
    return {user_input:args.plan.result.text,variables:{}};
  };
  const {snapshot, variables, runtime} = setup(send);
  snapshot.conversation_id = 'chat-1';
  snapshot.character_version = 'v2';
  snapshot.greetings = {first_mes:'Hello',alternate_greetings:[]};
  const text = '{{pick::red,blue}} {{charversion}} {{greeting}}';
  const expected = JSON.parse(prepare(JSON.stringify({snapshot,text,sendIfEmpty:''}))).text;
  assert.match(expected, /^(red|blue) v2 Hello$/);
  const actual = await runtime.createInputPreparation(snapshot, variables, send, () => snapshot.regexes)(text);
  assert.equal(actual, expected);
});

test('output regex macros use the same chat and card projection as Core', async () => {
  const {prepareOutput} = await import('../tavern/input.js');
  const send = async method => { assert.equal(method, 'output'); return {variables:{}}; };
  const {snapshot, variables, runtime} = setup(send);
  snapshot.conversation_id = 'chat-1';
  snapshot.character_version = 'v2';
  snapshot.greetings = {first_mes:'Hello',alternate_greetings:[]};
  snapshot.regexes.global = {enabled:true,rules:[{id:'r',findRegex:'/TOKEN/g',replaceString:'{{pick::red,blue}} {{charversion}} {{greeting}}',
    placement:[2],promptOnly:false,markdownOnly:false,trimStrings:[],substituteRegex:0}]};
  const expected = JSON.parse(prepareOutput(JSON.stringify({snapshot,text:'TOKEN',delta:'TOKEN',is_final:true})));
  assert.match(expected.final_text, /^(red|blue) v2 Hello$/);
  const result = runtime.createOutputPreparation(snapshot, variables, send, () => snapshot.regexes)('TOKEN', 'TOKEN', true);
  await result.committed;
  assert.equal(result.incremental, expected.incremental);
  assert.equal(result.final_text, expected.final_text);
});

test('a pure input failure leaves the queue usable; a rejected optimistic input write blocks it', async () => {
  const fail = async () => { throw new Error('tavern_conflict'); };
  const first = setup(fail);
  await assert.rejects(first.engine.api.generateRaw({generation_id:'read',ordered_prompts:[],user_input:'{{getvar::count}}'}), /tavern_conflict/);
  assert.deepEqual(first.variables.api.getVariables({type:'chat'}), {});
  const errors = [];
  const second = setup(fail, error => errors.push(error));
  await assert.rejects(second.engine.api.generateRaw({generation_id:'write',ordered_prompts:[],user_input:'{{incvar::count}}'}), /tavern_conflict/);
  assert.throws(() => second.variables.api.getVariables({type:'chat'}), /tavern_conflict/);
  assert.equal(errors.length, 1);
});

test('history effects precede hooks; their receipt preserves later writes and survives generation failure', async () => {
  let release, submitted;
  const gate = new Promise(resolve => { release = resolve; });
  const reached = new Promise(resolve => { submitted = resolve; });
  const calls = [];
  const {variables, engine, snapshot, runtime} = setup(async (method, args) => {
    calls.push(method);
    if (method === 'prepareInput') return {user_input:args.plan.result.text,variables:{}};
    if (method === 'historyContext') return {
      snapshot:structuredClone(snapshot), transcript:'transcript', settings:{}, history_budget:null, include_history:true,
      history:[{id:'m',name:'Character',role:'assistant',content:'{{incvar::count}}'}],
      user_input:args.user_input, input_inside_history:true,
    };
    if (method === 'generate') {
      assert.equal(args.history_plan.expected[1].revision, '0');
      assert.equal(args.history_plan.result.variables.chat.count, 1);
      assert.equal(variables.api.getVariables({type:'chat'}).count, 1);
      submitted(); await gate;
      engine.onEvent({type:'history_prepared',generation_id:'history'});
      return {variables:{chat:{version:{...args.history_plan.expected[1],revision:'1'}}}};
    }
    if (method === 'replaceVariables') {
      assert.equal(args.expected.revision, '1');
      assert.equal(JSON.parse(args.variables_json).count, 9);
      return {version:{...args.expected,revision:'2'}};
    }
    if (method === 'completePrompt') return {};
    assert.fail(method);
  });
  const request = engine.api.generateRaw({generation_id:'history',ordered_prompts:['chat_history'],user_input:'input'});
  await reached;
  variables.api.replaceVariables({count:9},{type:'chat'});
  release(); await variables.flush();
  assert.equal(variables.api.getVariables({type:'chat'}).count, 9);
  runtime.eventSource.on('generate_after_data', () => assert.equal(variables.api.getVariables({type:'chat'}).count, 9));
  engine.onEvent({type:'prompt',generation_id:'history',request_id:'hook',data:{prompt:[{role:'user',content:'input'}]}});
  await new Promise(resolve => setImmediate(resolve));
  engine.onEvent({type:'failed',generation_id:'history',code:'provider_error'});
  await assert.rejects(request, /provider_error/);
  await variables.flush();
  assert.equal(variables.api.getVariables({type:'chat'}).count, 9);
  assert.deepEqual(calls, ['prepareInput','historyContext','generate','replaceVariables','completePrompt']);
});

test('raw history limit scans canonical regexes before slicing; empty override bypasses them', async () => {
  const {prepareHistoryPreview}=await import('../tavern/input.js');
  const snapshot={messages:[],macro_environment:{char:'Character',user:'User'},variables:{global:{variables_json:'{}'},chat:{variables_json:'{}'}},
    depth_prompt:{prompt:'{{incvar::depth}}',depth:4,role:'system'},
    regexes:{global:{enabled:true,rules:[{id:'history-effects',findRegex:'/^/',replaceString:'{{incvar::regexCount}}:',
      placement:[2],promptOnly:true,markdownOnly:false,trimStrings:[],substituteRegex:0}]}},worldbooks:{entries:[]}};
  const base={snapshot,history:[{id:'a',role:'assistant',name:'Character',content:'OLD'},{id:'b',role:'assistant',name:'Character',content:'RECENT'}],
    settings:{},user_input:'INPUT',include_history:true,input_inside_history:true,history_budget:1000,worldbook_context:4096};
  const run=options=>JSON.parse(prepareHistoryPreview(JSON.stringify({...base,options})));
  const zero=run({max_chat_history:0});
  assert.equal(zero.variables.chat.regexCount,2);
  assert.equal(zero.variables.chat.depth,3);
  assert.deepEqual(zero.messages.map(message=>message.content),['1','INPUT']);
  const one=run({max_chat_history:1});
  assert.deepEqual(one.messages.map(message=>message.content),['1','2:RECENT','INPUT']);
  assert.equal(one.variables.chat.regexCount,2);
  const negative=run({max_chat_history:-1});
  assert.deepEqual(negative.messages.map(message=>message.content),['1','2:RECENT','INPUT']);
  const empty=run({overrides:{chat_history:{prompts:[],with_depth_entries:false,author_note:''}}});
  assert.equal(empty.skip_history,true);
  assert.equal(empty.variables.chat.regexCount,undefined);
  assert.equal(empty.variables.chat.depth,2);
  assert.equal(empty.messages,undefined);
  const override=run({max_chat_history:0,overrides:{chat_history:{prompts:[{role:'user',content:'OVERRIDE {{incvar::overrideCount}}'}]}}});
  assert.deepEqual(override.messages.map(message=>message.content),['1','OVERRIDE 1','INPUT']);
  assert.equal(override.variables.chat.regexCount,undefined);
  assert.equal(override.variables.chat.overrideCount,1);
});

test('send-if-empty follows the latest chat role, not the oldest', async () => {
  const { prepareHistoryPreview } = await import('../tavern/input.js');
  const snapshot = { messages: [], macro_environment: { char: 'Character', user: 'User' }, regexes: {},
    variables: { global: { variables_json: '{}' }, chat: { variables_json: '{}' } }, worldbooks: { entries: [] } };
  const base = { snapshot, settings: { send_if_empty: 'EMPTY' }, user_input: '',
    include_history: true, input_inside_history: false, history_budget: 1000, worldbook_context: 4096 };
  const user = { id: 'u', role: 'user', name: 'User', content: 'user' };
  const assistant = { id: 'a', role: 'assistant', name: 'Character', content: 'assistant' };
  const prepare = (history, changes = {}) => JSON.parse(prepareHistoryPreview(JSON.stringify({ ...base, history, ...changes })));
  assert.equal(prepare([user, assistant]).empty_input, 'EMPTY');
  assert.equal(prepare([assistant, user]).empty_input, '');
  const currentInput = prepare([user, assistant], { user_input: 'NOW', input_inside_history: true });
  assert.equal(currentInput.empty_input, '');
  assert.deepEqual(currentInput.messages.map(message => message.content), ['user', 'assistant', 'NOW']);
});

test('raw history keeps the newest messages within the cumulative budget and counts reserved input once', async () => {
  const { prepareHistoryPreview, previewTextTokens } = await import('../tavern/input.js');
  const snapshot = { messages: [], macro_environment: { char: 'Character', user: 'User' }, regexes: {},
    variables: { global: { variables_json: '{}' }, chat: { variables_json: '{}' } }, worldbooks: { entries: [] } };
  const history = ['OLD', 'MID', 'NEW'].map((content, index) =>
    ({ id: String(index), role: 'assistant', name: 'Character', content }));
  const base = { snapshot, history, settings: {}, user_input: '', include_history: true,
    input_inside_history: false, history_budget: 2 * previewTextTokens('OLD'), worldbook_context: 4096 };
  const prepare = changes => JSON.parse(prepareHistoryPreview(JSON.stringify({ ...base, ...changes })));
  assert.deepEqual(prepare({}).messages.map(message => message.content), ['MID', 'NEW']);
  assert.deepEqual(prepare({ user_input: 'INPUT', history_budget: previewTextTokens('OLD') }).messages
    .map(message => message.content), ['NEW']);
  assert.deepEqual(prepare({ user_input: 'INPUT', input_inside_history: true,
    history_budget: previewTextTokens('OLD') }).messages.map(message => message.content), ['NEW', 'INPUT']);
});

test('raw history reports a budget error instead of dropping its only current input', async () => {
  const { prepareHistoryPreview, previewTextTokens } = await import('../tavern/input.js');
  const snapshot = { messages: [], macro_environment: { char: 'Character', user: 'User' }, regexes: {},
    variables: { global: { variables_json: '{}' }, chat: { variables_json: '{}' } },
    depth_prompt: { prompt: 'LONG '.repeat(30), depth: 0, role: 'system' }, worldbooks: { entries: [] } };
  const result = JSON.parse(prepareHistoryPreview(JSON.stringify({ snapshot, history: [], settings: {},
    user_input: 'NOW', input_inside_history: true, include_history: true,
    history_budget: previewTextTokens('NOW'), worldbook_context: 4096 })));
  assert.equal(result.error, 'prompt_budget_exceeded');
});

test('preset worldbook effects are visible before dispatch and survive a stop during the Core receipt', async () => {
  let submitted,release;
  const reached=new Promise(resolve=>{submitted=resolve;});
  const gate=new Promise(resolve=>{release=resolve;});
  const calls=[];
  const {variables,engine,snapshot}=setup(async (method,args)=>{
    calls.push(method);
    if(method==='prepareInput') return {user_input:args.plan.result.text,variables:{}};
    if(method==='historyContext') {
      assert.equal(args.ordered_prompts,undefined);
      return {snapshot:structuredClone(snapshot),transcript:'canonical',preset:true,history:[],settings:{},
        user_input:args.user_input,options:args.preparation,worldbook_context:4096,history_budget:null};
    }
    if(method==='generate') {
      assert.equal(args.history_plan.result.worldbook.before,'');
      assert.equal(args.history_plan.result.source_history.length,0);
      assert.equal(variables.api.getVariables({type:'chat'}).count,1);
      submitted(); await gate;
      engine.onEvent({type:'history_prepared',generation_id:'preset-world'});
      return {variables:{chat:{version:{...args.history_plan.expected[1],revision:'1'}}}};
    }
    if(method==='stopGeneration') return true;
    assert.fail(method);
  });
  snapshot.worldbooks={settings:{data:defaultWorldbookSettings},entries:[{world:'Book',uid:1,disable:false,position:0,constant:true,selective:false,selectiveLogic:0,scanDepth:null,key:[],keysecondary:[],order:100,
    content:'{{incvar::count}}',triggers:[],useProbability:true,probability:100}]};
  const result=engine.api.generate({generation_id:'preset-world',max_chat_history:0,overrides:{world_info_before:'',chat_history:{prompts:[]}}});
  await reached;
  assert.equal(engine.api.stopGenerationById('preset-world'),true);
  release(); await variables.flush();
  engine.onEvent({type:'failed',generation_id:'preset-world',code:'cancelled'});
  await assert.rejects(result,/generation_cancelled/);
  assert.equal(variables.api.getVariables({type:'chat'}).count,1);
  assert.equal(variables.version({type:'chat'}).revision,'1');
  assert.deepEqual(calls,['prepareInput','historyContext','generate','stopGeneration']);
});

test('public raw options reach both Core context and dispatch with one captured value', async () => {
  const calls=[];
  let engine,snapshot;
  ({engine,snapshot}=setup(async (method,args)=>{
    if (method==='prepareInput') return {user_input:args.plan.result.text,variables:{}};
    if (method==='historyContext') {
      calls.push(JSON.parse(JSON.stringify(args.preparation)));
      return {snapshot,history:[],settings:{},user_input:args.user_input,include_history:true,input_inside_history:true,
        history_budget:null,worldbook_context:null,options:args.preparation,transcript:'t'};
    }
    if (method==='generate') {
      calls.push(JSON.parse(JSON.stringify(args.preparation)));
      assert.equal(args.history_plan.result.skip_history,true);
      queueMicrotask(()=>engine.onEvent({type:'completed',generation_id:args.generation_id,text:'OK'}));
      return {};
    }
    assert.fail(method);
  }));
  const overrides={chat_history:{prompts:[],with_depth_entries:false,author_note:''}};
  const promise=engine.api.generateRaw({generation_id:'options',user_input:'INPUT',ordered_prompts:['chat_history'],max_chat_history:0,overrides});
  overrides.chat_history.prompts.push({role:'user',content:'LATE MUTATION'});
  assert.equal(await promise,'OK');
  const expected={max_chat_history:0,overrides:{chat_history:{prompts:[],with_depth_entries:false,author_note:''}}};
  assert.deepEqual(calls,[expected,expected]);
});

test('stream cleanup publishes raw full, cleaned increments and cleaned end but resolves raw text', async () => {
  let engine, snapshot;
  const {prepareOutput}=await import('../tavern/input.js');
  let stored={}, revision=0;const preparedTexts=[];
  const built=setup(async (method,args) => {
    if(method==='prepareInput') return {user_input:args.plan.result.text,variables:{}};
    if(method==='historyContext') return {snapshot:structuredClone(snapshot),transcript:'t',settings:{},history:[],history_budget:null,
      user_input:args.user_input,preset:true};
    if(method==='generate') {assert.equal(args.output_hook,true);return {variables:{}};}
    if(method==='output') {
      const command=args.command;
      if(command.operation==='prepare') {
        const plan=command.plan;
        preparedTexts.push(plan.text);
        assert.equal(plan.expected[1].revision,String(revision));
        const current=structuredClone(snapshot);current.variables.chat.variables_json=JSON.stringify(stored);
        const actual=JSON.parse(prepareOutput(JSON.stringify({...plan,snapshot:current})));
        assert.deepEqual(JSON.parse(JSON.stringify(plan.result)),actual);
        if(actual.variables.chat) {stored=actual.variables.chat;revision++;}
        return {variables:actual.variables.chat?{chat:{version:{...plan.expected[1],revision:String(revision)}}}:{}};
      }
      assert.equal(command.operation,'finish');
      engine.onEvent({type:'completed',generation_id:'stream',text:raw});
      return {};
    }
    assert.fail(method);
  });
  ({engine,snapshot}=built);
  snapshot.regexes.global={enabled:true,rules:[{id:'out',findRegex:'/TOKEN/g',replaceString:'{{incvar::count}}',placement:[2],
    promptOnly:false,markdownOnly:false,trimStrings:[],substituteRegex:0}]};
  const events=[];
  const on=built.runtime.eventSource.on.bind(built.runtime.eventSource);
  on('js_stream_token_received_fully',(text,id)=>events.push(['full',text,id,built.variables.api.getVariables({type:'chat'}).count]));
  on('js_stream_token_received_incrementally',(text,id)=>events.push(['increment',text,id]));
  on('js_generation_before_end',value=>{events.push(['before',value.message]);value.message='listener replacement';});
  on('js_generation_ended',text=>events.push(['ended',text]));
  const result=engine.api.generate({generation_id:'stream',should_stream:true});
  await new Promise(resolve=>setImmediate(resolve));
  const first='Character: * TOKEN * \n',second='"tail',raw=first+second;
  engine.onEvent({type:'started',generation_id:'stream'});
  engine.onEvent({type:'delta',generation_id:'stream',text:first});
  assert.equal(built.variables.api.getVariables({type:'chat'}).count,1);
  engine.onEvent({type:'delta',generation_id:'stream',text:second});
  engine.onEvent({type:'output_finished',generation_id:'stream',request_id:'done',text:raw});
  assert.equal(await result,raw);
  assert.deepEqual(events,[['full',first,'stream',1],['increment','*1*','stream'],
    ['full',raw,'stream',1],['increment','"tail"','stream'],
    ['full',raw,'stream',2],['increment','','stream'],['before','*2*\n"tail'],['ended','*2*\n"tail']]);
  assert.deepEqual(preparedTexts,['','',raw]);
  assert.deepEqual(stored,{count:2});
});

test('already-visible stream regex effects persist across cancellation and preserve later writes', async () => {
  let release,submitted;
  const gate=new Promise(resolve=>release=resolve), reached=new Promise(resolve=>submitted=resolve);
  let engine,snapshot;const calls=[];
  const built=setup(async(method,args)=>{
    calls.push(method);
    if(method==='prepareInput') return {user_input:args.plan.result.text,variables:{}};
    if(method==='historyContext') return {snapshot:structuredClone(snapshot),transcript:'t',settings:{},history:[],history_budget:null,user_input:'',preset:true};
    if(method==='generate') return {variables:{}};
    if(method==='stopGeneration') return {};
    if(method==='output') {
      assert.equal(args.command.operation,'prepare');submitted();await gate;
      assert.equal(args.command.plan.result.variables.chat.count,1);
      return {variables:{chat:{version:{...args.command.plan.expected[1],revision:'1'}}}};
    }
    if(method==='replaceVariables') {
      assert.equal(args.expected.revision,'1');assert.equal(JSON.parse(args.variables_json).count,9);
      return {version:{...args.expected,revision:'2'}};
    }
    assert.fail(method);
  });
  ({engine,snapshot}=built);
  snapshot.regexes.global={enabled:true,rules:[{id:'out',findRegex:'/TOKEN/g',replaceString:'{{incvar::count}}',placement:[2],
    promptOnly:false,markdownOnly:false,trimStrings:[],substituteRegex:0}]};
  const request=engine.api.generate({generation_id:'cancel-stream',should_stream:true});
  const rejected=assert.rejects(request,/generation_cancelled/);
  await new Promise(resolve=>setImmediate(resolve));
  engine.onEvent({type:'started',generation_id:'cancel-stream'});
  engine.onEvent({type:'delta',generation_id:'cancel-stream',text:'TOKEN'});
  await reached;assert.equal(built.variables.api.getVariables({type:'chat'}).count,1);
  built.variables.api.replaceVariables({count:9},{type:'chat'});
  assert.equal(engine.api.stopGenerationById('cancel-stream'),true);
  engine.onEvent({type:'failed',generation_id:'cancel-stream',code:'generation_cancelled'});
  release();await rejected;await built.variables.flush();
  assert.equal(built.variables.api.getVariables({type:'chat'}).count,9);
  assert.equal(calls.filter(method=>method==='output').length,1);
});

test('output cleanup failure keeps prior regex writes without emitting a successful token', async () => {
  let snapshot,engine,runId;const operations=[];
  const built=setup(async(method,args)=>{
    if(method==='prepareInput')return {user_input:'',variables:{}};
    if(method==='historyContext')return {snapshot:structuredClone(snapshot),transcript:'t',settings:{},history:[],history_budget:null,user_input:'',preset:true};
    if(method==='generate'){runId=args.run_id;return {variables:{}};}
    assert.equal(method,'output');operations.push(args.command.operation);
    if(args.command.operation==='prepare') {
      assert.equal(args.command.plan.result.error,'invalid_input');
      assert.equal(args.command.plan.result.variables.chat.count,1);
      return {variables:{chat:{version:{...args.command.plan.expected[1],revision:'1'}}}};
    }
    assert.equal(args.command.operation,'fail');assert.equal(args.command.unsupported,false);
    assert.equal(args.command.run_id,runId);return {};
  });
  ({snapshot,engine}=built);
  const rule={id:'out',findRegex:'/TOKEN/g',replaceString:'{{incvar::count}}',placement:[2],promptOnly:false,markdownOnly:false,trimStrings:[],substituteRegex:0};
  snapshot.regexes.global={enabled:true,rules:[rule,{...rule,id:'invalid',findRegex:'/[/'}]};
  built.runtime.eventSource.on('js_stream_token_received_fully',assert.fail);
  const result=engine.api.generate({generation_id:'failed-output',should_stream:true});
  const rejected=assert.rejects(result,/invalid_input/);
  await new Promise(resolve=>setImmediate(resolve));
  engine.onEvent({type:'delta',generation_id:'failed-output',text:'TOKEN'});
  assert.equal(built.variables.api.getVariables({type:'chat'}).count,1);
  await rejected;await built.variables.flush();
  assert.equal(built.variables.api.getVariables({type:'chat'}).count,1);
  assert.deepEqual(operations,['prepare','fail']);
});

test('raw character fields evaluate in ST eager order before overrides and preserve failed-pass effects', async () => {
  const {prepareHistoryPreview}=await import('../tavern/input.js');
  const effect=label=>`${label}:{{incvar::phase}}`;
  const snapshot={messages:[],macro_environment:{char:'Character',user:'User',
    charprompt:effect('system'),mesexamplesraw:'',description:effect('description'),personality:effect('personality'),
    persona:effect('persona'),scenario:effect('scenario'),charinstruction:effect('jailbreak')},
    variables:{global:{variables_json:'{}'},chat:{variables_json:'{}'}},regexes:{},worldbooks:{entries:[]},
    depth_prompt:{prompt:effect('depth'),depth:0,role:'system'},creator_notes:effect('notes'),
    greetings:{first_mes:effect('greeting'),alternate_greetings:[effect('alternate')]}};
  const input={snapshot,history:[],settings:{},user_input:'INPUT',include_history:false,input_inside_history:false,
    history_budget:1000,worldbook_context:4096,field_slots:['char_description','char_personality','persona_description','scenario','dialogue_examples']};
  const run=options=>JSON.parse(prepareHistoryPreview(JSON.stringify({...input,options})));
  const result=run({overrides:{char_description:'override {{user}}',char_personality:''}});
  assert.equal(result.error,undefined);
  assert.deepEqual(result.fields,{char_description:'override {{user}}',char_personality:'',persona_description:'persona:7',scenario:'scenario:8',dialogue_examples:''});
  assert.equal(result.variables.chat.phase,13);
  const examples=run({overrides:{dialogue_examples:'<START>\nUser: Named example'}});
  assert.equal(examples.error,undefined);
  assert.deepEqual(examples.examples,[{role:'system',name:'example_user',content:'Named example'}]);
  assert.equal(examples.variables.chat.phase,13);
  const namedOptions={overrides:{char_description:'',char_personality:'',persona_description:'',scenario:'',
    dialogue_examples:'<START>\nUser: A\nCharacter: B'}};
  const namedBudget=budget=>JSON.parse(prepareHistoryPreview(JSON.stringify({...input,options:namedOptions,history_budget:budget})));
  assert.deepEqual(namedBudget(18).examples,[
    {role:'system',name:'example_user',content:'A'},
    {role:'system',name:'example_assistant',content:'B'}
  ]);
  assert.equal(namedBudget(17).error,'prompt_budget_exceeded');
  snapshot.macro_environment.description='{{incvar::phase}}{{random::unsupported}}';
  const failed=run({});
  assert.equal(failed.error,'tavern_unsupported');
  assert.equal(failed.variables.chat.phase,4);
  snapshot.macro_environment.description='plain';
  snapshot.macro_environment.persona='';
  const noPersona=run({overrides:{persona_description:'must remain gated'}});
  assert.equal(noPersona.fields.persona_description,'');
});
