# Translation catalogue

One file per language: `en.yml`, `de.yml`, `es.yml`.  Each is a version 1
catalogue with flat dotted keys.

```yaml
_version: 1
common.on: "On"
common.off: "Off"
console.input.gain: "Input gain"
```

Shared UI words live under `common.` and are used everywhere: a word is
translated once, so "Off" cannot drift between the console, a sheet and
the tuner.  A screen key is only for text that is unique to that screen.
The tests fail on a missing language, a key no `t!` uses, a `t!` key the
catalogue lacks, and two keys with the same (en, de, es) triple.

## Adding a language

1. Add its code to `LOCALES` and its own name to `native_name` in
   `src/app/language.rs`.  The name is written in that language, never
   translated.
2. Copy `en.yml` to `<code>.yml` and translate every value.  The tests
   fail until every key is present.
3. Add a line for it to the Language row in `docs/ui-spec.md`.

## Terms

Keep the glossary's meaning (`docs/ui-spec.md` §2.1); these are the usual
words.  A stage keeps its name in every language: *Double*, *Pitch*,
*Comp*, *Pre EQ*, *Amp*, *Cab*, *Gate*, *Post EQ*.

| English | German | Spanish |
|---|---|---|
| input | Eingang | entrada |
| output | Ausgang | salida |
| path | Pfad | ruta |
| chain | Kette | cadena |
| stage | Stufe | etapa |
| source | Quelle | fuente |
| level | Pegel | nivel |
| gain | Verstärkung | ganancia |
| buffer | Puffer | búfer |
| shared mode | Gemeinsam | compartido |
| exclusive mode | Exklusiv | exclusivo |
| dropout | Aussetzer | corte |
| session | Session | sesión |
| take | Take | toma |
| effect | Effekt | efecto |
| issue | Meldung | aviso |
| sheet | Blatt | panel |
| drawer | Leiste | panel lateral |

## Rules

- The glossary (`docs/ui-spec.md` §2.1) binds the English text.  A
  translated word follows the same meaning, not the English word.
- *Board* is a screen name and stays *Board* in every language.
- Use a `common.` key for a word another surface already has.  Do not add
  a second key with the same translation.
- Keep a string as short as the English one allows.  The window has fixed
  widths, and German runs about a third longer.
- Numbers, units and signs keep the format in `docs/ui-spec.md` §2.2 in
  every language: `1.5 dB`, not `1,5 dB`.
- A count is a label where that avoids a plural ("Paths: 3").  A sentence
  that needs one picks its form in code and uses `..._one` / `..._other`
  keys; the catalogue has no plural rules.
- The diagnostics report, the log and driver-reported text stay English,
  so a bug report reads the same across builds.
- A translation is a first pass until a native speaker has read it.
