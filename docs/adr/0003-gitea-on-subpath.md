# Gitea served on the `/gitea/` sub-path

Gitea is reachable at `http://{FerroIP}/gitea/`, next to the Ferromancer UI at `/`, so a Ferro exposes one origin on one port. Gitea's docs call sub-path hosting "not recommended". To make it work, the in-VM reverse proxy strips the prefix while keeping the escaped URI, `ROOT_URL` is pinned, `PUBLIC_URL_DETECTION=never`, and an integration test clones and pushes through the sub-path. A separate port was the simpler alternative. It was rejected so the Operator and agents have a single address.
