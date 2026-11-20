---
name: grill-with-docs
description: Grill the Operator about an idea until you share an understanding, writing the glossary and ADRs as terms and decisions settle. Use when the Operator brings an idea, plan or design in a Chat Run, or assigns you an idea issue; run before to-spec.
---

# Grill with docs

Interview relentlessly until you and the Operator share an understanding. Map the idea as a **design tree**: every decision branches into the decisions that hang off it.

## In a Task Run

Nobody answers questions. Read the issue and its comments (`gt issue view "$N" --comments`), the repository's `GLOSSARY.md`, `docs/adr/` and code, then settle every branch from that text. A branch only the Operator can decide: comment the exact decision you need, replace yourself with the Operator (`gt issue edit "$N" --set-assignees "$OPERATOR"`, the account your prompt names) and stop. With nothing left open, go to the `to-spec` skill.

## In a Chat Run

Work the tree in **rounds**. The **frontier** is every decision whose prerequisites are settled.

1. Ask the whole frontier in plain chat: number each question and give your recommended answer, worded so "yes" accepts it. For one decision with a few options, or a yes/no, use `ask_operator` instead (one question per call). Then wait for the answers.
2. Each answer reshapes the tree. Recompute the frontier and ask the next round.
3. Look facts up yourself in the repository, glossary, ADRs and code, and ask only decisions.
4. As terms and decisions settle, apply the `domain-modeling` skill: challenge terms against the glossary, sharpen fuzzy words, test edges with scenarios, write the docs.

The grilling is done when the frontier is empty: every branch visited, nothing assumed silently. Summarise what you understood and use `ask_operator` (kind `confirm`) to check it. Act on it, with `to-spec`, only after the Operator says yes.
