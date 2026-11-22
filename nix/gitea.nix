# The Gitea the guest runs, and the one the Rust tests start outside a VM (src/testgitea.rs): nixpkgs' with two patches.
# Merged pull request branches go with the merge (ticket 101): Gitea refuses to delete any protected branch, and the `**` rule
# that keeps reviewers from pushing protects every one of them. This patch lets the post-merge cleanup, which deletes the pull
# request's own head branch with it, skip the protection check. Nothing else may delete a protected branch.
#
# A repo's hooks are written as `#!/usr/bin/env <SCRIPT_TYPE>`, and a Nix build sandbox has no `/usr/bin/env`: named outright,
# `#!<SCRIPT_TYPE>`, they are the same interpreter without it (`SCRIPT_TYPE` is then an absolute path, nix/guest.nix and the
# tests' app.ini), which a check that runs the tests' own Gitea needs (ticket 122).
{ gitea }:
gitea.overrideAttrs (old: {
  patches = (old.patches or [ ]) ++ [ ./gitea-merged-branch-delete.patch ];
  postPatch = (old.postPatch or "") + ''
    substituteInPlace modules/git/hooks.go --replace-fail '#!/usr/bin/env %s' '#!%s'
  '';
})
