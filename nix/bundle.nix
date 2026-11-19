# One read-only store path per Agent holding everything Pi needs except secrets. A Run gets a writable copy as Pi's
# agent directory (Pi locks and writes files in it, so the store path itself cannot be used), which Pi reads
# as settings.json, models.json and APPEND_SYSTEM.md (ticket 15 records the Pi 1.5.2 references).
{ pkgs, lib, agents, providers }:
let
  prompt = a: lib.concatMapStringsSep "\n\n" lib.trim
    (map builtins.readFile [ ./prompts/base.md ./prompts/${a.role}.md ] ++ lib.optional (a.prompt != "") a.prompt);
  json = name: v: pkgs.writeText name (builtins.toJSON v);
in
lib.mapAttrs (name: a:
  let
    provider = lib.head (lib.splitString "/" a.model);
    model = lib.concatStringsSep "/" (lib.tail (lib.splitString "/" a.model)); # ids may hold slashes
    p = providers.${provider} or { baseUrl = null; api = null; }; # an undeclared one is host.nix's assertion
  in
  pkgs.linkFarm "ferro-pi-${name}" [
    { name = "settings.json"; path = json "settings.json" ({
        defaultProvider = provider;
        defaultModel = model;
        enableInstallTelemetry = false;
        defaultProjectTrust = "never"; # a cloned repo's .pi/ must not override the bundle
      } // lib.optionalAttrs (a.thinking != null) { defaultThinkingLevel = a.thinking; }
        // lib.optionalAttrs (a.tools.exclude != [ ]) { defaultTools = map (t: "-${t}") a.tools.exclude; }); }
    # The key is read from $FERRO_API_KEY, which the Run's unit is given (ticket 16), never stored here. Only an endpoint
    # of its own (with an `api`) needs its model declared; a bare baseUrl just proxies a built-in provider.
    { name = "models.json"; path = json "models.json" { providers.${provider} = { apiKey = "$FERRO_API_KEY"; }
        // lib.filterAttrs (_: v: v != null) { inherit (p) baseUrl api; }
        // lib.optionalAttrs (p.api != null) { models = [{ id = model; reasoning = !(builtins.elem a.thinking [ null "off" ]); }]; }; }; }
    { name = "APPEND_SYSTEM.md"; path = pkgs.writeText "APPEND_SYSTEM.md" (prompt a + "\n"); }
  ]) agents
