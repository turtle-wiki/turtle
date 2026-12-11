# Memory

How much memory Turtle holds, where it goes, and how to measure it again. Measure before each Release and add the run here when a number moved; a step that needs a fifth more than in the last run is a regression to find before the Release.

## What a small installation needs

For a team of a few dozen people with a few thousand Pages, **1 GB of memory is enough**, with one exception: a PDF Export of more than about 400 Pages at once takes more than that. Turtle typesets each PDF in a process of its own, so such an Export is refused with a message saying to export a part of the Area, and Turtle carries on.

| Turtle is | It holds about |
| --- | --- |
| started, empty | 30 MB |
| started on 10,000 Pages, rebuilding its search index | 60 MB |
| holding 2,000 Pages after importing them | 40 to 100 MB |
| with 100 people editing at once | 165 MB |
| taking in an Attachment | 4 times the file on top, while it arrives |
| making a ZIP Export | nothing to speak of as a download, as the web app makes it; 2.5 times the ZIP on top in base64, as an Agent gets it |
| making a PDF Export | 1.5 MB for each Page in the PDF on top, in the process typesetting it, all of which goes back when it ends |

Turtle holds no cache that grows with the number of Pages: an open Page is let go of once nobody edits it and it is saved, and the search index lives on disk. What it holds beyond the table is what a large Export or import took at its peak and the allocator kept.

## How it is measured

On Linux, with a release build:

1. **One step after another**: `scripts/measure-memory.py` starts a Turtle of its own on a fresh data directory and samples the resident memory (`VmRSS` in `/proc/<pid>/status`) of Turtle and the processes it started every 50 ms while it imports a Confluence space from `scripts/make-confluence-space.py` (2,000 Pages, 300 Attachments of 250 KB, a 75 MB ZIP), searches, exports the Area as a ZIP as a download and in base64, exports a Subtree and the whole Area as PDFs, restarts, and restarts with the search index removed, so it is rebuilt. It prints the tables below. `--binary` measures another build, such as one for musl.
2. **Many people editing, and over time**: `scripts/load-test.sh` (`docs/load-test.md`), with `TURTLE_LOAD_SECONDS=900` or longer for a soak. Beside it, sample the server's memory, open files and threads every 15 s:

   ```bash
   pid=$(pgrep -f 'release/turtle$'); while kill -0 "$pid"; do echo "$(date +%s) $(awk '/VmRSS/{print $2}' /proc/$pid/status) $(ls /proc/$pid/fd | wc -l) $(awk '/Threads/{print $2}' /proc/$pid/status)"; sleep 15; done
   ```

3. **An import of a real space**: `scripts/measure-import.sh` (`docs/confluence-import.md`).

A number here is the resident memory of Turtle and the processes it started, such as the one typesetting a PDF, together. Where it stays high after a step, `gdb -p <pid>` with `call (void)malloc_stats()` tells memory still in use (`in use bytes`) from memory the allocator keeps (`system bytes`), and `call (int)malloc_trim(0)` shows how much of it could be given back.

The container image and a build from source use glibc's allocator; the Release archives for Linux use musl's, which gives freed memory back more readily and is slower at typesetting PDFs. Turtle limits glibc to two memory pools (`MALLOC_ARENA_MAX=2`, below) unless `MALLOC_ARENA_MAX` is set when it starts.

No check in CI guards these numbers: they need a release build, which CI does not make, and memory under a debug build says little about a release one. `server/src/ops/search.rs` tests that a rebuild in batches still indexes every Page.

## Run of 2026-12-08

- Machine: a cloud container, 4 cores, 16 GB memory, Linux 6.18.
- Software: Rust 1.100, release builds; glibc 2.39, and musl for the last column.
- Before: `main` at 4516c3f. After: with the changes of #231 (below).

| Step | Before: peak | after the step | After: peak | after the step | musl: peak | after the step |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| idle after starting, empty | 28 MB | 28 MB | 28 MB | 28 MB | 25 MB | 25 MB |
| Confluence import, 2,000 Pages, 75 MB ZIP | 108 MB | 108 MB | 96 MB | 96 MB | 64 MB | 37 MB |
| settled, search index caught up | 109 MB | 109 MB | 97 MB | 97 MB | 44 MB | 35 MB |
| 20 searches | 110 MB | 110 MB | 99 MB | 99 MB | 38 MB | 38 MB |
| Export of the Area as a ZIP (75 MB) | 327 MB | 127 MB | 290 MB | 106 MB | 215 MB | 39 MB |
| PDF Export of a Subtree, 1,000 Pages (14 MB) | 1,579 MB | 1,560 MB | 1,485 MB | 738 MB | 1,523 MB | 492 MB |
| PDF Export of the Area, 2,000 Pages (29 MB) | 3,301 MB | 3,262 MB | 2,970 MB | 1,502 MB | 3,028 MB | 944 MB |
| restarted, search index as it was | 29 MB | 29 MB | 29 MB | 29 MB | 26 MB | 26 MB |
| restarted, search index rebuilt, 2,000 Pages | 59 MB | 55 MB | 42 MB | 36 MB | 37 MB | 29 MB |

