import { evaluateClassicMacros } from './upstream/st/macros.js';
import { getRegexedString } from './upstream/st/regex.js';
import { scanWorldbooks } from './upstream/st/worldbook.js';
import { macroEnvironment } from './macro_environment.js';
import { cleanUpMessage, balanceIncrement } from './upstream/st/output.js';
import { prepareCharacterFields, parseExamples } from './upstream/st/character_fields.js';

// Core stamps one seed and one timestamp per request; a missing stamp keeps the
// matching macro unsupported instead of guessing.
function stampOverrides(seed, time) {
  const overrides = {};
  if (seed) overrides.macro_seed = seed;
  if (time) overrides.macro_time = time;
  return overrides;
}

function textSnapshot(snapshot, variables, regexes) {
  return {
    conversation_id: snapshot.conversation_id,
    macro_environment: snapshot.macro_environment,
    messages: snapshot.messages,
    depth_prompt: snapshot.depth_prompt,
    creator_notes: snapshot.creator_notes,
    character_version: snapshot.character_version,
    greetings: snapshot.greetings,
    host_budget: snapshot.host_budget,
    outlets: snapshot.outlets,
    variables, regexes,
  };
}

function textContext(snapshot, overrides = {}) {
  const environment = macroEnvironment(snapshot, overrides);
  const variables = Object.fromEntries(['chat', 'global'].map(scope =>
    [scope, JSON.parse(snapshot.variables[scope].variables_json)]));
  const changed = new Set();
  const evaluate = (text, values, postProcess) => {
    const result = evaluateClassicMacros(text, values, variables, postProcess);
    for (const scope of result.changed) changed.add(scope);
    return result.text;
  };
  const substitute = (text, overrides = {}, postProcess) => evaluate(text, { ...environment, ...overrides }, postProcess);
  const baseSubstitute = text => {
    const values = { ...environment };
    // ST baseChatReplace delays character-field expansion until the later pass.
    for (const key of ['charprompt', 'charinstruction', 'charjailbreak', 'description',
      'personality', 'scenario', 'persona', 'mesexamplesraw']) delete values[key];
    return evaluate(text, values).replace(/\r/g, '');
  };
  const rules = ['global', 'preset', 'character'].flatMap(scope => {
    const value = snapshot.regexes[scope];
    return value?.enabled ? value.rules : [];
  });
  return { substitute, baseSubstitute, rules, changed, variables };
}

export function prepare(serialized) {
  const { snapshot, text, sendIfEmpty } = JSON.parse(serialized);
  const { substitute, rules, changed, variables } = textContext(snapshot);
  try {
    let input = substitute(text);
    if (input === '') input = sendIfEmpty.trim();
    input = getRegexedString(input, rules, 1, { isPrompt: true, depth: 0 }, substitute);
    return JSON.stringify({ text: input, variables: Object.fromEntries([...changed].map(scope => [scope, variables[scope]])) });
  } catch (error) {
    if (error.message.startsWith('tavern_unsupported:')) return JSON.stringify({ unsupported: true });
    throw error;
  }
}

export function prepareOutput(serialized) {
  const { snapshot, text, delta, is_final } = JSON.parse(serialized);
  const { substitute, rules, changed, variables } = textContext(snapshot);
  const clean = value => cleanUpMessage(value, snapshot.macro_environment,
    input => getRegexedString(input, rules, 2, {}, substitute));
  const result = value => JSON.stringify({...value,
    variables:Object.fromEntries([...changed].map(scope => [scope, variables[scope]]))});
  try {
    let incremental = clean(delta);
    if (!is_final) incremental = balanceIncrement(incremental);
    const final_text = is_final ? clean(text) : null;
    return result({incremental, final_text});
  } catch (error) {
    // An earlier regex (or macro pass) may already have written variables before
    // a later expression fails. Preserve those effects without publishing text.
    for (const scope of ['global','chat']) {
      if (JSON.stringify(variables[scope]) !== JSON.stringify(JSON.parse(snapshot.variables[scope].variables_json))) changed.add(scope);
    }
    return result({incremental:'',final_text:null,
      error:error.message.startsWith('tavern_unsupported:') ? 'tavern_unsupported' : 'invalid_input'});
  }
}

