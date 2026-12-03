# `nix run .#e2e-host` (ticket 64): boots the real Ferro with the dev VM app (`nix run .#dev-vm`) and checks it from the
# host's side of the forwarded port. It kills the VM outright and boots it again on the same disks before those checks (ticket
# 109), then stops it cleanly, boots it again, and checks the repo and its commit are still there. The dev VM is the real host
# module: qemu user-mode networking with a 127.0.0.1 forward, and virtiofsd serving the secrets dir. The
# Operator's password is a throwaway file in a 0700 temp dir, and a login proves the guest read it from the share.
# $devVm (the app's program) and $shutdown (the runner's `microvm-shutdown`) are set by the flake; 8080 is the dev host's
# port (nix/dev-vm-host.nix).
# It runs as root (ticket 138), to load the host module's rule that keeps qemu off the host's own addresses: the rule matches
# qemu's uid, so qemu and virtiofsd run as a throwaway uid of their own and the rule names that uid, not the invoking user's
# (whose browser and editor would lose localhost). $hostRules and $qemuUser (the uid the rule names) are set by the flake.
[ "$(id -u)" = 0 ] || exec sudo "$0" "$@"
base=http://127.0.0.1:8080
op=op
pw=e2e-operator-password
listen=18138 # a listener of the host's own, which the guest must not reach

dir=$(mktemp -d)
work=$dir/work
secrets=$dir/secrets
state=$dir/state
log=$dir/vm.log
console=$dir/console
umask 077
mkdir "$secrets"
printf '%s\n' "$pw" >"$secrets/op" # no provider key: the dev Ferro boots without one

# A uid (and gid) nothing on this machine has, for qemu and virtiofsd; /dev/kvm through the kvm group.
uid=
for u in $(seq 61100 61199); do
  if ! getent passwd "$u" >/dev/null && ! getent group "$u" >/dev/null && ! pgrep -u "$u" >/dev/null; then uid=$u; break; fi
done
[ -n "$uid" ] || { echo "e2e-host: no free uid in 61100-61199" >&2; exit 1; }
kvm=$(getent group kvm | cut -d: -f3)
groups=(--clear-groups)
[ -z "$kvm" ] || groups=(--groups="$kvm")
chown -R "$uid:$uid" "$dir"
# The serial console (qemu's stdio) reads this FIFO; fd 3 keeps it open across the VM's restarts.
mkfifo "$console"
exec 3<>"$console"

fail() {
  echo "e2e-host: $*" >&2
  exit 1
}

# The Operator's own credentials, as the API takes them.
api() {
  curl -sf -u "$op:$pw" "$@"
}

