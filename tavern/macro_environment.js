// Shared browser/Core projection of the canonical conversation for classic macros.
export function macroEnvironment(snapshot, overrides = {}) {
  const messages = snapshot.messages;
  const available = (message) => !message.swipes || message.swipe_id < message.swipes.length;
  const last = messages.findLast(available);
  const lastIndex = messages.indexOf(last);
  const current = messages.at(-1);
  return {
    ...snapshot.macro_environment,
    // ST keys {{pick}} on the chat file; snaphots without one keep it unsupported.
    macro_chat: typeof snapshot.conversation_id === 'string' ? snapshot.conversation_id : '',
    // World book outlets reach the request only through {{outlet::key}}.
    macro_outlets: snapshot.outlets && typeof snapshot.outlets === 'object' ? snapshot.outlets : {},
    lastmessage: last?.text ?? '',
    lastmessageid: lastIndex < 0 ? '' : String(lastIndex),
    lastusermessage: messages.findLast((message) => message.role === 'user' && available(message))?.text ?? '',
    lastcharmessage: messages.findLast((message) => message.role === 'assistant' && available(message))?.text ?? '',
    lastswipeid: current ? String(current.swipes.length) : '',
    currentswipeid: current ? String(current.swipe_id + 1) : '',
    allchatrange: messages.length ? `0-${messages.length - 1}` : '',
    ...(overrides.char === undefined ? {} : { group: overrides.char, charifnotgroup: overrides.char, groupnotmuted: overrides.char }),
    ...overrides,
  };
}
