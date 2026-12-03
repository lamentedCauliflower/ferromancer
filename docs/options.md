## services\.ferromancer\.enable



Whether to run the Ferro: a microVM holding Gitea, Postgres, the Ferromancer backend and web interface, and the Agents declared in ` agents `\. Off by default\.



*Type:*
boolean



*Default:*

```nix
false
```



*Example:*

```nix
true
```



## services\.ferromancer\.address

Host name or IP the Ferro is reached at, as the Operator and the Agents use it\. It is pinned into Gitea’s root URL (` http://<address>[:<port>]/gitea/ `), so it appears in every clone URL\. No default: a guess such as ` localhost ` would put clone URLs into Gitea that only the host itself can use\.



*Type:*
string



## services\.ferromancer\.agents



The Agents, by name\. Each name becomes a restricted Gitea Bot account, so it must be a valid Gitea username (letters, digits, ` _ `, ` . ` and ` - `, up to 40 characters), unique ignoring case, and different from the Operator’s username and from ` org `\. Zero Agents, the default, is valid: the Ferro then runs Gitea alone\.



*Type:*
attribute set of (submodule)



*Default:*

```nix
{ }
```



## services\.ferromancer\.agents\.\<name>\.chat\.enable



Whether the Operator can chat with this Agent: only chatable Agents accept Conversations\. Off by default, so an Agent works only from its Gitea work until you opt it in\.



*Type:*
boolean



*Default:*

```nix
false
```



## services\.ferromancer\.agents\.\<name>\.dailyCostCap



USD the Agent’s Runs may cost per UTC day\. Crossing it stops the Run and pauses the Agent until the next UTC midnight, or until the Operator unpauses it\. Null is no cap\. The default of 10 is a starting guard against a looping Agent, not a measured figure: raise it for an Agent that does heavy work\.



*Type:*
null or signed integer or floating point number



*Default:*

```nix
10
```



## services\.ferromancer\.agents\.\<name>\.defaultExtensions\.exclude



Default extensions to leave out of this Agent\. Every Agent has the rest, in Task and Chat Runs; the default is to leave none out\.
` mcp ` is Pi’s built-in MCP client, ` todo ` the ` todo ` tool, ` web-search ` the Brave ` web_search ` tool (usable only when
` services.ferromancer.webSearch.apiKeyFile ` is set) and ` web-fetch ` the ` web_fetch ` tool\. The ` subagent ` tool is off unless
` subagent.enable ` is set\. More extensions go in ` extensions `\.



*Type:*
list of (one of “mcp”, “todo”, “web-search”, “web-fetch”)



*Default:*

```nix
[ ]
```



*Example:*

```nix
[
  "web-search"
]
```



## services\.ferromancer\.agents\.\<name>\.description



One line on what this Agent is for, shown in the web interface and in the Config Mirror, so every Agent can read it\. Keep secrets out of it: they go in a file under ` services.ferromancer.secretsDir `, named by ` providers.<name>.apiKeyFile `, ` webSearch.apiKeyFile ` or ` operator.passwordFile `\.



*Type:*
string



## services\.ferromancer\.agents\.\<name>\.extensions



Pi packages loaded into every Run of this Agent, in addition to the default extensions\. Each entry is exactly one of ` npm ` or ` git `\. They are fetched at build time with the given hash and loaded as they are, never installed, so the build refuses a package that declares runtime ` dependencies `\. Empty by default\.



*Type:*
list of attribute-tagged union with choices: git, npm



*Default:*

```nix
[ ]
```



## services\.ferromancer\.agents\.\<name>\.extensions\.\*\.git



A Pi package fetched from a Git repository\.



*Type:*
submodule



## services\.ferromancer\.agents\.\<name>\.extensions\.\*\.git\.hash



Nix hash (SRI, ` sha256-... `) of the checkout\. A wrong hash fails the build, and the error shows the right one\.



*Type:*
string



## services\.ferromancer\.agents\.\<name>\.extensions\.\*\.git\.rev



Commit to fetch\.