# Everything the app runs (qemu, virtiofsd) has cwd $state (nix/dev-vm.nix), so that directory names exactly them.
pids() {
  for c in /proc/[0-9]*/cwd; do
    pid=${c#/proc/}
    pid=${pid%/cwd}
    if [ "$(readlink "$c" 2>/dev/null)" = "$state" ]; then echo "$pid"; fi
  done
}

# Kills whatever is left in $state with signal $1 and waits until nothing is (SIGTERM by default: stop's leftover cleanup).
waitgone() {
  local sig=${1:--TERM} left
  for _ in $(seq 120); do
    mapfile -t left < <(pids)
    [ "${#left[@]}" -eq 0 ] && return 0
    kill "$sig" "${left[@]}" 2>/dev/null || true
    sleep 0.5
  done
  echo "e2e-host: processes still running in $state" >&2
  return 0
}

# What the systemd unit's ExecStop does (the runner's own script, ACPI power-down through QMP), so the guest's filesystems
# are unmounted rather than cut off mid-write.
stop() {
  if [ -S "$state/ferro.sock" ]; then
    (cd "$state" && timeout 120 "$shutdown") || true
  fi
  waitgone
}

# A hard stop, as a host crash or a power loss is: SIGKILL to qemu and virtiofsd and no unmount, so whatever the guest has
# not committed to its disks is gone (ticket 109).
hardkill() {
  waitgone -9
}

cleanup() {
  stop
  nft delete table inet ferromancer-host 2>/dev/null || true
  [ -n "${www:-}" ] && kill "$www" 2>/dev/null
  rm -rf "$dir"
}
trap cleanup EXIT
trap 'exit 130' INT TERM

# The host module's rule as it ships, naming the throwaway uid instead of qemu's user.
rules=$(sed "s/skuid \"$qemuUser\"/skuid $uid/" "$hostRules")
if [ "$(grep -c "skuid $uid " <<<"$rules")" -lt 3 ] || grep -q 'skuid "' <<<"$rules"; then fail "the host rule does not name qemu's user as expected: $hostRules"; fi
nft -f - <<<"$rules" || fail "could not load the host rule"

start() {
  : >"$log"
  setpriv --reuid="$uid" --regid="$uid" "${groups[@]}" -- "$devVm" --dir "$state" --secrets "$secrets" <"$console" >>"$log" 2>&1 &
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
# Kill it hard at once, before anything else: Gitea made its OAuth2 JWT signing key on this first start, and a crash in the
# window before ext4 has committed that write used to leave a zero-length private.pem, on which Gitea then refused to start
# ("no valid PEM data"), restart-looping (ticket 109). Readiness means Gitea is serving, so this lands right in that window:
# with the key made and fsynced before Gitea starts, nothing is lost and the Ferro below comes up on the same disks.
hardkill
start
# `/` is the backend (it sends a browser to its own sign-in), not nginx's default or Gitea.
[ "$(curl -s -o /dev/null -w '%{http_code}' "$base/")" = 303 ] || fail "/ did not redirect to the backend's sign-in"
[ "$(curl -s -D- -o /dev/null "$base/" | tr -d '\r' | sed -n 's/^location: //p')" = '/auth/login?next=%2F' ] || fail "/ is not the backend"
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

# Stop the VM cleanly and boot it again on the same state dir: the repo and its commit are still there.
stop
start
[ "$(git ls-remote --heads "$url" main | cut -f1)" = "$sha" ] || fail "the commit is gone after the restart"
[ "$(git clone -q "$url" "$dir/again" && cat "$dir/again/e2e.txt")" = from-the-host ] || fail "the clone is wrong after the restart"

# Ticket 138, on the real slirp: the guest's connections to the host's own addresses are dropped by the host rule (the forward
# above still worked under it), and its DNS and internet are not. Commands go to the guest's root shell on the serial console;
# each prints its exit status behind a marker, read back from the log into $rc. Not in a subshell: a console that never answers
# must end the test, not read as a connection that failed.
n=0
rc=
# A line typed while the serial getty is still logging root in after a boot is flushed unread, and Gitea can answer first on
# warm disks: so a command that gets no answer is sent again (each is idempotent), under a new marker.
guest() {
  local try
  rc=
  for try in 1 2 3; do
    n=$((n + 1))
    printf '%s; echo "e2e-rc-%s=$?"\n' "$1" "$n" >&3
    for _ in $(seq 30); do
      rc=$(tr -d '\r' <"$log" | sed -n "s/.*e2e-rc-$n=\([0-9][0-9]*\).*/\1/p" | tail -1)
      if [ -n "$rc" ]; then return 0; fi
      sleep 1
    done
    echo "e2e-host: no answer from the guest's console (try $try), sending again" >&2
  done
  fail "the guest's console did not answer: $1"
}
# What the guest runs: `tcp URL` as root, which the guest's own ferro-runs table leaves alone, so only the host rule is tested;
# `dns`, a pool user asking qemu's resolver (10.0.2.3) itself, over UDP, as a Run's pasta does, so it passes ticket 136's exception
# and, on a host whose resolv.conf names a local stub, the host rule's port 53; `web`, a pool user fetching from the internet.
probe=$(base64 -w0 <<'EOF'
case $1 in
  tcp) curl -s -m 3 -o /dev/null "$2" ;;
  dns) runuser -u pool1 -- timeout 5 bash -c 'exec 3<>/dev/udp/10.0.2.3/53
    printf "\x12\x34\x01\x00\x00\x01\x00\x00\x00\x00\x00\x00\x05nixos\x03org\x00\x00\x01\x00\x01" >&3
    [[ $(head -c 4 <&3 | od -An -tx1 | tr -d " \n") =~ ^123481[0-9a-f]0$ ]]' ;;
  web) runuser -u pool1 -- curl -sf -m 15 -o /dev/null https://cache.nixos.org/nix-cache-info ;;
  *) exit 64 ;;
esac
EOF
)
guest "echo $probe | base64 -d >/tmp/e2e-probe"
[ "$rc" = 0 ] || fail "could not write the probe in the guest"
hostip=$(ip -o -4 addr show scope global | awk 'NR == 1 { split($4, a, "/"); print a[1] }')
[ -n "$hostip" ] || fail "this host has no global IPv4 address to probe"
mkdir "$dir/www"
python3 -m http.server "$listen" --bind :: --directory "$dir/www" >/dev/null 2>&1 &
www=$!
for _ in $(seq 50); do curl -s -o /dev/null "http://$hostip:$listen/" && break; sleep 0.1; done
curl -sf -o /dev/null "http://$hostip:$listen/" || fail "the host's own listener did not answer on $hostip:$listen"
reach() {
  guest "bash /tmp/e2e-probe $*"
  [ "$rc" = 0 ]
}
reach tcp "http://$hostip:$listen/" && fail "the guest reached the host's own address $hostip under the host rule"
reach tcp "http://10.0.2.2:$listen/" && fail "the guest reached the host's loopback through the gateway under the host rule"
reach dns || fail "a pool user's DNS query to qemu's resolver went unanswered under the host rule"
reach web || fail "a pool user could not reach the internet under the host rule"
# Red without the rule: the same connections then answer, so it is the rule that stopped them.
nft delete table inet ferromancer-host
reach tcp "http://$hostip:$listen/" || fail "the guest did not reach the host's own address $hostip without the host rule"
reach tcp "http://10.0.2.2:$listen/" || fail "the guest did not reach the host's loopback through the gateway without the host rule"

echo "e2e-host: ok (backend, Gitea, clone/push as $op, the password from the share, state after a hard kill and a clean restart, the host rule on qemu's slirp)"
