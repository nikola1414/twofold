# Coming from memoQ

## What works
- **MQXLIFF files.** Open `.mqxliff` exported from memoQ and return them for reimport. [STATUS - planned, T-010]
- **Generic XLIFF.** Many memoQ users exchange plain XLIFF 1.2 or 2.x; both are supported. [STATUS - planned]
- **Segment status** is preserved when the file goes back.
- **Your memory and terms.** Export your memoQ TM as TMX and termbases as TBX or CSV, then import them.

## What is different
- Only changed translations are written into the file; nothing else is touched.
- AI drafts from your own memory and glossary are always drafts; you confirm.
- Runs on Mac and Linux as well as Windows.

## Not in version 1
- Single `.mqxliff` files only. memoQ handoff packages (`.mqout` / `.mqback`) and server projects are not supported and not planned yet: export individual files from the package instead.
- No document filters of its own.
- No direct reading of memoQ TM files: use TMX.

Tip: if a memoQ file has a double extension such as `.xlf.mqxliff`, keep the name exactly as the agency sent it.

memoQ is a trademark of its owner. Twofold is not affiliated with memoQ.
