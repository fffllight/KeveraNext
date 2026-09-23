// These values depend on the transcript, even when an older displayed message
// and its display regexes have not changed. The host uses the same projection
// to decide whether its rendered message cache is still current.
export function messageMacroState(messages) {
  const available = (message) => !message.swipes || message.swipe_id < message.swipes.length;
  const last = messages.findLast(available);
  const lastIndex = messages.indexOf(last);
  const current = messages.at(-1);
  return {
    lastmessage: last?.text ?? '',
    lastmessageid: lastIndex < 0 ? '' : String(lastIndex),
    lastusermessage: messages.findLast((message) => message.role === 'user' && available(message))?.text ?? '',
    lastcharmessage: messages.findLast((message) => message.role === 'assistant' && available(message))?.text ?? '',
    lastswipeid: current?.swipes ? String(current.swipes.length) : '',
    currentswipeid: current && Number.isInteger(current.swipe_id) ? String(current.swipe_id + 1) : '',
    allchatrange: messages.length ? `0-${messages.length - 1}` : '',
  };
}

// Shared browser/Core projection of the canonical conversation for classic macros.
export function macroEnvironment(snapshot, overrides = {}) {
  return {
    ...snapshot.macro_environment,
    // ST keys {{pick}} on the chat file; snaphots without one keep it unsupported.
    macro_chat: typeof snapshot.conversation_id === 'string' ? snapshot.conversation_id : '',
    // World book outlets reach the request only through {{outlet::key}}.
    macro_outlets: snapshot.outlets && typeof snapshot.outlets === 'object' ? snapshot.outlets : {},
    // Card runtime fields and the active model budget feed their host macros.
    macro_card: {
      depth_prompt: snapshot.depth_prompt?.prompt ?? null,
      creator_notes: typeof snapshot.creator_notes === 'string' ? snapshot.creator_notes : null,
      version: typeof snapshot.character_version === 'string' ? snapshot.character_version : null,
      greeting: typeof snapshot.greetings?.first_mes === 'string' ? snapshot.greetings.first_mes : null,
      alternate: Array.isArray(snapshot.greetings?.alternate_greetings)
        ? snapshot.greetings.alternate_greetings : [],
    },
    macro_budget: snapshot.host_budget && typeof snapshot.host_budget === 'object' ? snapshot.host_budget : null,
    ...messageMacroState(snapshot.messages),
    ...(overrides.char === undefined ? {} : { group: overrides.char, charifnotgroup: overrides.char, groupnotmuted: overrides.char }),
    ...overrides,
  };
}
