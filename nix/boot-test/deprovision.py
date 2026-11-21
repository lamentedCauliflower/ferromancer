up()

# A repo, and an issue and a comment dev leaves behind before it is removed from the config.
ferro.succeed(bot("boss", "/orgs/ferro/repos", '{"name":"r1","auto_init":true,"default_branch":"main"}') + " | grep -q 201")
ferro.succeed(bot("dev", "/repos/ferro/r1/issues", '{"title":"dev was here"}') + " | grep -q 201")
ferro.succeed(bot("dev", "/repos/ferro/r1/issues/1/comments", '{"body":"and said so"}') + " | grep -q 201")
dev_token = ferro.succeed(tok.format("dev")).strip()
as_token = lambda t: ferro.succeed(f"curl -s -o /dev/null -w '%{{http_code}}' -H 'Authorization: token {t}' {gitea}/user")
login = lambda u, p: ferro.succeed(f"curl -s -o /dev/null -w '%{{http_code}}' -d 'user_name={u}&password={p}' http://127.0.0.1/gitea/user/login")
prohibit = lambda n: ferro.succeed(f"sudo -u gitea psql -d gitea -Atc \"select prohibit_login from \\\"user\\\" where lower_name = '{n}'\"").strip()
assert as_token(dev_token) == "200"

# An account Ferromancer never made that now carries a removed Agent's name: spender is turned into an ordinary user with its own password,
# email and token (as the `squat` case in boot.py does). Only dev, whose account still carries our marker, has one of ours to disable.
ferro.succeed(op + "/admin/users/spender -X PATCH -d '{\"type\":\"User\"}'")
ferro.succeed(op + "/admin/users/spender -X PATCH -d '{\"login_name\":\"spender\",\"source_id\":0,\"email\":\"spender@example.com\",\"password\":\"spender123\",\"must_change_password\":false}'")
plain_token = json.loads(ferro.succeed(f"curl -sf -u spender:spender123 -H 'Content-Type: application/json' {gitea}/users/spender/tokens -d '{{\"name\":\"mine\",\"scopes\":[\"read:user\"]}}'"))["sha1"]
assert as_token(plain_token) == "200" and login("spender", "spender123").startswith("303")

# The same Ferro with a config that no longer declares dev or spender: the start after it deprovisions both.
cfg = ferro.succeed("systemctl show ferromancer -p Environment --value | tr ' ' '\\n' | sed -n 's/^FERRO_CONFIG=//p'").strip()
assert cfg.startswith("/nix/store/"), cfg
ferro.succeed(f"jq 'del(.agents.dev, .agents.spender)' {cfg} > /tmp/no-agents.json")
ferro.succeed("mkdir -p /run/systemd/system/ferromancer.service.d && printf '[Service]\\nEnvironment=FERRO_CONFIG=/tmp/no-agents.json\\n' > /run/systemd/system/ferromancer.service.d/no-agents.conf && systemctl daemon-reload")
ferro.systemctl("restart ferromancer")
ferro.wait_for_open_port(8080)
ferro.wait_until_succeeds(f"test \"$({psql} \"select count(*) from agent_tokens where agent in ('dev', 'spender')\")\" = 0")
assert sql("select count(*) from agents_state where agent in ('dev', 'spender')") == "0"

# dev's token is dead, its account cannot log in, and its issue and comment still name it as the author.
assert as_token(dev_token) == "401"
assert not login("dev", "x").startswith("303")
dev_user = json.loads(ferro.succeed(f"{op}/users/dev"))
assert dev_user["type"] == "Bot" and dev_user["email"] == "dev@bots.invalid" and prohibit("dev") == "t", dev_user
issue = json.loads(ferro.succeed(op + "/repos/ferro/r1/issues/1"))
assert issue["user"]["login"] == "dev", issue["user"]
assert [c["user"]["login"] for c in json.loads(ferro.succeed(op + "/repos/ferro/r1/issues/1/comments"))] == ["dev"]
teams = {t["name"]: t["id"] for t in json.loads(ferro.succeed(op + "/orgs/ferro/teams"))}
member = lambda n: ferro.succeed(f"curl -s -o /dev/null -w '%{{http_code}}' -u op:hunter2hunter2 {gitea}/teams/{teams['role-implementer']}/members/{n}")
assert member("dev") == "404"

# The Operator's plain user of the same name is untouched: same type, email, password and token.
spender = json.loads(ferro.succeed(f"{op}/users/spender"))
assert spender["type"] == "User" and spender["email"] == "spender@example.com" and prohibit("spender") == "f", spender
assert as_token(plain_token) == "200" and login("spender", "spender123").startswith("303")

# Re-adding dev: a new token, login allowed again, back in its Role team, its history unchanged.
ferro.succeed("rm /run/systemd/system/ferromancer.service.d/no-agents.conf && systemctl daemon-reload")
ferro.systemctl("restart ferromancer")
ferro.wait_until_succeeds(health("dev") + " | grep -qx 'true:none'")
new_token = ferro.succeed(tok.format("dev")).strip()
assert new_token and new_token != dev_token
assert as_token(new_token) == "200" and as_token(dev_token) == "401"
dev_user = json.loads(ferro.succeed(f"{op}/users/dev"))
assert dev_user["type"] == "Bot" and prohibit("dev") == "f", dev_user
assert member("dev") == "200"
ferro.succeed(bot("dev", "/repos/ferro/r1/issues/1") + " | grep -qx 200")
assert json.loads(ferro.succeed(op + "/repos/ferro/r1/issues/1"))["user"]["login"] == "dev"
