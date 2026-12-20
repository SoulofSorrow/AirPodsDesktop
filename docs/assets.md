# Assets

## Animations (`public/animations`)

One turntable video per model and color, `<Model>.webm` or `<Model>/<color>.webm`, with a
`.webp` poster (first frame) beside it. 33 MB in total, down from 172 MB of AVI files in version 0.7.

| Property | Value |
| --- | --- |
| Codec | VP9, `yuva420p` (alpha), `alpha_mode=1` |
| Height | 300 px, width from the source aspect |
| Rate control | CRF 42, `-deadline good -cpu-used 4 -row-mt 1 -auto-alt-ref 0` |

The sources had a white background. `tools/convert-animations/knockout.cpp` is the background
removal of version 0.7 (`Detail::KnockOutAnimationBackground`), reading RGBA frames from stdin, so
the edges match the old app. `apd_core::presentation::animation_presentation` maps a model and
color code to a file; the test `maps_every_model_to_existing_assets` checks that every file exists.

## Stills (`public/stills/<Model>/{L,R,Case}.webp`)

Separate pods and case, shown when one pod is out of the case. WebP at quality 85.

## Translations (`src/locales/*.json`)

Flat key/value JSON, `{0}` for arguments. `en.json` is the reference. Generated once from the Qt
`.ts` files by `tools/convert-translations/convert.py`, which maps each key to a Qt context and source
text; from now on the JSON files are edited directly.

## Re-running the converters

Both tools read the sources of version 0.7, which are no longer in this branch:

```bash
git worktree add ../apd-0.7 v0.7.1
# Animations: needs ffmpeg, ffprobe and Qt 6 Gui to build knockout.cpp
bash tools/convert-animations/convert.sh ../apd-0.7/Source/Resource public
# Translations
python3 tools/convert-translations/convert.py ../apd-0.7/Source/Resource/Translation src/locales
```
