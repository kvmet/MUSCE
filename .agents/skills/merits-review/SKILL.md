---
name: merits-review
description: Evaluate plans, architecture proposals, and review follow-ups against existing MUSCE guarantees. Determine what is already built, what remaining work earns its cost, and what should wait or be dropped. Use for proposal audits and disputed or growing repair scope, rather than general defect discovery.
---

# Merits Review

Determine what each proposal adds before changing scope. Use one fresh integrated
reviewer followed by one skeptical validator. The orchestrator assembles evidence,
assigns these roles, and resolves disagreements; assigned agents perform only their
role and do not recursively launch this workflow.

## Output contract

Record implementation status separately from merit for every distinct item:

- `built`: the proposed guarantee exists in the current implementation.
- `partial`: some measures exist; separate them from the remaining work.
- `unbuilt`: the proposed guarantee is absent.
- `superseded`: another decision or implementation replaced the proposal; name it.

Built items are completed work, not `omit`. Built and superseded items add no
implementation scope. For each remaining measure, assign one merit classification:

- `required_now`: repairs an accepted finding, a demonstrated broken contract, or
  is necessary for the proposed repair to be correct.
- `worthwhile_now`: closes a demonstrated gap at proportionate cost but is not a
  prerequisite for the core repair.
- `defer_pair_with`: earns its value with a named client, schema, topology, policy,
  or operational change; record that trigger.
- `omit`: duplicates an existing guarantee, protects an unsupported hypothetical,
  or costs more than the demonstrated risk warrants.

Use a compact disposition table. Include the existing guarantee, incremental
benefit, concrete failure prevented, cost, coupling, confidence, and repository
references in short cells or item notes. Distinguish accepted findings from adjacent
issues and proposal-only items. For repairs, name a regression test or observation
that would distinguish correct behavior from the defect; distinguish executed
checks from proposed checks and source inspection.

Expand consequential decisions and disagreements, not routine completed items.
When evidence is insufficient, mark the assessment `unclear` and name the missing
evidence rather than inventing a status or forcing a verdict. Finish with the
minimal coherent current scope and named deferred triggers. Keep `worthwhile_now`
distinct from `required_now`.

## Workflow

### 1. Establish scope and evidence

- Identify the authoritative proposals or checklist, any accepted findings, and
  the current checkout. Split compound bullets into judgeable measures.
- Read applicable repository instructions and relevant architecture contracts.
  Start with [AGENTS.md](../../../AGENTS.md) and the
  [architecture index](../../../docs/architecture/README.md). Status markers are
  claims to verify against code and tests, not proof of completion.
- Preserve the user's current requirements and constraints: product behavior,
  supported clients, deployment assumptions, compatibility needs, and authorized
  scope. For MUSCE, consider persistent applications and AI-accessible actions when
  relevant. Carry explicit permission to break APIs or a stated absence of
  production users into the review; do not infer either from the project's age.
- For a small, clearly scoped review, assemble the evidence manifest locally. Use
  a fresh discovery agent only when finding the relevant implementation is itself
  substantial. Discovery identifies files and contracts, not recommended verdicts.
- Trace relevant callers, storage, transports, and clients as far as needed to
  establish the guarantee. One hop is a starting point, not a scope boundary.
  Extend read-only evidence discovery within the named task without another gate.

A named module or proposal set is sufficient authorization to discover its relevant
files. Ask only about an unresolved scope choice that materially changes the task;
do not request an exact manifest or repeat approval already given.

For substantial reviews, keep artifacts in `.fleet-review/merits-<UTC timestamp>/`
only after verifying that the intended artifact paths are ignored by Git. Otherwise
use a temporary directory outside the checkout; do not change repository ignore
rules merely to run a review. Keep intent and the evidence manifest there. For a
small review, the manifest and reports can remain in agent messages and the final
response. Do not create tracked summary documents unless requested. If filesystem
writes are forbidden, return all review output in messages.

Review is read-only with respect to source plans and application code. Temporary
probes are allowed within the user's authorized scope; keep them isolated from the
checkout and do not alter package or dependency configuration to enable them.

### 2. Run the integrated reviewer

The orchestrator launches a fresh reviewer without inherited conversation history,
using the available agent API's fresh-context option. Give it the repository,
evidence manifest, raw artifacts, explicit requirements, neutral rubric, and
read-only constraint. Require the output contract for every item.

Independence removes verdict bias, not requirements:

- Pass raw proposals, findings, code, tests, logs, and contracts.
- Preserve product constraints and user authorization. Withhold preferred verdicts,
  stakeholder advocacy, earlier recommendations, and the orchestrator's opinions.
- Do not characterize a measure as essential, overbuilt, cheap, or risky in the
  assignment; those are conclusions for the reviewer to establish.

Save the primary report in the run directory when one is used.

### 3. Validate skeptically

The orchestrator launches a second fresh agent with the same raw scope and
requirements plus the primary report. It attempts to refute every implementation
status and merit classification. It returns `confirmed`, `refuted`, or `unclear`,
with corrected assessments and evidence where applicable.

The validator sees the primary report to test its claims. It does not receive the
orchestrator's preferred outcome. Neither assigned agent needs access to further
subagents to fulfill its role; a lack of nested delegation does not invalidate its
independence from the orchestrator.

If the orchestrator cannot obtain fresh agents, apply the rubric locally and label
that assessment `non-independent`. If only part of the workflow ran independently,
state which roles ran and which are missing. Never present one local pass as the
full reviewer-and-validator workflow.

### 4. Resolve and report

- Ground-check citations and distinguish tests run from tests merely inspected.
- Surface every disagreement. Adopt a correction only when evidence resolves it;
  reserve genuine ambiguity for user decision.
- Lead with validated current scope, then completed/superseded, deferred, and
  omitted items. Keep the final response proportional to the number and importance
  of decisions. Persist primary, validation, and final reports only when using a
  run directory.
- Record affected architecture documents and, for wire changes, generated bindings.
  Name validation gaps such as an unexercised PostgreSQL backend. A merits review
  does not automatically require running the full workspace suite.

### 5. Apply only authorized changes

A review request alone does not authorize implementation or proposal edits. Present
concrete dispositions before asking for any approval still needed. When the user
has already authorized applying the reviewed outcome, proceed within that scope
without another approval gate. Honor an explicit request to reserve final approval.

When authorized to update proposals, mark completed items honestly, preserve useful
deferred work with its trigger, and update architecture status blocks and the
README's Built/Deferred lists together. Write the enduring decision and rationale,
not review history. Follow any separate implementation validation requirement that
actually applies; this skill does not invent one.

## Review discipline

- Judge runtime risk and operational cost, not elegance alone.
- Distinguish single-thread serialization, database constraints, transactions,
  atomic operations, and client behavior. Trace their boundaries before claiming
  that one supplies another's guarantee.
- Require a violated contract and concrete consequence for a race claim. Do not
  dismiss demonstrated authorization gaps, data loss, or broken contracts merely
  because they are adjacent to the original findings.
- Do not let a validator enlarge scope by inventing stronger product promises.
  Optional protocol support benefits only clients that use it; name the required
  client or deployment change.
- Apply the repository's reversibility rule. Cheap additions can wait. Consider a
  likely future need now only when postponement has a concrete high retrofit cost,
  such as a persisted-data migration or substantial changes across callers. Name
  both the evidence of likelihood and the retrofit cost; neither alone is enough.
- Keep fixes in the layer that owns the guarantee. Prefer existing standard-library
  or installed dependency support. Identify dependency/configuration changes as
  user decisions, not incidental implementation work.
