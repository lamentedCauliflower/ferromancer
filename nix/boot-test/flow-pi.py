# What every Run of the `flow` check does (nix/boot-test.nix plays this one script for every Agent): act through Gitea's API
# as the Agent running it (git's user.name), choosing by the state of Gitea, since a script cannot tell which item it was started on.
import json, os, re, subprocess, sys, time, urllib.error, urllib.request  # argv[1], argv[2], argv[3]: the to-spec, to-tickets and implement skills, whose commands the owner, the planner and the implementer run

sh = lambda *a: subprocess.check_output(a, text=True, stderr=subprocess.DEVNULL).strip()  # git push chatters on stderr
who = sh("git", "config", "user.name")
repo = re.sub(r".*/(ferro/.*)\.git", r"\1", sh("git", "remote", "get-url", "origin"))
token = os.environ["GITEA_TOKEN"]


def call(method, path, body=None):
    """(status, JSON) of a request to this repo's API."""
    req = urllib.request.Request(f"http://127.0.0.1:3000/api/v1/repos/{repo}{path}", json.dumps(body).encode() if body is not None else None,
                                 {"Authorization": f"token {token}", "Content-Type": "application/json"}, method=method)
    try:
        with urllib.request.urlopen(req) as r:
            return r.status, json.loads(r.read() or "null")
    except urllib.error.HTTPError as e:
        return e.code, json.loads(e.read() or "null")


def ok(*args):
    status, data = call(*args)
    assert status < 300, (args, status, data)
    return data


issue = lambda title: next(i for i in ok("GET", "/issues?state=all&type=issues&limit=50") if i["title"] == title)
blockers = lambda n: ok("GET", f"/issues/{n}/dependencies")
comment = lambda n, text: ok("POST", f"/issues/{n}/comments", {"body": text})


def skill(path, needle, setup="ORG=", **env):
    """The skill's own command blocks, run as they stand in its SKILL.md (extracted, not retyped), and what the one with the needle prints."""
    blocks = re.findall(r"```sh\n(.*?)\n```", open(path).read(), re.S)
    # An agent runs the skill's blocks in order in one shell: the block that sets ORG (when the skill has one), then the one that has the needle.
    p = subprocess.run(["bash", "-ec", "\n".join(next(b for b in blocks if n in b) for n in (setup, needle) if n)], env={**os.environ, **env}, capture_output=True, text=True)
    assert p.returncode == 0, (needle, p.stdout, p.stderr)
    return p.stdout.strip()


if who == "boss":  # the idea, as the Operator filed it: do what the to-spec skill says (its own command lines, run as they stand), then close the idea
    spec = lambda needle, **env: skill(sys.argv[1], needle, **env)
    make = {"NAME": "spec-new", "DESC": "made by to-spec"}
    spec("gt repo create", **make)
    assert sh("gt", "repo", "view", "ferro/spec-new", "--json", "private", "--jq", ".private") == "true"
    spec("gt repo create", **make)  # the repository exists now: the same line creates nothing and does not fail
    prd = json.loads(spec("gt issue create", NAME=repo.split("/")[1], TITLE="PRD", PLANNER="plan"))
    assert spec("gt issue view", NAME=repo.split("/")[1], N=str(prd["number"])) == "1"  # exactly one assignee
    assert [a["login"] for a in ok("GET", f"/issues/{prd['number']}")["assignees"]] == ["plan"]
    # The skill's own clone line, as it stands: the API's `clone_url` is under Gitea's root URL, which only git's insteadOf reaches from a Run.
    clone = re.search(r"`(git clone \$\(gt repo view [^`]*)`", open(sys.argv[1]).read()).group(1)
    assert sh("gt", "repo", "view", "ferro/spec-new", "--json", "clone_url", "--jq", ".clone_url") == "http://localhost/gitea/ferro/spec-new.git"
    assert subprocess.run(["bash", "-ec", clone + " ~/c"], env={**os.environ, "ORG": "ferro", "NAME": "spec-new"}, stderr=subprocess.DEVNULL).returncode == 0
    assert os.path.isdir(os.path.expanduser("~/c/.git"))
    idea = issue("idea")["number"]
    comment(idea, f"Filed the PRD as #{prd['number']}.")
    ok("PATCH", f"/issues/{idea}", {"state": "closed"})
    print(f"prd=#{prd['number']}")

