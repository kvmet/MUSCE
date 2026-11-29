"""Mutation checks for the Lean boundary regressions; run from any directory.

Applies each textual mutation (a historical faulty definition or a dropped
validity conjunct), rebuilds, and asserts two things: the build fails, and
it fails at the expected site. Attribution matters: a mutation whose only
failure is inside the model's own proofs (e.g. making `Term.fixedUnder`
vacuous makes `resolveEffects_fixes` a false theorem, which the model proof
rejects at the source) shows the definition is load-bearing in the proof,
not that the regressions cover it. Every `regression` mutation must produce
errors in its test module (`L0/BoundaryTests.lean` unless the entry names
another, such as `L0/MeterTests.lean` for a D4.5 charge) with the model files
still compiling; that is what establishes regression coverage.

Expectations are per mutation and explicit: `regression` (rejected by the
tests in BoundaryTests) or `model` (the mutated definition breaks a model
proof, so no test could compile against it; rejected at the definition).
A decision procedure, check list, or counted (metered) variant reaches each
boundary definition through that one definition, never through a
restatement beside an agreement lemma: a counted variant returns the
uncounted function as its outcome, and an admission or validity condition is
the conjunction of its named steps, which the procedure decides and the meter
counts. A restatement would turn every boundary mutation into a failure of
the agreement proof inside the model, so the regressions could never fire.

Supplements, never replaces, the Lean regressions themselves. Each rebuild
recompiles the mutated module and its dependents; the full run takes tens of
minutes.
"""

import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
PROOFS = ROOT / "proofs"
NOMINAL = PROOFS / "L0" / "Nominal.lean"
TRACES = PROOFS / "L0" / "Traces.lean"
PLAN = PROOFS / "L0" / "Plan.lean"
ENUMERATION = PROOFS / "L0" / "Enumeration.lean"
REDUCED = PROOFS / "L0" / "Reduced.lean"

MODEL_ERROR = re.compile(
    r"error: (L0/(?:Nominal|Traces|Allocation|Enumeration|Plan|Canonical|Reduced)"
    r"\.lean:\d+):\d+")


def test_error(module):
    return re.compile(rf"error: L0/{module}\.lean:\d+:\d+")


