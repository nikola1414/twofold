# Privacy FAQ

Translators work under confidentiality agreements. Twofold is built so that you do not have to trust us with your clients' text.

**Do I need an account?**
No. There is no account and no sign-in.

**Does Twofold send anything over the internet?**
Not by default. No telemetry, no usage statistics, no crash reports unless you choose to send one. [CONFIRM AT RELEASE: update checks, if any, and whether they can be turned off.]

**When does my text leave my computer?**
Only when you turn on an AI or machine-translation provider for a specific project and choose which one (for example DeepL or an OpenAI-compatible service). The project's title bar always shows the current setting, such as "Local only" or "Sends text to: DeepL".

**Can I use AI without sending text anywhere?**
Yes. Twofold supports Ollama, which runs language models on your own computer. Quality and speed depend on your model and hardware.

**What is sent to an AI provider?**
For each segment being drafted: the source text, up to 3 matches from your translation memory, matching glossary terms, neighbouring segments and your project style notes. Before a batch starts, Twofold shows an estimate of how much text will be sent. [CONFIRM AT RELEASE]

**Where are my API keys stored?**
In your operating system's keychain, never in project files.

**Can the AI change my confirmed work?**
No. AI output is always saved as a draft. Confirmed and locked segments are never overwritten, and only you can confirm a segment.

**Can I tell which segments the AI wrote?**
Yes. Every segment records who wrote it (you, an AI agent, a memory match or machine translation), which model, and when.

**What happens to my original file?**
Before Twofold writes anything, it keeps a timestamped copy of the original. It never deletes that copy automatically.

**Is the code open?**
Yes, Apache-2.0. Anyone can check what it does. [REPO URL]
