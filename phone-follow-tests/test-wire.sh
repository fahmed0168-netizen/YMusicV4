#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
base=$PWD
work=$(mktemp -d)
server_pid=
cleanup() {
    if [ -n "$server_pid" ]; then kill "$server_pid" 2>/dev/null || true; fi
    rm -rf "$work"
}
trap cleanup EXIT
umask 077
javac_cmd="${JAVA_HOME:+$JAVA_HOME/bin/}javac"
java_cmd="${JAVA_HOME:+$JAVA_HOME/bin/}java"
"$javac_cmd" --release 8 -Xlint:-options -d "$work" \
    androidApp/src/main/java/io/ymusic/android/PhoneFollowWire.java phone-follow-tests/WireClient.java
cd desktopRust
cargo build -p ym-phone-follow --example wire_interop
ip=$(python3 -c 'import socket; s=socket.socket(socket.AF_INET,socket.SOCK_DGRAM); s.connect(("192.0.2.1",9)); print(s.getsockname()[0]); s.close()')
"$base/desktopRust/target/debug/examples/wire_interop" "$ip" "$work/code" > "$work/server.log" 2>&1 &
server_pid=$!
for _ in $(seq 1 60); do [ ! -s "$work/code" ] || break; sleep 0.05; done
client=0
"$java_cmd" -cp "$work" io.ymusic.android.WireClient "$work/code" || client=$?
server=0
wait "$server_pid" || server=$?
server_pid=
cat "$work/server.log"
test "$client:$server" = 0:0
