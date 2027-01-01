#!/bin/sh
# Stands in for curl in the tests. Run through a link in a directory of the
# test, it keeps what it was given there and prints the next answer:
# `<n>.answer`, or the last one there is. `<n>.exit` makes it fail instead.
# It waits while there is a `<n>.hold`.
dir="$(/usr/bin/dirname "$0")"
n=1
while [ -e "$dir/$n.stdin" ]; do n=$((n + 1)); done
/bin/cat > "$dir/$n.stdin"
printf '%s\n' "$@" > "$dir/$n.args"
/usr/bin/env > "$dir/$n.env"
while [ -e "$dir/$n.hold" ]; do /bin/sleep 0.01; done
if [ -e "$dir/$n.exit" ]; then exit "$(/bin/cat "$dir/$n.exit")"; fi
while [ ! -e "$dir/$n.answer" ]; do
  n=$((n - 1))
  if [ "$n" -eq 0 ]; then exit 99; fi
done
/bin/cat "$dir/$n.answer"
