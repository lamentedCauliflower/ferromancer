#!/bin/sh
# The tests' root helper (`Config::root_helper`, which is `sudo -n ferro-run` in production). The real one hands a Run's command to
# systemd-run as the Run's pool user; this one runs it as the current user, in a directory of its own under $1 (the test's temp dir)
# with `HOME` there and stdin passed through, so the seed script (`supervisor::SEED`) reads the Agent's token from it.
# `/run/current-system/sw/bin/sh` is ferro-run's absolute shell (systemd-run's PATH holds only systemd): here it is `sh`.
# `set -m`: the command gets a process group of its own, so `stop` kills it and everything it started.
dir=$1; shift
case "$1" in
start)
  shift
  id=$1
  shift 3 # id, the pool user, the Agent
  [ "$1" = chat ] && shift 2
  [ "$1" = -- ] && shift
  if [ "$1" = /run/current-system/sw/bin/sh ]; then
    shift
    set -- sh "$@"
  fi
  home=$dir/run-$id
  rm -rf "$home"
  mkdir -p "$home"
  set -m
  (cd "$home" && HOME=$home exec "$@") &
  echo $! > "$dir/pid-$id"
  wait $!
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
check-key) exit 0 ;;
esac
