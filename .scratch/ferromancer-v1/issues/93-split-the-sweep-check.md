# 93: Split the sweep check

**What to build:** Since ticket 91 the `sweep` VM check takes about 633 s, the slowest of the parallel checks by far (the next is about 300 s), so it sets the wall time of every full verification in the loop. Split it into two or three themed checks the way ticket 82 split `boot`, e.g. claims and parking; review, Rework and the cap; Escalations and edge repos. Found reviewing ticket 91.

**Blocked by:** 91 (Rework for non-implementer pull requests)

**Status:** ready-for-agent

- [ ] No check takes more than about 350 s of test script
- [ ] Every assertion in `sweep` survives in exactly one new check, unweakened; a mapping goes in the commit message
- [ ] All checks built together are faster in wall time than before; report both