// Adapted from helper dataProcessor/processChatHistory and raw collection setup.
// Storage supplies the active canonical history, not a Web-owned chat copy.
function prepareDepthEntries(worldbook, note, depthText, substitute, preset = false) {
  const roles = ['system', 'user', 'assistant'];
  const depthPrompts = worldbook.depth.map(group => ({...group, content:preset ? group.entries.join('\n') : substitute(group.entries.join('\n'))}));
  const noteDepth = note?.depth ?? 4;
  const noteRole = roles.includes(note?.role) ? note.role
    : Number.isInteger(note?.role) && note.role >= 0 && note.role <= 2 ? roles[note.role] : 'system';
  if (depthText && (!Number.isInteger(noteDepth) || noteDepth < 0 || noteDepth > 10000)) {
    throw new Error('tavern_unsupported: invalid injection depth');
  }
  const depths = [...new Set([...depthPrompts.map(group => group.depth), ...(depthText ? [noteDepth] : [])])].sort((a,b) => a-b);
  const entries = [];
  for (const depth of depths) {
    const atDepth = [];
    for (const [roleIndex, role] of roles.entries()) {
      const worldText = depthPrompts.filter(group => group.depth === depth && group.role === roleIndex && group.content)
        .map(group => group.content).join('\n');
      const cardText = depthText && depth === noteDepth && role === noteRole
        ? (preset ? depthText.trim() : substitute(depthText.trim())) : '';
      // Native getExtensionPrompt sorts DEPTH_PROMPT before customDepthWI.
      // Raw pre-processes world groups and filters them out of that host call.
      let content = (preset ? [cardText,worldText] : [worldText,cardText])
        .filter(Boolean).map(text => text.trim()).join('\n');
      if (preset) content = substitute(content);
      if (content) atDepth.push({source:worldText ? 'worldbook_depth' : 'depth_prompt',role,content});
    }
    entries.push(...atDepth.map(entry => ({...entry, depth})));
  }
  // populateChatHistory prepares injected messages again, newest first:
  // ascending depth, then system/user/assistant. Dynamic canonical history
  // macros remain explicitly unsupported in the native preset path.
  if (preset) for (const entry of entries) entry.content = substitute(entry.content);
  return entries;
}

// Native assembly renders preset modules and card fields straight into the
// request, so the classic pass has to run before the provider sees them: a
// literal `{{getvar::x}}` would ship template text and drop the variable.
// `seed` makes {{random}} reproducible for every evaluation of one request.
export function evaluatePromptTexts(serialized) {
  const { snapshot, texts, seed, time } = JSON.parse(serialized);
  const { substitute, changed, variables } = textContext(snapshot, stampOverrides(seed, time));
  try {
    const expanded = texts.map(text => substitute(text));
    return JSON.stringify({ texts: expanded, variables: Object.fromEntries([...changed].map(scope => [scope, variables[scope]])) });
  } catch (error) {
    // A failed evaluation submits nothing: the caller may have rendered an
    // earlier field, but no variable change reaches storage.
    if (error.message?.startsWith('tavern_unsupported:')) return JSON.stringify({ unsupported: true });
    throw error;
  }
}

