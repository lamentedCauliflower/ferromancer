# Preface

For A long time I have been waiting for paperclip https://github.com/paperclipai/paperclip to get good and all that seems to be coming of it is a bloated mess, there is an obvious bloat problem and it is quite infurating to work with, I think it comes from it trying to be compatable with everything under the sun, 8 different agent runners when only one would work etc, it is also slow and clunky and isnt getting any better
 
My purpose for this project is to build an automatic code factory that is focused and resilient, built to run one harness, in one enviroment. Pi  https://github.com/earendil-works/pi in a microVM https://github.com/microvm-nix/microvm.nix

# Project

Name: Ferromancer

a code factory


First off some definitons

    a Ferro, when I say each Ferro I mean each instance of Ferromancer, including everything

    an Agent is esentially a configuration, theese will be defined in nix in a users config and verifed that way, each has its own pi config, system prompt, tool access, skill access, and gitea account, agents also have paperclip like heirarchys though theese are mostly cosmetic

    a workspace is a esentially a linux user it has its own home dir, it is by definition temporary it will be wiped out on vm reset, or by a periodic gc process  

    a run is an instance of an agent there are two main types of runs each run has a workspace

        Chat runs -> spawned via the chat interface for a human to discuss something with an agent - Chat Runs should have some framework for persistant editable memory but this memory is only for chat runs

        Task runs -> spawned via an Unblocked Assigned Open Gitea Issue

## Integrated Technology

### Gitea
https://github.com/go-gitea/gitea

The Central Organiser this is the one and only place where agents store persistant work and interact with one another through issuses and pull requests. 

Each Ferro has its own internally hosted gitea instance that is outside accessable via http:{FerroIP}/gitea/

On the instance is created an admin account for the human, as well as an organistion, different agents have different accounts

agent accounts have different permission levels like implementers can open prs but not merge and planners can create issues but not prs and reviewers can merge prs and owners are the only ones that create repos, typically one owner agent per Ferro

use something to trigger a task run when an Unblocked Open issue or pull request is open for a agents user and not already been claimed

### Nix

Everything is defined in the End Users Nix Config the agents can make no permanant changes to thier enviroment

It would make sense for the config to be created as a read only repo on each start where agents can submit pull requests and issues, 

Though this would be complicated to maintian and keep persistant, each updated to it would need to be a new commit

This would be how new agents are 'hired' to use paperclips terms and how new secrets are assigned etc

It should not be possible to create a valid nix config such that a Ferro does not at least start and start gitea

#### Devenv 
https://devenv.sh/reference

This will be how agents define the required enviroment to test a repo it will not be mandatory to use but it should be the default

It should give agents access to everything they could ever reasonably want including docker

### Pi
https://github.com/earendil-works/pi

Pi is the harness to use it should work with every provider the config should allow user to add extentsions usually installed through `pi install` as well as model choice and provider detail

a reasonable set of extensions should be included by default to reach parity with something like claude code

able to both install skills from github and write own both via nix


## Example usage

This is not me explaing the structure it should always take but me explaining one it may take,

### Createing a Project

AGENT1 is a owner
AGENT2 is a planner
AGENT3 is an implementer
AGENT4 is a reveiwer

USER disscusses a plan with AGENT1, it asks questions and uses that to build out a PRD as a Markdown File

AGENT1 Creates a gitea repo 

AGENT1 Creates an issue1 with the PRD 

AGENT1 looks for a planner whos domain this most adiquatly fits if it is split accross domains it is split into multiple PRDs

AGENT1 Assignes it to AGENT2

After a Schedualed Check Ferromancer finds the open unblocked Issue1 and starts AGENT3 with a prompt pointing it to the issue

AGENT3 Creates a PLAN and Replies to issue1 with the Plan

AGENT3 Creates Issues for each small discrete task in the Plan

AGENT3 Assigns Blockers to each

AGENT2 Assigns each to the implementer most fit to handle it

AGENT2 Assigns all to AGENT3 In issue Says that it must be reviewed by AGENT4 (could be multiple)

Scheduler sees all the unblocked issues and Starts task runs for each

AGENT3 writes code -> commits as pr

AGENT3 assigns Reviewer in pr to AGENT4

AGENT4 reviews approves and merges or makes nessecery changes then merges

if there are multiple reviewers they are run in series until all agree
 
Issues Closed

New issues are unblocked etc.

Please look at matt pocooks skill for doing this it is roughly his flow,

## Interface

Main Interface exists at http://{FerroIP}/

it shouldnt repeat a lot from gitea, it exists to show details about current and historic agent runs,

as well as holding the chat interface,

chat interface is a basic agent chat though you would need to make it able to present cards like multiple choice question etc,

it should be fully seperate from the backend process and communicate through an api,


#### Tools to use

RUST
POSTGRES (if needed)
NIX
DEVENV for devl enviroment
Use astryx for any frontend https://github.com/meta/astryx

# What to do before asking questions

Research the tools used and Integrated Technologys as well as tencents loopforge as i think that is a simalar conecpt.

Alot of the work that needs to be done is writing skills as well as writing code
