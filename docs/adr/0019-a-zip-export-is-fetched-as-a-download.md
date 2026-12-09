# A ZIP Export is fetched as a download

An operation answers in JSON (ADR-0005), so `export` sent its ZIP in base64 inside the answer. That holds the ZIP in memory several times over: the ZIP as it is built, its base64, and the answer serialized around it. Exporting an Area of 2,000 Pages and 300 Attachments, a 75 MB ZIP, took Turtle to 290 MB at its peak, and the browser held the base64, the decoded bytes and the file it saved besides (docs/memory.md). This is ADR-0014 the other way round.

So `export` can make its ZIP a download: with `as_download`, the ZIP is written to a file in `downloads/` in the data directory as it is made, and the answer holds a `download_url` in place of `content`. `GET /api/downloads/{id}` sends the file a piece at a time, as an attachment named as `file_name` says. The web app always asks for a download and lets the browser follow the URL, so the browser saves the ZIP to disk itself, with its own progress, and the page never holds it.

The route carries bytes and decides nothing about them, like `POST /api/uploads` (ADR-0014) and `GET /api/attachments/{id}` (ADR-0009). What is exported, and who may export it, is decided by `export` when it makes the download. The route only checks that whoever fetches it is whoever made it, by a function in the operation layer. `content` in base64 stays, without `as_download`, so an Agent that reaches Turtle only through MCP still gets its ZIP in the answer.

- **A download belongs to whoever asked for it.** Only they can fetch it; to anyone else it does not exist. A Member's browser and their Tokens are the same person here.
- **It does not stay.** It is sent once, and one nobody fetches is removed after an hour. What Turtle knows of downloads is held in memory, so none outlasts a restart, and `downloads/` is emptied at each start.
- **One at a time for each person.** A new download takes the place of the last, so a person's downloads take at most one ZIP on disk.
- **Only someone signed in exports**, as before, with the Read Role on what is exported; a read-only Token may, since exporting changes nothing.

## Considered Options

- **Streaming the ZIP in the answer of `export`**: no file on disk, but an operation's answer is JSON, and the ZIP would have to become a second kind of answer that only HTTP has, without a file name, a length or a way to retry.
- **Building the ZIP while it is sent, from the route**: nothing on disk at all, but deciding what goes into an Export would move out of the operation and into the HTTP adapter, which decides nothing (ADR-0005).
- **Keeping base64 and lowering its cost**: base64 is a third larger than the ZIP and has to be held whole to be encoded into JSON, however it is written.

## Consequences

Making a ZIP Export now takes about as much memory as one Page and one Attachment at a time, whatever the size of the ZIP. The data directory needs room for one ZIP for each person exporting, for up to an hour.

A browser that does not save what a link gives as a download, or a proxy that refuses a `GET` with a large answer, gets a failed download in place of a toast.

The route's answer is not in the catalogue. The web app follows the URL with a link and reads nothing from its answer, so nothing is written by hand for it.
