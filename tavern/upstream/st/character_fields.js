// Adapted 2026-09-08 from ST script.js getCharacterCardFields/Lazy and
// openai.js parseExampleIntoIndividual, revision 8172dcd0ee672d3cd9a5e5f7af134f91a45cd2b8 (AGPL-3.0).
// Helper override/filter order follows dataProcessor.ts at
// 8e0f4324e7d051025a333831411f03bd3145fac8 (AFPL v9).
// Single character, Chat Completion, pinned default host preferences.
export function prepareCharacterFields(snapshot, overrides, baseSubstitute) {
  const environment = snapshot.macro_environment;
  const read = text => baseSubstitute((text ?? '').trim());
  read(environment.charprompt);
  const mesExamples = read(environment.mesexamplesraw);
  const description = read(environment.description);
  const personality = read(environment.personality);
  const persona = read(environment.persona);
  const scenario = read(environment.scenario);
  read(environment.charinstruction);
  read(snapshot.depth_prompt?.prompt);
  read(snapshot.creator_notes);
  read(snapshot.greetings?.first_mes);
  for (const greeting of snapshot.greetings?.alternate_greetings ?? []) read(greeting);
  return {
    char_description: overrides.char_description ?? description,
    char_personality: overrides.char_personality ?? personality,
    // ST's IN_PROMPT gate checks the original persona setting, before overrides.
    persona_description: environment.persona ? overrides.persona_description ?? persona : '',
    scenario: overrides.scenario ?? scenario,
    dialogue_examples: overrides.dialogue_examples ?? mesExamples,
  };
}

export function parseExamples(text, user, character) {
  if (!text || text === '<START>') return [];
  if (!text.startsWith('<START>')) text = '<START>\n' + text.trim();
  const messages = [];
  for (const block of text.split(/<START>/gi).slice(1)) {
    const lines = (`{Example Dialogue:}\n${block.trim()}\n`).replace(/\r/g, '').split('\n');
    let current = [], inUser = false, inBot = false;
    const add = (name, speaker) => {
      messages.push({role:'system', name:speaker, content:current.join('\n').replace(name + ':', '').trim()});
      current = [];
    };
    for (const line of lines.slice(1)) {
      if (line.startsWith(user + ':')) {
        inUser = true;
        if (inBot) add(character, 'example_assistant');
        inBot = false;
      } else if (line.startsWith(character + ':')) {
        inBot = true;
        if (inUser) add(user, 'example_user');
        inUser = false;
      }
      current.push(line);
    }
    if (inUser) add(user, 'example_user');
    else if (inBot) add(character, 'example_assistant');
  }
  return messages;
}
