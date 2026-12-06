# M-002 Phase 0 interview kit

Drafts only. The owner sends every message from their own accounts. Replace [Name], [link], [email] before sending.
Goal (docs/plan.md Phase 0): 15 interviews, 20+ non-confidential test files across 3+ formats, 3-5 reimport testers.
Gate: 8 of 15 would try it. Kill signal: fewer than 5 of 15 interested.

Rules for every message: say "I am building this", say nothing exists yet to download, no hype words, no promises of dates, never ask for client files.

---

## 1. Interview script (15-20 minutes, video or text chat)

**Opening (1 min)**
"Thanks for your time. I am a developer building a free, open-source translation tool, and before I write much code I want to understand how you actually work. There are no right answers, and I am not selling anything. Is it OK if I take notes? I will not record or share your name without asking."

**A. Your work (4 min)**
1. What language pairs and what kinds of texts do you translate?
2. Roughly what share of your work comes from agencies versus direct clients?
3. When an agency sends a job, what do you receive? (Trados package, SDLXLIFF, memoQ file, XLIFF, Word, something else) Which is most common?
4. What operating system do you work on? Have you ever had to run Windows only for a translation tool?

**B. Tools (4 min)**
5. Which translation tools do you use today, and which do you pay for? About how much per year?
6. What is the most annoying thing about them? Ask for a recent concrete example.
7. Has a file you returned ever failed to import on the agency side? What happened?
8. How big is your translation memory (roughly, in segments or years of work)? How fast is matching for you?

**C. AI (4 min)**
9. Do you use machine translation or AI (DeepL, ChatGPT, Claude, other) in your work? How exactly: copy-paste, plugin, built-in?
10. What stops you from using it more? (quality, confidentiality, client rules, cost, tags breaking)
11. Would you let an AI pre-translate a file from your own memory and glossary, if it could only write drafts and you confirmed every segment? What would you need to trust it?
12. Does it matter to you that text stays on your computer? Do your contracts say anything about it?

**D. Would you try it (3 min)**
13. If a free tool opened your agency files on [your OS], used your existing TMX, checked tags and numbers, and returned files that import cleanly, would you try it on a real job? What would make you say no?
14. What is the one feature that would have to work on day one?

**E. Help (2 min)**
15. Could you share any non-confidential sample files (test jobs, onboarding tests, or a file you create yourself)? Never client material.
16. Do you have a Trados or memoQ license, and would you be willing to test whether our returned files import cleanly (about 15 minutes per file, a few times over the next months)?
17. Can I contact you again when there is something to try? Do you know anyone else I should talk to?

**Closing**
"Thank you, this really helps. I will send you a short summary of what I learned from all interviews."

### Notes template (one per interview)
```
Date / ID (no full names in files):
Language pairs: | OS: | Agency share:
File types received:
Tools + yearly cost:
Biggest pain (quote):
Reimport failures:
TM size:
AI use / blockers:
Would try (yes / maybe / no) + reason:
Must-have day one:
Sample files offered (formats): | Reimport tester (Trados / memoQ / no):
Follow-up OK:
```

---

## 2. Outreach posts

### ProZ.com forum (CAT tools section)
Title: Developer looking for 20 minutes of feedback from translators who work with agency files

Hello everyone. I am a software developer and I am building a free, open-source translation tool that runs on Mac, Linux and Windows. To be clear up front: there is nothing to download yet, and I am the author, so this post is about my own project.

Before writing most of the code I want to learn how you really work: which files agencies send you, what breaks when you return them, and how (or whether) you use AI.

If you could spare 15-20 minutes for a call or a text chat, I would be very grateful. I am especially keen to hear from people on Mac or Linux and from anyone who has had a returned file fail to import.

You can reply here or send me a private message. Thank you.

### r/TranslationStudies
(Read the subreddit rules first. If self-promotion or surveys need mod approval, message the mods before posting.)

Title: Asking for feedback, not advertising: how do you handle agency XLIFF/Trados files?

I am a developer and I am building a free, open-source translation tool (I am the author, and there is nothing to download yet). Before going further I want to understand real workflows instead of guessing.

A few questions anyone can answer in the comments:
- Which file types do agencies send you most often?
- Has a file you returned ever failed to import on their side?
- Do you use DeepL or an LLM in your work, and what stops you from using it more?

If you are willing to do a 15-20 minute chat, please send me a message. Thank you for your time.

### LinkedIn (personal post)
I am building a free, open-source translation tool for freelance translators, and I would like to learn from people who do this work every day before I write most of the code.

If you receive Trados, memoQ or XLIFF files from agencies, I would be grateful for 15-20 minutes of your time. I want to hear what is slow, what breaks when you return files, and how you use (or avoid) AI.

Nothing to sell and nothing to download yet. Comment or message me if you are open to a short chat, and feel free to share this with a colleague.

### LinkedIn direct message (to a translator)
Hello [Name], I am a developer building a free, open-source tool for translators who work with agency files. I saw your work in [language pair / post] and wondered if you would be open to a 15-20 minute chat about your workflow. I am not selling anything; I just want to build the right thing. Either way, thank you for reading.

### Facebook translator groups
(Message an admin first. Post only if they agree.)

Admin message: Hello, I am a developer building a free, open-source translation tool. Would it be OK to post one message asking members for a short feedback chat? It contains no links and nothing for sale. If not, no problem at all.

Post: Hello everyone, and thanks to the admins for allowing this post. I am building a free, open-source translation tool (I am the author) and I am looking for translators willing to share 15-20 minutes about how they handle agency files and AI. Nothing to download or buy. Comment or message me if you can help. Thank you.

---

## 3. Request for sample / test files

Thank you for talking with me. One more question: could you share any files that are not confidential? Examples:
- a sample or test job an agency sent you (only if it carries no client restrictions),
- an onboarding or translation test,
- or a file you create yourself in Trados or memoQ from any public text (for example a Wikipedia article or an EU document).

Useful formats: Trados packages (.sdlppx) and .sdlxliff, memoQ .mqxliff, and plain XLIFF 1.2 or 2.x. Files with tags, numbers, locked segments and unusual characters are especially helpful.

Please never send client material. The files will only be used to test that our tool returns files unchanged except for the translation, and I will delete any file on request. You can send them to [email] or by [link].

## 4. Request for reimport testers

I am looking for 3-5 translators who own a Trados or memoQ license to help prove one thing: that a file edited in our tool imports back into Trados or memoQ cleanly, with segment states preserved.

What it involves: a few times over the next months, I send you a file (made from public text, never confidential), you import it into your tool and tell me whether it worked, with a screenshot of any error. About 15 minutes each time. No installation of our tool is needed for this.

In return: you get early access, your name in the credits if you want it, and a direct line to influence what gets built. Would you be interested?

---

## 5. Thank-you and follow-up

Thank you again for your time on [date]. As promised, here is what I heard most often across the interviews: [3 short points]. I will contact you only when there is something to try. If you would rather not hear from me, just reply and say so.