# (name, file, exact original text, mutated text, expected site[, test module])
MUTATIONS = [
    ("M1 stale guard domain (no live intersection)", NOMINAL,
     "  | some K => O.live ∩ K\n",
     "  | some K => K\n",
     "regression"),
    ("M2 known domain collapsed across input roles", TRACES,
     "  known a (order.get i)\n",
     "  Finset.univ.biUnion (known a)\n",
     "regression"),
    # The literal superset, not `⊤`: `Finset.top` needs a
    # `Fintype ResolutionMode` instance the model does not provide, and an
    # mutation that fails to elaborate reports at the definition, not the tests.
    ("M3 planning policy admits every mode", TRACES,
     "  ⟨Q.policy ⊆ {ResolutionMode.deterministic, "
     "ResolutionMode.contested}⟩ ::ₘ",
     "  ⟨Q.policy ⊆ {ResolutionMode.deterministic, "
     "ResolutionMode.contested, ResolutionMode.opaque}⟩ ::ₘ",
     "regression"),
    ("M4 admission equality (M = I) dropped", TRACES,
     "⟨Q.M = maxIdentity⟩ ::ₘ",
     "⟨True⟩ ::ₘ",
     "regression"),
    ("M5 result references offered past the reference window", TRACES,
     "    (Finset.range j ×ˢ (Finset.univ : Finset Prm)).image",
     "    (Finset.range (j + 1) ×ˢ (Finset.univ : Finset Prm)).image",
     "regression"),
    # `Term.fixedUnder := True` makes `resolveEffects_fixes` false; the model
    # proof must reject it, so this one can only be caught at the definition.
    ("M6 fixity premise made vacuous", TRACES,
     "  p (resolve t η ρ) = resolve t η ρ",
     "  True",
     "model"),
    ("M7a Known values unchecked against the universe", TRACES,
     "⟨Q.known a q ⊆ (Q.schemas a).ctx.U⟩",
     "⟨True⟩",
     "regression"),
    # `queryEnv_admitted` consumes the actor step, so the model proof
    # rejects this mutation before BoundaryTests compiles.
    ("M7b actor unchecked against the universe", TRACES,
     "⟨Q.actor ∈ (Q.schemas a).ctx.U⟩",
     "⟨True⟩",
     "model"),
    ("M8 goal admitted as if every input were declared", PLAN,
     "  Q.toQuery.validConds + Formula.admitConds Q.goalCtx Q.goal +",
     "  Q.toQuery.validConds + Formula.admitConds { Q.goalCtx with inputs := "
     "Finset.univ } Q.goal +",
     "regression"),
    # `PlanQuery.validB_iff` is the D4.1 decision theorem: validation decides
    # coherence over the live set, so a weaker conjunct breaks that proof
    # before BoundaryTests compiles.
    ("M9 initial observation only Valid, not Coherent", PLAN,
     "    Q.init.Coherent Q.native ∧ FrontierAt Q.initF Q.init",
     "    Q.init.Valid Q.native.containment ∧ FrontierAt Q.initF Q.init",
     "model"),
    ("M10 guard admitted without a refusal reason", NOMINAL,
     "      ⟨α.guards.length = α.guardReasons.length⟩ ::ₘ",
     "      ⟨True⟩ ::ₘ",
     "regression"),
    ("M11 registry admitted without alias admission", PLAN,
     "    Env.admitConds Q.goalCtx Q.goalEnv + "
     "aliasConds Q.native.idComp Q.native.alias_of +\n",
     "    Env.admitConds Q.goalCtx Q.goalEnv + 0 +\n",
     "regression"),
    ("M12 dispatch gate reads the fixed authority context", PLAN,
     "      else if (Q.schemas a.affordance).gate cur Q.actor vs = false "
     "then .blocked .gate",
     "      else if (Q.schemas a.affordance).gate Q.auth Q.actor vs = false "
     "then .blocked .gate",
     "regression"),
    ("M13 guard block reports the first guard's reason, not the first false "
     "guard's", PLAN,
     '        | some i => .blocked (.guard i ((Q.schemas a.affordance).guardReasons'
     '.getD i ""))',
     '        | some i => .blocked (.guard i ((Q.schemas a.affordance).guardReasons'
     '.getD 0 ""))',
     "regression"),
    ("M14 registry admitted without containment declared acyclic", NOMINAL,
     "  ⟨(mt cont).acyclic = true⟩ ::ₘ\n",
     "  ⟨True⟩ ::ₘ\n",
     "regression"),
    # `PlanQuery.Admitted.controlsAcyclic` supplies the Controls flag to
    # `PlanQuery.cT2_3_focusAcyclic`, so the model proof rejects this
    # mutation before BoundaryTests compiles.
    ("M15 registry admitted without Controls declared acyclic", NOMINAL,
     "    {⟨(mt controls).acyclic = true⟩}",
     "    {⟨True⟩}",
     "model"),
    ("M16 goal context admitted with a parameter declared twice", PLAN,
     "    Q.goalCtx.validConds + nativeKindConds",
     "    0 + nativeKindConds",
     "regression"),
    ("M17 exclusions admitted without arity or identity-space checks", TRACES,
     "    Q.exclusionConds\n",
     "    0\n",
     "regression"),
    # `PlanQuery.settle_arity` and `PlanQuery.settle_eq_committed` state the
    # D5.2 arity check, so the model proof rejects this mutation before
    # BoundaryTests section 19 compiles.
    ("M18 actual tuple published without the arity check", PLAN,
     "      if β.length = (Q.schemas a.affordance).resultOrder.length then\n",
     "      if True then\n",
     "model"),
    # `PlanQuery.settle_refused` states the D5.2 classification, so the model
    # proof rejects this mutation before BoundaryTests section 19 compiles.
    ("M19 handler refusal forwarded without its resolution mode", PLAN,
     "      if (Q.schemas a.affordance).mode = .deterministic then "
     ".error .deterministicRefusal\n      else .refused rsn\n",
     "      .refused rsn\n",
     "model"),
    # The label generator's output theorems hold at any charge, so the model
    # compiles and only MeterTests section 7's budgets reject the mutation.
    ("M20 label generator's mode test charged nothing", ENUMERATION,
     "    o.bind (o.call (Call.unit (admitted a))) fun ok =>\n",
     "    o.bind (o.call ⟨0, .ok (admitted a)⟩) fun ok =>\n",
     "regression", "MeterTests"),
    # `canonBetaM_out` holds at any charge, so the model compiles and only
    # MeterTests section 8's budgets reject the mutation.
    ("M21 canonical frontier test charged nothing", REDUCED,
     "  o.bind (o.call (Call.unit (decide (F + cq.length ≤ sc.M)))) fun ok =>\n",
     "  o.bind (o.call ⟨0, .ok (decide (F + cq.length ≤ sc.M))⟩) fun ok =>\n",
     "regression", "MeterTests"),
    # `PlanQuery.plan_out` states that D4.9 raises `namedAboveFrontier` when
    # C-T3.6 premise 1 fails, so the model proof rejects this mutation before
    # BoundaryTests section 22 compiles.
    ("M22 entry point runs D4.8 without deciding premise 1", REDUCED,
     "  o.bind (o.call ⟨Multiset.card Q.namedBelowConds,\n"
     "    if Q.NamedBelow then .ok () else .error .namedAboveFrontier⟩) fun _ =>\n",
     "  o.bind (o.call ⟨Multiset.card Q.namedBelowConds, .ok ()⟩) fun _ =>\n",
     "model"),
    # `canonBetaM_out` holds at any scan charge, so the model compiles and only
    # MeterTests section 8's budgets reject the mutation.
    ("M23 Create-order scan charged nothing", REDUCED,
     "  o.bind (o.call ⟨cqC.1, .ok cqC.2⟩) fun cq =>\n",
     "  o.bind (o.call ⟨0, .ok cqC.2⟩) fun cq =>\n",
     "regression", "MeterTests"),
    # `tabsM_out` holds at any charge, so the model compiles and only
    # MeterTests sections 6 and 9's budgets reject the mutation.
    ("M24 table slot values charged nothing", ENUMERATION,
     "  o.bind (o.call ⟨(rels.flatMap fun r => (finList U).map fun s => (rv r s).1).sum +\n",
     "  o.bind (o.call ⟨0 * (rels.flatMap fun r => (finList U).map fun s => (rv r s).1).sum +\n",
     "regression", "MeterTests"),
    # Tech debt: no mutation reopens a new subject's unmentioned slot in
    # `relVals` (`else [none]`). `relTab_mem_relVals` rewrites that branch with
    # `List.mem_singleton`, so the mutation fails in Enumeration.lean although
    # the theorem stays true; MeterTests section 6 never compiles against it.
    # Prove that membership without the singleton rewrite, then add the
    # mutation as `regression` in MeterTests.
]


