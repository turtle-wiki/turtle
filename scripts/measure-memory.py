#!/usr/bin/env python3
"""Measures how much memory a release build of Turtle holds, the way it runs:
started on a fresh data directory, through the HTTP API, one thing after the
other, and prints a table of each step's resident memory (RSS) when it ended
and at its peak. docs/memory.md says what the numbers mean and keeps those of
the last run.

    scripts/measure-memory.py [--pages 2000] [--attachments 300] [--attachment-kb 250] [--binary path]

Steps: idle after starting; a Confluence import of a space from
scripts/make-confluence-space.py; a few searches; an Export of the Area as a
ZIP, as a download as the browser gets it and in base64 as an Agent gets it; a PDF Export of a part of it and of all of it; restarting with the search
index as it was, and restarting with it rebuilt. Many people editing at once
is measured by scripts/load-test.sh instead.

It needs a release build with the web app (scripts/preview.sh's steps with
--release, or scripts/load-test.sh's) at server/target/release/turtle, and
Linux, where /proc tells a process's memory. It is not part of
scripts/check.sh.
"""
import argparse
import base64
import http.cookiejar
import json
import os
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import threading
import time
import urllib.request

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
RELEASE_BUILD = os.path.join(ROOT, "server", "target", "release", "turtle")
# The Turtle measured, as --binary says.
BINARY = RELEASE_BUILD


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--pages", type=int, default=2000, help="pages and folders of the space (default 2000)")
    parser.add_argument("--attachments", type=int, default=300, help="attachments of the space (default 300)")
    parser.add_argument("--attachment-kb", type=int, default=250, help="size of each attachment in KB (default 250)")
    parser.add_argument("--binary", default=RELEASE_BUILD, help="the Turtle to measure (default: the release build)")
    parser.add_argument("--keep", action="store_true", help="keep the data directory and say where it is")
    args = parser.parse_args()
    global BINARY
    BINARY = args.binary
    if not os.path.exists("/proc/self/status"):
        sys.exit("This needs Linux: it reads a process's memory from /proc.")
    if not os.path.exists(BINARY):
        sys.exit(f"There is no release build at {BINARY}. Build one first, see the top of this script.")

    work = tempfile.mkdtemp(prefix="turtle-memory.")
    space = os.path.join(work, "space.zip")
    subprocess.run([sys.executable, "-I", os.path.join(ROOT, "scripts", "make-confluence-space.py"), "xml", space,
                    "--pages", str(args.pages), "--versions", "2", "--attachments", str(args.attachments),
                    "--attachment-kb", str(args.attachment_kb)], check=True, stdout=subprocess.DEVNULL)
    data = os.path.join(work, "data")
    os.mkdir(data)
    turtle = Turtle(data)
    rows = []
    try:
        turtle.start()
        rows.append(turtle.measure("idle after starting, empty", lambda: time.sleep(3)))
        api = turtle.api
        api.call("create_first_account", {"email": "ada@example.test", "name": "Ada", "password": "a long password to measure with"})
        area = api.call("create_area", {"name": "Big Space"})["id"]

        def importing():
            with open(space, "rb") as zip:
                uploaded = api.post("/api/uploads", zip.read(), "application/zip")
            started = api.call("start_import_confluence", {"area_id": area, "upload_id": uploaded["upload_id"]})
            while True:
                progress = api.call("get_import_progress", {"import_id": started["import_id"]})
                if progress.get("error"):
                    raise RuntimeError(progress["error"])
                if progress.get("imported"):
                    return
                time.sleep(0.5)

        size = os.path.getsize(space) // (1024 * 1024)
        rows.append(turtle.measure(f"Confluence import, {args.pages} Pages, {size} MB ZIP", importing))
        rows.append(turtle.measure("settled after the import (search index caught up)", lambda: time.sleep(8)))
        rows.append(turtle.measure("20 searches", lambda: [api.call("search", {"query": word}) for word in
                                                           ["deploy", "server runbook", "relase", "check*", "plan"] * 4]))

        def exporting():
            export = api.call("export", {"area_id": area})
            return f"{len(base64.b64decode(export['content'])) // (1024 * 1024)} MB ZIP"

        def exporting_as_download():
            export = api.call("export", {"area_id": area, "as_download": True})
            return f"{api.fetched_bytes(export['download_url']) // (1024 * 1024)} MB ZIP"

        rows.append(turtle.measure("Export of the Area as a ZIP, as a download", exporting_as_download))
        rows.append(turtle.measure("Export of the Area as a ZIP, in base64", exporting))
        tree = api.call("get_tree", {"area_id": area})
        first = tree["entries"][0]
        sub = first["children"][0] if first.get("children") else first

        def pdf(entry):
            def exporting():
                exported = api.call("export_pdf", {"area_id": area, **({"entry_id": entry} if entry else {})})
                return f"{len(base64.b64decode(exported['content'])) // (1024 * 1024)} MB PDF"
            return exporting

        rows.append(turtle.measure(f"PDF Export of a Subtree ({count(sub)} Pages and Folders)", pdf(sub["id"])))
        rows.append(turtle.measure(f"PDF Export of the Area ({count(first)} Pages and Folders)", pdf(None)))
        rows.append(turtle.measure("idle after all of it", lambda: time.sleep(5)))
        turtle.stop()

        turtle.start()
        rows.append(turtle.measure("restarted, search index as it was", lambda: time.sleep(5)))
        turtle.stop()
        # Gone, so it is rebuilt from the database, as after an upgrade that
        # changes its schema or a Turtle that was not stopped cleanly.
        shutil.rmtree(os.path.join(data, "search"))
        turtle.start()
        rows.append(turtle.measure("restarted, search index rebuilt", lambda: time.sleep(15)))
    finally:
        turtle.stop()
        if args.keep:
            print(f"The data directory is {data}.")
        else:
            shutil.rmtree(work, ignore_errors=True)

    print()
    print("| Step | Peak RSS | RSS after | Took | |")
    print("| --- | ---: | ---: | ---: | --- |")
    for step, peak, after, took, note in rows:
        print(f"| {step} | {peak} MB | {after} MB | {took:.1f} s | {note or ''} |")


