# Shared by every boot-test check (nix/boot-test.nix prepends it to the check's own script, after `ferro` and the
# check's header exist): the Operator's login, Gitea and database helpers, and the Run and chat helpers.
import json
import shlex

ui = "http://localhost"  # browsers (curl here) use the pinned URL's host
gitea = "http://127.0.0.1/gitea/api/v1"
app_file = "/state/ferromancer-oauth/app.json"
psql = "sudo -u ferromancer psql -d ferromancer -Atc"
sql = lambda q: ferro.succeed(f"{psql} \"{q}\"").strip()
said = lambda repo, n, who: [c["body"] for c in json.loads(ferro.succeed(f"curl -sf -u op:hunter2hunter2 {gitea}/repos/ferro/{repo}/issues/{n}/comments")) if c["user"]["login"] == who]  # what `who` commented on the item, oldest first
git = "git -c user.name=t -c user.email=t@example.com"

# Gitea, as the Operator and as an Agent (by the token Ferromancer stored for it).
tok = "sudo -u ferromancer psql -d ferromancer -Atc \"select token from agent_tokens where agent='{}'\""
agents = ["dev", "boss", "plan", "rev", "rev2"]
health = lambda n: f"{psql} \"select healthy || ':' || coalesce(reason, 'none') from agents_state where agent = '{n}'\""
bot = lambda n, path, data=None: f"curl -s -o /dev/null -w '%{{http_code}}' -H \"Authorization: token $({tok.format(n)})\" -H 'Content-Type: application/json' {gitea}{path}" + (f" -d '{data}'" if data else "")
boss = lambda path, data, method="POST": bot("boss", path, data) + f" -X {method}"
op = f"curl -sf -u op:hunter2hunter2 -H 'Content-Type: application/json' {gitea}"
email = lambda n, e: op + f"/admin/users/{n} -X PATCH -d '{{\"email\":\"{e}\"}}'"
tokens = lambda: ferro.succeed("; ".join(tok.format(n) for n in agents))
held = lambda: [(n, t["id"]) for n in agents for t in json.loads(ferro.succeed(f"curl -sf -u op:hunter2hunter2 {gitea}/users/{n}/tokens"))]  # tokens, by id


def up(healthy=("boss", "dev", "rev", "rev2", "plan", "squat", "ghoul", "capped", "spender", "timer"), unhealthy=("nokey", "badmodel")):
    """A booted, provisioned Ferro: the stack is up, and every Agent is healthy (or, for nokey and badmodel, unhealthy by design)."""
    ferro.wait_for_unit("gitea.service")
    ferro.wait_for_unit("nginx.service")
    ferro.wait_for_open_port(80)
    ferro.wait_for_unit("ferromancer.service")
    ferro.wait_for_unit("ferromancer-bootstrap.service")
    for n in healthy:
        ferro.wait_until_succeeds(health(n) + " | grep -qx 'true:none'")
    for n in unhealthy:
        ferro.wait_until_succeeds(health(n) + " | grep -q '^false:.'")


def unhealthy_ghoul():
    """One Agent is unhealthy from here on (its email is no longer ours, its token gone), so provisioning runs on every sweep, merges included."""
    ferro.wait_until_succeeds(tok.format("ghoul") + " | grep -q .")
    ferro.succeed(email("ghoul", "ghoul@example.com"))
    ferro.succeed(f"{psql} \"delete from agent_tokens where agent = 'ghoul'\"")
    ferro.systemctl("restart ferromancer")
    ferro.wait_until_succeeds(health("ghoul") + " | grep -q '^false:.'")


def paused(*cmds):
    """Run shell commands with the backend frozen, so no sweep sees what they do half-done: a repo created and then edited (a sweep that listed the org in between reads the edited repo as it was)."""
    stop = "systemctl kill --kill-who=main -s"
    ferro.succeed(f"{stop} STOP ferromancer; {' && '.join(cmds)}; r=$?; {stop} CONT ferromancer; exit $r")


# The Operator's browser: curl with a cookie jar.
code = lambda jar, url, more="": ferro.succeed(f"curl -s -b {jar} -c {jar} {more} -o /dev/null -w '%{{http_code}} %{{redirect_url}}' '{url}'").strip()


def sign_in(jar, user, password):
    """The browser's side of the flow; returns what the backend's callback answered. This Gitea has no CSRF token to fetch: it refuses cross-origin browsers instead, and curl is not one."""
    authorize = code(jar, ui + "/auth/login").split(" ")[1]
    assert authorize.startswith(ui + "/gitea/login/oauth/authorize?"), authorize
    form = f"--data-urlencode user_name={user} --data-urlencode password={password}"
    assert code(jar, ui + "/gitea/user/login", form).startswith("303 ")
    status, _, callback = code(jar, authorize).partition(" ")
    if status == "200":  # the first time, Gitea asks the user to authorize the application
        state = authorize.split("state=")[1].split("&")[0]
        form = f"--data-urlencode client_id={json.loads(ferro.succeed('cat ' + app_file))['client_id']} --data-urlencode redirect_uri={ui}/auth/callback --data-urlencode state={state} -d granted=true -d scope= -d nonce="
        status, _, callback = code(jar, ui + "/gitea/login/oauth/grant", form).partition(" ")
    assert status == "303" and callback.startswith(ui + "/auth/callback?code="), (status, callback)
    return code(jar, callback)