*Type:*
string



## services\.ferromancer\.agents\.\<name>\.extensions\.\*\.git\.url



URL of the Git repository\.



*Type:*
string



## services\.ferromancer\.agents\.\<name>\.extensions\.\*\.npm



A Pi package fetched from the npm registry\.



*Type:*
submodule



## services\.ferromancer\.agents\.\<name>\.extensions\.\*\.npm\.hash



Nix hash (SRI, ` sha256-... `) of the package’s tarball\. A wrong hash fails the build, and the error shows the right one\.



*Type:*
string



## services\.ferromancer\.agents\.\<name>\.extensions\.\*\.npm\.name



Package name on npm, scope included (` @scope/name `)\.



*Type:*
string



## services\.ferromancer\.agents\.\<name>\.extensions\.\*\.npm\.version



Exact version to fetch\.



*Type:*
string



## services\.ferromancer\.agents\.\<name>\.maxConcurrentRuns



Most Runs of this Agent at once, its Task Runs and Chat Runs together\. Over it the Agent’s Task Runs wait and start as its Runs end, while a chat message is refused (HTTP 429) meanwhile\. Null, the default, is no cap of its own: only the global cap, ` services.ferromancer.vm.maxConcurrentRuns `, holds\.



*Type:*
null or (positive integer, meaning >0)



*Default:*

```nix
null
```



## services\.ferromancer\.agents\.\<name>\.mcpServers



MCP servers for Pi’s built-in MCP client, by name\. Each value is a server entry as Pi’s MCP documentation writes it:
` command ` and ` args ` for a stdio server, ` url ` for an HTTP one, plus the optional ` env `, ` headers `, ` timeout `, ` exposure ` and ` description `\.
None by default: MCP is present but idle\. A stdio server’s command must already exist in the guest or the Nix store, because nothing
is installed at Run time; it runs with the same limits as ` bash `\. ` ${VAR} ` in ` env ` and ` headers ` reads the Run’s
environment, which holds only the provider key (` FERRO_API_KEY `) and the Brave key (` BRAVE_SEARCH_API_KEY `, when ` services.ferromancer.webSearch.apiKeyFile ` is set); Ferromancer hands a Run no other key to pass on, so a server that needs a key of its own is not supported\. The values land in the Nix store, which every user of the host can read, so put only non-secret settings in them\. Ignored when ` mcp ` is in ` defaultExtensions.exclude `\.



*Type:*
attribute set of attribute set of anything



*Default:*

```nix
{ }
```



*Example:*

```nix
{ files = { command = "${pkgs.mcp-server-filesystem}/bin/mcp-server-filesystem"; args = [ "/workspace" ]; }; docs.url = "https://example.com/mcp"; }
```



## services\.ferromancer\.agents\.\<name>\.model



The model the Agent’s Runs use, as ` <provider>/<model id> `\. The provider must be declared in ` services.ferromancer.providers `, and everything after the first ` / ` is the model id, which may itself contain ` / `\. No default: models differ in price and ability\.



*Type:*
string



*Example:*

```nix
"anthropic/claude-sonnet-5-5"
```



## services\.ferromancer\.agents\.\<name>\.prompt



The Agent’s own system prompt, as Markdown\. It is appended after Ferromancer’s base prompt and the Role’s prompt, so it holds only what is specific to this Agent\. It is readable by every Agent through the Config Mirror, so a secret goes in a file under ` services.ferromancer.secretsDir `, named by ` providers.<name>.apiKeyFile `, ` webSearch.apiKeyFile ` or ` operator.passwordFile `\. Empty by default: the base and Role prompts are enough to start\.



*Type:*
strings concatenated with “\\n”



*Default:*

```nix
""
```



## services\.ferromancer\.agents\.\<name>\.reportsTo



The name of the Agent this one reports to, for display in the Config Mirror and the web interface\. It grants nothing: it has no effect on permissions or on which Agent acts\. It must name a declared Agent and must not form a cycle (an Agent cannot report to itself, directly or through others): the evaluation fails otherwise, so the web interface’s tree always has a root\. Null, the default, is no manager\.