def count(entry):
    return 1 + sum(count(child) for child in entry.get("children", []))


def resident_kb(pid):
    """A process's resident memory in KB; 0 once it has ended."""
    try:
        with open(f"/proc/{pid}/status") as status:
            for line in status:
                if line.startswith("VmRSS:"):
                    return int(line.split()[1])
    except OSError:
        pass
    return 0


def with_descendants(pid):
    """The process and every process it started, and they started."""
    found = [pid]
    for parent in found:
        try:
            tasks = os.listdir(f"/proc/{parent}/task")
        except OSError:
            continue
        for task in tasks:
            try:
                with open(f"/proc/{parent}/task/{task}/children") as children:
                    found.extend(int(child) for child in children.read().split())
            except OSError:
                pass
    return found


class Turtle:
    """A Turtle of its own on a free port, and the memory it holds."""

    def __init__(self, data):
        self.data = data
        self.process = None

    def start(self):
        with socket.socket() as s:
            s.bind(("127.0.0.1", 0))
            port = s.getsockname()[1]
        env = dict(os.environ, TURTLE_DATA=self.data, TURTLE_PORT=str(port))
        self.process = subprocess.Popen([BINARY], env=env, stdout=subprocess.DEVNULL)
        self.api = Api(f"http://127.0.0.1:{port}")
        for _ in range(600):
            try:
                urllib.request.urlopen(self.api.base + "/healthz", timeout=1).read()
                break
            except OSError:
                if self.process.poll() is not None:
                    sys.exit("Turtle stopped while starting.")
                time.sleep(0.1)

    def stop(self):
        if self.process and self.process.poll() is None:
            self.process.send_signal(signal.SIGTERM)
            self.process.wait(timeout=120)
        self.process = None

    def rss(self):
        """Resident memory in MB of Turtle and the processes it started,
        such as the one typesetting a PDF."""
        return sum(resident_kb(pid) for pid in with_descendants(self.process.pid)) // 1024

    def measure(self, step, work):
        """Runs `work`, sampling memory meanwhile: the step, its peak, the
        memory after, the seconds it took and what `work` reported."""
        peak = [self.rss()]
        done = threading.Event()

        def sample():
            while not done.is_set():
                peak[0] = max(peak[0], self.rss())
                time.sleep(0.05)

        sampler = threading.Thread(target=sample)
        sampler.start()
        started = time.monotonic()
        try:
            note = work()
        finally:
            done.set()
            sampler.join()
        took = time.monotonic() - started
        after = self.rss()
        row = (step, max(peak[0], after), after, took, note if isinstance(note, str) else None)
        print(f"{step}: peak {row[1]} MB, after {after} MB, {took:.1f} s", file=sys.stderr)
        return row


class Api:
    """Calls operations as one signed-in person, keeping the session cookie
    across restarts."""

    cookies = http.cookiejar.CookieJar()

    def __init__(self, base):
        self.base = base
        self.opener = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(Api.cookies))

    def post(self, path, body, content_type):
        request = urllib.request.Request(self.base + path, data=body, headers={"content-type": content_type})
        try:
            with self.opener.open(request, timeout=3600) as response:
                answer = json.load(response)
        except urllib.error.HTTPError as error:
            answer = json.load(error)
        if isinstance(answer, dict) and "error" in answer:
            raise RuntimeError(f"{path}: {answer['error'].get('message')}")
        return answer

    def fetched_bytes(self, path):
        """Fetches what `path` gives a piece at a time, as a browser saving it
        would, and says how many bytes it was."""
        with self.opener.open(self.base + path, timeout=3600) as response:
            size = 0
            while piece := response.read(1 << 20):
                size += len(piece)
            return size

    def call(self, operation, input):
        return self.post(f"/api/{operation}", json.dumps(input).encode(), "application/json")


if __name__ == "__main__":
    main()
