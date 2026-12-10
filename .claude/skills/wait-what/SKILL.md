---
name: wait-what
description: "Stop. That Decision needed did not land: re-pitch it so I can decide."
argument-hint: "[issue or pull request number]"
disable-model-invocation: true
---

Wait, I don't understand what I am to decide here. Take the `## Decision needed` comment on #$ARGUMENTS in turtle-wiki/turtle; with no number, each open issue and pull request labelled `needs-decision`, one after the other. Read the issue or pull request around it and the change it is about.

Re-pitch it: give me a little bit of context, say why it is mine to decide (`docs/agents/decisions.md`), what each option changes for existing installations and for later work, and what happens if I do nothing. If a routine is still working on it (checks running, no Review comment yet), say so. Talk in ASD-STE100 Simplified Technical English, in the language I write in, and use the ubiquitous language from `GLOSSARY.md`.

Then ask me which option I take. Post nothing before I answer. When I answer, post my answer as a comment on that issue or pull request, in English, and remove `needs-decision`.