*Type:*
null or string



*Default:*

```nix
null
```



## services\.ferromancer\.agents\.\<name>\.role



The Agent’s Role, which sets what its Gitea account may do; Gitea enforces it, so a prompt cannot widen it\. No default: every Agent states its Role\.



*Type:*
one of “owner”, “planner”, “implementer”, “reviewer”



## services\.ferromancer\.agents\.\<name>\.runTimeout



Seconds a Run may last\. When the time is up every process of the Run is killed and the Run is recorded as ` timed_out `\. The default of 7200 (two hours) is a starting figure: raise it for tickets that take longer, lower it to end a stuck Run sooner\.



*Type:*
positive integer, meaning >0



*Default:*

```nix
7200
```



## services\.ferromancer\.agents\.\<name>\.skills



Skills the Agent’s Runs can load, besides ` ferro `, which explains how the Ferro works, and ` coding-standards `, which holds the preferred patterns and anti-patterns of each language and is for writing, reworking and reviewing code, and for filing work for those who do (every Agent has both; declaring either is an error), and its Role’s default skills (owner: grill-with-docs, to-spec, domain-modeling; planner: to-tickets; implementer: implement, tdd; reviewer: review, which reviews through the lens skills the Agent declares, such as ` code-review ` for code; and ` resolve ` for the Merger, whatever its Role), which need no declaring\. Each entry is exactly one of ` github `, ` builtin ` or ` inline `\. GitHub skills are fetched at build time with the given hash, so a Run never needs the network to load one\. Empty by default: the Role’s skills are enough to start\.



*Type:*
list of attribute-tagged union with choices: builtin, github, inline



*Default:*

```nix
[ ]
```



*Example:*

```nix
[
  {
    builtin = "code-review";
  }
  {
    inline = {
      name = "hi";
      text = ''
        ---
        name: hi
        description: Say hi
        ---
        Say hi.'';
    };
  }
]
```



## services\.ferromancer\.agents\.\<name>\.skills\.\*\.builtin



A skill Ferromancer ships, by name: code-review, domain-modeling, grill-with-docs, implement, resolve, review, tdd, to-spec, to-tickets\.



*Type:*
string



## services\.ferromancer\.agents\.\<name>\.skills\.\*\.github



A skill fetched from a GitHub repository at a pinned commit\.



*Type:*
submodule



## services\.ferromancer\.agents\.\<name>\.skills\.\*\.github\.hash



Nix hash (SRI, ` sha256-... `) of the fetched source\. A wrong hash fails the build, and the error shows the right one\.



*Type:*
string



## services\.ferromancer\.agents\.\<name>\.skills\.\*\.github\.owner



GitHub user or organisation that owns the repository\.



*Type:*
string



## services\.ferromancer\.agents\.\<name>\.skills\.\*\.github\.path



The skill’s directory in the repository; empty is its root\.



*Type:*
string



*Default:*

```nix
""
```



## services\.ferromancer\.agents\.\<name>\.skills\.\*\.github\.repo



Repository name\.



*Type:*
string



## services\.ferromancer\.agents\.\<name>\.skills\.\*\.github\.rev



Commit (or tag) to fetch\. Pin a commit so the skill only changes when you change it\.



*Type:*
string



## services\.ferromancer\.agents\.\<name>\.skills\.\*\.inline



A skill written in the config itself\.



*Type:*
submodule



## services\.ferromancer\.agents\.\<name>\.skills\.\*\.inline\.name



Skill name, the name of its directory in the Agent’s skills\.



*Type:*
string



## services\.ferromancer\.agents\.\<name>\.skills\.\*\.inline\.text



The whole SKILL\.md, frontmatter included\.



*Type:*
strings concatenated with “\\n”



## services\.ferromancer\.agents\.\<name>\.subagent\.enable



