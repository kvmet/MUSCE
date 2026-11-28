# 2. Native structural construction (Layer 0)

> Status: rewritten to the Entity-only core; review status is in the
> [rework register](rework-register.md). Correspondence
> with production mutation traces remains unproved.

This defines the structural part of [C-D2.5](02-transitions.md). It operates on
finite maps, not on an executing handler. Let `U = O.L union B` as in C-D2.2.

## C-D2.6 Candidate patch

For each old live subject, start with its relation targets and ordinary component
presence in `O`. For each new subject in `B`, start with no relation target and
no ordinary component (C-D2.2). Apply all normalized explicit slot assignments
simultaneously, producing `P*` and `C*`. A relation-presence constraint chooses
a target in `U`; all constraints on that slot must agree with the choice. This
target is the only free choice in the patch, for old and new subjects alike.

Unmentioned old ordinary component slots and relation slots retain their original
values at this stage. Unmentioned slots of a new subject stay absent. A negative
component or clear-relation clause on a subject outside `U` already holds. A
positive clause on such a subject cannot hold. Reject any positive relation
assignment whose source or target is outside `U`.

The candidate need not satisfy final native invariants before destruction.
Final validation occurs after closure. Effects that differ only by aliases still
constrain the same slot. An ordinary component here excludes Id and registered
relation forward-components; those are normalized by C-D2.4.

## C-D2.7 Death closure

Let `D0` be the identities in `U` named by Destroy or RemoveComponent(Id). Define:

```text
F(D) = D0 union D union
       {s in U : some DespawnSources relation r has P*_r(s) in D}
D = least fixed point of F
```

Compute it with a worklist:

```text
D = set(D0)
pending = list(D0)
while pending is not empty:
    target = pending.pop()
    for each DespawnSources predecessor s of target in P*:
        if s not in D:
            D.add(s)
            pending.push(s)
L' = U minus D
```

This worklist is the reference procedure for D4.5's charges: it finds each
target's DespawnSources predecessors by scanning `U`. Exhaustion depends on the
chosen procedure, so equal budgets need not give equal completion outcomes
across implementations. An indexed alternative must enumerate the patched `P*`
predecessors exactly and charge its index construction, maintenance, lookup,
and iteration.

Use the patched graph. An explicit detach can therefore rescue a source before
its old target is removed in this nominal prediction. Multiple destruction roots
are processed together. This is not a claim that all orders of actual World calls
have the same result.

A sequential handler can realize that rescue by detaching the source before
despawning its target. Despawning first can destroy the source. This is a trace
choice for that case, not a universal handler order; C-D2.1 governs mismatches.

## C-D2.8 Relation repair

Remove every outgoing relation and ordinary component of subjects in `D`. For
each survivor `s` and relation `r`, repair the target from the fixed map `P*`:

- Retain None or a target in `L'`.
- For Detach with a target in `D`, use None.
- For DespawnSources, a survivor cannot point into `D` by C-D2.7.
- For Reparent with a target in `D`, follow that relation through dead targets to
  the first survivor. Return None if the path ends or repeats a dead identity.

```text
reparent(target, P*, D):
    seen = empty_set
    while target in D:
        if target in seen:
            return None
        seen.add(target)
        target = P*(target)
    return target
```

Each repair reads `P*`; it does not read another repair's partly updated graph.
For relation kinds that permit cycles, the first survivor can be `s` itself.
Validate acyclicity on the repaired graph for every acyclic kind except Focus;
Containment and Controls are registered acyclic kinds and receive this
validation. Focus receives its additional repair next. Invalid candidates are
rejected.

## C-D2.9 Focus and derived reads

Controls targets point from a controlled entity to its controller. Let `G_ctl`
be the repaired Controls target function. A Focus edge `s -> t` is valid exactly
when `s != t` and following `G_ctl` from `t` reaches `s` along a nonempty path.
This makes `t` a proper Controls descendant of `s`; the path follows stored
targets from the focused entity back to the controller. For example,
`G_ctl(t) = Some(s)` permits `Focus(s) = Some(t)`.

Retain each valid Focus edge and clear each invalid one. Then validate all
remaining native invariants, including Focus acyclicity and live endpoints.

This applies the sparse frame at the predicted final boundary. Actual Controls
mutations can temporarily invalidate and clear a Focus that would be valid in
the final graph. Such loss is a prediction mismatch, not a requirement that the
handler restore Focus. An intended final loss can be declared as
`ClearRelation(s, Focus)`. Focus must be registered in the authored vocabulary
to name that effect.

For surviving subjects, old and new, ordinary components take their values from
`C*`. All nonlive subjects have no components.
Derive Id presence from `L'` and relation-component presence from repaired targets.
Compute locus using final containment and final Locus markers, as in C-D1.3.
Recheck every final structural clause in C-D2.3, including the boundary-aware locus
clauses. Any disagreement rejects the candidate.

## C-D2.10 Exact structural frame

The construction permits only these structural changes. For an old identity
the change is from its value in `O`. For a new identity in `B` the change is
from the empty start of C-D2.2: live, no relation target, no ordinary
component, and the derived reads of that state.

| Slot | Permitted cause of change |
| --- | --- |
| Liveness | Membership in the death closure |
| Ordinary component presence | Explicit normalized assignment or subject death |
| Relation target | Explicit normalized assignment, subject death, target cascade repair, or invalid Focus cleanup |
| Id or relation-component presence | Change of its underlying native slot |
| Locus | Change of a primitive read used by the original ancestor lookup |

All other structural slots retain their values: an old slot its value in `O`,
a new subject's slot its absence.

The locus lookup reads subject liveness, containment targets along the traversed
path, and marker presence at each visited strict ancestor, stopping at the first
marker. Preserving those reads preserves locus. A changed read permits only the
locus derived by C-D2.9, never an independent locus assignment.

## Source correspondence

Native policy definitions are in
[relation.rs](../../../musce_core/src/relation.rs). Allocation, live relation
checks, and immediate cascade operations are in
[World](../../../musce_core/src/world.rs): `alloc_id`, `spawn`, `relate`,
`despawn_with_cause`, and `despawn_relation`. Focus validity and immediate cleanup
are in [control.rs](../../../musce_core/src/control.rs): `validate_focus` and
`clear_invalid_focus`. Locus is defined by
[enclosing_locus](../../../musce_core/src/containment.rs).

These sources establish the primitive meanings. They do not establish the
simultaneous composite predictor above. In particular, no permutation or
registration-order equivalence is assumed. The test-only
[EffectOracle](../../../musce_action/src/contract.rs) checks advertised effects;
it does not yet check this complete frame. Facts, narration, mutation errors,
and intermediate trace behavior remain outside this final predicate relation.
