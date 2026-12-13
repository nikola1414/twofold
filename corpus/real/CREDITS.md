# Real-tool samples

Files produced by real CAT tools (Trados Studio, memoQ, Matecat), taken from public repositories under open licenses. They are test data only, unchanged from the source. Each folder holds the files from one source; the license is the source repository's.

| Folder | Source | License | Commit |
|---|---|---|---|
| rws-sdl-community/ | https://github.com/RWS/Sdl-Community (SDLTM Import Plus and XLIFF Manager unit test files) | Apache-2.0 | 70229c412c |
| matecat-xliff-parser/ | https://github.com/matecat/xliff-parser (tests/files) | LGPL-3.0 | aaabc73386 |
| paulfilkin-python-scripts/ | https://github.com/paulfilkin/Python-scripts (AI_QE sample files, by Paul Filkin) | Unlicense | e5b4593563 |
| ikuehirata-xliffkit/ | https://github.com/ikuehirata/xliffkit (examples) | MIT | a1db2b747a |
| bb-io-openai/ | https://github.com/bb-io/OpenAI (Tests.OpenAI/Input) | MIT | 243660992e |

Thanks to the authors of these projects.

Notes:
- Some matecat files have no `<sdl:seg-defs>` and restart `mid` in every trans-unit; Prevod handles both (status is not written where the file has no place for it).
- No SDLPPX packages are public; package code is still tested on synthetic packages only.