Rebuilding the search index of 10,000 Pages (`--pages 10000` and no Attachments), each build twice: before 152 and 147 MB at the peak, 139 and 145 MB afterwards; after 61 and 61 MB at the peak, 45 and 42 MB afterwards.

An Attachment of 24 MB, sent in base64 as `attach_file` takes it: 119 MB at the peak, from 30 MB, and 63 MB afterwards.

### Many people editing, and over time

100 editors on 20 Pages, a keystroke every 500 ms each (200 changes a second), with `scripts/load-test.sh`:

| Run | Memory after setting up | at most | once everyone left | p99 latency |
| --- | ---: | ---: | ---: | ---: |
| before, 15 minutes | 150 MB | 575 MB | 575 MB | 23 ms |
| before, 4 minutes | 156 MB | 543 MB | 543 MB | 25 ms |
| before, 4 minutes, `MALLOC_ARENA_MAX=2` | 165 MB | 165 MB | 164 MB | 26 ms |
| after, 4 minutes | 165 MB | 165 MB | 164 MB | 25 ms |

In the 15 minutes, 179,587 changes, every one delivered. Sampled every 15 s from shortly after editing began, memory went from 405 MB to 531 MB in the first minute and then rose by about 2 MB a minute to 575 MB, and did not come down when everyone had left. Open files stayed at 116 and threads at 112 throughout: no connections or file handles pile up.

The growth was not the Pages: with the allocator limited to two pools, the same load stays at 165 MB from start to end.

### The big spenders

1. **The allocator's memory pools.** glibc keeps up to eight pools per core, one for each thread that finds the others busy, and holds on to what was freed in each. Turtle runs a thread per core for connections and up to hundreds for operations, so under editing load it held three times what it used. Fixed (below).
2. **PDF Export.** Typesetting takes about 1.5 MB for each Page, in proportion: 835 MB for 500 Pages, 1.5 GB for 1,000, 3 GB for 2,000. The table of contents is about a quarter of it (633 MB without one for 500 Pages). Afterwards Typst's memoization (comemo) keeps the capacity of its caches, 0.5 to 0.7 MB for each Page of the largest PDF so far: `malloc_stats` shows 339 MB still in use after a PDF of 500 Pages. On a 1 GB machine an Export of more than about 400 Pages got Turtle killed. Since #282 the PDF is typeset in a process of its own (below).
3. **ZIP Export.** The ZIP is built in memory, encoded in base64 into the answer, and serialized once more: about 2.5 times the ZIP at the peak. Since #283 the web app gets it as a download (below); in base64, as an Agent gets it, it is as it was.
4. **Rebuilding the search index** read every Page's text into memory before indexing any of it: 150 MB for 10,000 short Pages, more for long ones. Fixed (below).

Smaller, and left as they are: an Attachment is sent in base64 inside JSON and decoded whole, so taking in the largest one (25 MB by default) takes about 90 MB for a moment; an import's ZIP sent in base64 is held whole the same way, which is why larger ones are uploaded to a file first (ADR-0014). An open Page holds its document and up to 1,024 frames for its connections, and is let go of once nobody edits it.

### Fixed in #231

- **glibc keeps two memory pools**, not eight per core (`server/src/memory.rs`): under editing load Turtle holds 165 MB instead of 543 MB, as fast as before. `MALLOC_ARENA_MAX` set by whoever runs Turtle takes precedence.
- **The search index is rebuilt 100 Pages at a time**, each batch read from the database, indexed and dropped, in one commit as before. A rebuild of 10,000 Pages peaks at 61 MB instead of 150 MB, and the database is free for operations between batches.
- **After typesetting a PDF, Turtle gives freed memory back** to the operating system (`malloc_trim`, glibc only), and **typesets one PDF at a time**, so two Exports at once need as much as the larger, not both. What stays after a 2,000-Page PDF went from 3.26 GB to 1.5 GB.