def build(module="BoundaryTests"):
    return subprocess.run(
        ["lake", "build", f"L0.{module}"], cwd=PROOFS,
        capture_output=True, text=True, timeout=14400)


def run_mutation(name, path, original, mutated, expect, module="BoundaryTests"):
    text = path.read_text()
    count = text.count(original)
    assert count == 1, f"{name}: anchor found {count} times, expected 1"
    path.write_text(text.replace(original, mutated))
    try:
        result = build(module)
        out = result.stdout + result.stderr
        if result.returncode == 0:
            print(f"FAIL: {name}: build succeeded with the faulty definition")
            return False
        model_failed = MODEL_ERROR.search(out) is not None
        tests_failed = test_error(module).search(out) is not None
        if expect == "regression":
            if model_failed:
                print(f"FAIL: {name}: only the model proof rejected it "
                      f"({model_files(out)}); the regressions never fired, so "
                      f"they do not establish coverage")
                return False
            if not tests_failed:
                print(f"FAIL: {name}: build failed but no error was reported "
                      f"in L0/{module}.lean")
                return False
            print(f"ok: {name}: rejected in L0/{module}.lean "
                  f"(regression coverage)")
            return True
        if not model_failed:
            print(f"FAIL: {name}: expected the model proof to reject it, "
                  f"but no model-file error appeared")
            return False
        print(f"ok: {name}: rejected in the model proof ({model_files(out)}); "
              f"definition load-bearing in the bridge, not test coverage")
        return True
    finally:
        path.write_text(text)


def model_files(out):
    return ", ".join(sorted({m.group(1) for m in MODEL_ERROR.finditer(out)}))


def main():
    result = build()
    if result.returncode != 0:
        print("baseline build failed:")
        print(result.stdout[-4000:])
        print(result.stderr[-4000:])
        return 1
    print("baseline: L0.BoundaryTests builds clean")

    failed = [m[0] for m in MUTATIONS if not run_mutation(*m)]
    for module in ("BoundaryTests", "MeterTests"):
        result = build(module)
        assert result.returncode == 0, "restore failed to rebuild clean"
    if failed:
        print(f"{len(failed)} mutation(s) misattributed or survived: {failed}")
        return 1
    n_reg = sum(1 for m in MUTATIONS if m[4] == "regression")
    print(f"all {len(MUTATIONS)} boundary mutations rejected: {n_reg} at the "
          f"regression site, {len(MUTATIONS) - n_reg} at a load-bearing model "
          f"proof")
    return 0


if __name__ == "__main__":
    sys.exit(main())
