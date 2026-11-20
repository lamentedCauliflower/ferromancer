# One read-only store path per Agent holding everything Pi needs except secrets. A Run gets a writable copy as Pi's
# agent directory (Pi locks and writes files in it, so the store path itself cannot be used), which Pi reads
# as settings.json, models.json and APPEND_SYSTEM.md (ticket 15 records the Pi 1.5.2 references), plus skills/ (discovered as <agent dir>/skills/*/SKILL.md) and the
# extensions as local Pi packages in settings.json (loaded as they are, nothing installed; ticket 17).
{ pkgs, lib, agents, providers, operator }:
let
  prompt = a: lib.concatMapStringsSep "\n\n" lib.trim
    (map (f: builtins.replaceStrings [ "@operator@" ] [ operator ] (builtins.readFile f)) [ ./prompts/base.md ./prompts/${a.role}.md ] ++ lib.optional (a.prompt != "") a.prompt);
  skill = s:
    if s ? github then
      let g = s.github; src = pkgs.fetchFromGitHub { inherit (g) owner repo rev hash; };
      in { name = if g.path == "" then g.repo else baseNameOf g.path; path = lib.removeSuffix "/" "${src}/${g.path}"; }
    else if s ? builtin then { name = s.builtin; path = ./skills/${s.builtin}; }
    else { name = s.inline.name; path = pkgs.writeTextDir "SKILL.md" s.inline.text; };
  # Pi loads a local package as it is, never running `npm install`, so a package with `dependencies` would fail on its first import.
  extension = e:
    let
      fetched = if e ? git then pkgs.fetchgit { inherit (e.git) url rev hash; } else
        let n = e.npm; in pkgs.fetchurl {
          url = "https://registry.npmjs.org/${n.name}/-/${baseNameOf n.name}-${n.version}.tgz"; inherit (n) hash; };
      src = if e ? git then fetched else pkgs.runCommand "pi-ext-${baseNameOf e.npm.name}-${e.npm.version}" { } ''
        mkdir $out && tar -xzf ${fetched} --strip-components=1 -C $out
      '';
    in pkgs.runCommand "pi-ext-checked" { nativeBuildInputs = [ pkgs.jq ]; passthru = { inherit fetched; }; } ''
      ! [ -e ${src}/package.json ] || jq -e '(.dependencies // {}) == {}' ${src}/package.json >/dev/null \
        || { echo "${src}: runtime dependencies are not supported in Pi extensions"; exit 1; }
      ln -s ${src} $out
    '';
  json = name: v: pkgs.writeText name (builtins.toJSON v);
  # Each Role's default skills (ticket 47), ahead of the Agent's own `skills`; the planner's is ticket 48, the implementer's ticket 49, the reviewer's ticket 50.
  roleSkills = { owner = [ "grill-with-docs" "to-spec" "domain-modeling" ]; planner = [ "to-tickets" ]; implementer = [ "implement" "tdd" ]; reviewer = [ "code-review" ]; };
in
lib.mapAttrs (name: a:
  let
    provider = lib.head (lib.splitString "/" a.model);
    model = lib.concatStringsSep "/" (lib.tail (lib.splitString "/" a.model)); # ids may hold slashes
    p = providers.${provider} or { baseUrl = null; api = null; }; # an undeclared one is host.nix's assertion
    extensions = map extension a.extensions;
    skills = map skill (map (builtin: { inherit builtin; }) roleSkills.${a.role} ++ a.skills);
  in
  # `extensions` is for the checks, which build one on its own; `skillNames` is for the Config Mirror.
  { inherit extensions; skillNames = map (s: s.name) skills; } // pkgs.linkFarm "ferro-pi-${name}" [
    { name = "settings.json"; path = json "settings.json" ({
        defaultProvider = provider;
        defaultModel = model;
        enableInstallTelemetry = false;
        packages = extensions;
        defaultProjectTrust = "never"; # a cloned repo's .pi/ must not override the bundle
      } // lib.optionalAttrs (a.thinking != null) { defaultThinkingLevel = a.thinking; }
        // lib.optionalAttrs (a.tools.exclude != [ ]) { defaultTools = map (t: "-${t}") a.tools.exclude; }); }
    # The key is read from $FERRO_API_KEY, which the Run's unit is given (ticket 16), never stored here. Only an endpoint
    # of its own (with an `api`) needs its model declared; a bare baseUrl just proxies a built-in provider.
    { name = "models.json"; path = json "models.json" { providers.${provider} = { apiKey = "$FERRO_API_KEY"; }
        // lib.filterAttrs (_: v: v != null) { inherit (p) baseUrl api; }
        // lib.optionalAttrs (p.api != null) { models = [{ id = model; reasoning = !(builtins.elem a.thinking [ null "off" ]); }]; }; }; }
    { name = "skills"; path = pkgs.linkFarm "ferro-skills-${name}" skills; } # Pi discovers <agent dir>/skills/*/SKILL.md
    { name = "APPEND_SYSTEM.md"; path = pkgs.writeText "APPEND_SYSTEM.md" (prompt a + "\n"); }
  ]) agents
