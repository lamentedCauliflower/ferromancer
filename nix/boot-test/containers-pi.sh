# What the `containers` check's fake Pi does in a Run ($1: a directory with a static busybox): what Podman holds at the start,
# then `docker build` of an image from nothing but that busybox, a two-service `docker compose` stack that publishes 8080
# (the same port in every Run), what the Run sees of it, a container reaching the outside node but not the blocked one, and an image from Docker Hub
# (the check's stand-in, through the guest's cache). The stack is left running.
echo "before=$(docker ps -aq | wc -l) $(docker images -q | wc -l)"
cd "$(mktemp -d)"
cp "$1/bin/busybox" .
cat > Containerfile <<'E'
FROM scratch
COPY busybox /bin/busybox
RUN ["/bin/busybox", "--install", "-s", "/bin"]
ENV PATH=/bin
RUN mkdir -m 1777 /tmp
E
cat > compose.yaml <<'E'
services:
  web:
    image: ferro-test
    pull_policy: never
    command: sh -c "echo $$WHO > /tmp/index.html; exec httpd -f -p 8080 -h /tmp"
    environment: [WHO]
    ports: ["8080:8080"]
  probe:
    image: ferro-test
    pull_policy: never
    command: sh -c "while true; do wget -qO- http://web:8080; sleep 1; done"
    depends_on: [web]
E
export WHO=$(basename "$XDG_RUNTIME_DIR") COMPOSE_PROJECT_NAME=ferro
docker build -q -t ferro-test . >build.log 2>&1 || { cat build.log; exit 1; }
docker compose up -d >up.log 2>&1 || { cat up.log; exit 1; }
for _ in $(seq 100); do curl -sf -m 1 http://127.0.0.1:8080/ >/dev/null && break; sleep 0.1; done  # until the web service listens
for _ in $(seq 100); do docker compose logs probe 2>/dev/null | grep -q "$WHO" && break; sleep 0.1; done  # until the probe has seen it
echo "web=$(curl -s -m 3 http://127.0.0.1:8080/)"
echo "probe=$(docker compose logs --no-log-prefix probe 2>/dev/null | tail -1)"
echo "running=$(docker ps --format '{{.Names}}' | sort | tr '\n' ' ')"
echo "outside=$(docker run --rm ferro-test wget -qO- http://outside.test:8000/)"
docker run --rm ferro-test wget -T 3 -qO- http://fakehost:8000/ >/dev/null 2>&1 && echo fakehost=reached || echo fakehost=refused
echo "hub=$(docker run --rm docker.io/library/ferro-hello:1 2>&1 | tail -1)"
