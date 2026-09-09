import { macroEnvironment } from './macro_environment.js';
import { evaluateClassicMacros } from './upstream/st/macros.js';

export function createMacros(snapshot: any, variables: any, send: Function) {
  function substitute(text: string, overrides: any = {}, postProcess?: Function): string {
    variables.ensureReady();
    const environment = macroEnvironment(snapshot, overrides);
    const values = {
      chat: variables.api.getVariables({ type: 'chat' }),
      global: variables.api.getVariables({ type: 'global' }),
    };
    const result = evaluateClassicMacros(text, environment, values, postProcess);
    // Evaluation has succeeded. Validate/capture every write before changing the
    // synchronous projection. Persistence uses the same queue as helper variables.
    const writes = result.changed.map(scope => variables.prepareWrite(values[scope], { type: scope }));
    for (const write of writes) write.apply();
    for (const write of writes) variables.enqueue(async () => write.accept(await send('replaceVariables', write.command())));
    return result.text;
  }
  // The misspelling is the upstream public API name.
  return { api: { substitudeMacros: (text: string) => substitute(text) }, substitute };
}
