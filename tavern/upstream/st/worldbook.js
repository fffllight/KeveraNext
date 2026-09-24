// Adapted from pinned SillyTavern world-info.js (AGPL-3.0), see README.md.
// Core supplies ordered, bound entries. Only the explicitly supported single
// constant/selective/recursive scan is implemented; unsupported active rules fail visibly.
// `removed` carries the entries a WORLDINFO_ENTRIES_LOADED listener dropped before
// activation, so they never reach the scan.
import { assertWebRegexSafe, getRegexedString } from './regex.js';

export function worldbookEntryKey(world, uid) { return `${world}\u0000${uid}`; }

export function parseRegexFromString(input) {
  const match = input.match(/^\/([\w\W]+?)\/([gimsuy]*)$/);
  if (!match) return null;
  let [, pattern, flags] = match;
  if (pattern.match(/(^|[^\\])\//)) return null;
  pattern = pattern.replace('\\/', '/');
  try { return new RegExp(pattern, flags); } catch { return null; }
}

function unsupported(detail) { throw new Error(`tavern_unsupported: worldbook ${detail}`); }
function check(entry) {
  if (![0, 1, 4, 7].includes(entry.position)) unsupported('injection position');
  if (entry.vectorized || entry.delayUntilRecursion || entry.sticky > 0 || entry.cooldown > 0 || entry.delay > 0 ||
      (entry.useProbability && entry.probability !== 100) || entry.group || entry.automationId || entry.triggers.length ||
      entry.content.startsWith('@@') || entry.characterFilter?.names?.length || entry.characterFilter?.tags?.length ||
      ['matchPersonaDescription', 'matchCharacterDescription', 'matchCharacterPersonality',
        'matchCharacterDepthPrompt', 'matchScenario', 'matchCreatorNotes'].some(key => entry[key])) unsupported('activation dependency');
  if (entry.position === 4 && (!Number.isInteger(entry.depth) || entry.depth < 0 || entry.depth > 10000 ||
      ![0,1,2,null].includes(entry.role))) unsupported('injection depth or role');
  if (entry.scanDepth !== null && (!Number.isInteger(entry.scanDepth) || entry.scanDepth < 0)) unsupported('scan depth');
  if (![0, 1, 2, 3].includes(entry.selectiveLogic)) unsupported('secondary logic');
}
function matchKey(haystack, needle, entry, settings) {
  const regex = parseRegexFromString(needle);
  if (regex) {
    assertWebRegexSafe(regex, 'worldbook key');
    return regex.test(haystack);
  }
  if (!(entry.caseSensitive ?? settings.case_sensitive)) { haystack = haystack.toLowerCase(); needle = needle.toLowerCase(); }
  if (!(entry.matchWholeWords ?? settings.match_whole_words) || needle.split(/\s+/).length > 1) return haystack.includes(needle);
  const escaped = needle.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  return new RegExp(`(?:^|\\W)(${escaped})(?:$|\\W)`).test(haystack);
}
export function scanWorldbooks(store, history, input, context, substitute, rules, textTokens, removed = []) {
  const injection = input ? substitute(input) : '';
  if (store?.missing?.length) unsupported('missing bound library');
  const dropped = new Set(removed.map(key => worldbookEntryKey(key.world, key.uid)));
  const entries = (store?.entries ?? [])
    .filter(entry => !entry.disable && !dropped.has(worldbookEntryKey(entry.world, entry.uid)))
    .map(entry => ({...entry}));
  const output = {before:'', after:'', depth:[]};
  if (!entries.length) return output;
  entries.forEach(check);
  if (!Number.isFinite(context) || context <= 0) unsupported('unknown context budget');
  const settings = store.settings.data;
  let budget = Math.round(context * settings.context_percentage / 100) || 1;
  if (settings.budget_cap > 0) budget = Math.min(budget, settings.budget_cap);
  // Helper reverses ST's reverse oaiMessages before handing it to the scanner.
  // This deliberately scans the oldest side first, matching the pinned helper.
  const chat = history.filter(message => message.role !== 'system').map(message => message.scan.trim()).slice(0, 1000);
  const activated = new Map();
  const recursive = [];
  let allActivatedText = '';
  for (let step = 0; !settings.max_recursion_steps || step < settings.max_recursion_steps; step++) {
    const candidates = entries.filter(entry => {
      if (activated.has(`${entry.world}.${entry.uid}`) || (step > 0 && entry.excludeRecursion)) return false;
      if (entry.constant) return true;
      const depth = Math.min(entry.scanDepth ?? settings.scan_depth, 1000);
      const direct = depth <= 0 ? '' : '\x01' + chat.slice(0, depth).join('\n\x01') + (injection ? '\n\x01' + injection : '');
      const haystack = direct + (recursive.length ? (direct ? '\n' : '') + '\x01' + recursive.join('\n\x01') : '');
      if (!entry.key.find(key => { const value = substitute(key).trim(); return value && matchKey(haystack, value, entry, settings); })) return false;
      if (!entry.selective || !entry.keysecondary.length) return true;
      let any = false, all = true;
      for (const key of entry.keysecondary) {
        const value = substitute(key).trim(); const matches = value && matchKey(haystack, value, entry, settings);
        if (matches) any = true; else all = false;
        if (entry.selectiveLogic === 0 && matches) return true;
        if (entry.selectiveLogic === 1 && !matches) return true;
      }
      return (entry.selectiveLogic === 2 && !any) || (entry.selectiveLogic === 3 && all);
    });
    let ignored = candidates.filter(entry => entry.ignoreBudget).length;
    let content = '', overflow = false;
    const previousTokens = allActivatedText ? textTokens(allActivatedText) - 4 : 0;
    for (const entry of candidates) {
      ignored -= entry.ignoreBudget ? 1 : 0;
      if (overflow && !entry.ignoreBudget) { if (ignored > 0) continue; break; }
      entry.content = substitute(entry.content);
      content += `${entry.content}\n`;
      if (!entry.ignoreBudget && previousTokens + textTokens(content) - 4 >= budget) { overflow = true; continue; }
      activated.set(`${entry.world}.${entry.uid}`, entry);
    }
    const next = candidates.filter(entry => !entry.preventRecursion);
    if (!settings.recursive || overflow || !next.length) break;
    const text = next.map(entry => entry.content).join('\n');
    if (text) { recursive.push(text); allActivatedText = text + '\n' + allActivatedText; }
  }
  const before = [], after = [], depth = [], outlets = {};
  for (const entry of [...activated.values()].sort((a,b) => b.order - a.order)) {
    const text = getRegexedString(entry.content, rules, 5, {depth:entry.position === 4 ? entry.depth : null, isPrompt:true}, substitute);
    if (!text) continue;
    if (entry.position === 7) {
      // ST collects outlet content per name and exposes it to {{outlet::key}}
      // only: it is never injected by position. An entry without a name is
      // unreachable, so ST warns and drops it; there is nothing to omit.
      if (typeof entry.outletName !== 'string' || entry.outletName.length === 0) continue;
      Object.defineProperty(outlets, entry.outletName, {
        value: Object.hasOwn(outlets, entry.outletName)
          ? `${outlets[entry.outletName]}\n${text}` : text,
        writable: true, enumerable: true, configurable: true,
      });
    } else if (entry.position === 4) {
      let group = depth.find(group => group.depth === entry.depth && group.role === (entry.role ?? 0));
      if (!group) { group = {depth:entry.depth,role:entry.role ?? 0,entries:[]}; depth.push(group); }
      group.entries.unshift(text);
    } else (entry.position === 0 ? before : after).unshift(text);
  }
  // `activated` is the set ST publishes to WORLD_INFO_ACTIVATED listeners: the
  // entries the scan actually kept, in activation order. It is scan metadata,
  // not request content: the Web adapter strips it before the plan crosses to
  // Core, which reads only `worldbook` (RawHistory ignores the extra key, so
  // both sides still agree on the projection).
  return {before:before.join('\n'), after:after.join('\n'), depth, outlets, activated:[...activated.values()]};
}
