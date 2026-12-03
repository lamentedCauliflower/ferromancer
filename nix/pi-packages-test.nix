# Skills and extensions (ticket 17), offline: the fixtures under nix/tests stand in for the registry, GitHub and a git
# remote, served from the store to the real fixed-output fetchers, so the pinned hashes are genuinely checked. The real
# Pi then lists what it loaded from a Run's writable copy of the bundle. The default extensions (ticket 18) come with the Agent and are
# the real pinned packages, fetched at build time.
{ pkgs, lib, hostWith, agent }:
let
  tests = ./tests;
  tarball = name: dir: top: pkgs.runCommand "${name}-tgz" { } ''
     mkdir ${top} && cp -r ${dir}/. ${top}/
    tar --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner -c ${top} | gzip -n > t.tgz && mkdir $out && mv t.tgz $out/
  '';
  npmTgz = tarball "ext-npm" "${tests}/ext-npm" "package";
  ghTgz = tarball "skill-gh" "${tests}/skill-gh" "repo-abc123";
  gitRepo = pkgs.runCommand "ext-git-repo" { nativeBuildInputs = [ pkgs.git ]; } ''
    cp -r --no-preserve=mode ${tests}/ext-git w && cd w
    export GIT_AUTHOR_DATE="1970-01-01T00:00:00Z" GIT_COMMITTER_DATE="1970-01-01T00:00:00Z" GIT_AUTHOR_NAME=f GIT_AUTHOR_EMAIL=f@x GIT_COMMITTER_NAME=f GIT_COMMITTER_EMAIL=f@x
    git init -q -b main && git add . && git commit -qm fixture && git clone -q --bare . $out
  '';
  gitRev = "6f41919372d361d77504556091275acff423a911";
  # The same fetchers, reading a store path in place of the network.
  local = tgz: args: args // { url = "file://${tgz}${lib.optionalString (lib.hasSuffix "-tgz" tgz.name) "/t.tgz"}"; nativeBuildInputs = (args.nativeBuildInputs or [ ]) ++ [ tgz ]; };
  # (a registry package other than the fixture is a real one, the default extensions of ticket 18: plain attributes, never fetchzip's function)
  fetchurl = args:
    if builtins.isAttrs args && lib.hasInfix "registry" args.url && !lib.hasInfix "@scope/" args.url then pkgs.fetchurl args
    else pkgs.fetchurl (self: let a = lib.toFunction args self; in local (if lib.hasInfix "registry" a.url then npmTgz else ghTgz) a);
  testPkgs = pkgs // {
    inherit fetchurl;
    fetchFromGitHub = pkgs.fetchFromGitHub.override { fetchzip = pkgs.fetchzip.override { inherit fetchurl; }; };
    fetchgit = args: pkgs.fetchgit (local gitRepo args // { url = "file://${gitRepo}"; });
  };
  skills = [
    { github = { owner = "o"; repo = "r"; rev = "abc123"; hash = "sha256-P0gpCK+UZhzIlgc46298UOfqeEbhXQbRpjI4ecKbVJk="; path = "ghs"; }; }
    { builtin = "code-review"; }
    { inline = { name = "hi"; text = "---\nname: hi\ndescription: Inline fixture skill.\n---\nHi.\n"; }; }
  ];
  npm = { name = "@scope/ferro-fixture-npm"; version = "1.0.0"; hash = "sha256-lCINPT32hIZHoAH6cZWOhpabYbeURrfM/t55T2wKovo="; };
  git = { url = "https://example.com/ext-git"; rev = gitRev; hash = "sha256-7MDV14qenayso7TYJki7XcpkgucPWHHABRu+b07cbl8="; };
  b =
    let c = (hostWith { services.ferromancer.agents.dev = agent // { inherit skills; extensions = [ { inherit npm; } { inherit git; } ]; }; }).config.services.ferromancer;
    in (import ./bundle.nix { pkgs = testPkgs; inherit lib; webSearch = true; inherit (c) agents providers merger; operator = c.operator.username; inherit (c) org; }).dev;
  # A pinned hash is the fetch's fixed output hash, so a wrong one fails the build with `hash mismatch in fixed-output
  # derivation` (a build failure cannot be asserted from inside a build: to see it, change a digit of a hash above and build this check).
  fetchedHashes = map (e: e.fetched.outputHash) b.extensions;
in
assert lib.assertMsg (fetchedHashes == [ npm.hash git.hash ]) "pinned hashes do not reach the fetchers: ${toString fetchedHashes}";
pkgs.runCommand "pi-packages" { nativeBuildInputs = [ pkgs.jq ]; } ''
  # A Run gets a writable copy of the bundle as Pi's agent directory, with no network and nothing to install.
  cp -rL --no-preserve=mode ${b} agent && mkdir home
  echo '{"type":"get_commands"}' | HOME=$PWD/home PI_CODING_AGENT_DIR=$PWD/agent PI_OFFLINE=1 PI_TELEMETRY=0 PI_SKIP_VERSION_CHECK=1 \
    ${pkgs.pi-coding-agent}/bin/pi --mode rpc --no-session > out.json
  jq -c '.data.commands[] | {name, source}' out.json
  jq -e '[.data.commands[] | select(.source != "extension" or (.sourceInfo.source | startswith("builtin") | not)) | .name] | sort
    == ["fixture-git", "fixture-npm", "skill:code-review", "skill:coding-standards", "skill:ferro", "skill:ghs", "skill:hi", "skill:implement", "skill:tdd", "todos"]' out.json
  # The default set (ticket 18): `todos` above is the todo extension's, and MCP is Pi's built-in client, present with no servers.
  jq -e '[.data.commands[] | select(.name == "mcp") | .sourceInfo.source | startswith("builtin")] == [true]' out.json
  touch $out
''
