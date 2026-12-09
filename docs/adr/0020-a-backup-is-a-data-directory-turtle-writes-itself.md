# A backup is a data directory Turtle writes itself

A backup was a copy of the data directory (ADR-0004, ADR-0009), which is only whole when Turtle is stopped: the database is in SQLite's WAL mode, so a copy of `turtle.db` from under a running Turtle can be torn, and an Attachment's file is written before its row and removed after it, so the files copied a moment later may not be the ones the copied database names. The container image has no shell and no `sqlite3` to do it properly from outside.

So Turtle writes the backup: `turtle backup <directory>` works on the data directory beside a running Turtle, as the operator commands do. It has SQLite write the database as of one moment into the backup (`VACUUM INTO`, one read of the database, one file with no write-ahead log beside it) and then copies every file that database names: Attachments, uploaded fonts, logos of PDF Styles and Profile pictures. What it writes is a data directory. There is no restore command: starting Turtle on a copy of a backup is the restore, and backing up a backup copies it. Stopping Turtle and copying the data directory still gives a whole backup.

- **A file removed while the backup is written.** Turtle removes a file only once no row names it, so a file the written database names is in the data directory unless it was removed since. The backup then writes the database again, as it is by then, and goes on from there, keeping the files it has that the newer database still names. After five times in a row, each naming a file gone by then, it refuses and leaves the directory as it was. It never asks the running Turtle to wait: the two share no lock but the database's, and holding that for as long as copying takes would stop every write.
- **A file the data directory has lost.** One that was already missing before the database that still names it was written was not removed by Turtle. The backup is then as whole as the Turtle it is of: it is written, and the command names the files on its standard error. Refusing would leave a Turtle that lost one file without any backup from then on.
- **The database gets its name last.** It is `turtle.db.partial` until every file is there, so a directory with a `turtle.db` is a whole backup and an interrupted one is not taken for one.
- **In it, besides:** `operator.log`, the record of what was done from the command line, which nothing else holds. **Not in it:** the search index, which Turtle builds from the database; `uploads/` and `downloads/`, which do not outlast Turtle stopping; and the copy kept before an update.

An update is the other moment a database is lost: a newer Turtle migrates it in place, and the Release before refuses it afterwards. So before `store::open` applies a pending migration to a database that holds anything, it writes the database as it was to `turtle.db.before-update` beside it, the same way, and does not migrate if it cannot. Only the copy from the newest update is kept. Going back is stopping Turtle, putting that copy in the database's place and starting the earlier Release; what was written since the update is lost. It holds the database only, since a migration touches no file beside it.

The migrations a start has to apply are applied in one transaction, where each had its own before. An update that fails part way would otherwise leave a database neither Release starts on, and the next start, which a container makes by itself, would keep a copy of that half-updated database in the place of the one to go back to. Now a failed update leaves the database as the Release before wrote it.

## Considered Options

- **Documented `sqlite3` steps instead of a command**: nothing to build, but the image has no `sqlite3`, and the steps would have to get the files to match the database by hand.
- **Copying the files before the database**: a file attached between the two would be named and missing, with no later moment to notice it.
- **A lock the backup and Turtle share**, so nothing is removed meanwhile: it would need the running Turtle to know of the backup, and removals to wait for a copy that may take minutes.
- **SQLite's online backup API**: copied in steps it starts over whenever Turtle writes, which a Turtle in use does all the time; `VACUUM INTO` reads once, and what it writes is compact.
- **A copy before every start, or several kept**: a database is only at risk when it is migrated, and each copy is as large as the database.

## Consequences

The data directory needs room for a second database while the newest update's copy is kept. The first start after an update takes as long as writing that copy takes.

A backup holds what the database held at that moment. Turtle writes what people type to the database every two seconds, so the last seconds of typing may be missing, as after a crash.

A directory added beside the database has to be named to the backup, as a directory of stored files or as one left out; a test fails until it is.
