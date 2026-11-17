# Bundled spell-check dictionary notices

The built-in dictionaries are distributed with this program for convenience.
They are data, not part of the Rust source code.

## English dictionaries

`en_US` and `en_GB` come from SCOWL (Spell Checker Oriented Word Lists) and
are converted to Hunspell format by the SCOWL `make-hunspell-dict` script.

- `en_US`: version 2020.12.07
- `en_GB`: version 2026.02.25
- Source: <https://github.com/en-wl/wordlist>
- Project: <https://wordlist.aspell.net/>
- License: SCOWL's MIT-like license, plus the BSD-licensed Ispell affix file
  terms reproduced in the dictionary README files.
- Copyright: Kevin Atkinson and the other contributors listed in the README
  files.

`en_GB` uses the `-ise` British spelling variant.

## Spell engine

`spellbook` is licensed under the Mozilla Public License 2.0.

- Source: <https://github.com/kevina/spellbook>
- License: <https://www.mozilla.org/en-US/MPL/2.0/>

The full license and copyright text for each component is in the
corresponding upstream files and in the Cargo dependency sources used to build
this program.
