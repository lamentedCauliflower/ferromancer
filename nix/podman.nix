# Podman with the rootless-netns thread fix (ticket 60, nix/podman-netns-thread.patch). Without it, the second container a
# `podman system service` starts after a bridge network's first setup often fails: "crun: executable file `sh` not found".
pkg: pkg.overrideAttrs (o: { patches = (o.patches or [ ]) ++ [ ./podman-netns-thread.patch ]; })