export function prepareHistory(serialized, tokens = globalThis.__keveraTextTokens) {
  const { snapshot, history, settings, user_input, input_inside_history, include_history, history_budget, budget_exceeded, worldbook_context, worldbook_slots, field_slots, options, preset, expand_fields, macro_seed, macro_time, worldbook_removed } = JSON.parse(serialized);
  const { substitute, baseSubstitute, rules, changed, variables } = textContext(snapshot, stampOverrides(macro_seed, macro_time));
  // ST publishes what the scan activated. The Web adapter forwards this to the
  // `world_info_activated` listeners and drops it before the plan reaches Core,
  // which reads only `worldbook`.
  let activated = [];
  const result = value => JSON.stringify({...value, activated,
    variables:Object.fromEntries([...changed].map(scope => [scope, variables[scope]]))});
  try {
    const overrides = options?.overrides ?? {};
    const historyOverride = overrides.chat_history;
    const hasOverride = Array.isArray(historyOverride?.prompts);
    const skip_history = hasOverride && historyOverride.prompts.length === 0;
    const note = snapshot.depth_prompt;
    if (note?.prompt != null && typeof note.prompt !== 'string') throw new Error('tavern_unsupported: invalid depth prompt');
    // Native assembly renders the card fields itself with the same pass, so it
    // asks for the history projection only; running them here too would execute
    // every write macro in a description a second time.
    const expandFields = expand_fields !== false;
    const depthText = note?.prompt && !skip_history ? baseSubstitute(note.prompt.trim()) : '';
    // prepareAndOverrideData reads this field again after handleCharDepthPrompt.
    // Even a raw order without chat_history runs these base-data macro effects.
    if (note?.prompt) baseSubstitute(note.prompt.trim());
    if (expandFields && snapshot.creator_notes) baseSubstitute(snapshot.creator_notes.trim());
    const fields = expandFields ? prepareCharacterFields(snapshot, overrides, baseSubstitute) : {};
    const examples = parseExamples(fields.dialogue_examples, snapshot.macro_environment.user, snapshot.macro_environment.char);
    const names = settings.names_behavior ?? 0;
    if (![-1, 0, 2].includes(names) && (include_history || names !== 1)) throw new Error('tavern_unsupported: completion message names');
    const includeNames = snapshot.worldbooks?.settings?.data?.include_names === true;
    const scanText = (role, content) => includeNames
      ? `${snapshot.macro_environment[role === 'user' ? 'user' : 'char']}: ${content}` : content;
    let regexed = hasOverride ? historyOverride.prompts.map(message => ({id:null,source:'history_override',...message,
      scan:scanText(message.role, message.content)})) : history.map((message, index) => {
      let content = getRegexedString(message.content, rules, message.role === 'user' ? 1 : 2,
        { isPrompt: true, depth: history.length - index - 1 }, substitute);
      if (names === 2 && message.role !== 'system') content = `${message.name}: ${content}`;
      return { id: message.id, role: message.role, content: content.replace(/\r/g, ''),
        scan: scanText(message.role, content.replace(/\r/g, '')) };
    });
    if (!hasOverride && options?.max_chat_history != null) regexed = regexed.reverse().slice(0,options.max_chat_history).reverse();
    const { activated: worldbookActivated = [], outlets: worldbookOutlets = {}, ...worldbook } = scanWorldbooks(snapshot.worldbooks, regexed, user_input, worldbook_context, substitute, rules, tokens, worldbook_removed ?? []);
    activated = worldbookActivated;
    if (overrides.world_info_before != null) worldbook.before = overrides.world_info_before;
    if (overrides.world_info_after != null) worldbook.after = overrides.world_info_after;
    if (historyOverride?.with_depth_entries === false) worldbook.depth = [];
    if (preset) {
      const depth_prompts = skip_history ? [] : prepareDepthEntries(worldbook, note, depthText, substitute, true);
      return result({worldbook,outlets:worldbookOutlets,depth_prompts,skip_history,source_history:regexed.map(({scan,...message})=>message)});
    }
    // setName recounts even an empty example's framing. Empty content is omitted
    // only by getChat, after its collection has consumed budget.
    const exampleTokens = field_slots?.includes('dialogue_examples') ? examples.reduce((sum, message) =>
      sum + Math.max(4, tokens(message.content)) + Math.max(0, tokens(message.name) - 4), 0) : 0;
    const worldbookTokens = (worldbook_slots ?? []).reduce((sum, slot) => sum + tokens(worldbook[slot]), 0);
    const fieldTokens = (field_slots ?? []).filter(slot => slot !== 'dialogue_examples')
      .reduce((sum, slot) => sum + tokens(fields[slot]), 0);
    const remainingBudget = history_budget === null ? null : history_budget - worldbookTokens - fieldTokens - exampleTokens;
    if (budget_exceeded || (remainingBudget !== null && remainingBudget < 0)) return result({error:'prompt_budget_exceeded'});
    if (!include_history || skip_history) return result({worldbook,outlets:worldbookOutlets,skip_history,fields,examples});
    const separator = substitute(settings.new_chat_prompt ?? '');
    let capacity = remainingBudget === null ? Infinity : remainingBudget - tokens(separator);
    if (capacity < 0) return result({error:'prompt_budget_exceeded'});
    const inputMessage = input_inside_history ? {id:null,role:'user',content:user_input} : null;
    const candidates = inputMessage ? [...regexed, inputMessage] : regexed;
    const depthEntries = prepareDepthEntries(worldbook, note, depthText, substitute);
    candidates.reverse();
    let inserted = 0;
    for (const depth of [...new Set(depthEntries.map(entry => entry.depth))]) {
      const atDepth = depthEntries.filter(entry => entry.depth === depth).map(({depth,...entry}) => ({id:null,...entry}));
      candidates.splice(depth + inserted, 0, ...atDepth);
      inserted += atDepth.length;
    }
    candidates.reverse();
    // Core has already reserved the current input, whether it occupies a
    // separate prompt slot or this chat collection. ST admits chat from newest
    // to oldest and charges each accepted message against the remaining budget.
    let empty_input = !inputMessage && regexed.at(-1)?.role === 'assistant' ? settings.send_if_empty ?? '' : '';
    if (tokens(empty_input) > capacity) empty_input = '';
    capacity -= tokens(empty_input);
    const messages = [];
    let inputIncluded = !inputMessage;
    for (const message of [...candidates].reverse()) {
      const content = substitute(message.content);
      const cost = tokens(content) - (message === inputMessage ? tokens(user_input) : 0);
      if (cost > capacity) break;
      capacity -= cost;
      if (message === inputMessage) inputIncluded = true;
      const {scan, ...prepared} = message;
      messages.unshift({...prepared,content});
    }
    if (!inputIncluded) return result({error:'prompt_budget_exceeded'});
    return result({ separator, messages, empty_input, worldbook, outlets:worldbookOutlets, fields, examples });
  } catch (error) {
    // Earlier field/regex writes survive a later preparation error, including a
    // partial macro pass that threw before returning its changed-scope list.
    for (const scope of Object.keys(variables)) {
      if (JSON.stringify(variables[scope]) !== JSON.stringify(JSON.parse(snapshot.variables[scope].variables_json))) changed.add(scope);
    }
    return result({error:error.message?.startsWith('tavern_unsupported:') ? 'tavern_unsupported' : 'invalid_input'});
  }
}

