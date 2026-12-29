# From 1.0 on, what others build on only grows within a major Release

People write clients against the operations, keep Exports for years and update Turtle without reading every note. Below 1.0 each Release may change any of that. From 1.0 on they need to know what they can count on, and we need to know which changes are not ours to make on the way.

So, starting with the Release 1.0.0 and not before: within 1.x, what is public is added to and never removed, renamed, narrowed or given another meaning. A client written for 1.0 keeps working with every 1.x, and updating to a later 1.x needs nothing done by hand. What breaks waits for 2.0 and is deprecated in a 1.x Release first. The same holds within 2.x, and so on. Until 1.0.0 is out, nothing here is a promise.

`docs/compatibility.md` lists what is public and what may change in it, for people who write clients or run Turtle. In short, it is the operations over HTTP and as MCP tools, the few HTTP routes that carry files beside them, the Markdown Turtle reads and writes, the Export format (ADR-0011), the data directory as a whole, and what an update would otherwise make someone change by hand: settings, commands and addresses. The web app's inner workings, the editing WebSocket, the tables in the database, the search index, log lines and the wording of messages are not.

- **Updates only, not downgrades.** Any 1.x starts on the data directory of any earlier 1.x, also when Releases in between were skipped. An earlier Release is not promised to start on what a later one wrote. The code cannot offer that: migrations go one way, and `store::open` refuses a database with more migrations than it knows. The way back from an update that disappoints is the copy Turtle keeps before it migrates, `turtle.db.before-update`, or a Backup (ADR-0020). Both lose what was written since. That way back stays within 1.x.
- **Clients pass over what they do not know.** A new field in an answer, a new value in a list of values and a new kind of tagged object are additions. Without that rule every new icon or import outcome would need a major Release.
- **A security hole outranks the promise.** If one cannot be closed without breaking something, it is closed in 1.x, breaking as little as possible, and the release notes say so first.
- **A check holds us to it.** `scripts/check.sh` compares the operation catalogue with that of the last Release, kept in `server/compatibility/operations.json`, and fails on what breaks, naming the operation and the field. Accepting a break is a command that writes it with its reason into `server/compatibility/breaking-changes.json`, where the pull request shows it and the maintainer decides. The check runs already, below 1.0, where a break is allowed but should not be an accident.

## Considered Options

- **Promising downgrades too**: every migration would need a way back, kept and tested for each pair of Releases, and what the earlier Release has no place for would be lost anyway. The copy before the update does it without that, at the cost of what was written since.
- **Promising that a 1.x without a migration can be downgraded**: true today, by accident of the check in `store::open`. But a Page can hold content only the newer Release knows, without any migration, so it would promise something no test looks at.
- **A version in the address, such as `/api/v1/`**: two versions could be served side by side, but each operation would exist twice in the one operation layer (ADR-0005), and MCP has no place for it. An operation that has to change gets a new name beside the old one.
- **Leaving the browser-only operations out of the promise**: no Token can call them, so few clients do. But scripts that set up a Turtle sign in with them, and they are operations of the HTTP API like the rest.
- **`web/src/lib/operations.gen.ts` as the snapshot**: it is committed and comes from the catalogue already, but it changes with every operation, so it holds the last commit's operations, not the last Release's. It also has lost what TypeScript cannot say, such as the range of a number or a default. The snapshot comes from the same `turtle catalogue` instead.
- **A snapshot updated with every pull request**: what was added since the last Release could then not be changed again without counting as a break, though nobody has it yet, and a break would hide among the additions in the snapshot's diff.

## Consequences

A mistake in an operation's name or shape stays until 2.0, beside its replacement. New operations are worth a second look before the Release that brings them, since until then they are free to change.

The check sees names, types, defaults and what is required. It does not see an operation that does something else under the same description, nor the Export format, the Markdown, the routes beside the operations, settings or addresses. Data directories have a test of their own, `server/tests/updates.rs`; the rest is for tests and review to hold.
