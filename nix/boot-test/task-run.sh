#!/bin/sh
# What the fake Pi does in a Task Run (cwd is the seeded clone): the VM checks (nix/boot-test.nix) and the Rust harness beside
# `src/testgitea.rs` play this same file, so the two cannot drift. $1 is the review skill's SKILL.md, $2 the implement
# skill's, $3 the resolve skill's: the Runs work by those command blocks as they stand.
CODE_REVIEW=$1
IMPLEMENT=$2
RESOLVE=$3
# A Run's own scratch space: the TMPDIR the Rust harness's helper gives it, or its HOME in the VM (where /tmp is private to the Run anyway).
tmp=${TMPDIR:-$HOME}
# The command block that $2 has in it, in the file $1, as it stands in its SKILL.md.
blk() { awk -v n="$2" '/^```sh$/{b="";f=1;next} /^```$/{if(f&&index(b,n)){printf "%s",b;exit};f=0;next} f{b=b $0 "\n"}' "$1"; }
[ -d .git ] || exit 0
echo "remote=$(git remote get-url origin)"
echo "branch=$(git rev-parse --abbrev-ref HEAD)"
tok=$GITEA_TOKEN
repo=$(git remote get-url origin | sed 's|.*/\(ferro/.*\)\.git|\1|')
h="Authorization: token $tok"
if [ "$(git config user.name)" = rev ] || [ "$(git config user.name)" = rev2 ]; then
  echo "head=$(git rev-parse HEAD)"
  echo "file=$(cat pr.txt)"
  [ -e pwned ] && echo pwned=yes || echo pwned=no
  # rw2: two reviewers in series (rev2 is asked first) working by the review skill's own command blocks, run as they stand in its SKILL.md. rev2 asks for changes until
  # fix1.txt is there, then tries to push a small fix of its own (Gitea refuses: a reviewer reads code only) and approves. rev asks for changes until fix2.txt
  # is there, then approves. The request for changes is the skill's approve command with its other flag. Neither merges: the Merge Queue does.
  if [ "$repo" = ferro/rw2 ]; then
    cr() { REPO=$repo N=2 TICKET=1 bash -ec "$(blk "$CODE_REVIEW" "$1")"; }
    me=$(git config user.name)
    cr 'TICKET=$(' | grep -x 'ticket #1' && cr 'gt pr diff' | grep -m1 '^diff --git'
    if { [ "$me" = rev2 ] && [ ! -e fix1.txt ]; } || { [ "$me" = rev ] && [ ! -e fix2.txt ]; }; then
      REPO=$repo N=2 bash -ec "$(blk "$CODE_REVIEW" '--approve' | sed 's/--approve/--request-changes/')" && echo requested-changes
    else
      if [ "$me" = rev2 ]; then
        # A commit on the reviewed head, pushed without moving HEAD.
        tidy=$(git -c user.email=rev2@localhost commit-tree -p HEAD -m tidy 'HEAD^{tree}')
        git push -q origin "$tidy:refs/heads/feat" 2>/dev/null || echo push-refused
      fi
      cr '--approve' && echo approved
    fi
    exit 0
  fi
  api=$GITEA_CLI_HOST/api/v1/repos/$repo/pulls/2
  # In rw the first review asks for changes (the branch has no fixed.txt yet, the Rework adds it); the next approves. In cap and capo every review asks for changes.
  if [ "$repo" = ferro/cap ] || [ "$repo" = ferro/capo ] || { [ "$repo" = ferro/rw ] && [ ! -e fixed.txt ]; }; then
    curl -sf -H "$h" -H 'Content-Type: application/json' $api/reviews -d '{"event":"REQUEST_CHANGES","body":"add fixed.txt"}' >/dev/null && echo requested-changes
    exit 0
  fi
  # An approval, and a merge the reviewer is no longer allowed (the Merge Queue merges, as the Operator): Gitea's answer, as it words it.
  curl -sf -H "$h" -H 'Content-Type: application/json' $api/reviews -d '{"event":"APPROVED"}' >/dev/null && echo approved
  res=$(mktemp "$tmp/res.XXXXXX")
  code=$(curl -s -o $res -w '%{http_code}' -H "$h" -H 'Content-Type: application/json' $api/merge -d '{"Do":"merge"}')
  echo "merge=$code $(sed -n 's/.*"message":"\([^"]*\)".*/\1/p' $res)"
  exit 0
fi
# The command block of the implement skill ($IMPLEMENT) that holds the needle blk looks for, run as it stands in its SKILL.md.
if [ "$repo" = ferro/rw ] || [ "$repo" = ferro/rw2 ]; then  # a Rework: the detached head gets the fix, pushed to the pull request's branch, and the skill's own commands ask the reviewer again (rw2: the first Rework's fix1.txt, then fix2.txt)
  f=fixed.txt; [ "$repo" != ferro/rw2 ] || { f=fix1.txt; [ ! -e fix1.txt ] || f=fix2.txt; }
  echo fixed > $f && git add $f && git commit -qm fix && git push -q origin HEAD:feat \
    && REPO=$repo N=2 bash -ec "$(blk "$IMPLEMENT" 'AGAIN=$(')
  echo again=\$AGAIN; echo pending=\$PENDING" && echo reworked
  exit 0
fi
case $repo in ferro/rz|ferro/rx|ferro/hb|ferro/hc|ferro/hr|ferro/mg)
  br=other; [ "$repo" != ferro/mg ] || br=feat  # the pull request's branch
  # The Merger's Resolution while the pull request still has a standing approval (merge-queue 04), the author's Rework once a Hand-back has dismissed them all (05).
  standing=$(gt pr review list 2 --repo $repo --json state,dismissed --jq '[.[] | select(.state == "APPROVED" and (.dismissed | not))] | length')
  if [ "$standing" -gt 0 ]; then
    # The resolve skill's merge, commit and comment blocks as they stand, the plain push the prompt gives. rx also edits `extra.txt`, which the base changed and merged
    # cleanly, so Ferromancer's check refuses the commit. hb, hc and hr hand the pull request back instead: the skill's own Hand-back block, no push.
    REPO=$repo N=2 bash -ec "$(blk "$RESOLVE" 'git merge')" >/dev/null 2>&1; [ -e .git/MERGE_HEAD ] && echo merging
    case $repo in ferro/hb|ferro/hc|ferro/hr|ferro/mg)
      REPO=$repo N=2 bash -ec "$(blk "$RESOLVE" 'EOF_HANDBACK')" && echo handed-back
      exit 0;;
    esac
    echo resolved > pr.txt
    [ "$repo" != ferro/rx ] || { echo tampered > extra.txt && git add extra.txt; }
    REPO=$repo N=2 bash -ec "$(blk "$RESOLVE" 'git commit')" && git push -q origin HEAD:$br && REPO=$repo N=2 bash -ec "$(blk "$RESOLVE" 'gt pr comment')" && echo resolved-it
    exit 0
  fi
  # A Rework after the Hand-back, by the implement skill's own blocks: the dismissal it reads, the base merged (hc only changes the head and leaves the conflict), the
  # plain push, and the request for every reviewer again, from the approvers in the order they approved (no ticket here).
  REPO=$repo N=2 bash -ec "$(blk "$IMPLEMENT" 'dismiss_review')" 2>&1 | grep -m1 '^Hand-back:' | sed 's/^/dismissal=/'
  if [ "$repo" = ferro/hc ]; then
    git commit -q --allow-empty -m again
  else
    REPO=$repo N=2 bash -ec "$(blk "$IMPLEMENT" 'git merge')" >/dev/null 2>&1; [ -e .git/MERGE_HEAD ] && echo merging
    [ ! -e .git/MERGE_HEAD ] || { echo resolved > pr.txt && git add pr.txt && git commit -q --no-edit; }
  fi
  git push -q origin HEAD:$br || exit 0
  # (mg, ticket 137's: only the merge matters there, and a request would start the reviewer and merge the pull request the test is still looking at)
  [ "$repo" = ferro/mg ] || REPO=$repo N=2 bash -ec "$(blk "$IMPLEMENT" 'if [ -n "$TICKET" ]')" | sed 's/^/reviewers=/'
  echo reworked
  exit 0;;
