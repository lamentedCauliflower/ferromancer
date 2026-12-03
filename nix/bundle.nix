# One read-only store path per Agent holding everything Pi needs except secrets. A Run gets a writable copy as Pi's
# agent directory (Pi locks and writes files in it, so the store path itself cannot be used), which Pi reads
# as settings.json, models.json and APPEND_SYSTEM.md (ticket 15 records the Pi 1.5.2 references), plus skills/ (discovered as <agent dir>/skills/*/SKILL.md) and the
# extensions as local Pi packages in settings.json (loaded as they are, nothing installed; ticket 17), plus the default set (ticket 18).
# `merger` is the Merger's name (or null): its Agent has the `resolve` skill beside its Role's.
# `webSearch` is whether a Brave key is configured (services.ferromancer.webSearch.apiKeyFile): without one the `web-search` default is left out.
{ pkgs, lib, agents, providers, operator, org, webSearch, merger }:
let
  prompt = a: lib.concatMapStringsSep "\n\n" lib.trim
    (map (f: builtins.replaceStrings [ "@operator@" "@org@" ] [ operator org ] (builtins.readFile f)) [ ./prompts/base.md ./prompts/${a.role}.md ] ++ lib.optional (a.prompt != "") a.prompt);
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
        ${lib.optionalString (e.npm ? patch) "patch -d $out -p1 < ${e.npm.patch}"}
      '';
    in pkgs.runCommand "pi-ext-checked" { nativeBuildInputs = [ pkgs.jq ]; passthru = { inherit fetched; }; } ''
      ! [ -e ${src}/package.json ] || jq -e '(.dependencies // {}) == {}' ${src}/package.json >/dev/null \
        || { echo "${src}: runtime dependencies are not supported in Pi extensions"; exit 1; }
      ln -s ${src} $out
    '';
  # The default extension set (ticket 18): `todo`, `web-search` and `subagent` are pinned npm packages (chosen in the ticket's notes; `subagent`
  # only with `subagent.enable`), `web-fetch` is Ferromancer's own, and MCP is Pi's built-in extension, so it needs no package, only `-builtin:mcp` to leave it out.
  defaultPackages = lib.mapAttrs (_: extension) {
    todo.npm = { name = "@ravshansbox/pi-todo"; version = "2.0.4"; hash = "sha256-4aCEbJMCp8PZW6RVj4ihAsi137BCrBz4vgmMnl+knug="; };
    web-search.npm = { name = "@zeldrisho/pi-web-search"; version = "0.15.2"; hash = "sha256-0ptTfw05BtmjI+etu6pcyOAWOV6jgPSab7ZVS3xTqX8="; };
    # Patched (ticket 95) so a child's usage is always in the tool result, where the backend counts it toward the cost cap.
    subagent.npm = { name = "@ravshansbox/pi-subagent"; version = "2.13.0"; hash = "sha256-/xzIgQCds33AuPQx37OqHDZb0HK0RNdWnseiR3KojYA="; patch = ./pi-subagent-no-background.patch; };
  } // { web-fetch = ./extensions/web-fetch; };
  # The `ferro` skill (ticket docs/04) is in every bundle, whatever the Agent's options: its glossary is the repo's, copied whole at build time.
  ferroSkill = { name = "ferro"; path = pkgs.runCommand "ferro-skill" { } "mkdir $out && cp ${./skills/ferro/SKILL.md} $out/SKILL.md && cp ${../GLOSSARY.md} $out/GLOSSARY.md"; };
  # The `coding-standards` skill (coding-standards 02) is in every bundle too, with every page of its directory beside its SKILL.md.
  codingStandardsSkill = skill { builtin = "coding-standards"; };
  json = name: v: pkgs.writeText name (builtins.toJSON v);
  # Each Role's default skills (ticket 47), ahead of the Agent's own `skills`; the planner's is ticket 48, the implementer's ticket 49, the reviewer's ticket 50.
  roleSkills = { owner = [ "grill-with-docs" "to-spec" "domain-modeling" ]; planner = [ "to-tickets" ]; implementer = [ "implement" "tdd" ]; reviewer = [ "review" ]; };
in
lib.mapAttrs (name: a:
  let
    provider = lib.head (lib.splitString "/" a.model);
    model = lib.concatStringsSep "/" (lib.tail (lib.splitString "/" a.model)); # ids may hold slashes
    p = providers.${provider} or { baseUrl = null; api = null; }; # an undeclared one is host.nix's assertion
    extensions = map extension a.extensions;
    defaults = lib.attrValues (removeAttrs defaultPackages (a.defaultExtensions.exclude ++ lib.optional (!webSearch) "web-search" ++ lib.optional (!a.subagent.enable) "subagent"));
    mcp = !(builtins.elem "mcp" a.defaultExtensions.exclude);
    skills = [ ferroSkill codingStandardsSkill ] ++ map skill (map (builtin: { inherit builtin; }) (roleSkills.${a.role} ++ lib.optional (merger == name) "resolve") ++ a.skills);
  in
  # `extensions` is for the checks, which build one on its own; `skillNames` is for the Config Mirror.
  { inherit extensions; skillNames = map (s: s.name) skills; } // pkgs.linkFarm "ferro-pi-${name}" [
    { name = "settings.json"; path = json "settings.json" ({
        defaultProvider = provider;
        defaultModel = model;
        enableInstallTelemetry = false;
        packages = defaults ++ extensions;
        defaultProjectTrust = "never"; # a cloned repo's .pi/ must not override the bundle
        # One provider-level retry, so that a `retry-after` past Pi's 60 s maximum fails with `Server requested <N>s retry delay`: the backend reads
        # it to pause an Agent that is out of usage until its usage resets (`supervisor::retry_after`). Without it Pi drops the header.
        retry.provider.maxRetries = 1;
      } // lib.optionalAttrs (a.thinking != null) { defaultThinkingLevel = a.thinking; }
        // lib.optionalAttrs (a.tools.exclude != [ ]) { defaultTools = map (t: "-${t}") a.tools.exclude; }
        // lib.optionalAttrs (!mcp) { extensions = [ "-builtin:mcp" ]; }); }
    { name = "mcp.json"; path = json "mcp.json" { mcpServers = a.mcpServers; }; } # Pi's built-in MCP client reads it; empty means no servers
    # The key is read from $FERRO_API_KEY, which the Run's unit is given (ticket 16), never stored here. Only an endpoint
    # of its own (with an `api`) needs its model declared; a bare baseUrl just proxies a built-in provider.
    { name = "models.json"; path = json "models.json" { providers.${provider} = { apiKey = "$FERRO_API_KEY"; }
        // lib.filterAttrs (_: v: v != null) { inherit (p) baseUrl api; }
        // lib.optionalAttrs (p.api != null) { models = [{ id = model; reasoning = !(builtins.elem a.thinking [ null "off" ]); }]; }; }; }
    { name = "skills"; path = pkgs.linkFarm "ferro-skills-${name}" skills; } # Pi discovers <agent dir>/skills/*/SKILL.md
    { name = "APPEND_SYSTEM.md"; path = pkgs.writeText "APPEND_SYSTEM.md" (prompt a + "\n"); }
  ]) agents
