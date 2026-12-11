# Security

BrainCue runs on your computer. Speech is transcribed locally, your documents and sessions are stored locally, and your AI provider key is kept by the app and used only to call the provider you chose.

## Reporting a problem

**Please don't open a public issue for a security problem.**

Report it privately through [GitHub security advisories](https://github.com/tpikachu/BrainCue/security/advisories/new). Say what you found, how to reproduce it, and what an attacker would gain.

You can expect a reply within 72 hours. Confirmed reports are credited in the release notes unless you ask otherwise.

## What counts

- Your API key leaving the app, or being written somewhere in plain text.
- BrainCue's windows appearing in a screen share or recording when they should be hidden.
- Audio, transcripts or documents leaving your computer other than the question and context sent to your AI provider.
- A problem in the installer or the updater, such as an update that isn't verified.

Not covered: problems that need a computer that is already compromised, and problems in third-party services (please report those to the service).

## Supported versions

Only the latest BrainCue 3 release receives fixes. BrainCue 2 and earlier are no longer updated.