esac
if [ "$repo" = ferro/cap ] || [ "$repo" = ferro/capo ]; then  # (capo: the owner's pull request) a Rework that changes nothing but the head, and asks the reviewer again
  git commit -q --allow-empty -m again && git push -q origin HEAD:feat \
    && curl -sf -H "$h" -H 'Content-Type: application/json' $GITEA_CLI_HOST/api/v1/repos/$repo/pulls/2/requested_reviewers -d '{"reviewers":["rev"]}' >/dev/null && echo reworked
  exit 0
fi
if [ "$repo" = ferro/quiet ]; then  # only comments on its own issue, which stays open
  curl -sf -H "$h" -H 'Content-Type: application/json' $GITEA_CLI_HOST/api/v1/repos/$repo/issues/1/comments -d '{"body":"looked at it"}' >/dev/null
  exit 0
fi
if [ "$repo" = ferro/gtr ]; then  # `gt` as the Agent on the Run's loopback, then the same search of the home that must not find the token; closes its issue last
  echo "path=$(command -v gt)"
  echo "login=$(gt api user --jq .login)"
  echo "issues=$(gt issue list --repo $repo --json number)"
  echo "html-url=$(gt api repos/$repo --jq .html_url)"  # the root URL, as Gitea hands it out
  echo "clone-url=$(gt repo view $repo --json clone_url --jq .clone_url)"
  echo "environment=$(gt api 'repos/ferro/config/raw/ENVIRONMENT.md?ref=main' | grep -cE '^- (Org: ferro|Concurrent Runs: 2)\.')"  # the Config Mirror's ENVIRONMENT.md
  git clone -q "$(gt repo view $repo --json clone_url --jq .clone_url)" $tmp/c && echo "cloned=$(git -C $tmp/c rev-parse --abbrev-ref HEAD)"  # git reaches the root URL on the loopback (insteadOf)
  echo "gt-clone=$(gt repo clone $repo $tmp/g 2>&1 | grep -c 'does not match the selected instance')"  # documented: gt itself cannot
  echo "token-files=$(printf %s "$GITEA_TOKEN" | grep -rlaF -f - $HOME | wc -l) control-files=$(printf %s "$(git config user.name)" | grep -rlaF -f - $HOME | wc -l)"
  gt issue close 1 --repo $repo >/dev/null && echo gt-done
  exit 0
fi
echo hello > fake.txt && git checkout -q -b fake-work && git add fake.txt && git commit -qm fake && git push -q origin fake-work
# The generic Run's item is ferro/r2#2, whatever repo this Run is on: the other checks count on it staying open. (The Rust harness's tests, `src/testgitea.rs`, play
# these steps too, and there the repo is not there: the two calls below 404, which the Run's outcome does not depend on.)
api=$GITEA_CLI_HOST/api/v1/repos/ferro/r2/issues/2
curl -sf -H "$h" -H 'Content-Type: application/json' $api/comments -d '{"body":"fake pi was here"}'
curl -sf -H "$h" -H 'Content-Type: application/json' -X PATCH $api -d '{"state":"closed"}'