## Run of 2026-12-09: PDFs typeset in a process of their own

Turtle starts itself as `turtle typeset` for each PDF, hands it what to typeset on standard input and reads the PDF from standard output (#282). Same machine as the run before; `scripts/measure-memory.py` now counts the typesetting process too. Before: #284. After: with #282.

| Step | Before: peak | after the step | After: peak | after the step |
| --- | ---: | ---: | ---: | ---: |
| PDF Export of a Subtree, 1,000 Pages (14 MB) | 1,485 MB | 738 MB | 1,546 MB | 141 MB |
| PDF Export of the Area, 2,000 Pages (29 MB) | 2,970 MB | 1,502 MB | 3,007 MB | 184 MB |
| idle after all of it | 1,502 MB | 1,502 MB | 184 MB | 184 MB |

The other steps are as in the run before. Typesetting needs as much as ever while it runs; afterwards Turtle holds what it held before it.

Under a limit of 1 GB (a cgroup's `memory.limit_in_bytes`, as a container or a small VPS has), an Export of an Area of 1,500 Pages:

- before: the system killed Turtle, every connection with it;
- after: the system killed the typesetting process; the Export was refused with "This PDF would take more memory than this Turtle has. Export a part of the Area instead, such as one Folder.", and Turtle went on answering, holding 124 MB.

## Run of 2026-12-09: a ZIP Export as a download

**A ZIP Export is made as a download** (#283, ADR-0019): with `as_download`, `export` writes the ZIP to a file in `downloads/` as it is made, one Page and one Attachment at a time, and `GET /api/downloads/{id}` sends it a piece at a time. The web app always asks for one and lets the browser save it. Same machine as the runs before, glibc, with the changes of #231:

| Step | Peak | after the step |
| --- | ---: | ---: |
| 20 searches, before either Export | 96 MB | 96 MB |
| Export of the Area as a ZIP (75 MB), as a download | 96 MB | 96 MB |
| the same Export in base64 | 273 MB | 100 MB |

The download takes nothing a sample every 50 ms would see; the browser, which held the base64, the ZIP and the file it saved besides, now holds none of it.

## Run of 2026-12-09: Release 0.8.0

Before tagging 0.8.0, on another machine than the runs before: a Podman VM on an Apple M5 Pro, 4 cores, 6 GB memory, Linux 7.1 for aarch64; Rust 1.100, release build, glibc 2.36. Before: the latest number for each step in the runs above. After: 0.8.0 as prepared for its tag in #295, which holds all their changes.

| Step | Before: peak | after the step | After: peak | after the step |
| --- | ---: | ---: | ---: | ---: |
| idle after starting, empty | 28 MB | 28 MB | 26 MB | 26 MB |
| Confluence import, 2,000 Pages, 75 MB ZIP | 96 MB | 96 MB | 94 MB | 94 MB |
| settled, search index caught up | 97 MB | 97 MB | 95 MB | 95 MB |
| 20 searches | 96 MB | 96 MB | 97 MB | 97 MB |
| Export of the Area as a ZIP (75 MB), as a download | 96 MB | 96 MB | 97 MB | 97 MB |
| the same Export in base64 | 273 MB | 100 MB | 295 MB | 114 MB |
| PDF Export of a Subtree, 1,000 Pages (14 MB) | 1,546 MB | 141 MB | 1,557 MB | 147 MB |
| PDF Export of the Area, 2,000 Pages (29 MB) | 3,007 MB | 184 MB | 3,031 MB | 168 MB |
| idle after all of it | 184 MB | 184 MB | 168 MB | 168 MB |
| restarted, search index as it was | 29 MB | 29 MB | 26 MB | 26 MB |
| restarted, search index rebuilt, 2,000 Pages | 42 MB | 36 MB | 41 MB | 33 MB |

No step needs a fifth more. The largest difference, the base64 ZIP Export at 8 % more at its peak and 14 MB more afterwards, is what the allocator keeps of a 75 MB ZIP held about 2.5 times over, and it changed with the machine, not with the code: nothing on the way to an Export changed after the run that measured it.

## Run of 2026-12-10: Release 0.9.0

Before tagging 0.9.0, on yet another machine: a cloud container with 4 cores of an Intel Xeon at 2.1 GHz, 15 GB memory, Linux 6.18 for x86_64; Rust 1.100, release build, glibc 2.39. Before: 0.8.0, the commit tagged `v0.8.0`, measured again on this machine. After: 0.9.0 as prepared for its tag in the pull request that adds this run, which holds the Settings screens and the password changes of 0.9. Each was measured three times, one after the other, and each number is the median of its three.

| Step | Before: peak | after the step | After: peak | after the step |
| --- | ---: | ---: | ---: | ---: |
| idle after starting, empty | 28 MB | 28 MB | 28 MB | 28 MB |
| Confluence import, 2,000 Pages, 75 MB ZIP | 94 MB | 94 MB | 97 MB | 97 MB |
| settled, search index caught up | 95 MB | 95 MB | 98 MB | 98 MB |
| 20 searches | 97 MB | 97 MB | 100 MB | 100 MB |
| Export of the Area as a ZIP (75 MB), as a download | 97 MB | 97 MB | 100 MB | 100 MB |
| the same Export in base64 | 287 MB | 104 MB | 296 MB | 103 MB |
| PDF Export of a Subtree, 1,000 Pages (14 MB) | 1,529 MB | 116 MB | 1,544 MB | 120 MB |
| PDF Export of the Area, 2,000 Pages (29 MB) | 2,985 MB | 171 MB | 2,991 MB | 155 MB |
| idle after all of it | 171 MB | 171 MB | 155 MB | 155 MB |
| restarted, search index as it was | 29 MB | 29 MB | 28 MB | 28 MB |
| restarted, search index rebuilt, 2,000 Pages | 41 MB | 36 MB | 42 MB | 36 MB |

No step needs a fifth more, nor more than about 3 % at any step but the memory kept after the PDF Exports. That one varies from run to run with either version: 140 to 173 MB idle after all of it for 0.8.0 and 152 to 187 MB for 0.9.0, what the allocator and Typst's caches keep of the 3 GB peak. Nothing 0.9 changed runs on these steps except the list of common passwords, which is read only when a password is set. Next to the 0.8.0 run above, everything right after starting is 2 to 3 MB higher; measured on the same machine, 0.8.0 is as high, so that came with the machine, an x86_64 build and a newer glibc where the run before was on aarch64.

## Run of 2026-12-10: Release 0.10.0

Before tagging 0.10.0, on the same kind of machine as the run for 0.9.0 above: a cloud container with 4 cores of an Intel Xeon at 2.1 GHz, Linux 6.18 for x86_64; Rust 1.100, release build, glibc 2.39. 0.10.0 as prepared for its tag in the pull request that adds this run, measured three times, one after the other; each number is the median of its three. Beside it, the 0.9.0 numbers of the run above, not measured again.

| Step | 0.9.0: peak | after the step | 0.10.0: peak | after the step |
| --- | ---: | ---: | ---: | ---: |
| idle after starting, empty | 28 MB | 28 MB | 30 MB | 30 MB |
| Confluence import, 2,000 Pages, 75 MB ZIP | 97 MB | 97 MB | 100 MB | 100 MB |
| settled, search index caught up | 98 MB | 98 MB | 100 MB | 100 MB |
| 20 searches | 100 MB | 100 MB | 102 MB | 102 MB |
| Export of the Area as a ZIP (75 MB), as a download | 100 MB | 100 MB | 102 MB | 102 MB |
| the same Export in base64 | 296 MB | 103 MB | 295 MB | 104 MB |
| PDF Export of a Subtree, 1,000 Pages (14 MB) | 1,544 MB | 120 MB | 1,571 MB | 120 MB |
| PDF Export of the Area, 2,000 Pages (29 MB) | 2,991 MB | 155 MB | 3,062 MB | 183 MB |
| idle after all of it | 155 MB | 155 MB | 183 MB | 183 MB |
| restarted, search index as it was | 28 MB | 28 MB | 31 MB | 31 MB |
| restarted, search index rebuilt, 2,000 Pages | 42 MB | 36 MB | 45 MB | 38 MB |

No step needs a fifth more. Right after starting, 0.10.0 holds 2 to 3 MB more, which carries through the steps after it. I did not pin down where it goes; new at start is a loop that looks every 10 minutes for a Backup Target that is due. Rebuilding the search index peaks 3 MB higher, as the index now keeps the Statuses of every Page for `status:`. The memory kept after the PDF Exports, 178 to 187 MB over the three runs, is within what 0.9.0 kept in its runs, 152 to 187 MB. Nothing else 0.10 changed runs on these steps: Replace across Pages, Duplicate and a backup run are not measured here.
