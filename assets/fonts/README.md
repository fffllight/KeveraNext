# Bundled fonts

## Latin: Anthropic type families

Anthropic's own current variable web fonts, version 26.043.1, downloaded
from the font resources referenced by `https://claude.com/` on 2026-08-28
(same source set as the original Kevera app). Flutter accepts TTF/OTF
assets rather than WOFF2, so the files were converted without subsetting
or outline changes using FontTools.

- `AnthropicSans-Roman.ttf` / `AnthropicSans-Italic.ttf` — app UI font
- `AnthropicSerif-Roman.ttf` / `AnthropicSerif-Italic.ttf` — assistant prose
- `AnthropicMono-Roman.ttf` / `AnthropicMono-Italic.ttf` — code blocks

## CJK: Noto Sans CJK SC

`NotoSansCJKsc-VF.ttf` is the Google Fonts variable release of
Noto Sans SC (same design source as Noto Sans CJK SC / Source Han Sans SC),
covering wght 100–900 in a single 17.0 MB (17,772,300 bytes) file. Downloaded from
`https://fonts.google.com/noto/specimen/Noto+Sans+SC` (variable TTF
`NotoSansSC[wght].ttf`).

Because the Anthropic families contain no CJK glyphs, Chinese text falls
back to this family via `fontFamilyFallback: ['NotoSansCJKsc']` — English
renders in Anthropic Sans/Serif/Mono, 中文 renders in Noto Sans CJK SC.

Both font sets are used under their respective licenses (Anthropic web
fonts per claude.com terms; Noto under the SIL Open Font License 1.1).
