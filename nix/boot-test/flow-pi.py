# What every Run of the `flow` check does (nix/boot-test.nix plays this one script for every Agent): act through Gitea's API
# as the Agent running it (git's user.name), choosing by the state of Gitea, since a script cannot tell which item it was started on.
import json, os, re, subprocess, sys, time, urllib.error, urllib.request

sh = lambda *a: subprocess.check_output(a, text=True, stderr=subprocess.DEVNULL).strip()  # git push chatters on stderr
who = sh("git", "config", "user.name")
repo = re.sub(r".*/(ferro/.*)\.git", r"\1", sh("git", "remote", "get-url", "origin"))
token = re.search(r"://[^:]*:([^@]*)@", open(os.path.expanduser("~/.git-credentials")).read()).group(1)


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
block = lambda n, by: ok("POST", f"/issues/{n}/dependencies", {"owner": "ferro", "repo": repo.split("/")[1], "index": by})
comment = lambda n, text: ok("POST", f"/issues/{n}/comments", {"body": text})

if who == "boss":  # the idea, as the Operator filed it: turn it into a PRD for the planner, and close the idea
    prd = ok("POST", "/issues", {"title": "PRD", "body": "Build it in two steps.", "assignees": ["plan"]})
    idea = issue("idea")["number"]
    comment(idea, f"Filed the PRD as #{prd['number']}.")
    ok("PATCH", f"/issues/{idea}", {"state": "closed"})
    print(f"prd=#{prd['number']}")

elif who == "plan":
    prd = issue("PRD")["number"]
    if not blockers(prd):  # the first Run: plan, block, then assign (so nothing is Runnable before it is blocked)
        t1, t2 = (ok("POST", "/issues", {"title": f"ticket {n}"})["number"] for n in (1, 2))
        block(t2, t1)
        block(prd, t1)
        block(prd, t2)
        for t in (t1, t2):
            ok("PATCH", f"/issues/{t}", {"assignees": ["dev"]})
        comment(prd, f"Plan: #{t1}, then #{t2}.")
        print(f"planned=#{t1},#{t2}")
    else:  # both tickets are done: the PRD is Runnable again
        assert all(b["state"] == "closed" for b in blockers(prd)), blockers(prd)
        comment(prd, "Both tickets are done.")
        ok("PATCH", f"/issues/{prd}", {"state": "closed"})
        print("closed")

elif who == "dev":  # the first ticket that is open and no longer blocked: a pull request that closes it, assigned to me, asking rev
    n, issue_ = next((n, i) for n in (1, 2) if (i := issue(f"ticket {n}"))["state"] == "open" and all(b["state"] == "closed" for b in blockers(i["number"])))
    sh("git", "checkout", "-q", "-b", f"t{n}")
    open(f"t{n}.txt", "w").write(f"ticket {n}\n")
    sh("git", "add", f"t{n}.txt")
    sh("git", "commit", "-qm", f"ticket {n}")
    sh("git", "push", "-q", "origin", f"t{n}")
    pull = ok("POST", "/pulls", {"head": f"t{n}", "base": "main", "title": f"ticket {n}", "body": f"Closes #{issue_['number']}", "assignees": ["dev"]})["number"]
    ok("POST", f"/pulls/{pull}/requested_reviewers", {"reviewers": ["rev"]})
    print(f"ticket=#{issue_['number']} pull=#{pull}")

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
