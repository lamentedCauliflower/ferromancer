# `nix run .#dev-vm -- --dir <state dir> --secrets <dir>`: the real Ferro as an ordinary user with `/dev/kvm` (ticket 102).
# microvm.nix's `virtiofsd-run` cannot run unprivileged (its supervisord is `user=root`, and the socket is given to the kvm
# group), so virtiofsd is started here instead, then the runner is left in the foreground; the volume images and the qemu and
# virtiofsd sockets are relative names, so both live in --dir.
{ lib, pkgs, runner, virtiofsd, share }:
pkgs.writeShellApplication {
  name = "ferromancer-dev-vm";
  runtimeInputs = [ pkgs.coreutils ];
  text = ''
    usage() {
      echo "usage: $0 --dir <state dir> --secrets <secrets dir>" >&2
      exit 2
    }
    dir=
    secrets=
    while [ $# -gt 0 ]; do
      case $1 in
        --dir) dir=$2; shift 2 ;;
        --secrets) secrets=$2; shift 2 ;;
        *) usage ;;
      esac
    done
    [ -n "$dir" ] && [ -n "$secrets" ] && [ -d "$secrets" ] || usage
    mkdir -p "$dir"
    dir=$(realpath "$dir")
    secrets=$(realpath "$secrets")
    cd "$dir"
    # One Ferro per directory: a stale socket of a killed run would stop qemu from binding.
    rm -f ferro.sock ${share.socket}
    ${lib.getExe virtiofsd} --socket-path=${share.socket} --shared-dir="$secrets" \
      --cache=auto --posix-acl --xattr --readonly --sandbox none &
    vfsd=$!
    trap 'kill "$vfsd" 2>/dev/null || true' EXIT
    trap 'exit 130' INT TERM
    for _ in $(seq 100); do [ -S ${share.socket} ] && break; sleep 0.1; done
    [ -S ${share.socket} ] || { echo "$0: virtiofsd did not start" >&2; exit 1; }
    echo "Ferro on http://localhost:8080/ (Ctrl-C stops it)"
    ${lib.getExe' runner "microvm-run"}
  '';
}
