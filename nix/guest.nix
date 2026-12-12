# Inside the Ferro: Gitea and the Ferromancer backend on Postgres behind nginx. Everything persistent lives under
# /state, which the host mounts from the state volume; the rest of the guest is wiped on restart.
{ lib, config, pkgs, ... }:
let
  cfg = config.ferromancer;
  gitea = config.services.gitea.package;
  # Non-secret config the backend reads at start.
  configFile = pkgs.writeText "ferromancer.json" (builtins.toJSON {
    operator = cfg.operator.username;
    inherit (cfg) org agents merger maxConcurrentRuns chatIdleSeconds runRetentionDays mirror;
    piCommand = cfg.pi.command;
    modelsFile = "${cfg.pi.models}";
  });
  # The Config Mirror's files (path to text): what Agents may know of their Ferro and of each Agent, never a key, a key file or a token.
  mirrorFiles = let
    list = xs: if xs == [ ] then "none" else lib.concatStringsSep ", " xs;
    usd = n: lib.head (builtins.match "([0-9]+(\\.[0-9]*[1-9])?)\\.?0*" (toString n)); # 2.5 and not 2.500000
  in {
    "AGENTS.md" = ''
      # Agents

      The Ferro's own values are in [ENVIRONMENT.md](ENVIRONMENT.md).

      ${lib.concatStringsSep "\n" (lib.mapAttrsToList (n: a: "- [${n}](agents/${n}.md), ${a.role}: ${a.description}") cfg.agents)}
    '';
    "ENVIRONMENT.md" = ''
      # Environment

      - Gitea root URL: ${cfg.rootUrl}. Start every link you write in an issue or comment with it, so the Operator can follow it.
      - Merger: ${if cfg.merger == null then "none" else "${cfg.merger}. It resolves the conflicts at the front of every Merge Queue."}
      - Org: ${cfg.org}. Every repository you work in is `${cfg.org}/<repo>`.
      - Concurrent Runs: ${toString cfg.maxConcurrentRuns}. Across all Agents; with that many Runs going, your next item waits for one to end.
      - Chat idle time: ${toString cfg.chatIdleSeconds} seconds. A chat Run ends after that long without a message and its Workspace is wiped, so push what must survive before you wait.
      - Transcript retention: ${toString cfg.runRetentionDays} days. Your transcript is deleted that long after your Run ends: comments and commits are what lasts.
      - State volume: ${toString cfg.stateSize} GiB. Every repository, comment and transcript lives in it, so keep large binaries out of git.
      - Workspaces volume: ${toString cfg.workspacesSize} GiB. The Workspaces of all running Runs share it (clones, build output, container images); when it is full, Runs fail on writes.
      - Nix store volume: ${toString cfg.nixStoreSize} GiB. What every Run builds or downloads with nix lands here, and garbage collection trims it, weekly and whenever a build finds under a tenth of it free; when it is full anyway, builds fail.
    '';
  } // lib.mapAttrs' (n: a: lib.nameValuePair "agents/${n}.md" ''
    # ${n}

    - Role: ${a.role}
    - Description: ${a.description}
    - Title: ${if a.title == null then "none" else a.title}
    - Merger: ${if cfg.merger == n then "yes, you resolve the conflicts at the front of every Merge Queue" else "no"}
    - Reports to: ${if a.reportsTo == null then "none" else a.reportsTo}
    - Model: ${a.model}
    - Thinking: ${if a.thinking == null then "Pi's default" else a.thinking}
    - Daily cost cap: ${if a.dailyCostCap == null then "none" else "${usd a.dailyCostCap} USD per UTC day. Past it your Run stops and you wait for the next UTC midnight."}
    - Run timeout: ${toString a.runTimeout} seconds. Then every process of your Run is killed, so push and comment before.
    - Concurrency: ${if a.maxConcurrentRuns == null then "none of its own, only the global cap of ${toString cfg.maxConcurrentRuns} Runs" else "${toString a.maxConcurrentRuns} Runs of this Agent at once, chat included. A Task Run over that waits for one to end; a chat message over it is refused."}
    - Chat: ${if a.chat.enable then "yes, the Operator can talk with this Agent" else "no, this Agent works from Gitea only"}
    - Skills: ${list bundles.${n}.skillNames}
    - Tools excluded: ${list a.tools.exclude}

    ## Prompt

    ${if a.prompt == "" then "(none of its own)" else a.prompt}
  '') cfg.agents;
  giteaPort = 3000; # a Run reaches it on its own loopback at this same port (pasta -T)
  mirrorPort = 5000; # the Docker Hub cache, likewise
  api = "http://127.0.0.1:${toString giteaPort}/api"; # what nginx forwards, minus the /gitea prefix
  ferroUrl = lib.removeSuffix "/gitea/" cfg.rootUrl; # where browsers reach the backend
  # Where bootstrap leaves the OAuth2 application's id and secret for the backend (the login, ticket 38).
  oauthFile = "/state/ferromancer-oauth/app.json";
  # Where bootstrap leaves the Operator's access token for the backend (ticket 65): all the backend's Gitea calls use it. A file next to the OAuth
  # one, not a database row: bootstrap runs as the gitea user, which cannot write Ferromancer's database, and the token must exist before the backend works.
  tokenFile = "/state/ferromancer-oauth/admin-token";
  # Where bootstrap leaves the HMAC secret of Gitea's system webhook for the backend (ticket 31), made once like the token (a lost file means a new secret and webhook).
  hookSecretFile = "/state/ferromancer-oauth/webhook-secret";
  backendPort = 8080; # what FERRO_LISTEN defaults to, and where nginx and the webhook go
  # What the backend does as the Operator: Agents (write:admin, and write:user for their tokens), teams (write:organization), repos, protection
  # and the mirror (write:repository), Escalations (write:issue). Sorted, as the token list shows them.
  tokenScopes = [ "write:admin" "write:issue" "write:organization" "write:repository" "write:user" ];
  # Idempotent: converges the Operator admin (and its password), its `ferromancer` access token, the (private) org and the UI's OAuth2 application. Runs as the gitea user.
  # ponytail: the password is briefly in the gitea CLI argv (no file option); email/admin-flag drift is not repaired. Only the CLI uses the
  # password: every API call is made by token, so two-factor auth on the Operator breaks nothing.
  bootstrap = pkgs.writeShellApplication {
    name = "ferromancer-bootstrap";
    runtimeInputs = [ pkgs.curl pkgs.jq pkgs.postgresql gitea ];
    text = ''
      until curl -sf ${api}/healthz >/dev/null; do sleep 1; done
      pw=$(cat "$CREDENTIALS_DIRECTORY/operator-password")
      gitea admin user create --admin --must-change-password=false \
        --username ${lib.escapeShellArg cfg.operator.username} --email ${lib.escapeShellArg cfg.operator.email} --password "$pw" \
        || gitea admin user change-password --must-change-password=false \
        --username ${lib.escapeShellArg cfg.operator.username} --password "$pw"
      # The token is the Basic "password" (and curl -K - keeps it out of argv): Gitea's tokens API takes no `token` header, only Basic, which a token passes too.
      call() { printf 'user = "%s:%s"\n' ${lib.escapeShellArg cfg.operator.username} "$(cat ${tokenFile})" | curl -sS -K - -H 'Content-Type: application/json' "$@"; }
      # Gitea shows a token's secret once, so the file's is reused only while it works and its token has exactly the scopes. Otherwise the token of that
      # name is dropped (in Gitea's database: with the secret lost, no API call can) and made again by the CLI, which needs no password, so no 2FA code.
      scopes=${lib.escapeShellArg (builtins.toJSON tokenScopes)}
      if ! { [ -s ${tokenFile} ] && call -f ${api}/v1/users/${lib.escapeShellArg cfg.operator.username}/tokens \
          | jq -e --argjson s "$scopes" '[.[] | select(.name == "ferromancer")] | length == 1 and (.[0].scopes | sort) == $s' >/dev/null; }; then
        psql -h /run/postgresql -d gitea -qAt -v op=${lib.escapeShellArg cfg.operator.username} <<<"delete from access_token where name = 'ferromancer' and uid = (select id from \"user\" where lower_name = lower(:'op'))"
        # Group ferromancer (the directory is setgid) reads it, nobody else.
        (umask 037; gitea admin user generate-access-token --raw --username ${lib.escapeShellArg cfg.operator.username} --token-name ferromancer \
          --scopes "$(jq -r 'join(",")' <<<"$scopes")" >${tokenFile}.new)
        mv ${tokenFile}.new ${tokenFile}
      fi
      # Gitea's system webhook (ticket 31): wakes the backend's sweep early on an assignment, a review request or a new repository, and nothing else, as the sweep stays the truth (ADR 0004).
      # Loopback only (nginx does not proxy it; Gitea's security.ALLOWED_HOST_LIST allows it). Gitea never shows a webhook's secret again, so a hook is kept only while the secret file
      # exists, and changed only when it differs: one with a lost secret goes, then a new secret and hook are made.
      hookUrl=http://127.0.0.1:${toString backendPort}/api/hooks/gitea
      hookEvents='["issue_assign","pull_request_assign","pull_request_review_request","repository"]'
      hooks() { call -f "${api}/v1/admin/hooks?limit=50"; }
      unhook() { for id in $(hooks | jq '.[] | select(.name == "ferromancer") | .id'); do call -f -o /dev/null -X DELETE ${api}/v1/admin/hooks/"$id"; done; }
      if [ ! -s ${hookSecretFile} ]; then
        unhook
        # Group ferromancer (the directory is setgid) reads it, nobody else.
        (umask 037; od -An -N24 -tx1 /dev/urandom | tr -d ' \n' >${hookSecretFile}.new)
        mv ${hookSecretFile}.new ${hookSecretFile}
      fi
      if ! hooks | jq -e --arg u "$hookUrl" --argjson e "$hookEvents" \
          '[.[] | select(.name == "ferromancer")] | length == 1 and (.[0] | .active and .config.url == $u and .config.content_type == "json" and (.events | sort) == ($e | sort))' >/dev/null; then
        unhook
        call -f -o /dev/null -d "$(jq -n --arg u "$hookUrl" --arg s "$(cat ${hookSecretFile})" --argjson e "$hookEvents" \
          '{type: "gitea", name: "ferromancer", active: true, events: $e, config: {url: $u, content_type: "json", secret: $s, is_system_webhook: "true"}}')" ${api}/v1/admin/hooks
      fi
      if [ "$(call -o /dev/null -w '%{http_code}' ${api}/v1/orgs/${lib.escapeShellArg cfg.org})" = 404 ]; then
        call -f -o /dev/null -d ${lib.escapeShellArg (builtins.toJSON { username = cfg.org; visibility = "private"; })} ${api}/v1/orgs
      fi
      # An org made public by an earlier Ferro is switched.
      case $(call -f ${api}/v1/orgs/${lib.escapeShellArg cfg.org}) in
        *'"visibility":"private"'*) ;;
        *) call -f -o /dev/null -X PATCH -d '{"visibility":"private"}' ${api}/v1/orgs/${lib.escapeShellArg cfg.org} ;;
      esac
      # The UI's login. Gitea shows an application's secret once, so one that is missing from the file (or has a stale
      # redirect URI) is replaced, and an intact one is left alone.
      uri=${lib.escapeShellArg "${ferroUrl}/auth/callback"}
      apps=$(call -f ${api}/v1/user/applications/oauth2)
      if [ "$(jq --arg u "$uri" '[.[] | select(.name == "ferromancer" and .redirect_uris == [$u])] | length' <<<"$apps")" != 1 ] || [ ! -s ${oauthFile} ]; then
        for id in $(jq '.[] | select(.name == "ferromancer") | .id' <<<"$apps"); do
          call -f -o /dev/null -X DELETE ${api}/v1/user/applications/oauth2/"$id"
        done
        # Group ferromancer (the directory is setgid) reads it, nobody else.
        (umask 037; call -f -d "$(jq -n --arg u "$uri" '{name: "ferromancer", confidential_client: true, redirect_uris: [$u]}')" ${api}/v1/user/applications/oauth2 >${oauthFile}.new)
        mv ${oauthFile}.new ${oauthFile}
      fi
    '';
  };
  bundles = import ./bundle.nix { inherit pkgs lib; inherit (cfg) agents providers merger; operator = cfg.operator.username; inherit (cfg) org; webSearch = cfg.webSearchKeyFile != null; };
  # What ferro-run knows of each Agent: its bundle and its provider's key file (in the share). An undeclared provider is host.nix's assertion.
  agentCases = lib.concatStringsSep "\n" (lib.mapAttrsToList (n: b:
    let key = (cfg.providers.${lib.head (lib.splitString "/" cfg.agents.${n}.model)} or { apiKeyFile = ""; }).apiKeyFile;
    in "${lib.escapeShellArg n}) bundle=${b} keyfile=${lib.escapeShellArg key} timeout=${toString cfg.agents.${n}.runTimeout} ;;") bundles);
  poolUsers = lib.genList (i: "pool${toString (i + 1)}") cfg.maxConcurrentRuns;
  # The Rust build cache every Run shares (ferro-run): on the Workspaces volume, so it fills that and never Gitea's or Postgres's, and emptied
  # with it at boot. ponytail: sccache's default 10 GiB bound, out of the volume's 40; an option if a Ferro needs another.
  sccacheDir = "/state/workspaces/sccache";
  # Two things keep sccache's disk cache to one user, both patched: it writes each entry 0600, which no default ACL widens (the patch creates it
  # 0666, so the directory's ACL decides), and it bumps an entry's times on every read and fails the read when it cannot, which it cannot on
  # a file another pool user wrote (the bump is best effort). ponytail: a hit on another user's entry leaves it as old as it was, so the LRU
  # may evict it early.
  sccache = pkgs.sccache.overrideAttrs (o: { patches = (o.patches or [ ]) ++ [ ./sccache-shared-cache.patch ]; });
  # Fixed uids (ticket 75), so the firewall below names the pool users by number and its build-time check can run. NixOS keeps system users in 400-999, accounts
  # in 1000-29999, the nixbld users in 30000-31000, systemd's DynamicUser in 61184-65519 and the auto subuid ranges from 100000 up: 40001 and above, one per
  # pool user, collides with none of them (a clash with another declared user is NixOS's own assertion).
  poolUid = n: 40000 + n;
  # The Run's own Podman (ticket 20), started inside its namespaces so it ends with the unit: `docker` and `docker compose`
  # talk to this service through CONTAINER_HOST and DOCKER_HOST. There is no user systemd session, hence cgroupfs and the file events logger.
  # Podman keeps its images and layers in the Workspace's `containers` directory on the Workspaces volume (FERRO_CONTAINERS, wiped by ferro-run after
  # the unit), and its runtime state (sockets, locks, networks) in the Run's runtime directory, which goes with the unit. That leaves the home and /dev/shm clean (the file lock).
  # It stays the Run's parent (not an exec) to take the containers and the service down when Pi ends.
  # `/run/systemd` is masked in runNs, or aardvark-dns looks for a user scope bus (spike 02).
  podmanService = pkgs.writeShellScript "ferro-run-podman" ''
    export CONTAINERS_CONF=$XDG_RUNTIME_DIR/containers.conf CONTAINERS_STORAGE_CONF=$XDG_RUNTIME_DIR/storage.conf
    cat > "$CONTAINERS_CONF" <<EOF
    [engine]
    cgroup_manager="cgroupfs"
    events_logger="file"
    lock_type="file"
    [network]
    network_config_dir="$XDG_RUNTIME_DIR/networks"
    EOF
    printf '[storage]\ndriver="overlay"\ngraphroot="%s"\n' "$FERRO_CONTAINERS" > "$CONTAINERS_STORAGE_CONF"
    export DOCKER_HOST=unix://$XDG_RUNTIME_DIR/podman.sock
    XDG_CONFIG_HOME=$XDG_RUNTIME_DIR/config podman system service --time=0 "$DOCKER_HOST" >"$XDG_RUNTIME_DIR/podman.log" 2>&1 &
    svc=$!
    for _ in $(seq 100); do [ -S "$XDG_RUNTIME_DIR/podman.sock" ] && break; sleep 0.1; done
    # Pi runs as the pool user, not as root: Podman needs uid 0 of the Run's namespace, but tools refuse root (initdb, so devenv's
    # services.postgres and with it `devenv test`). A user namespace nested in the Run's maps the pool user's own uid onto that uid 0, so
    # Pi holds no capability, and its `docker` and `podman` go to the service (CONTAINER_HOST): a local Podman needs that root.
    env -u _CONTAINERS_USERNS_CONFIGURED -u _CONTAINERS_ROOTLESS_UID -u _CONTAINERS_ROOTLESS_GID CONTAINER_HOST="$DOCKER_HOST" \
      ${pkgs.util-linux}/bin/unshare --user --map-user="$_CONTAINERS_ROOTLESS_UID" --map-group="$_CONTAINERS_ROOTLESS_GID" -- "$@" && status=0 || status=$?
    # Containers a Run leaves running ignore the unit's SIGTERM: they would hold the stop for TimeoutStopSec.
    podman rm -fa -t 0 >/dev/null 2>&1 || true
    kill $svc
    exit $status
  '';
  # Every Run starts in its own user, mount and network namespaces (spike 02's recipe, as the pool user): the netns is a
  # bind mount that goes with the mount namespace, and pasta (no auto-forwarding, no route to the guest's loopback)
  # gives it the internet and two forwards, Gitea and the Docker Hub cache, on the Run's own loopback. Pasta sits in the unit's cgroup, so it
  # ends with the unit. Inside, uid 0 is the pool user (Podman's; Pi is back to the pool user's own uid, in podmanService) and its subuid range maps to 1..65536. The netns file must not be
  # named `netns`: rootless Podman keeps its containers' network namespaces in a directory of that name.
  # The mask on /run/systemd hides the file /etc/resolv.conf points to (resolved's stub), so a resolver that reads it itself (Nix's curl fetching a
  # `github:` input, Go) finds no nameserver and a Run cannot resolve a name: the guest's upstream resolv.conf is put there instead, copied before the mask.
  # /var/tmp is `containers/tmp` on the Workspaces volume, not the unit's private one in the guest's RAM: a build sent to the service stages its
  # context and two copies of each layer it commits there (in /var/tmp itself, whatever TMPDIR says), and so does what Pi writes there.
  runNs = pkgs.writeShellScript "ferro-run-ns" ''
    export _CONTAINERS_USERNS_CONFIGURED=done _CONTAINERS_ROOTLESS_UID=$(${pkgs.coreutils}/bin/id -u) _CONTAINERS_ROOTLESS_GID=$(${pkgs.coreutils}/bin/id -g)
    exec ${pkgs.util-linux}/bin/unshare --user --map-root-user --map-auto --mount -- ${pkgs.runtimeShell} -ec '
      dns=$(${pkgs.coreutils}/bin/cat /run/systemd/resolve/resolv.conf 2>/dev/null || true)
      ${pkgs.util-linux}/bin/mount -t tmpfs none /run/systemd
      ${pkgs.coreutils}/bin/mkdir "$FERRO_CONTAINERS/tmp"; ${pkgs.util-linux}/bin/mount --bind "$FERRO_CONTAINERS/tmp" /var/tmp
      if [ -n "$dns" ]; then ${pkgs.coreutils}/bin/mkdir /run/systemd/resolve; echo "$dns" > /run/systemd/resolve/stub-resolv.conf; fi
      NS=$XDG_RUNTIME_DIR/pasta-ns; touch "$NS"
      ${pkgs.util-linux}/bin/unshare --net="$NS" true
      ${pkgs.passt}/bin/pasta --config-net -t none -u none -U none --no-map-gw -T ${toString giteaPort},${toString mirrorPort} --netns "$NS" >/dev/null
      exec ${pkgs.util-linux}/bin/nsenter --net="$NS" -- ${podmanService} "$@"' sh "$@"
  '';
  # Gives the Run its Agent's bundle as a writable copy (Pi locks and writes files in its agent directory), then runs
  # the rest. It lives in the Run's runtime directory, which goes with the unit and keeps the home clean.
  # A Chat Run's Chat Memory (ticket 57) arrives as the credential `memory` (ferro-run only passes it to a Chat Run, and only when
  # it is not empty): appended to the copy's system prompt, after the Agent's own, under a heading. A Task Run has none.
  # The provider key arrives as a systemd credential (only the unit's user reads it) and is exported only now, so it
  # is in no unit property, argv or file, just the environment of the processes that follow, which Pi's models.json reads.
  withBundle = pkgs.writeShellScript "ferro-run-bundle" ''
    ${pkgs.coreutils}/bin/cp -rL --no-preserve=mode "$1" "$XDG_RUNTIME_DIR/pi-agent"
    shift
    if [ -s "$CREDENTIALS_DIRECTORY/memory" ]; then
      { printf '\n# Chat Memory\n\nYour notes from earlier Conversations with the Operator, saved with the `memory` tool:\n\n'
        ${pkgs.coreutils}/bin/cat "$CREDENTIALS_DIRECTORY/memory"; } >> "$XDG_RUNTIME_DIR/pi-agent/APPEND_SYSTEM.md"
    fi
    FERRO_API_KEY=$(${pkgs.coreutils}/bin/cat "$CREDENTIALS_DIRECTORY/provider-key") || exit 1
    export FERRO_API_KEY
    # The default `web_search` tool (ticket 18) is in the bundle only when a Brave key is configured; it is read from the environment.
    if [ -s "$CREDENTIALS_DIRECTORY/web-search-key" ]; then
      BRAVE_SEARCH_API_KEY=$(${pkgs.coreutils}/bin/cat "$CREDENTIALS_DIRECTORY/web-search-key") || exit 1
      export BRAVE_SEARCH_API_KEY
    fi
    exec "$@"
  '';
  # Root-owned; the backend's only way to start or stop a Run unit (ticket 69).
  # A Workspace is /state/workspaces/<pool user>/{home,containers} on the Workspaces volume, a disk of its own (a Run's clone and images
  # must not live in the guest's RAM), created empty before the unit and removed, as root, after it: not by the unit,
  # whose TimeoutStopSec would cut a large wipe short (ticket 83). Recipe proven in spike 02.
  runHelper = pkgs.writeShellApplication {
    name = "ferro-run";
    runtimeInputs = [ pkgs.systemd pkgs.coreutils pkgs.util-linux ];
    text = ''
      # Sets bundle, keyfile and timeout (seconds) for an Agent: the backend only ever names the Agent, never a path or a limit.
      pick() {
        bundle="" keyfile="" timeout=""
        case $1 in
          ${agentCases}
          *) return 64 ;;
        esac
      }
      # Stops the Run units still alive, as a pool user's ($1) or, with no argument, all of them. A unit outlives its `start` when the backend is
      # killed: systemd-run --wait dying does not stop it, and no trap runs on SIGKILL. Ferromancer stops them all at startup (ticket 35);
      # `start` stops its own user's before it wipes, so two Runs never share a uid and a wipe never runs under a live Run.
      reap() {
        local u
        for u in $(systemctl list-units --plain --no-legend --state=active,activating,deactivating 'ferro-run-*.service' | cut -d' ' -f1); do
          if [ -z "''${1:-}" ] || [ "$(systemctl show -p User --value "$u")" = "''${1:-}" ]; then systemctl stop "$u" || true; fi
        done
      }
      verb=$1 id=''${2:-}
      if [ "$verb" = stop-all ]; then
        [ $# = 1 ] || exit 64
        reap
        exit 0
      fi
      # Whether the Agent's provider key file is in the share and not empty (only root reads it).
      if [ "$verb" = check-key ]; then
        pick "$id" || exit 64
        [ -s "$keyfile" ]
        exit 0
      fi
      [[ $id =~ ^[0-9]+$ ]] || exit 64
      case $verb in
        # A stop (the timeout's, a failed Run's, and the Operator's cancel) kills the whole cgroup: SIGTERM, then SIGKILL after
        # TimeoutStopSec (set on the unit below), so a container that ignores SIGTERM cannot hold a Run for 90 s.
        stop) exec systemctl stop "ferro-run-$id.service" ;;
        start)
          user=$3 agent=$4
          case $user in ${lib.concatStringsSep "|" poolUsers}) ;; *) exit 64 ;; esac
          pick "$agent" || exit 64
          shift 4
          # A Chat Run (`chat <Conversation id>`) is given that Conversation's directory, nothing else of the state volume: the
          # id is checked as a number, and the path is built here. Pi's session file lives in it, so it outlasts the Run's
          # Workspace. The directory is the pool user's for the Run only (owner while it lasts, the backend's before and after).
          # Pi's working directory is /workspace, the home under a name that is the same for every pool user: Pi records it in
          # the session file and resumes in it, and the next Run may get another user.
          ws=/state/workspaces/$user
          where=(-p "WorkingDirectory=$ws/home")
          # Pi's extra arguments. Only a Chat Run's Pi is given ask_operator and memory (`-e`), so a Task Run has no such tools (tickets 55, 57).
          extra=()
          if [ "''${1:-}" = chat ]; then
            [[ ''${2:-} =~ ^[0-9]+$ ]] || exit 64
            dir=/state/ferromancer/conversations/$2
            install -d -m 0700 -o ferromancer -g ferromancer "$dir"
            where=(-p WorkingDirectory=/workspace -p "BindPaths=$dir:/conversation $ws/home:/workspace"
                   -p "ExecStartPre=+${pkgs.coreutils}/bin/chown -R $user $dir" -p "ExecStopPost=+${pkgs.coreutils}/bin/chown -R ferromancer:ferromancer $dir")
            extra=(-e ${./extensions/ask-operator} -e ${./extensions/memory})
            # The Agent's Chat Memory, if it has any: the unit gets a private copy (only the backend writes the file), the pool user reads no other.
            if [ -s "/state/ferromancer/memory/$agent.md" ]; then where+=(-p "LoadCredential=memory:/state/ferromancer/memory/$agent.md"); fi
            shift 2
          fi
          [ "''${1:-}" = -- ] || exit 64
          shift
          # systemd expands `%` specifiers and `$` variables in a command line, so no argument may carry either unescaped.
          args=("''${@//%/%%}")
          args=("''${args[@]//\$/\$\$}" "''${extra[@]}")
          # One start per pool user at a time: the lock is held until the wipe is done, so the next Run on this user starts
          # after it. The wipe stays inside the Workspace: the user is one of the pool's (checked above), /state/workspaces
          # is root's alone to change, and rm does not follow symlinks. Subuid-owned layers are plain files to root. It runs
          # before the Run too, for what a crash left, and first stops any unit of this user still alive (also on SIGTERM, when the backend stops under a Run). Unlike a unit's ExecStopPost it is bounded by nothing but the disk.
          # The Brave key, when one is configured and not empty (only root reads it): the unit gets a private copy (an empty file leaves `web_search` failing for want of a key).
          web=()
          ${lib.optionalString (cfg.webSearchKeyFile != null) ''
            if [ -s ${lib.escapeShellArg cfg.webSearchKeyFile} ]; then web=(-p "LoadCredential=web-search-key:"${lib.escapeShellArg cfg.webSearchKeyFile}); fi
          ''}
          exec {lock}>"/run/ferro-run-$user.lock"
          flock "$lock"
          wipe() { reap "$user"; rm -rf --one-file-system "$ws"; }
          trap wipe EXIT
          wipe
          install -d -m 0700 -o "$user" "$ws" "$ws/home" "$ws/containers" "$ws/cargo"
          # Rust builds share one sccache across Runs: without it every Run, its Workspace empty, compiles every dependency again (20 min
          # and more on a small Ferro). sccache keys a compile by its working directory, which for a registry crate is under CARGO_HOME, so
          # CARGO_HOME is /cargo in every Run (the Workspace's own `cargo`, gone with it) and the same crate hits whichever pool user built it.
          systemd-run --system --quiet --pipe --wait --collect --unit="ferro-run-$id.service" --slice=ferro-runs.slice \
            -p "User=$user" -p Delegate=yes -p "RuntimeDirectory=$user" "''${where[@]}" \
            -p "BindPaths=$ws/cargo:/cargo" -E CARGO_HOME=/cargo -E RUSTC_WRAPPER=${sccache}/bin/sccache -E SCCACHE_DIR=${sccacheDir} \
            -p "LoadCredential=provider-key:$keyfile" "''${web[@]}" \
            -p "RuntimeMaxSec=$timeout" -p KillMode=control-group -p TimeoutStopSec=5 \
            -p PrivateTmp=yes -p PrivateIPC=yes -p TemporaryFileSystem=/dev/shm:mode=1777 \
            -E "HOME=$ws/home" -E "FERRO_CONTAINERS=$ws/containers" -E "XDG_RUNTIME_DIR=/run/$user" -E PATH=/run/wrappers/bin:/run/current-system/sw/bin -E NIX_REMOTE=daemon \
            -E "PI_CODING_AGENT_DIR=/run/$user/pi-agent" -E PI_TELEMETRY=0 -E PI_OFFLINE=1 -E PI_SKIP_VERSION_CHECK=1 \
            -- ${withBundle} "$bundle" ${runNs} "''${args[@]}" ;;
        *) exit 64 ;;
      esac
    '';
  };