// Synchronous preview of prompt/estimator.rs. Core recalculates with its own
// estimator before accepting any effect or message; this never sets a budget.
export function previewTextTokens(text) {
  if (!text) return 0;
  let cjk = 0, ascii = 0, other = 0;
  for (const char of text) {
    const c = char.codePointAt(0);
    if ((c >= 0x4e00 && c <= 0x9fff) || (c >= 0x3400 && c <= 0x4dbf) ||
        (c >= 0x20000 && c <= 0x2a6df) || (c >= 0xf900 && c <= 0xfaff) ||
        (c >= 0x3000 && c <= 0x303f) || (c >= 0xff00 && c <= 0xffef) ||
        (c >= 0x3040 && c <= 0x309f) || (c >= 0x30a0 && c <= 0x30ff) ||
        (c >= 0xac00 && c <= 0xd7af)) cjk++;
    else if (c <= 0x7f) ascii++;
    else other += c <= 0x7ff ? 2 : c <= 0xffff ? 3 : 4;
  }
  return 4 + cjk + Math.ceil(ascii / 4) + other;
}

export function prepareHistoryPreview(serialized) {
  return prepareHistory(serialized, previewTextTokens);
}

// `loadEntries` projects the loaded lore groups to the host listeners and
// returns the entries they dropped; Core repeats that removal on its own scan.
// `notifyActivated` publishes the scan's real activation to the host
// `world_info_activated` listeners; both are injected because this module is
// also evaluated by Core, where no host event source exists.
export function createHistoryPreparation(epoch, variables, send, loadEntries, notifyActivated) {
  return async (user_input, ordered_prompts, stopped, generate, preparation = {}) => {
    const context = await send('historyContext', {epoch, user_input, ordered_prompts, preparation});
    if (stopped()) throw new Error('generation_cancelled');
    context.worldbook_removed = await loadEntries(context.snapshot.worldbooks);
    if (stopped()) throw new Error('generation_cancelled');
    variables.ensureReady();
    context.snapshot.variables = Object.fromEntries(['global', 'chat'].map(scope =>
      [scope, {variables_json:JSON.stringify(variables.api.getVariables({type:scope}))}]));
    const result = JSON.parse(prepareHistoryPreview(JSON.stringify(context)));
    const activated = result.activated ?? [];
    delete result.activated;
    const writes = Object.entries(result.variables).map(([scope, value]) =>
      [scope, variables.prepareWrite(value, {type:scope})]);
    for (const [, write] of writes) write.apply();
    let rejected;
    await variables.enqueue(async () => {
      try {
        // Once effects are visible, cancellation still submits this transaction.
        // The generation's prompt hook prevents provider work until it is accepted.
        const receipt = await generate({transcript:context.transcript, result,
          worldbook_removed: context.worldbook_removed,
          // Core recomputes this request, so it needs the stamps this preview used.
          macro_seed: context.macro_seed, macro_time: context.macro_time,
          expected:['global', 'chat'].map(scope => variables.version({type:scope}))});
        for (const [scope, write] of writes) write.accept(receipt.variables[scope]);
      } catch (error) {
        if (writes.length) throw error;
        rejected = error;
      }
    });
    if (rejected) throw rejected;
    // ST emits this from prompt assembly, after the entry macros have taken
    // effect and before the request leaves. A refused plan throws above, so a
    // rejected preparation never reports activation.
    await notifyActivated(activated);
  };
}

