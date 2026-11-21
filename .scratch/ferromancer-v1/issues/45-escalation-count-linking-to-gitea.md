# 45: Escalation count linking to Gitea

**What to build:** The UI shows how many open items are assigned to the Operator, linking to that view in Gitea, without listing them itself.

**Blocked by:** 28 (Multiple-assignee Escalation), 38 (Gitea OIDC login, admins only)

**Status:** done

- [x] The count matches the open items assigned to the Operator
- [x] The link opens Gitea's assigned-to-me view under `/gitea/`

## Notes

- `GET /api/escalations` answers `{"issues": n, "pulls": m}`: the open items assigned to the Operator, from Gitea's own search
  (`/repos/issues/search?assigned=true&state=open&type=…`) as the Operator, one request per type and no per-repo reads. The count is the
  search's `X-Total-Count`, so `limit=1` keeps the body to one item, which is not read.
- The header shows both figures, each linking to its Gitea view under `/gitea/`: `issues?type=assigned&state=open` and
  `pulls?type=assigned&state=open` (Gitea 28 lists them separately; only `issues` would hide the pull requests). Nothing is listed here.
- Tests: the `web` check assigns one issue and one pull request to the Operator (1 + 1), closes the issue (1 pull left); the headless
  `question-card` check renders both figures from a mock API and asserts each link's href. Gitea's issue indexer lags the writes, so the
  VM test waits for the count.
