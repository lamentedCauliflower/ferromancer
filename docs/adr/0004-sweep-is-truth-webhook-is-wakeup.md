# Reconcile sweep decides Runnable; webhooks only wake it

The scheduler decides which items are Runnable by sweeping Gitea every 60s. Gitea webhooks only cause an early sweep, and Claims live solely in Ferromancer's Postgres. A webhook-driven scheduler was rejected for three reasons. Gitea delivers each webhook once with no retry. Adding or removing a blocker emits no event. Events can be lost across restarts. Gitea also has no native claim or lock, and assignment isn't exclusive. Don't "optimise" this into event-driven scheduling without replacing those guarantees.
