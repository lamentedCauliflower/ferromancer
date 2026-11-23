#!/usr/bin/env bash
# The tests' root helper (`Config::root_helper`, which is `sudo -n ferro-run` in production). The real one hands a Run's command to
# systemd-run as the Run's pool user; this one runs it as the current user, in a directory of its own under $1 (the test's temp dir)
# with `HOME` and `TMPDIR` there and stdin passed through, so the seed script (`supervisor::SEED`) reads the Agent's token from it,
# and a Run's temp files are its own rather than the host's shared /tmp (a Run's /tmp is private in the VM).
# `/run/current-system/sw/bin/sh` is ferro-run's absolute shell (systemd-run's PATH holds only systemd): here it is `sh`.
# `bash`, and `set -m`: the command gets a process group of its own, so `stop` kills it and everything it started (`sh` does no job
# control without a tty, so it would make no group and `stop` would signal nothing).
dir=$1; shift
case "$1" in
start)
  shift
  id=$1
  shift 3 # id, the pool user, the Agent
  [ "$1" = chat ] && shift 2
  [ "$1" = -- ] && shift
  home=$dir/run-$id
  if [ "$1" = /run/current-system/sw/bin/sh ]; then
    shift
    set -- sh "$@"
  fi
  # `ferro-run` binds the Conversation's directory at /conversation in a Chat Run (`supervisor::SESSION`); here it is under the Run's own home.
  args=()
  for a in "$@"; do args+=("${a//\/conversation\//$home/conversation/}"); done
  set -- "${args[@]}"
  rm -rf "$home"
  mkdir -p "$home/tmp" "$home/conversation"
  set -m
  (cd "$home" && HOME=$home TMPDIR=$home/tmp exec "$@") &
  echo $! > "$dir/pid-$id"
  wait $!
  status=$?
  # Gone with its Run: a later `stop` must not signal whatever has that process group now (under devenv, one of the developer's own).
  rm -f "$dir/pid-$id"
  exit $status
  ;;
stop)
  pid=$(cat "$dir/pid-$2" 2>/dev/null) && kill -TERM -"$pid" 2>/dev/null
  exit 0
  ;;
stop-all)
  for f in "$dir"/pid-*; do
    [ -e "$f" ] || continue
    pid=$(cat "$f")
    kill -TERM -"$pid" 2>/dev/null
  done
  exit 0
  ;;
# ponytail: always succeeds; the real helper looks for the provider's key share in /run/secrets, which a test has none of.
check-key) exit 0 ;;
*)
  echo "fake-ferro-run.sh: unknown subcommand: $1" >&2
  exit 2
  ;;
esac
