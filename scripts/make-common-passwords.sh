#!/usr/bin/env bash
# Makes server/src/ops/common_passwords.txt, the common and breached
# passwords Turtle refuses (ASVS 4.0.3 2.1.7), from SecLists:
#
#   scripts/make-common-passwords.sh
#
# The source is Passwords/Common-Credentials/Pwdb_top-1000000.txt of
# SecLists (https://github.com/danielmiessler/SecLists, MIT licence,
# copyright Daniel Miessler, notice in server/src/ops/common_passwords.LICENSE),
# the million most frequent passwords of public breaches, at the commit
# below, so running it again makes the same file.
# Only passwords of 12 characters or more are kept, since shorter ones are
# refused already, and not those holding U+FFFD, the replacement character,
# which stands for bytes of the source that are not UTF-8 and so for no
# password anyone can type; they are lower-cased, as the list is compared
# without regard to case, and sorted without duplicates.
set -euo pipefail

commit=71e15663e90f800cfe7b48dd321387537316fb6a
url="https://raw.githubusercontent.com/danielmiessler/SecLists/$commit/Passwords/Common-Credentials/Pwdb_top-1000000.txt"
out=server/src/ops/common_passwords.txt

cd "$(dirname "$0")/.."
curl --fail --silent --show-error --location "$url" |
  python3 -I -c '
import sys
for line in sys.stdin.buffer.read().decode("utf-8").split("\n"):
    line = line.rstrip("\r")
    if len(line) >= 12 and "\ufffd" not in line:
        print(line.lower())
' |
  LC_ALL=C sort -u >"$out"
echo "Wrote $(wc -l <"$out") passwords to $out."
