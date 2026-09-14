// Selected JS-Slash-Runner conversion API, adapted 2026-09-08. See LICENSE.
import { regex_placement } from '../regex_host';
type RegexScriptData = Record<string, any>;
export type TavernRegex = {
  id: string;
  script_name: string;
  enabled: boolean;

  find_regex: string;
  trim_strings: string[];
  replace_string: string;

  source: {
    user_input: boolean;
    ai_output: boolean;
    slash_command: boolean;
    world_info: boolean;
    reasoning: boolean;
  };

  destination: {
    display: boolean;
    prompt: boolean;
  };
  run_on_edit: boolean;

  min_depth: number | null;
  max_depth: number | null;
};

export function to_tavern_regex(regex_script_data: RegexScriptData): TavernRegex {
  return {
    id: regex_script_data.id,
    script_name: regex_script_data.scriptName,
    enabled: !regex_script_data.disabled,

    find_regex: regex_script_data.findRegex,
    trim_strings: regex_script_data.trimStrings || [],
    replace_string: regex_script_data.replaceString,

    source: {
      user_input: regex_script_data.placement.includes(regex_placement.USER_INPUT),
      ai_output: regex_script_data.placement.includes(regex_placement.AI_OUTPUT),
      slash_command: regex_script_data.placement.includes(regex_placement.SLASH_COMMAND),
      world_info: regex_script_data.placement.includes(regex_placement.WORLD_INFO),
      reasoning: regex_script_data.placement.includes(regex_placement.REASONING),
    },

    destination: {
      display: regex_script_data.markdownOnly,
      prompt: regex_script_data.promptOnly,
    },
    run_on_edit: regex_script_data.runOnEdit,

    min_depth: typeof regex_script_data.minDepth === 'number' ? regex_script_data.minDepth : null,
    max_depth: typeof regex_script_data.maxDepth === 'number' ? regex_script_data.maxDepth : null,
  };
}

export function from_tavern_regex(tavern_regex: TavernRegex): RegexScriptData {
  return {
    id: tavern_regex.id,
    scriptName: tavern_regex.script_name,
    disabled: !tavern_regex.enabled,
    runOnEdit: tavern_regex.run_on_edit,

    findRegex: tavern_regex.find_regex,
    trimStrings: tavern_regex.trim_strings || [],
    replaceString: tavern_regex.replace_string,

    placement: [
      ...(tavern_regex.source.user_input ? [regex_placement.USER_INPUT] : []),
      ...(tavern_regex.source.ai_output ? [regex_placement.AI_OUTPUT] : []),
      ...(tavern_regex.source.slash_command ? [regex_placement.SLASH_COMMAND] : []),
      ...(tavern_regex.source.world_info ? [regex_placement.WORLD_INFO] : []),
      ...(tavern_regex.source.reasoning ? [regex_placement.REASONING] : []),
    ],

    substituteRegex: 0, // TODO: handle this?

    // @ts-expect-error 类型是正确的
    minDepth: tavern_regex.min_depth,
    // @ts-expect-error 类型是正确的
    maxDepth: tavern_regex.max_depth,

    markdownOnly: tavern_regex.destination.display,
    promptOnly: tavern_regex.destination.prompt,
  };
}