Whether this Agent’s Runs have the ` subagent ` tool, which starts child Pi processes on the Agent’s model to work in parallel or in their own context\. Their spend counts toward the Agent’s ` dailyCostCap `\. Not recommended, and off by default: each child multiplies a Run’s cost\. Leave it off unless an Agent’s work cannot be done without it\.



*Type:*
boolean



*Default:*

```nix
false
```



## services\.ferromancer\.agents\.\<name>\.thinking



How much the model reasons before it answers, in Pi’s levels (` off ` is none, ` max ` the most)\. More thinking costs more tokens\. Null leaves Pi’s own default, ` medium `, so a model without thinking support works unchanged; a model that has none ignores any value\.



*Type:*
null or one of “off”, “minimal”, “low”, “medium”, “high”, “xhigh”, “max”



*Default:*

```nix
null
```



## services\.ferromancer\.agents\.\<name>\.title



The Agent’s job name, such as “Lead planner”, shown under its name in the web interface and in the Config Mirror\. It is display-only and grants nothing: it is not the Role and has no effect on permissions or on which Agent acts\. Null, the default, shows the Role instead\.



*Type:*
null or string



*Default:*

```nix
null
```



## services\.ferromancer\.agents\.\<name>\.tools\.exclude



Exact names of Pi’s built-in tools to take away from this Agent (` read `, ` bash `, ` edit `, ` write `)\. Empty by default: an Agent has all four\.



*Type:*
list of string



*Default:*

```nix
[ ]
```



*Example:*

```nix
[
  "bash"
]
```



## services\.ferromancer\.merger



The name of the Agent that resolves conflicts at the front of every Merge Queue: its Resolution merges the base into the pull request and the result merges without review (ADR 0005)\. Required once the Ferro declares a reviewer, because only reviewer approvals fill a queue; a Ferro with no reviewer, or no Agents, may leave it null, the default, so Agents can be added one at a time\. Being the Merger is not a Role and grants nothing in Gitea: a Resolution pushes to the pull request’s branch with the rights of the Merger’s Role, so it must be an owner or an implementer\. The evaluation fails when it names an Agent that is not declared, a planner or a reviewer\.



*Type:*
null or string



*Default:*

```nix
null
```



*Example:*

```nix
"builder"
```



## services\.ferromancer\.operator\.email



Operator’s email address, set on their Gitea account\. No default: it is the Operator’s own\.



*Type:*
string



## services\.ferromancer\.operator\.passwordFile



Host path of a file holding the Operator’s Gitea password\. It must be inside ` secretsDir `\. The Operator signs in to Gitea with it\. No default: a default would be a password known to everyone\.



*Type:*
string



## services\.ferromancer\.operator\.username



Operator’s Gitea administrator username\. No default: the Operator chooses their own account\. It must differ from ` org ` (ignoring case) and from every Agent’s name; the evaluation fails otherwise\.



*Type:*
string



## services\.ferromancer\.org



Gitea organisation that holds the Ferro’s repositories\. Gitea users and organisations share one namespace, so no Agent may have this name or the Operator’s username\. The default ` ferro ` suits any Ferro: each runs in its own Gitea\.



*Type:*
string



*Default:*

```nix
"ferro"
```



## services\.ferromancer\.port



Host TCP port forwarded to the Ferro’s HTTP port, on all host addresses\. It becomes part of Gitea’s root URL unless it is 80, and a port under 1024 is bound with ` CAP_NET_BIND_SERVICE `\. The default of 80 gives a URL with no port\.



*Type:*
16 bit unsigned integer; between 0 and 65535 (both inclusive)



*Default:*

```nix
80
```



## services\.ferromancer\.providers



Model providers by name; the name is the ` <provider> ` in an Agent’s ` model `\. None by default: declare each provider the Agents use\.



*Type:*
attribute set of (submodule)



*Default:*

```nix
{ }
```



## services\.ferromancer\.providers\.\<name>\.api



Pi API type that ` baseUrl ` speaks (` openai-completions `, ` openai-responses `, ` anthropic-messages ` or ` google-generative-ai `)\. Setting it, with ` baseUrl `, declares a provider of your own; null, the default, means a built-in provider\.