export function createInputPreparation(snapshot, variables, send, getRegexes) {
  return user_input => {
    variables.ensureReady();
    const values = Object.fromEntries(['global', 'chat'].map(scope =>
      [scope, {variables_json: JSON.stringify(variables.api.getVariables({type: scope}))}]));
    const result = JSON.parse(prepare(JSON.stringify({
      snapshot: textSnapshot(snapshot, values, getRegexes()),
      text: user_input, sendIfEmpty: snapshot.send_if_empty ?? '',
    })));
    if (result.unsupported) throw new Error('tavern_unsupported: input macro dependency');
    const writes = Object.entries(result.variables).map(([scope, value]) =>
      [scope, variables.prepareWrite(value, {type: scope})]);
    for (const [, write] of writes) write.apply();
    let prepared;
    let rejected;
    const committed = variables.enqueue(async () => {
      try {
        const receipt = await send('prepareInput', {epoch: snapshot.epoch, plan: {
          user_input, expected: ['global', 'chat'].map(scope => variables.version({type: scope})), result,
        }});
        for (const [scope, write] of writes) write.accept(receipt.variables[scope]);
        prepared = receipt.user_input;
      } catch (error) {
        // A failed optimistic write blocks later reads/writes, as usual. A pure
        // input failure has no variable projection to invalidate.
        if (writes.length) throw error;
        rejected = error;
      }
    });
    return committed.then(() => { if (rejected) throw rejected; return prepared; });
  };
}

export function createOutputPreparation(snapshot, variables, send, getRegexes) {
  return (text, delta, is_final) => {
    variables.ensureReady();
    // Incremental cleanup only reads the new delta. Carry the cumulative text
    // once for final cleanup instead of copying it across the bridge on every
    // streamed token.
    const finalInput = is_final ? text : '';
    const values = Object.fromEntries(['global', 'chat'].map(scope =>
      [scope, {variables_json: JSON.stringify(variables.api.getVariables({type: scope}))}]));
    const result = JSON.parse(prepareOutput(JSON.stringify({snapshot:textSnapshot(snapshot, values, getRegexes()),
      text:finalInput, delta, is_final})));
    const writes = Object.entries(result.variables).map(([scope, value]) =>
      [scope, variables.prepareWrite(value, {type: scope})]);
    for (const [, write] of writes) write.apply();
    let rejected;
    const committed = variables.enqueue(async () => {
      try {
        const receipt = await send('output', {epoch:snapshot.epoch, command:{operation:'prepare', plan:{
          text:finalInput, delta, is_final, expected:['global','chat'].map(scope => variables.version({type:scope})), result,
        }}});
        for (const [scope, write] of writes) write.accept(receipt.variables[scope]);
      } catch (error) {
        if (writes.length) throw error;
        rejected = error;
      }
    }).then(() => {
      if (rejected) throw rejected;
      if (result.error) throw new Error(result.error);
    });
    return {...result, committed};
  };
}
