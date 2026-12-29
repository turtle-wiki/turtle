<p align="center">
  <img src="web/public/favicon.svg" alt="" width="96" height="96">
</p>

<h1 align="center">Turtle Wiki</h1>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/github/license/turtle-wiki/turtle" alt="Licence: AGPL-3.0"></a>
  <a href="https://github.com/turtle-wiki/turtle/actions/workflows/check.yml"><img src="https://github.com/turtle-wiki/turtle/actions/workflows/check.yml/badge.svg" alt="Check"></a>
  <a href="https://github.com/turtle-wiki/turtle/releases"><img src="https://img.shields.io/github/v/release/turtle-wiki/turtle?include_prereleases" alt="Latest release"></a>
</p>

<p align="center">
  <a href="https://demo.turtle-wiki.app"><b>Demo</b></a> · <a href="https://docs.turtle-wiki.app"><b>Docs</b></a> · <a href="https://turtle-wiki.app"><b>Website</b></a>
</p>

Turtle is a self-hosted wiki where people and AI agents write documentation together.

![A runbook being edited in Turtle, last changed by "Ada Example via Claude"](docs/screenshot.png)

<p align="center">
  <a href="https://www.youtube.com/watch?v=KYHl8X5aNZo"><img src="https://img.youtube.com/vi/KYHl8X5aNZo/maxresdefault.jpg" alt="Watch the Turtle video on YouTube" width="640"></a>
  <br>
  <a href="https://www.youtube.com/watch?v=KYHl8X5aNZo">▶ Watch the video on YouTube</a>
</p>

## Features

- **No feature behind a paywall.** There is no enterprise edition: every feature is in this repository.
- **One binary, nothing else to run.** The web app is built into the binary, and the SQLite database and the Attachments live in one data directory. No database server, no outside services.
- **An Agent never has more access than its person.** Agents work through MCP with almost every operation people have. What an Agent changes shows under its Member's name, as "Ada Example via Claude" above.
- **Writing together.** Several people, and their Agents, edit the same Page at the same time and see each other's changes as they type.
- **Your writing stays Markdown.** Every Page can be read and written as Markdown, and an Area or Subtree exports as a ZIP of Markdown files with its Attachments, or as a PDF.
- **Coming from Confluence?** Turtle imports a space from its export and reports what became of everything in it; [docs/confluence-import.md](docs/confluence-import.md) lists what comes across.

## Installation

With [Docker](https://docs.docker.com/get-started/get-docker/):

```bash
docker run -d --name turtle -p 4100:4100 -v turtle-data:/data ghcr.io/turtle-wiki/turtle:latest
```

Turtle then listens on <http://localhost:4100> and asks you to create the first account, which becomes the Workspace Admin. Everything it keeps is in the `turtle-data` volume.

Without Docker, each [release](https://github.com/turtle-wiki/turtle/releases) has Turtle as one ready-built file for Linux and macOS: unpack it and start `turtle`, which listens on <http://127.0.0.1:4100>.

The [documentation](https://docs.turtle-wiki.app) explains how to use Turtle and how to run it: with [compose.yml](compose.yml) or the ready-built binary, behind a reverse proxy, with mail, and how to connect AI. Every setting is listed in [docs/settings.md](docs/settings.md).

Turtle is at an early stage: until 1.0, a Release may still change the API and the formats. [docs/compatibility.md](docs/compatibility.md) says what will stay compatible from 1.0 on. [ROADMAP.md](ROADMAP.md) says what is being built now and what comes next, [GLOSSARY.md](GLOSSARY.md) defines its terms, and [docs/adr/](docs/adr/) records the decisions behind it.

## Contributing

Contributions are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) says what is welcome, how to build Turtle and develop it, and when a change is done.

## Licence

Turtle is licensed under [AGPL-3.0](LICENSE). Contributions stay AGPL, and there is no CLA.