*Type:*
null or string



*Default:*

```nix
null
```



*Example:*

```nix
"openai-completions"
```



## services\.ferromancer\.providers\.\<name>\.apiKeyFile



Host path of a file holding the provider’s API key\. It must be inside ` secretsDir `\. Every Run of an Agent on this provider is handed the key, so code and tools the Run executes can read it\.



*Type:*
string



## services\.ferromancer\.providers\.\<name>\.baseUrl



URL of a custom endpoint\. Alone, it routes a built-in provider through a proxy; with ` api `, it declares a provider of its own\. Null, the default, uses the provider’s standard endpoint\. Pi makes the calls from inside each Run, so an endpoint on a private address (a model server on your LAN) is out of reach until ` runAllowedAddresses ` names it\.



*Type:*
null or string



*Default:*

```nix
null
```



## services\.ferromancer\.runAllowedAddresses



Addresses or CIDR ranges that Runs may reach, though they are in a private, link-local or CGNAT range\. By default Runs reach the internet
and nothing on the Operator’s own networks: the VM’s user-mode NIC opens a Run’s connection from the host itself, so without this drop a
Run could reach the host on its LAN address and every machine on its private networks (` 10.0.0.0/8 `, ` 172.16.0.0/12 `, ` 192.168.0.0/16 `,
` 169.254.0.0/16 `, ` 100.64.0.0/10 `, ` fc00::/7 `, ` fe80::/10 `)\. Name here, for example, a LAN proxy, package mirror or model server, such as a
provider’s ` baseUrl ` that points at a machine on your network\. Every Run of every Agent, and every build a Run starts, can then connect to
everything at that address on every port, so list only machines you would let any code a Run executes talk to: opening an address exposes
every service on it, and a range exposes every machine in it\. It cannot open the VM’s gateway (` 10.0.2.2 `, which reaches the host’s
loopback), the VM’s own addresses or any address of the host itself, loopback and its public addresses included: the host drops what the
VM’s qemu connects to there (apart from DNS, port 53), whatever this option says, so a service Runs need must run on another machine\. The Nix daemon’s substituters and the backend are not affected: they do not run as
a Run\.



*Type:*
list of string



*Default:*

```nix
[ ]
```



*Example:*

```nix
[
  "192.168.1.20"
  "10.1.0.0/16"
]
```



## services\.ferromancer\.runRetentionDays



Days a finished Run’s session file (its transcript) is kept, counted from the end of the Run\. After that it is deleted and the Task Run’s pane says the transcript has expired; the Run’s record (metadata, tokens, cost) is kept forever\. Conversations’ session files are not covered: they are what a chat resumes from\. The default of 30 keeps a month of transcripts for review while they take space on the state volume\.



*Type:*
positive integer, meaning >0



*Default:*

```nix
30
```



## services\.ferromancer\.secretsDir



Host directory holding every secret file the other options name (` operator.passwordFile `, each provider’s ` apiKeyFile `,
` webSearch.apiKeyFile `); the evaluation fails for a path outside it\. Only those files are copied, root-only, to /run/ferromancer-secrets on each
Ferro start and shared read-only into the VM, so a rotated secret reaches the Ferro on its next start and the rest of this directory never
reaches the guest\. A declared file that is missing is skipped with a line in ` journalctl -u ferromancer-secrets `\. A missing provider key leaves the Agents on that
provider unhealthy; a missing or empty ` webSearch.apiKeyFile ` leaves ` web_search ` failing for want of a key; a missing ` operator.passwordFile `
fails the guest’s ` ferromancer-bootstrap ` unit (systemd cannot load the credential), so no Operator account is created\. It is a string,
never a path, so that it is not copied into the Nix store\. The default is sops-nix’s\.



*Type:*
string



*Default:*

```nix
"/run/secrets"
```



## services\.ferromancer\.vm\.chatIdleSeconds