elif who == "plan":  # do what the to-tickets skill says, its command blocks as they stand
    prd = issue("PRD")["number"]
    tk = lambda needle, **env: skill(sys.argv[2], needle, setup=None, REPO=repo, PRD=str(prd), OPERATOR="op", **env)
    if tk("blocked_by | length") == "0":  # the first Run: plan, file, block, then assign (so nothing is Runnable before it is blocked)
        tk("gt issue comment")
        t1, t2 = (tk("gt issue create", TITLE=f"ticket {n}") for n in (1, 2))
        for t in (t1, t2):  # the ticket's body is the template the model fills in: here, its Reviewers section
            ok("PATCH", f"/issues/{t}", {"body": "## What to build\n\nA file.\n\n## Reviewers\n\n1. rev\n"})
        tk("--add-blocked-by", T=t2, BLOCKERS=t1)
        tk("--add-blocked-by", T=str(prd), BLOCKERS=f"{t1},{t2}")
        for t in (t1, t2):
            tk("--set-assignees", T=t, IMPLEMENTER="dev")
            one, prd_view = tk("assignees | length", T=t).split("\n", 1)  # the skill's check: exactly one assignee, and the PRD's assignees and blockers
            assignees, blocked_by = json.loads(prd_view)
            assert one == "1" and assignees == ["plan"] and sorted(blocked_by) == [int(t1), int(t2)], (one, prd_view)
        # Native blockers, one assignee each, the PRD blocked by both and still the planner's.
        assert [d["number"] for d in blockers(t2)] == [int(t1)] and blockers(t1) == [] and sorted(d["number"] for d in blockers(prd)) == [int(t1), int(t2)]
        assert [[a["login"] for a in ok("GET", f"/issues/{n}")["assignees"]] for n in (t1, t2, prd)] == [["dev"], ["dev"], ["plan"]]
        assert any(c["body"].strip() == "<the plan>" for c in ok("GET", f"/issues/{prd}/comments"))
        print(f"planned=#{t1},#{t2}")
    else:  # both tickets are done: the PRD is Runnable again
        assert all(b["state"] == "closed" for b in blockers(prd)), blockers(prd)
        tk("for T in")
        tk("gt issue close")
        print("closed")

elif who == "dev":  # the first ticket that is open and no longer blocked: do what the implement skill says, its command blocks as they stand
    n, issue_ = next((n, i) for n in (1, 2) if (i := issue(f"ticket {n}"))["state"] == "open" and all(b["state"] == "closed" for b in blockers(i["number"])))
    t = str(issue_["number"])
    im = lambda needle, setup=None, **env: skill(sys.argv[3], needle, setup=setup, REPO=repo, N=t, BRANCH=f"ticket-{t}", TITLE=issue_["title"], **env)
    assert im("REVIEWERS=$(") == "rev"  # the ticket's Reviewers section, in order
    im("git switch -c")
    open(f"t{n}.txt", "w").write(f"ticket {n}\n")
    sh("git", "add", f"t{n}.txt")
    sh("git", "commit", "-qm", f"ticket {n}")
    im("git push")
    pull = int(im("gt pr create", "REVIEWERS=$(").splitlines()[-1])
    pr = ok("GET", f"/pulls/{pull}")  # `Closes #n`, assigned to me, rev asked
    assert pr["body"].startswith(f"Closes #{t}\n") and [a["login"] for a in pr["assignees"]] == ["dev"] and [r["login"] for r in pr["requested_reviewers"]] == ["rev"], pr
    im("gt issue comment", PR=str(pull), REVIEWERS="rev")
    assert any(f"#{pull}" in c["body"] for c in ok("GET", f"/issues/{t}/comments"))
    print(f"ticket=#{t} pull=#{pull}")

elif who == "rev":  # the pull request that asks me: approve, merge, retrying only while Gitea re-checks mergeability (405 "Please try again later")
    pull = next(p["number"] for p in ok("GET", "/pulls?state=open") if any(r["login"] == "rev" for r in p["requested_reviewers"] or []))
    ok("POST", f"/pulls/{pull}/reviews", {"event": "APPROVED"})
    for _ in range(60):
        status, data = call("POST", f"/pulls/{pull}/merge", {"Do": "merge"})
        if (status, (data or {}).get("message")) != (405, "Please try again later"):
            break
        time.sleep(1)
    print(f"pull=#{pull} merge={status}")
    sys.exit(status != 200)
