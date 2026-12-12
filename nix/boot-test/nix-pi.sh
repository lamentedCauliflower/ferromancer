# What the `nix` and `nix-devenv` checks' fake Pi does in a Run ($1: the sample repository; /run/nix-outside: the outside node's address;
# /run/nix-profile: the profile `nix-devenv`'s first Run printed): it copies the sample into its home, then does what /run/nix-mode says.
# `build`: what Nix says of itself and of this user, whether initdb runs (it refuses root), a build, and its registration time (the check compares two Runs). `fod`: fixed-output
# builds, which run in the guest's own network namespace, to the outside node (by address and by name) and to the guest's loopback services. `devenv`: `devenv shell`
# and `devenv test` in the sample's devenv, its profile and registration time; while /run/hold exists it then stays in a `devenv shell` (the
# check runs the GC meanwhile) and shows that its profile still works. `reuse`: whether that profile is still valid, and its registration time,
# with no `devenv` command (ticket 118). `above`: a repository with no `devenv.nix`, and one the Run wrote a directory above its clone (the `implement` skill's routine):
# `devenv shell --` and `devenv test` inside the clone use it, and the clone stays as it was.
cp -rL --no-preserve=mode "$1" "$HOME/repo" && cd "$HOME/repo" || exit 1
reg() { nix path-info --json --json-format 1 "$1" | jq -r 'to_entries[0].value.registrationTime'; }
case $(cat /run/nix-mode) in
build)
  echo "user=$(id -un)"
  initdb --no-sync -D "$HOME/pg" >initdb.log 2>&1 && echo initdb=ok || echo "initdb=$(tail -1 initdb.log)"
  echo "remote=$NIX_REMOTE"
  echo "trusted=$(nix store info 2>&1 | sed -n 's/^Trusted: //p')"
  echo "trusted-users=$(nix config show trusted-users)"
  echo "substituters=$(nix config show substituters)"
  echo "keys=$(nix config show trusted-public-keys)"
  out=$(nix build -f default.nix -L --no-link --print-out-paths 2>build.err) || { cat build.err; exit 1; }
  echo "out=$out"
  echo "builds=$(grep -c "building '" build.err)"
  echo "reg=$(reg "$out")"
  echo "content=$(cat "$out")"
  # A restricted setting from a user who is not trusted is ignored, with a warning.
  echo "ignored=$(nix build -f default.nix --no-link --option sandbox false 2>&1 | grep -ci "client-specified setting 'sandbox'")"
  ;;
fod)
  for url in "http://$(cat /run/nix-outside):8000/" http://outside.test:8000/ http://127.0.0.1:8080/ http://127.0.0.1:3000/api/healthz; do
    if nix build -f fod.nix --argstr url "$url" --no-link 2>fod.err; then r=fetched; else r=$(grep -oE 'hash mismatch|failed with exit code [0-9]+' fod.err | head -1); fi
    echo "$url=$r"
  done
  ;;
devenv)
  git init -q .
  # (`devenv test` builds its own shell and leaves the `shell` link on it, so the shell goes second: the profile below is the one it holds.)
  devenv test >test.out 2>&1; echo "test=$? $(cat test-ran)"
  [ -e test-ran ] || tail -5 test.out
  echo "shell=$(devenv shell -- hello 2>devenv.err)"
  [ -s devenv.err ] && grep -E 'error|×' devenv.err | head -5
  profile=$(readlink -f .devenv/gc/shell)
  echo "profile=$profile"
  echo "reg=$(reg "$profile")"
  echo "roots=$(ls .devenv/gc | wc -l)"
  if [ -e /run/hold ]; then
    devenv shell -- sh -c 'touch "$HOME/in-shell"; while [ -e /run/hold ]; do sleep 1; done; echo "after=$(hello)"; ls "$(readlink -f .devenv/gc/shell)" | head -1'
  fi
  ;;
reuse)
  # Nix builds a path only when it is not valid: a profile that is valid in the shared store, with the registration time the first Run printed,
  # was not rebuilt.
  profile=$(cat /run/nix-profile)
  nix-store --check-validity "$profile" || exit 1
  echo "profile=$profile"
  echo "reg=$(reg "$profile")"
  ;;
above)
  mv devenv.yaml "$HOME" && cd "$HOME" && mkdir clone && cd clone && git init -q . && echo x > README && git add README && git -c user.name=run -c user.email=run@bots.invalid commit -qm init
  echo '{ pkgs, ... }: { packages = [ pkgs.hello ]; enterTest = "hello | grep -q Hello"; }' > ../devenv.nix
  echo "bare=$(command -v hello || echo none)"
  before=$(sha256sum .git/info/exclude)
  echo "shell=$(devenv shell -- hello 2>../devenv.err)"
  [ -s ../devenv.err ] && grep -E 'error|×' ../devenv.err | head -5
  devenv test >../test.out 2>&1; echo "test=$?"
  [ -e ../.devenv ] || tail -5 ../test.out
  echo "above=$(cd .. && ls -d .devenv devenv.lock | tr '\n' ' ')"
  echo "exclude=$([ "$before" = "$(sha256sum .git/info/exclude)" ] && echo same || echo changed)"
  echo "files=$(ls -A | grep -v '^.git$' | tr '\n' ' ')"
  echo "status=[$(git status --porcelain)]"
  ;;
esac