Seconds a Chat Run waits for the next message before it ends and its Workspace is wiped; the next message resumes the Conversation in a new Run\. Global, for every chatable Agent\. A Chat Run also ends early, once idle, when Runnable work is waiting for a Workspace\. The default of 900 (15 minutes) frees the Workspace soon after a conversation pauses\.



*Type:*
positive integer, meaning >0



*Default:*

```nix
900
```



## services\.ferromancer\.vm\.maxConcurrentRuns



Global cap on concurrent Runs, across all Agents; also the number of Workspaces\. A Task Run over the cap waits for a Workspace to free; a chat message that finds none free is refused (HTTP 503)\. Every Run shares the VM’s CPUs, RAM and Workspaces volume, so a higher cap needs more ` vm.vcpu `, ` vm.memory ` and ` vm.workspacesSize `\. The default of 4 is a modest start for the default VM size\.



*Type:*
positive integer, meaning >0



*Default:*

```nix
4
```



## services\.ferromancer\.vm\.memory



RAM of the Ferro’s microVM, in MiB\. No Run has a memory limit of its own: all Runs together share 85% of it, and the rest is kept for Gitea, Postgres and the backend (over the 85%, a Run’s largest process is killed, never Gitea’s), so raise it when you raise ` vm.maxConcurrentRuns `\. Workspaces live on disk, not in RAM\. The default is 8192 (8 GiB)\. Exactly 2048 is refused, because qemu hangs at exactly 2 GiB (microvm\.nix issue 171); use 2047, 2049 or any other size\.



*Type:*
positive integer, meaning >0



*Default:*

```nix
8192
```



## services\.ferromancer\.vm\.nixStoreSize



Size in GiB of the Nix store volume: the writable layer over the guest’s read-only store, which Runs fill with what they build and download (shared by all of them) and garbage collection trims, weekly and whenever a build finds under a tenth of it free (down to three quarters full)\. The volume is sparse: it takes host disk only as it fills\. It is a volume of its own, so that a Run that fills it never reaches Postgres or Gitea\. Raise it if Runs build or download a lot\. The default is 20\. Applies only when the image is created: changing it later does not resize an existing image\.



*Type:*
positive integer, meaning >0



*Default:*

```nix
20
```



## services\.ferromancer\.vm\.stateSize



Size in GiB of the state volume, which holds Gitea (repositories), Postgres and the Run transcripts\. The volume is sparse: it takes host disk only as it fills\. It holds no Workspace, so Runs cannot fill it; raise it for many or large repositories or long-kept transcripts\. The default is 10\. Applies only when the image is created: changing it later does not resize an existing image\.



*Type:*
positive integer, meaning >0



*Default:*

```nix
10
```



## services\.ferromancer\.vm\.vcpu



Number of virtual CPUs of the Ferro’s microVM, shared by Gitea, Postgres and every running Run\. More concurrent Runs than vCPUs compete for CPU time, so raise it when you raise ` vm.maxConcurrentRuns `\. The default is 4\.



*Type:*
positive integer, meaning >0



*Default:*

```nix
4
```



## services\.ferromancer\.vm\.workspacesSize



Size in GiB of the Workspaces volume, shared by every running Run’s Workspace (clones, build output, container images)\. The volume is sparse: it takes host disk only as it fills\. When it is full only Runs fail, never Gitea or Postgres\. There is no limit per Run: the default of 40 is 10 GiB each if the default four Runs share it evenly, but one Run can take it all and the others then fail\. Applies only when the image is created: changing it later does not resize an existing image\.



*Type:*
positive integer, meaning >0



*Default:*

```nix
40
```



## services\.ferromancer\.webSearch\.apiKeyFile



Host path of a file holding a Brave Search API key\. It must be inside ` secretsDir `\. Every Run is handed it like a provider key (as
` BRAVE_SEARCH_API_KEY `), which switches on the ` web_search ` tool of the default ` web-search ` extension\. Without it (null, the default)
no Agent has ` web_search `; a configured file that is missing or empty leaves the tool failing for want of a key\. Like the provider key,
code and tools a Run executes can read it\.



*Type:*
null or string



*Default:*

```nix
null
```