in
{
  options.ferromancer.rootUrl = lib.mkOption {
    type = lib.types.str;
    default = "http://localhost/gitea/";
    description = "Public URL of Gitea, sub-path included. Set by the host module.";
  };
  options.ferromancer.org = lib.mkOption {
    type = lib.types.str;
    default = "ferro";
    description = "Gitea organisation that holds the Ferro's repositories.";
  };
  options.ferromancer.operator = {
    username = lib.mkOption { type = lib.types.str; };
    email = lib.mkOption { type = lib.types.str; };
    passwordFile = lib.mkOption {
      type = lib.types.str; # a string, never a path: it must not be copied into the Nix store
      description = "Guest path of a file holding the Operator's Gitea password. Only the bootstrap unit can read it.";
    };
  };
  options.ferromancer.agents = lib.mkOption {
    default = { };
    description = "The Agents; each becomes a Gitea Bot account.";
    type = lib.types.attrsOf (import ./agent.nix { inherit lib; });
  };
  options.ferromancer.providers = lib.mkOption {
    default = { };
    description = "Model providers. A Run's unit is handed its Agent's provider key file as a credential (ferro-run); the backend never holds one.";
    type = lib.types.attrsOf (lib.types.submodule {
      options.apiKeyFile = lib.mkOption { type = lib.types.str; }; # a string, never a path: no store copy
      options.baseUrl = lib.mkOption { type = lib.types.nullOr lib.types.str; default = null; };
      options.api = lib.mkOption { type = lib.types.nullOr lib.types.str; default = null; };
    });
  };
  options.ferromancer.webSearchKeyFile = lib.mkOption {
    type = lib.types.nullOr lib.types.str; # a string, never a path: no store copy
    default = null;
    description = "A Brave Search API key file in the share. ferro-run hands it to each Run as the credential `web-search-key`, exported as BRAVE_SEARCH_API_KEY; without one (null) the bundles have no `web_search` tool.";
  };
  options.ferromancer.maxConcurrentRuns = lib.mkOption {
    type = lib.types.ints.positive;
    default = 4;
    description = "Global cap on concurrent Runs; also the number of Workspace pool users (pool1..poolN).";
  };
  options.ferromancer.chatIdleSeconds = lib.mkOption {
    type = lib.types.ints.positive;
    default = 15 * 60;
    description = "How long a Chat Run waits for the next message before it ends (see the host option of the same name).";
  };
  options.ferromancer.stateSize = lib.mkOption {
    type = lib.types.ints.positive;
    default = 10;
    description = "GiB of the state volume, for the Config Mirror only: the host module creates the volume (see the host option `vm.stateSize`).";
  };
  options.ferromancer.workspacesSize = lib.mkOption {
    type = lib.types.ints.positive;
    default = 40;
    description = "GiB of the Workspaces volume, for the Config Mirror only (see the host option `vm.workspacesSize`).";
  };
  options.ferromancer.nixStoreSize = lib.mkOption {
    type = lib.types.ints.positive;
    default = 20;
    description = "GiB of the Nix store volume, for the Config Mirror only (see the host option `vm.nixStoreSize`).";
  };
  options.ferromancer.merger = lib.mkOption {
    type = lib.types.nullOr lib.types.str;
    default = null;
    description = "The Merger's name, for the Config Mirror only (see the host option of the same name).";
  };
  options.ferromancer.mirror = lib.mkOption {
    type = lib.types.attrsOf lib.types.str;
    internal = true;
    readOnly = true;
    default = mirrorFiles;
    description = "The Config Mirror's files, path to text; the flake's checks read it.";
  };
  options.ferromancer.runRetentionDays = lib.mkOption {
    type = lib.types.ints.positive;
    default = 30;
    description = "Days a finished Run's session file (its transcript) is kept; the Run row is kept forever (see the host option of the same name).";
  };
  options.ferromancer.runBlockedAddresses = lib.mkOption {
    type = lib.types.listOf lib.types.str;
    default = [ ];
    description = "Addresses outside the guest that Runs must not reach: the hypervisor's gateway, which can forward to the host's loopback. Set by the host module.";
  };
  options.ferromancer.runDnsAddresses = lib.mkOption {
    type = lib.types.listOf lib.types.str;
    default = [ ];
    description = "The resolvers the guest resolves names through, in a private range: Runs reach their port 53 and nothing else of them. Set by the host module.";
  };
  options.ferromancer.runAllowedAddresses = lib.mkOption {
    type = lib.types.listOf lib.types.str;
    default = [ ];
    description = "Addresses or ranges in the private ranges that Runs may reach (see the host option of the same name).";
  };
  options.ferromancer.pi.package = lib.mkOption {
    type = lib.types.package;
    default = pkgs.pi-coding-agent; # pinned by flake.lock; the pi-pin check ties src/pi.rs to its version
    description = "The Pi a Run executes.";
  };
  options.ferromancer.pi.command = lib.mkOption {
    type = lib.types.listOf lib.types.str;
    default = [ "${cfg.pi.package}/bin/pi" "--mode" "rpc" "--no-session" ];
    description = "What a Run executes: the pinned Pi (the fake Pi in tests). `--no-session` keeps Pi's own session files out of the Workspace; the backend's runs_dir transcript is the record. Each Run is given its Agent's bundle (ticket 15) and key.";
  };
  options.ferromancer.pi.models = lib.mkOption {
    type = lib.types.path;
    # Pi's built-in model ids per provider, read from its own catalogue, offline. A provider with an endpoint of its own
    # (an `api`) is null: the Agent's model is declared in its bundle's models.json, so it is known by construction.
    default = pkgs.runCommand "pi-models.json" { } ''
      ${pkgs.nodejs}/bin/node --input-type=module -e '
        import { MODELS } from "${cfg.pi.package}/lib/node_modules/pi-monorepo/node_modules/@earendil-works/pi-ai/dist/models.generated.js";
        const known = Object.fromEntries(Object.entries(MODELS).map(([p, m]) => [p, Object.keys(m)]));
        console.log(JSON.stringify({ ...known, ...JSON.parse(process.argv[1]) }))' '${builtins.toJSON (lib.mapAttrs (_: _: null) (lib.filterAttrs (_: p: p.api != null) cfg.providers))}' > $out
    '';
    description = "JSON file of provider to the model ids it knows (null: not checked); an Agent whose model is not listed is unhealthy.";
  };
  options.ferromancer.package = lib.mkOption {
    type = lib.types.package;
    description = "The Ferromancer backend binary. Set by the host module.";
  };

  config = {
    services.postgresql = {
      enable = true;
      dataDir = "/state/postgres";
      # Unix socket only: Runs reach the gateway through pasta, so TCP here would expose it.
      enableTCPIP = false;
      settings.listen_addresses = lib.mkForce "";
      ensureDatabases = [ "ferromancer" ];
      ensureUsers = [{ name = "ferromancer"; ensureDBOwnership = true; }];
    };

    # Rootless Podman for the pool users (ticket 20): the build with ticket 60's fix, `docker` as its alias, compose as `docker-compose`.
    virtualisation.podman = { enable = true; dockerCompat = true; package = import ./podman.nix pkgs.podman; };
    # Docker Hub through one pull-through cache (the registry's proxy mode): a Run's own images go with its Workspace, so without it every
    # Run pulled the same images again. It is on the Workspaces volume, emptied at boot like the rest of it, and the proxy drops what nobody
    # pulled for a week. Other registries are pulled direct.
    services.dockerRegistry = {
      enable = true;
      port = mirrorPort;
      storagePath = "/state/workspaces/registry";
      extraConfig.proxy.remoteurl = "https://registry-1.docker.io";
    };
    systemd.services.docker-registry.unitConfig.RequiresMountsFor = "/state/workspaces";
    virtualisation.containers.registries.settings.registry = [
      { prefix = "docker.io"; location = "docker.io"; mirror = [ { location = "127.0.0.1:${toString mirrorPort}"; insecure = true; } ]; }
    ];
    environment.systemPackages = [ pkgs.docker-compose pkgs.passt pkgs.devenv (pkgs.callPackage ./gitea-cli.nix { }) ]; # `gt` for the Agents (ticket 89); the gitea-cli package, so never nixpkgs' USB `gt`. devenv and nix (always there) for the Runs (ticket 21)

    # Nix for the Runs (ticket 21). A Run is an unprivileged user on the guest's own nix-daemon (NIX_REMOTE=daemon, ferro-run) and
    # never a trusted one, so it cannot set sandbox, substituters or keys itself: the daemon-wide ones below are all it gets.
    # cache.nixos.org is NixOS's default; devenv's cache is added here, where devenv's own request for it (a client setting) would be ignored.
    nix.settings = {
      sandbox = true; # builds a Run asks for run as nixbld users in the daemon's sandbox
      experimental-features = [ "nix-command" "flakes" ];
      substituters = [ "https://devenv.cachix.org" ];
      trusted-public-keys = [ "devenv.cachix.org-1:w1cLUi8dv3hnoSPGAuibQv+f9TZLr6cv/Hm9XgU50cw=" ];
      # A build that finds under a tenth of the store volume free collects garbage first, until a quarter is: Runs that build a lot (a VM
      # image per commit) would otherwise fill it well before the weekly collection below.
      min-free = cfg.nixStoreSize * 1024 * 1024 * 1024 / 10;
      max-free = cfg.nixStoreSize * 1024 * 1024 * 1024 / 4;
    };
    # What no Run roots (its `result` and `.devenv/gc` links go with its Workspace) is collected, so the caches live at most a week;
    # what a live Run holds is safe: its links are indirect roots the root GC follows into the Workspace, and the processes it runs
    # are runtime roots (/proc).
    nix.gc = { automatic = true; dates = "weekly"; options = "--delete-older-than 14d"; };

    # The Nix database goes with the store volume (ticket 21): microvm.nix keeps /nix/var/nix/db in RAM, so a path built into the writable overlay
    # would be forgotten after a restart and the next GC would unlink it. A sysinit unit — the default dependencies would put it after basic.target,
    # which is after the daemon socket it must precede — wanted by sysinit.target and not by the daemon alone, so root using Nix directly (no
    # NIX_REMOTE=daemon) finds the same database. microvm.nix loads the closure from `boot.postBootCommands`, which may run either side of this,
    # hence the second load. A host without the volume has nothing to keep and leaves the database alone.
    systemd.services.ferromancer-nix-db = {
      description = "Keep the Nix database on the store volume";
      wantedBy = [ "sysinit.target" ];
      before = [ "sysinit.target" "shutdown.target" "nix-daemon.service" "nix-daemon.socket" "nix-gc.service" ];
      conflicts = [ "shutdown.target" ];
      unitConfig = {
        DefaultDependencies = false;
        RequiresMountsFor = "/nix/.rw-store";
      };
      path = [ config.nix.package ];
      serviceConfig = { Type = "oneshot"; RemainAfterExit = true; };
      script = ''
        [ -d /nix/.rw-store ] || exit 0
        mkdir -p /nix/.rw-store/db /nix/var/nix
        [ -L /nix/var/nix/db ] || rm -rf /nix/var/nix/db
        ln -sfn /nix/.rw-store/db /nix/var/nix/db
        if [[ "$(cat /proc/cmdline)" =~ regInfo=([^ ]*) ]]; then nix-store --load-db < "''${BASH_REMATCH[1]}"; fi
      '';
    };

    programs.git.enable = true; # Task Runs clone their repo (seeded by the supervisor) and Agents use git
    # Gitea hands out clone URLs under its root URL, which a Run cannot reach: git (clone, fetch, push) goes to Gitea on the Run's
    # own loopback instead (ticket 90). `gt repo clone` still refuses (the instance itself would have to be the root URL, and a
    # listener there is a new path to nginx and so to the backend, ticket 73), so skills `git clone` the `clone_url`.
    programs.git.config.url."http://127.0.0.1:${toString giteaPort}/".insteadOf = cfg.rootUrl;

    # Nothing else depends on this unit: Gitea and Postgres stay up if it stops or crashes.
    users.groups.ferromancer = { };
    # A fixed gid, like the pool uids: the guest's root is tmpfs, so NixOS allocates every unfixed gid afresh at each boot, from 999 down
    # in name order, and a new group without one takes the gid that `ferromancer` (later in that order) had, with it its files on /state.
    users.groups.ferro-pool.gid = 40000;
    users.groups.docker-registry.gid = 39999; # the same, for the Docker Hub cache's user and group (its uid below)
    # Workspace pool: one user per concurrent Run, each with a subuid/subgid range for rootless Podman (ticket 20).
    # A Workspace (home and container storage, tickets 83 and 87) is on the Workspaces volume and mode 0700, so a Run cannot read another's. ferro-run wipes it before and after each Run.
    users.users = {
      ferromancer = { isSystemUser = true; group = "ferromancer"; };
      docker-registry.uid = 39999;
    } // lib.listToAttrs (lib.genList (i: lib.nameValuePair "pool${toString (i + 1)}" {
      isNormalUser = true;
      home = "/state/workspaces/pool${toString (i + 1)}/home";
      uid = poolUid (i + 1);
      createHome = false; # ferro-run makes it, on the Workspaces volume
      autoSubUidGidRange = true;
      extraGroups = [ "ferro-pool" ]; # the shared build cache's group
    }) cfg.maxConcurrentRuns);
    # Every Run (ferro-run) shares one memory budget below the guest's RAM, which has no swap: over it, the kernel reclaims and OOM-kills
    # inside the Runs only. Without it three Rust builds at once (a linker each near 1 GiB) evicted Gitea's, Postgres's and the backend's
    # own executables, which then thrashed on re-reads from the store disk: Gitea went down, the UI answered in minutes and Runs timed out.
    systemd.slices.ferro-runs.sliceConfig.MemoryMax = "85%";

    # The backend holds no systemd rights: polkit sees neither a transient unit's properties nor its User=, and
    # one `ExecStartPre=+...` is root. It may instead sudo this one helper, which fixes everything except the
    # pool user (checked against the declared pool) and the command, which runs as that user.
    security.sudo.extraRules = [{
      users = [ "ferromancer" ];
      commands = [{ command = lib.getExe runHelper; options = [ "NOPASSWD" ]; }];
    }];

    systemd.services.ferromancer = {
      wantedBy = [ "multi-user.target" ];
      path = [ runHelper "/run/wrappers" pkgs.git ]; # ferro-run, sudo; git for the Resolution check (src/resolution.rs), which a service's default PATH lacks
      environment.FERRO_SCRATCH_DIR = "/state/ferromancer/scratch"; # the check's scratch repositories: on the state volume, not tmpfs (ADR 0001)
      environment.FERRO_RUNS_DIR = "/state/ferromancer/runs"; # session files; the backend's user only
      environment.FERRO_MEMORY_DIR = "/state/ferromancer/memory"; # Chat Memory, one file per Agent (ticket 57); the backend's user only
      wants = [ "postgresql.target" ];
      after = [ "postgresql.target" ];
      environment.FERRO_CONFIG = configFile;
      environment.FERRO_URL = ferroUrl;
      environment.FERRO_OAUTH_FILE = oauthFile;
      environment.FERRO_GITEA_TOKEN_FILE = tokenFile;
      environment.FERRO_WEBHOOK_SECRET_FILE = hookSecretFile;
      environment.FERRO_KEY_HASHES = "/run/ferromancer/key-hashes"; # written by ExecStartPre below
      environment.FERRO_LISTEN = "127.0.0.1:${toString backendPort}";
      environment.FERRO_WEB = "${cfg.package.web}";
      environment.DATABASE_URL = "postgres://ferromancer@localhost/ferromancer?host=/run/postgresql"; # socket wins over host; peer auth
      serviceConfig = {
        ExecStart = lib.getExe config.ferromancer.package;
        User = "ferromancer";
        # The socket Runs are started on (no scheduler yet); a pool user cannot even reach it.
        RuntimeDirectory = "ferromancer";
        RuntimeDirectoryMode = "0700";
        # No credentials: not the Operator's password (only bootstrap reads it), not provider keys (a missing one is its Agents' health, provisioning asks ferro-run).
        # Only each key's length and SHA-256, written as root before the start, so a key an Agent printed into its transcript is redacted (src/redact.rs).
        ExecStartPre = "+" + pkgs.writeShellScript "ferromancer-key-hashes" ''
          out="$RUNTIME_DIRECTORY/key-hashes"
          : > "$out"
          for f in ${lib.escapeShellArgs (map (p: p.apiKeyFile) (lib.attrValues cfg.providers) ++ lib.optional (cfg.webSearchKeyFile != null) cfg.webSearchKeyFile)}; do
            [ -s "$f" ] || continue
            k=$(${pkgs.coreutils}/bin/cat "$f") # as ferro-run's `$(cat …)` reads it: trailing newlines dropped
            printf '%s %s\n' "''${#k}" "$(printf %s "$k" | ${pkgs.coreutils}/bin/sha256sum | ${pkgs.coreutils}/bin/cut -d' ' -f1)" >> "$out"
          done
          ${pkgs.coreutils}/bin/chown ferromancer: "$out"
          ${pkgs.coreutils}/bin/chmod 0400 "$out"
        '';
        Restart = "on-failure";
        RestartSec = 2;
      };
    };

    # A fresh state volume is empty; postgres's mount namespace needs its dir to exist.
    systemd.tmpfiles.rules = [
      "d /state/postgres 0700 postgres postgres -"
      "d /state/ferromancer 0700 ferromancer ferromancer -"
      "d /state/ferromancer/memory 0700 ferromancer ferromancer -" # Chat Memory files, one per chatable Agent
      "D /state/ferromancer/scratch 0700 ferromancer ferromancer -" # the Resolution check's scratch repositories; what a crash left is removed at boot
      "d /state/ferromancer/conversations 0700 ferromancer ferromancer -" # Chat Runs' session files, one directory per Conversation
      "D /state/workspaces 0711 root root -" # the Workspaces volume's root (host.nix mounts it here; one directory per pool user); what a crash left is removed at boot
      # The shared build cache (ferro-run): every pool user writes in it, and what one writes the others can write beside, whatever its umask
      # (setgid, and default ACLs that give the group rwx). A Run can so put an artifact in it that another Agent's Run then links.
      "d ${sccacheDir} 2770 root ferro-pool -"
      "a+ ${sccacheDir} - - - - default:group::rwx,default:mask::rwx"
      "d /state/workspaces/registry 0700 docker-registry docker-registry -" # the Docker Hub cache
      "d /state/ferromancer-oauth 2750 gitea ferromancer -" # written by bootstrap (the OAuth app, the Operator's token), read by the backend
      "Z /state/ferromancer-oauth - gitea ferromancer -" # and its files: unfixed gids are allocated anew at each boot, so what one boot wrote can name another group
    ];

    services.gitea = {
      enable = true;
      stateDir = "/state/gitea";
      # nixpkgs' with the patch that lets a merged pull request's branch be deleted (./gitea.nix, ticket 101): the one the tests start too.
      package = pkgs.callPackage ./gitea.nix { };
      database = {
        type = "postgres";
        createDatabase = true;
        socket = "/run/postgresql";
      };
      settings.server = {
        HTTP_ADDR = "127.0.0.1";
        HTTP_PORT = giteaPort;
        ROOT_URL = config.ferromancer.rootUrl;
        PUBLIC_URL_DETECTION = "never"; # never trust the Host header
        LANDING_PAGE = "login"; # signed out (`logout` ends at Gitea's `/`), the login, not Gitea's marketing home
      };
      settings.admin.DISABLE_REGULAR_ORG_CREATION = true;
      # Gitea's issue search is SQL (`db`), not the bleve index: the index is on-disk state that Gitea writes without fsync and
      # treats as fatal when a hard stop has truncated it ("jsontext: unexpected EOF" on its 12-byte rupture_meta.json, then
      # `log.Fatal`, ticket 109), while the database answers the same searches and cannot be half-written (Postgres fsyncs its
      # WAL). `db` is Gitea's own supported indexer, exact-words LIKE search instead of bleve's fuzzy matching.
      settings.indexer.ISSUE_INDEXER_TYPE = "db";
      # The shell of a repo's hooks (`#!/usr/bin/env bash` upstream: ./gitea.nix patches the shebang to name it outright, so the
      # same package serves a Nix build sandbox, which has no /usr/bin/env).
      settings.repository.SCRIPT_TYPE = "${pkgs.bash}/bin/bash";
      settings.service.REQUIRE_SIGNIN_VIEW = true; # nothing is readable anonymously; only the Operator and Agents get in
      # Gitea's system webhook reaches the backend (ticket 31) and nothing else (ticket 97): strict means only listed targets (lax lets public hosts through), by exact IP and port.
      settings.security.EGRESS_MODE = "strict";
      settings.security.ALLOWED_HOST_LIST = "127.0.0.1:${toString backendPort}";
      settings.repository.ALLOW_FORK_WITHOUT_MAXIMUM_LIMIT = false; # forks then count against max_repo_creation (0)
      # AGit (`git push HEAD:refs/for/main`) is off (ticket 101). Gitea has no setting for it: it is enabled by the git version
      # alone (`receive.procReceiveRefs` in this same global git config) and its pre-receive path asks only for pull request read,
      # so a reviewer could open a pull request by pushing. Hiding the ref makes git itself refuse the push. Agents open pull
      # requests from a branch, as they already do; the Config Mirror has no pull requests at all.
      settings."git.config"."receive.hideRefs" = "refs/for/";
    };

    # Gitea makes its OAuth2 JWT signing key itself, once: it opens data/jwt/private.pem with O_CREATE|O_TRUNC and writes the PEM
    # without fsync or a rename (services/oauth2_provider/jwtsigningkey.go), and it makes a key only when that path is *absent*.
    # A hard stop (a host crash or power loss, a killed VM) inside the window before ext4 has committed that write leaves a
    # zero-length private.pem, and every later start dies on "no valid PEM data found in .../private.pem" (ticket 109). So the
    # key is made here, before Gitea looks: written to a temporary file, fsynced, then renamed over it, so a crash leaves either
    # no key or a whole one, and made again whenever the file is missing or is not the PKCS#8 "PRIVATE KEY" Gitea reads. Gitea's
    # own creation path is then never reached, and an existing Ferro with a truncated key heals on its next start.
    systemd.services.gitea.preStart = lib.mkAfter ''
      key=data/jwt/private.pem
      if ! ${pkgs.openssl}/bin/openssl pkey -in "$key" -noout 2>/dev/null \
        || ! [ "$(head -c 27 "$key" 2>/dev/null)" = '-----BEGIN PRIVATE KEY-----' ]; then
        install -d -m 0750 data/jwt
        (umask 077; ${pkgs.openssl}/bin/openssl genpkey -algorithm RSA -pkeyopt rsa_keygen_bits:4096 -out "$key.new")
        sync "$key.new" # ponytail: no directory fsync; a crash before the rename is committed only costs a new key next boot
        mv -f "$key.new" "$key"
      fi
    '';

    # Not wanted by or ordered before Gitea: a failed bootstrap never takes Gitea down.
    systemd.services.ferromancer-bootstrap = {
      wantedBy = [ "multi-user.target" ];
      wants = [ "gitea.service" ];
      after = [ "gitea.service" ];
      environment = { inherit (config.systemd.services.gitea.environment) GITEA_WORK_DIR GITEA_CUSTOM; };
      serviceConfig = {
        Type = "oneshot";
        RemainAfterExit = true;
        User = "gitea";
        LoadCredential = "operator-password:${cfg.operator.passwordFile}";
        ExecStart = lib.getExe bootstrap;
      };
    };

    services.nginx = {
      enable = true;
      # Not `recommendedProxySettings`: it sends `Host $host`, which drops the port, so on a forwarded port (host `port` not 80) Gitea sees a Host
      # that never matches the browser's Origin and refuses every form POST as cross-origin. `$http_host` keeps it.
      recommendedProxySettings = false;
      commonHttpConfig = ''
        # gixy (the build-time nginx check) refuses `Host $http_host` outright; a header with a port goes through this map instead.
        map $http_host $ferro_host { default $host; "~:\\d+$" $http_host; }
        proxy_set_header Host $ferro_host;
        proxy_set_header X-Real-IP $remote_addr;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
        proxy_set_header X-Forwarded-Host $ferro_host;
        map $request_uri $gitea_path { default ""; ~^/gitea(?<p>/.*)$ $p; }
      '';
      clientMaxBodySize = "0"; # git pushes can be big
      virtualHosts."_" = {
        default = true;
        extraConfig = "absolute_redirect off;"; # the forwarded port is not the guest's port 80
        # The webhook is for the guest's own Gitea (ticket 31): never through nginx. The HMAC guards it either way.
        locations."= /api/hooks/gitea".return = "404";
        locations."/".proxyPass = "http://127.0.0.1:${toString backendPort}";
        locations."= /gitea".return = "301 /gitea/";
        # Strip /gitea but proxy the raw request URI, so %2F and friends stay escaped (ADR 0003).
        locations."/gitea/".extraConfig = ''
          if ($gitea_path = "") { return 400; }
          proxy_pass http://127.0.0.1:3000$gitea_path;
        '';
      };
    };
    networking.firewall.allowedTCPPorts = [ 80 ];
    # Pasta runs as the pool user, so its sockets carry the uid. A Run may reach loopback (Gitea, by pasta's -T) and the
    # outside world, but not the hypervisor's gateway (user-mode networking maps it to the host's loopback) and not the
    # guest's own non-loopback addresses, where pasta would connect from the host side of the namespace. Nor may it reach
    # any private, link-local or CGNAT range (ticket 136): qemu opens a connection to the host's LAN address, or to any
    # machine on its networks, from the host itself, so the Operator's host and LAN answer. Only the resolvers' port 53
    # and what `runAllowedAddresses` names are let through, after the drops above them.
    networking.nftables.enable = true;
    networking.nftables.tables.ferro-runs = {
      family = "inet";
      content = let
        pool = "meta skuid { ${lib.concatMapStringsSep ", " (u: toString config.users.users.${u}.uid) poolUsers} }";
        # A Run can have the daemon build a fixed-output derivation, which runs as a nixbld user in the guest's own network namespace
        # (no sandbox netns, so it would reach the backend, Gitea and the gateway as the guest): the build users get no local address at all.
        build = "meta skgid ${toString config.ids.gids.nixbld}";
        v6 = lib.partition (lib.hasInfix ":") cfg.runBlockedAddresses;
        rule = verdict: who: family: addrs: lib.optionalString (addrs != [ ]) "${who} ${family} daddr { ${lib.concatStringsSep ", " addrs} } ${verdict}";
        drop = rule "drop";
        private = {
          wrong = [ "10.0.0.0/8" "172.16.0.0/12" "192.168.0.0/16" "169.254.0.0/16" "100.64.0.0/10" ]; # IPv4 (`partition` calls the false side `wrong`)
          right = [ "fc00::/7" "fe80::/10" ];
        };
        dns = lib.partition (lib.hasInfix ":") cfg.runDnsAddresses;
        allowed = lib.partition (lib.hasInfix ":") cfg.runAllowedAddresses;
        # DNS and the allowed addresses first (accept ends the chain), then the ranges.
        lan = who: ''
          ${rule "meta l4proto { tcp, udp } th dport 53 accept" who "ip" dns.wrong}
          ${rule "meta l4proto { tcp, udp } th dport 53 accept" who "ip6" dns.right}
          ${rule "accept" who "ip" allowed.wrong}
          ${rule "accept" who "ip6" allowed.right}
          ${drop who "ip" private.wrong}
          ${drop who "ip6" private.right}
        '';
      in ''
        chain output {
          type filter hook output priority 0; policy accept;
          ${pool} fib daddr type local ip daddr != 127.0.0.0/8 drop
          ${pool} fib daddr type local ip6 daddr != ::1 drop
          ${build} fib daddr type local drop
          ${drop pool "ip" v6.wrong}
          ${drop pool "ip6" v6.right}
          ${drop build "ip" v6.wrong}
          ${drop build "ip6" v6.right}
          ${lan pool}
          ${lan build}
        }
      '';
    };

    system.stateVersion = "26.05";
  };
}
