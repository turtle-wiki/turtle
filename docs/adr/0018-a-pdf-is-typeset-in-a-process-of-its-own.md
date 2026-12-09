# A PDF is typeset in a process of its own

Typesetting a PDF takes about 1.5 MB of memory for each Page in it, 3 GB for 2,000 Pages, and Typst keeps the capacity of its caches afterwards (`docs/memory.md`). Inside the server, as ADR-0012 had it, a large Export could get Turtle killed for memory on a small machine, ending every editing session with it, and what Typst kept stayed with Turtle until it stopped.

So Turtle typesets each PDF in a process of its own: it starts its own program as `turtle typeset`, hands it the layout's data, the images and the uploaded fonts on standard input, and reads the PDF from standard output. Typst is still a library inside the one binary, which still needs nothing else on disk (ADR-0002). Everything before typesetting, deciding what goes into the PDF and who may read it, stays in the server's operation (ADR-0005); the process only typesets. One PDF is typeset at a time.

## Considered Options

- **Typesetting in the server, giving memory back afterwards** (`malloc_trim`), as #231 did: halves what stays, but Typst keeps the rest and a large Export can still take the server down.
- **A limit on the Pages one PDF may hold**: refuses large Exports a machine with enough memory could make, and still takes everything up to the limit into the server.
- **A separate typesetting service**: a second program to install and run, against ADR-0002.

## Consequences

If the system kills the process for memory, or Rust is refused memory in it, the Export is refused with a sentence that says to export a part of the Area, and Turtle carries on. Starting the process takes a few milliseconds per PDF. Tests in `server/src/ops` typeset in the test process, since there is no `turtle` binary to start there; `server/tests/pdf_export.rs` tests the real one. Checking a PDF Style's logo still typesets inside the server: it is one image on one page.
