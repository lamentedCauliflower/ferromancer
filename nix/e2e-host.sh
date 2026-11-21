# `nix run .#e2e-host` (ticket 64): boots the real Ferro with the dev VM app (`nix run .#dev-vm`) and checks it from the
# host's side of the forwarded port, then restarts it on the same state dir and checks the repo is still there. The dev VM
# is the real host module: qemu user-mode networking with a 127.0.0.1 forward, and virtiofsd serving the secrets dir. The
# Operator's password is a throwaway file in a 0700 temp dir, and a login proves the guest read it from the share.
# $devVm (the app's program) and $shutdown (the runner's `microvm-shutdown`) are set by the flake; 8080 is the dev host's
# port (nix/dev-vm-host.nix).
base=http://127.0.0.1:8080
op=op
pw=e2e-operator-password

dir=$(mktemp -d)
work=$dir/work
secrets=$dir/secrets
state=$dir/state
log=$dir/vm.log
umask 077
mkdir "$secrets"
printf '%s\n' "$pw" >"$secrets/op" # no provider key: the dev Ferro boots without one

fail() {
  echo "e2e-host: $*" >&2
  exit 1
}

# The Operator's own credentials, as the API takes them.
api() {
  curl -sf -u "$op:$pw" "$@"
}

# The app shell, its virtiofsd and qemu all run with cwd $state (nix/dev-vm.nix), so a unique temp dir names exactly them.
stop() {
  # What the systemd unit's ExecStop does (the runner's own script, ACPI power-down through QMP), so the guest's filesystems
  # are unmounted rather than cut off mid-write.
  if [ -S "$state/ferro.sock" ]; then
    (cd "$state" && timeout 120 "$shutdown") || true
  fi
  for _ in $(seq 120); do
    alive=no
    for c in /proc/[0-9]*/cwd; do
      pid=${c#/proc/}
      pid=${pid%/cwd}
      if [ "$(readlink "$c" 2>/dev/null)" = "$state" ]; then
        alive=yes
        kill "$pid" 2>/dev/null || true
      fi
    done
    [ "$alive" = yes ] || return 0
    sleep 0.5
  done
  echo "e2e-host: processes still running in $state" >&2
  return 0
}

cleanup() {
  stop
  rm -rf "$dir"
}
trap cleanup EXIT
trap 'exit 130' INT TERM

start() {
  : >"$log"
  "$devVm" --dir "$state" --secrets "$secrets" >>"$log" 2>&1 &
  vm=$!
  # Gitea answers nothing anonymously (ticket 72), so the app is up for us once the Operator's password from the share signs in.
  for _ in $(seq 600); do
    if api "$base/gitea/api/v1/version" >/dev/null; then return 0; fi
    if ! kill -0 "$vm" 2>/dev/null; then
      tail -40 "$log" >&2
      fail "the VM exited"
    fi
    sleep 1
  done
  tail -40 "$log" >&2
  fail "the VM did not answer on $base"
}

start
# `/` is the backend (it sends a browser to its own sign-in), not nginx's default or Gitea.
[ "$(curl -s -o /dev/null -w '%{http_code}' "$base/")" = 303 ] || fail "/ did not redirect to the backend's sign-in"
[ "$(curl -s -D- -o /dev/null "$base/" | tr -d '\r' | sed -n 's/^location: //p')" = /auth/login ] || fail "/ is not the backend"
# Gitea, through the /gitea/ sub-path and the same forward.
api "$base/gitea/api/v1/version" | grep -q '"version"' || fail "/gitea/ did not answer with Gitea's version"
# The Operator's password file from the share: bootstrap read /run/host-secrets/op on the guest and made it the admin's.
[ "$(api "$base/gitea/api/v1/user" | jq -r .login)" = "$op" ] || fail "the Operator cannot sign in with the password from the share"

# Create, clone through the forwarded port, commit, push, and read the commit back over the API.
api -H 'Content-Type: application/json' -d '{"name":"e2e","private":true}' "$base/gitea/api/v1/user/repos" >/dev/null || fail "could not create the repo"
url=http://$op:$pw@127.0.0.1:8080/gitea/$op/e2e.git
git clone -q "$url" "$work" || fail "could not clone through the forwarded port"
echo from-the-host >"$work/e2e.txt"
git -C "$work" add e2e.txt
git -C "$work" -c user.name=$op -c user.email=op@example.com commit -qm 'e2e from the host'
git -C "$work" push -q origin HEAD:main || fail "could not push through the forwarded port"
sha=$(git -C "$work" rev-parse HEAD)
[ "$(api "$base/gitea/api/v1/repos/$op/e2e/git/commits/$sha" | jq -r .sha)" = "$sha" ] || fail "the API does not show the pushed commit"

# Stop the VM and boot it again on the same state dir: the repo and its commit are still there.
stop
start
[ "$(git ls-remote --heads "$url" main | cut -f1)" = "$sha" ] || fail "the commit is gone after the restart"
[ "$(git clone -q "$url" "$dir/again" && cat "$dir/again/e2e.txt")" = from-the-host ] || fail "the clone is wrong after the restart"

echo "e2e-host: ok (backend, Gitea, clone/push as $op, the password from the share, state after a restart)"
