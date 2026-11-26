# What every Run of the delivery flow does (`src/testgitea.rs`'s `the_whole_delivery_flow_runs_through_gitea` plays this one script for every Agent): act
# through Gitea's API as the Agent running it (git's user.name), choosing by the state of Gitea, since a script cannot tell which item it was started on.
import json, os, re, subprocess, sys, urllib.error, urllib.request  # argv[1] to argv[4]: the to-spec, to-tickets, implement and review skills, whose commands the owner, the planner, the implementer and the reviewer run

sh = lambda *a: subprocess.check_output(a, text=True, stderr=subprocess.DEVNULL).strip()  # git push chatters on stderr
who = sh("git", "config", "user.name")
repo = re.sub(r".*/(ferro/.*)\.git", r"\1", sh("git", "remote", "get-url", "origin"))
token = os.environ["GITEA_TOKEN"]
# Gitea as this Run reaches it for the API: `ferro-run`'s seed exports it for `gt`. Its ROOT_URL, which the API's `clone_url` is under, is not
# reachable from a Run; git's `insteadOf` sends those URLs to this one, as the guest's own git config does (nix/guest.nix, tests/fake-ferro-run.sh).
root = os.environ["GITEA_CLI_HOST"]


def call(method, path, body=None):
    """(status, JSON) of a request to this repo's API."""
    req = urllib.request.Request(f"{root}/api/v1/repos/{repo}{path}", json.dumps(body).encode() if body is not None else None,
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
    # The skill's own clone line, as it stands: the API's `clone_url` is the repository's `html_url` + `.git`, under Gitea's ROOT_URL, which a Run
    # cannot reach (`root` is the address it can). The clone below works only through git's `insteadOf` (nix/guest.nix, tests/fake-ferro-run.sh).
    clone = re.search(r"`(git clone \$\(gt repo view [^`]*)`", open(sys.argv[1]).read()).group(1)
    url = f"{root}/api/v1/repos/ferro/spec-new"
    spec_new = json.load(urllib.request.urlopen(urllib.request.Request(url, headers={"Authorization": f"token {token}"})))
    assert sh("gt", "repo", "view", "ferro/spec-new", "--json", "clone_url", "--jq", ".clone_url") == spec_new["clone_url"] == f"{spec_new['html_url']}.git"
    assert not spec_new["clone_url"].startswith(root), spec_new["clone_url"]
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

elif who == "rev":  # the pull request that asks me: do what the review skill says, its command blocks as they stand
    pull = next(p["number"] for p in ok("GET", "/pulls?state=open") if any(r["login"] == "rev" for r in p["requested_reviewers"] or []))
    cr = lambda needle, **env: skill(sys.argv[4], needle, setup=None, REPO=repo, N=str(pull), **env)
    ticket = re.match(r"Closes #(\d+)", ok("GET", f"/pulls/{pull}")["body"]).group(1)
    read = cr("TICKET=$(")  # the pull request with its comments, then the ticket it closes
    assert f"ticket #{ticket}" in read.splitlines() and "## Reviewers" in read, read
    assert "diff --git" in cr("gt pr diff")
    cr("--approve")  # the formal review, its body as the skill's template has it
    review = next(r for r in ok("GET", f"/pulls/{pull}/reviews") if r["user"]["login"] == "rev")
    assert review["state"] == "APPROVED" and review["body"].startswith("## <each lens's heading") and "\n## Spec\n" in review["body"], review
    assert cr("LAST=$(", TICKET=ticket) == "last"  # I am the last of the ticket's Reviewers
    # The skill's merge block with a gt that answers 405 "Please try again later" twice (as gt words it once its own retry has run out), then is the real one.
    stub = os.path.expanduser("~/stub")
    os.makedirs(stub)
    open(f"{stub}/gt", "w").write(f"""#!/bin/sh
n=$(cat {stub}/n 2>/dev/null || echo 0)
if [ "$1 $2" = "pr merge" ] && [ "$n" -lt 2 ]; then
  echo $((n + 1)) > {stub}/n
  echo "pull request #{pull} cannot be merged yet: Gitea is still checking whether it can be merged; retry in a moment: Gitea API returned HTTP 405 for POST /repos/{repo}/pulls/{pull}/merge: Please try again later" >&2
  exit 1
fi
exec {sh("bash", "-c", "command -v gt")} "$@"
""")
    os.chmod(f"{stub}/gt", 0o755)
    assert cr("gt pr merge", PATH=f"{stub}:{os.environ['PATH']}").splitlines() == ["Gitea is re-checking: try 1", "Gitea is re-checking: try 2", "merged"]
    assert ok("GET", f"/pulls/{pull}")["merged"] is True
    print(f"pull=#{pull} merged")
