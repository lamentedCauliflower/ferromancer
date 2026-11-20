# What the `workspaces` check's fake Pi does in a Run ($1: a directory with a static busybox): what the Workspace holds at the start,
# a file in the home larger than /run's tmpfs, then `docker build` of an image of about 1 GB in many files, owned by a subuid.
# Everything is on the Workspaces volume's disk. `touch built` tells the check it is all in place.
# With /run/fill instead, it writes until the volume is full and prints what the write said.
echo "before=$(ls -A "$HOME" | wc -l) $(docker images -q | wc -l)"
[ -e /run/light ] && exit 0
[ -e /run/fill ] && { dd if=/dev/zero of="$HOME/fill" bs=1M 2>&1 | grep -m1 'No space'; exit 0; }
run_mb=$(df -m --output=size /run | tail -1)
dd if=/dev/zero of="$HOME/big" bs=1M count=$((run_mb + 64)) status=none
echo "big=$(($(stat -c %s "$HOME/big") / 1048576)) run=$run_mb"
cd "$(mktemp -d)"
cp "$1/bin/busybox" .
cat > Containerfile <<'E'
FROM scratch
COPY busybox /bin/busybox
RUN ["/bin/busybox", "--install", "-s", "/bin"]
ENV PATH=/bin
RUN mkdir -p /data && cd /data && for d in 1 2 3 4 5 6 7 8 9 10; do mkdir $d; for f in $(seq 100); do head -c 786432 /dev/zero > $d/$f; done; done && chown -R 1234:1234 /data
E
docker build -q -t ferro-big . >build.log 2>&1 || { cat build.log; exit 1; }
echo "images=$(docker images -q | wc -l)"
touch "$HOME/built"