def operator(jar="/tmp/op2"):
    """The Operator signed in, in `jar` (the cookie every API call below sends)."""
    assert sign_in(jar, "op", "hunter2hunter2") == f"303 {ui}/"


# Runs, over the backend's ctl socket (a Workspace cannot reach it).
ctl = "--unix-socket /run/ferromancer/ctl.sock -H 'Content-Type: application/json' http://x"
sock = ctl + "/runs"
start = lambda agent: f"sudo -u ferromancer curl -sf {sock} -d '{{\"agent\":\"{agent}\",\"prompt\":\"go\"}}'"


def sweeps(n=1):
    """Wait for `n` passes asked for here (`POST /pass`): each answers only once a pass that started after the call is over, and a failed one fails the check, so it can never pass for a pass that went by. They are requested passes, not periodic ones: they move no interval (`due`), so a check that means "the periodic sweep would have run by now" cannot use this. The curl has its own bound as well as the backend's 60 s per Gitea call (ticket 131): a pass that hangs fails the check instead of hanging it."""
    for _ in range(n):
        ferro.succeed(f"sudo -u ferromancer curl -sf --max-time 180 -X POST {ctl}/pass")


# Only a Chat Run's Pi is started with the ask_operator extension (`-e`); Task Runs have no such tool.
argv = lambda user: ferro.succeed(f"tr '\\0' ' ' < /proc/$(pgrep -u {user} fake-pi)/cmdline")


def run_events(run):
    """The Run's events so far: whole lines only, since the backend appends to the file while a check reads it, so a last line whose newline is not there yet is not an event yet."""
    return [json.loads(l) for l in ferro.succeed(f"cat /state/ferromancer/runs/{run}.jsonl").split("\n")[:-1]]


def wait_line(run, pattern, n=1, exact=False, **kw):
    """Wait until the Run's file has `n` whole lines matching `pattern` (exactly `n` where a later one would mean the Pi went on unasked), by the same rule as run_events."""
    f = f"/state/ferromancer/runs/{run}.jsonl"
    count = f"grep -c -- {shlex.quote(pattern)} {f}"
    ferro.wait_until_succeeds(f'test $({count}) {"-eq" if exact else "-ge"} {n} && [ -z "$(tail -c1 {f})" ]', **kw)


tool_out = lambda run: [e["result"]["content"][0]["text"] for e in run_events(run) if e["type"] == "tool_execution_end"]


# The `nix` and `nix-devenv` checks share these two (ticket 134): their fake Pi (nix/boot-test/nix-pi.sh) does in a Run what /run/nix-mode says.
nix_runs = 0


def nix_run(mode, hold=False):
    """One Run of the fake Pi in `mode`; with `hold` it stays up until /run/hold goes. Returns the Run's id."""
    global nix_runs
    ferro.succeed(f"echo {mode} > /run/nix-mode; rm -f /run/hold" + ("; touch /run/hold" if hold else ""))
    ferro.succeed(start("dev"))
    nix_runs += 1
    return nix_runs


def nix_finished(rid):
    """The Run's output lines, once it has succeeded."""
    ferro.wait_until_succeeds(f"{psql} \"select state from runs where id = {rid}\" | grep -qx succeeded", timeout=900)
    lines = tool_out(rid)[0].splitlines()
    print(f"Run {rid}:", *lines, sep="\n  ")
    return lines

# The Operator's API, as the UI uses it (the cookie in /tmp/op2).
get = lambda path: json.loads(ferro.succeed(f"curl -sf -b /tmp/op2 '{ui}/api/agents{path}'"))


def chat_post(path, body):
    out = ferro.succeed(f"curl -s -b /tmp/op2 -H 'Origin: {ui}' -H 'Content-Type: application/json' -w '\\n%{{http_code}}' {ui}{path} -d {shlex.quote(json.dumps(body))}")
    text, status = out.rsplit("\n", 1)
    return int(status), (json.loads(text) if text.startswith("{") else text)


settled = {}


def ask(c, text):
    """A message is answered with the Run's id at once (202); then wait until Pi has settled that message and read the reply from the Run's file."""
    status, m = chat_post(f"/api/conversations/{c}/messages", {"text": text})
    if status != 202:
        return status, m
    run = m["run"]
    assert list(m) == ["run"], m
    settled[run] = settled.get(run, 0) + 1
    wait_line(run, "agent_settled", settled[run])
    said = [b["text"] for e in run_events(run) if e["type"] == "message_end" and e["message"]["role"] == "assistant" for b in e["message"]["content"] if b["type"] == "text"]
    return status, {"run": run, "reply": said[-1]}
