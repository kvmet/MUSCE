# Lean coverage map (criterion 7)

> Status: Sections 1 through 3 audited against `proofs/L0/`; Sections 4
> through 6 proved over the successor interface and instantiated with the
> Section 1 through 3 model. Open rows block completion.

Criterion 7 and the [Lean completion gate](README.md#lean-completion-gate) define
completion. Each row maps a specification item to its Lean counterpart with a
verdict. **Full** means the same domain, premises no stronger, and a conclusion
no weaker, directly or through a named bridge. **Partial** names what is
narrower. **Missing** has no counterpart. **Spec gap** means the specification
is ambiguous or wrong, with a concrete case. Every listed theorem depends only
on `propext`, `Classical.choice`, and `Quot.sound`.

Paths: `Lg` Language, `Ob` Observation, `Tn` Transitions, `N` Nominal,
`A` Allocation, `T` Traces, `E` Enumeration, `S` Search, `X` Exec, `P` Plan, all under
`proofs/L0/`.

## Section 1

| Item | Lean | Verdict |
| --- | --- | --- |
| C-D1.1 values, vocabulary | `Entity`, `identities`, `Context` | Full |
| C-D1.2 terms, formulas | `Term`, `Formula` | Full |
| C-D1.2 modes | `Position`, `Term.AdmittedAt`, `PlanQuery.goalCtx` (P) | Full: a goal is admitted in its own context; a root goal declares no inputs, so `Input(q)` is rejected (BoundaryTests section 9) |
| C-D1.2 `PlanArgument` | `PlanArgument` (A) | Full |
| C-D1.3 primitive reads | `Observation`, `Observation.Valid`, `Observation.Coherent` | Full: `Coherent` adds `live ⊆ identities` to `Valid` |
| C-D1.3 derived aliases | `Observation.idCoherent`, `Observation.aliasCoherent`, `Observation.Coherent`, `PlanQuery.Valid` (P) | Full: the Id and forward-component reads are slots that `Coherent` fixes to their primitives, so they carry no independent value; D4.1 admits only a coherent initial observation (BoundaryTests section 10) |
| C-D1.3 locus | `locus`, `locus_correct` | Full |
| C-D1.3 native invariants | `Valid` checks containment only | Partial: C-D1.3 names five invariants; `Coherent` covers live endpoints, absent dead reads, and derived-read coherence, but checks acyclicity for containment only and omits Focus validity on the initial observation. Successors satisfy registered acyclicity and Focus validity (`nominal_successor_coherent`, `cT2_3_focusAcyclic`) |
| C-D1.4 atoms | `Atom`, `atomTrue` | Full |
| C-D1.5 bindings, domains | `Env`, `resolve`, `formulaTrue` | Full (total `Env`; see C-T1.1) |
| C-D1.6 validation | `Formula.Admitted`, `Env.Admitted`, `Formula.Admitted.decidable`, `Env.Admitted.decidable` (Lg); `Schema.Admitted.decidable` (N) | Full: each check (unique declarations, registered identifiers, term modes, local scope, the universe bound) is decided without `Classical` and without reading an observation; the schema admission decision reduces in the kernel (BoundaryTests section 13). Under a total `Env` the required-bindings check is the term-mode check; `cT1_1_complete` shows unread bindings never matter |
| C-D1.7 affordances | `Schema` (`guards`, `guardMasks`, `guardReasons`), `Schema.Admitted`, `Effect`, `ResolutionMode` (N) | Partial: ordered guards each carry a refusal reason, and admission requires one reason per guard (BoundaryTests section 13); the gate is not yet C-D1.7's `gate(auth, actor, GroundAction)` |
| C-T1.1 unique resolution | `cT1_1`, `cT1_1_complete` | Full: resolution is a total function, and truth reads the environment only at the formula's free terms, so any completion of a partial binding map gives the same truth |
| C-T1.2 substitution | `cT1_2` | Full |
| C-T1.3 evaluation | `evaluate`, `cT1_3`; `evaluateC`, `evaluateC_snd` (Lg) | Full: `evaluateC` counts one unit per witness attempt and per atom evaluation plus the atom's reads (a locus atom's reads are its container and marker reads), and has `evaluate`'s outcome |
| C-T1.4 renaming | `cT1_4`, `cT1_4_canonical`, `Formula.freeFixed` | Full: the premise fixes only the free terms and constants the formula reads |
| C-T1.5 restriction | `Formula.Sat`, `cT1_5_sat_mono`, `cT1_5_domain_mono` | Full: every satisfying assignment over the restricted domain is a satisfying assignment over the original; truth follows |
| C-T1.5 knowledge | `cT1_5_knowledge_implies_canonical` | Full |
| C-T1.5 local renaming | `Formula.mapLocals`, `cT1_5_rename` | Full: a map `L → L'` injective on the declared locals, with the image list as the renamed declarations. Capture freedom comes from validation's local scope (`WellScoped`), part of the statement's validated-formula assumption |
| C-T1.5 reorderings | `cT1_5_locals_perm`, `cT1_5_atoms_perm` | Full |

## Section 2

| Item | Lean | Verdict |
| --- | --- | --- |
| C-D2.1 boundary | `resolveEffects`, `finalClausesC`, `Nominal` | Full |
| C-D2.2 primitives | `rsOf`, `RelMeta` | Full |
| C-D2.2 bindings | `NominalInputs`, `NominalBindings`, `createParams` | Full: `beta` injective on the declared Create parameters, so a repeated `Create(p)` names one result (BoundaryTests section 8) |
| C-D2.3 clauses, Area | `clause`, `InArea` | Full |
| C-D2.4 normalization | `pinsRel*`, `D0Of`, `compC` | Full |
| C-D2.5 relation | `Nominal`; `nominalStep`, `nominalStep_error`, `nominalStep_ok`, `nominalStep_nil`, `betaOut_nominalStep` (E) | Full: at supplied `B`, `beta`, and frontier, `nominalStep` reports `malformedBindings` exactly when C-D2.1 and C-D2.2 fail (`NominalInputs`), and otherwise lists exactly the nominal successors; the empty list is exactly an impossible conjunction at well-formed bindings. C-D3.9 applies it only at bindings that pass its Create certificate, where it never errors and the binding emits exactly its list; an enumerated binding that fails the certificate is a rejected choice, not a supplied binding. Exhaustion is the D4.5 meter (C-D3.9 row) |
| C-D2.5 read assumptions of `O'` | `nominal_successor_coherent`, `cT2_3_coherent`, `AliasesWF` | Partial: alias well-formedness is the premise `AliasesWF`, not yet the registry admission C-D1.3 requires |
| C-D2.6 candidate | `Candidate`, `Candidate.WF` | Full |
| C-D2.7 death closure | `closureC` (N); `pushNew`, `worklist`, `cT2_1_worklist` (Tn); `predCands`, `predScanC`, `relScanC`, `closeLoopC`, `rootsC`, `closureWL`, `closureWL_snd` (E) | Full: `closureC` states the least fixed point; the procedure runs the spec's worklist (`closureWL`): roots pushed once each, then pop a target and push each DespawnSources predecessor not yet in `D`, with `|U|` pops as fuel. Every identity is pushed at most once, so the fuel suffices, and the result equals `closureC` for every order of the pending roots and of each target's candidates and at every fuel from `|U|` on (`cT2_1_worklist`, `closureWL_snd`). The model enumerates the predecessors of a target by reading `P*` at each identity of `U` for each DespawnSources relation (see the D4.5 row) |
| C-D2.8 repair | `repairTarget`, `finalRel`, `validC` | Full |
| C-D2.9 Focus | `focusSlot`, `focusSlot_eq_some_iff`, `focusRetain` | Full: validity is judged on the C-D2.8 repaired Focus target (BoundaryTests section 7) |
| C-D2.9 derived reads | `compC`, `projC` | Full |
| C-D2.10 liveness, components | `cT2_3_frame_live`, `cT2_3_frame_comp` | Full |
| C-D2.10 relation targets | `cT2_3_frame_rel`, `cT2_3_frame_focus` | Full: an unmentioned slot of a survivor keeps its value unless its original target dies (target cascade repair); for Focus, also unless the repaired edge fails C-D2.9 validity (invalid Focus cleanup) |
| C-D2.10 Id, alias rows | `cT2_3_frame_id`, `cT2_3_frame_alias`, `Observation.idRead_frame`, `Observation.forwardRead_frame` | Full for Id: the read changes exactly when liveness changes. Full under `AliasesWF` for forward-components (see the C-D2.5 row): the read changes exactly when `R_r` set-ness changes |
| C-D2.10 sparse locus | `locus_frame_sparse`, `cT2_3_frame_locus_sparse`, `Observation.lookupAgrees` | Full: agreement is required only on the reads the original lookup traverses, stopping at the first marker. Subject liveness is not a separate premise: in a valid observation it is decided by the container read of the subject |
| C-T2.1 | `cT2_1_fix`, `cT2_1_reach`, `cT2_1_least`, `cT2_1_worklist` | Full |
| C-T2.2 | `cT2_2_*` | Full: the DespawnSources survivor step is `cT2_2_despawn_survivor` |
| C-T2.3 coherence | `cT2_3_coherent`, `cT2_3_valid`, `cT2_3_focusAcyclic`, `locus_correct` | Partial: as the C-D2.5 read-assumptions row |
| C-T2.3 frame | C-D2.10 rows | Full, as those rows |
| C-T2.3 locus read change | `cT2_3_locus_change_read_change` | Full: the changed read is one the original lookup traverses before it stops at the first marker |
| C-T2.4 soundness | `cT2_4_sound`, `cT2_4_acceptIff` | Full: the successor-side binding conditions follow from construction and validation; `emits` checks only `NominalInputs` |
| C-T2.4 conditional completeness | `cT3_5_complete` | Full for the C-D3.9 choice set |

## Section 3

| Item | Lean | Verdict |
| --- | --- | --- |
| C-D3.1 | `PlanArgument`, `ValidRef`, `candidateArgs` | Full |
| C-D3.2 | `Bnd`, `storeOf`, `resolveAction`, `applicable` | Full |
| C-D3.3 | `Query.known`, `candidateArgs`, `schemaGuards` | Full |
| C-D3.4 | `allocate`, `allocRun`, `FrontierAt`, `HighWater`, `highWater_step`, `highWater_trace` (A, T) | Full: the allocation history is the list of identities issued so far; one certified advance and a whole chain keep the high-water clause at the next frontier, issue nothing already in the history, and keep it free of repeats. Values below `F` need not be in the history. The initial clause is the premise C-T3.3 names |
| C-D3.5 | `Certificate`, `NominalCertified` | Full |
| C-D3.6 | `TraceStep`, `storeOfSteps` | Full |
| C-D3.7 | `PlanQuery.N`, `traceB`, `PlanQuery.E`, `PlanQuery.W`, `PlanQuery.locals_le_W`, `PlanQuery.Relabeling`, `cD3_7_relabel` (P); `TraceRelabel`, `WFTransport`, `mapTraceStep`, `distinctChain_iff`, `cD3_7_floor`, `cD3_7_locals_alias` (T) | Full for relabeling: over a completed nominal trace in the query's scope, a bijection fixing `N ∪ B ∪ E` and the value of every free term of the goal and of each step's effects and guards, with each head state transported below its frontier, meets `TraceRelabel`, the exclusion set's fixity, and C-T1.4's premise for the goal and every guard at every position. The well-formedness premise covers head states only, and the original states' bound comes from the trace. `E` is the exclusion values alone: `WeightFn` reads only planned labels, so the weight context holds no Entity value. Frontier: Full, transport keeps the frontier counter fixed; the identity numbered `F` may move. Quotient: condition 3's floor is necessary for every `W` (`cD3_7_floor`) and not per query (`cD3_7_locals_alias`); no merge criterion is defined because the specification leaves its sufficiency open |
| C-D3.8 | `WeightFn`, `Excluded` | Full |
| C-D3.9 | `SuccChoiceT`, `emits`, `succSetL` (T); `enumLabel`, `enumSucc`, `labelOut`, `succOut`, `mem_labelOut`, `mem_succOut`, `validTab_iff`, `meterOf_enumSucc` (E) | Full: a total procedure in the spec's loop order (label and mode, resolution, applicability and exclusion, `F'`, `β`, schema and Create certificate, tables, validation, emission) whose output as a set is `succSetL` under every iteration order that lists each vocabulary and exactly the scope's labels (`Order.Covers`); every test decides without `Classical`. Errors propagate through `Ops`; the model's tests are total, so none is raised. Every test, iteration, and emission is charged, so a cutoff reports exhaustion (D4.5) |
| C-D3.10 | `succSetL_finite` (T), `cD3_10_traces_finite`, `Observation.restrict`, `Observation.eq_of_restrict_eq`, `cD3_10_bound` (P), BoundaryTests section 11 | Full: represented traces from the initial state within `H` form a finite set, effective enumeration is C-D3.9's procedure, and the `F'=5` counterexample is proved (no nominal one-step trace with `F' <= 3` reaches the goal). The pairs `(O, F)` with `O` coherent and `1 <= F <= M` number at most `M * 2^J * 2^(c*J) * (J+1)^(r*J)` with `M = maxIdentity`, `J = maxIdentity + 1`, `c` the ordinary components (`ordinaryComp`), and `r = |R|`: a coherent observation is determined by its primitive tables over `I` (`eq_of_restrict_eq`). The bound fixes the observation's `containment` and `marker` fields, which are the spec's fixed native containment relation and locus marker (C-D1.3), not reads |
| C-T3.1 | `ValidAction`, `cT3_1_action_resolves`, `resolveAction_eq_some`, `cT3_1_action_extend`, `cT3_1_partial` (A) | Full: a validated action resolves against a complete prefix store to the tuple of its per-input values; any later extension keeps that resolution; on a partial store resolution fails exactly when some input names a missing key |
| C-T3.2 | `cT3_2_guard`, `resolveEffect_bindTerms` | Full |
| C-T3.3 advances | `cT3_3_advance_iff` and helpers | Full |
| C-T3.3 Create bindings, cross-occurrence freshness | `allocRun_eq_some`, `cT3_3_run`, `cT3_3_run_realize`, `cT3_3_certificate_iff`, `cT3_3_create_bindings` (A), `cT3_3_issued_disjoint`, `cT3_3_issued_fresh`, `highWater_trace` (T) | Full: `k` allocations issue exactly `Issued F (F+k)` without repeats and every certificate with its Create set in the interval is a run of `F'-F` allocations; Create parameters bind distinct interval members; in a nominal trace (and a represented one, through `cT3_5_trace_sound`) issued intervals of distinct steps are disjoint, and each issued identity is not live at any earlier head state and not in the earlier history |
| C-T3.4 formulas | `cT3_4_trace_formulas` (T); `maskDom_map`, `cT3_4_formulas_masked`, `PlanQuery.cT3_4_goal`, `PlanQuery.cT3_4_guards` (P) | Full: over each formula's own C-D3.3 domain; with the mask members in `N` the transported masked domain is the image of the original, so the goal and every guard decision of a participating schema agree in each transported state |
| C-T3.4 transition | `cT3_4_transition`, `cT3_4_traceLift` | Full per step and over a trace |
| C-T3.4 provenance, weights | `cT3_4_trace_provenance`, `cT3_4_trace_weights` | Full |
| C-T3.4 exclusions | `resolveAction_map` (A), `cT3_4_trace_resolution`, `cT3_4_trace_exclusions` (T) | Full: at each position the transported label resolves in the transported prefix store to `vs.map p` exactly when the original resolves to `vs`, and the exclusion decision on that tuple agrees |
| C-T3.4 merge necessity, prefix counterexample | `Observation.merge`, `cT3_4_floor_twins`, `cT3_4_merge_onto_named`, `cT3_4_merge_read_disagreement`, `cT3_4_read_disagreement_instance`, `nominalCertified_frontierAt`, `maxIdentity_not_live`, `cT3_4_maxIdentity_dead` (T); `prefix12_original`, `prefix12_swap`, `prefix12_renamed` (BoundaryTests section 12) | Full for the three merge counterexamples (each merge fixes the named identities and, where stated, keeps the floor count, yet flips truth) and for the prefix counterexample: no state of a nominal trace has `M` live, the swap of 2 and `M` meets `TraceRelabel` at the prefix, the original prefix has a nominal continuation that Creates 2 and resolves the stored `ResultRef` to a live input, and the renamed prefix's reference holds `M` in every extension. Merge sufficiency is open by the specification's own statement (C-D3.7, C-T3.4), so it owes no Lean |
| C-T3.5 termination | `enumSucc`, `enumSucc_out`, `mem_succOut` (E) | Full: `enumSucc` is a structural fold over finite lists (no `partial`), and its uncut run returns a list that is exactly `succSetL` |
| C-T3.5 one step | `emits_stepOk`, `cT3_9_step_complete` | Full |
| C-T3.5 represented to nominal | `cT3_5_trace_sound`, `TraceInScope`, `cT3_5_trace_iff` | Full: concludes `NomTrace` and every per-position premise of `cT3_5_trace_complete`, so the two directions form an iff over the same scope |
| C-T3.5 nominal to represented | `cT3_5_trace_complete`, `queryTraceComplete` | Full |
| C-T3.5 applicability | `registryOf` (guards from `schemaGuards`) | Partial: the gate is a fixed per-schema test, not C-D1.7's `gate(auth, actor, GroundAction)` over an opaque authority context |

## Section 4

| Item | Lean | Verdict |
| --- | --- | --- |
| D4.1 validation | `PlanQuery`, `PlanQuery.Admitted`, `PlanQuery.Valid`, `Observation.CoherentOnLive`, `Observation.coherentOnLive_iff`, `PlanQuery.validB`, `PlanQuery.validB_iff`, `PlanQuery.validChecks`, `PlanQuery.validChecks_all`, `PlanQuery.iface` (P); `Query.Valid.decidable` (T) | Partial: the registry's alias admission and the authority context of C-D1.7 are not yet part of validation (see C-D2.5 and C-T3.5 applicability). Otherwise: `validate` runs `validB`, decided without `Classical`. Structural validation is decided outright; coherence is decided over the live set and equals `Coherent` on an observation whose reads at nonlive identities are absent (`Observation.Supported`, the part of O1 that ranges over all identities, which no procedure can check on total read functions; D4.1 takes the observation's coherence as given, and `c1` carries it as D6.1 premise 3). `validate` charges one unit per validation step (`PlanQuery.validChecks`, `validChecks_all`): one per instance of `ValidOnLive`'s bounded quantifiers, with a schema's and the goal's admission split into their checks (`Schema.admitChecks`, `Formula.admitChecks`, `Env.admitChecks`), plus one per observation read of the coherence steps (`PlanQuery.validReads`). |
| D4.2 nodes, edges | `PNode`, `PlanQuery.model`, `PlanQuery.tuple_congr` (P) | Full through `tuple_congr`: nodes are represented traces, finer than `(O, F, Bnd, p)`; goal truth, applicability, weights, and the tuples of `Post_Q` read only the tuple |
| D4.3 routes, cost | `Route`, `Succ`, `cost` (S) | Full |
| D4.4 results | `SearchResult`, `runResult`, `meterResult` (S) | Full |
| D4.5 meter | `charge`, `chargeN`, `meterOps`, `meterOps_call_run`, `meterOps_call_ok`, `meterOps_call_add`, `meterOf_bind_cut`, `meterOf_bind_pass` (S); `evaluateC`, `boundChecks`, `nodupChecks`, `Formula.admitChecks`, `Formula.admitChecks_all`, `Env.admitChecks`, `Env.admitChecks_all` (Lg); `schemaGuardsC`, `Effect.admitChecks`, `Effect.admitChecks_all`, `Schema.admitChecks`, `Schema.admitChecks_all` (N); `resolveArgsC`, `resolveArgsC_snd` (A); `Registry.guardWork`, `registryOf_guardsC` (T); `appC`, `appC_snd`, `rootC`, `rootC_snd`, `closureWork`, `closureWL`, `closureWL_snd`, `reparentWalkC`, `reparentWalkC_snd`, `repairTargetC`, `repairTargetC_snd`, `reachC`, `reachC_true`, `focusSlotC`, `focusSlotC_snd`, `repairWork`, `mentionsRelC`, `mentionsRelC_snd`, `mentionsCompC`, `mentionsCompC_snd`, `ordinaryCompC`, `ordinaryCompC_snd`, `pinC`, `pinC_snd`, `areaC`, `areaC_snd`, `locusScanC`, `locusScanC_snd`, `clauseC`, `clauseC_snd`, `validTabChecks`, `validTabChecks_all`, `certChecks`, `certChecks_all`, `meterOf_enumLabel`, `enumLabel_atomic`, `Ops.allM`, `Ops.anyM`, `allC_atomic`, `anyC_atomic`, `reparentWalkM`, `repairTargetM`, `repairTarget_atomic`, `closureWLM`, `closureWL_atomic` (E); `PlanQuery.validChecks`, `PlanQuery.validReads`, `PlanQuery.evalGoalC`, `PlanQuery.appWork`, `PlanQuery.iface` (P) | Full, under the decided reading that a walk or scan is charged per visited identity and per inspected effect or vocabulary member: one unit for a whole walk would let a small budget hide arbitrarily much engine work. Every charge pays for one operation, and each charge precedes the operation it pays for. A call charges its work before it yields its outcome. One call charging an errorless procedure's counted work meters exactly as the procedure charging step by step at every budget: the charge splits at any point (`meterOps_call_add`), a cut inside a prefix is exhausted whatever the later steps would do (`meterOf_bind_cut`), and the walks and scans are written step by step with the same meter (`repairTarget_atomic`, `allC_atomic`, `anyC_atomic`, `closureWL_atomic`); `post` charges the C-D3.9 procedure's counted work as one call with the same exhausted or error outcome (`enumLabel_atomic`). Each counted variant has the uncounted outcome (`evaluateC_snd`, `resolveArgsC_snd`, `appC_snd`, `rootC_snd`, `closureWL_snd`, `reparentWalkC_snd`, `repairTargetC_snd`, `reachC_true`, `focusSlotC_snd`, `mentionsRelC_snd`, `mentionsCompC_snd`, `ordinaryCompC_snd`, `pinC_snd`, `areaC_snd`, `locusScanC_snd`, `clauseC_snd`, `validTabChecks_all`, `certChecks_all`, and the `admitChecks_all` lemmas), so the nominal successor set and the uncut optimum are unchanged. The procedure charges each label, frontier, binding, and table iteration and each emission; the resolution at one unit per input, a `ResultRef` input being one read of the binding store (`resolveArgsC`); applicability at one read per liveness test, one unit for the gate and the exclusion test, and the guards' witness attempts, atom evaluations, and reads (`appC`); a binding's schema and certificate test at one unit for the schema lookup and the frontier's range, one per live identity and member of `B` it compares, one per effect scanned for `Create` values, and one per pair of effects tested for injectivity, up to the first failure (`certChecks`). A table's validation charges the death closure as C-D2.7's worklist (`closureWork`, `closureWL`): each identity of `U` with its root scan of the effect list (`rootC`) and each root's push; then each pop, each relation tested for DespawnSources, for a DespawnSources relation one read of `P*` per identity of `U` (the predecessor scan), and per predecessor found one membership test in `D` and, when it is new, one push; the repair (`repairWork`): each survivor slot iterated, its read of `P*` and survival test, and for a Reparent target in `D` each identity the walk visits and each dead identity's read, so a walk through `k` dead identities to a survivor costs `2k + 1` (`reparentWalkC`), plus each read of a Focus slot's reachability test (`focusSlotC`); and its checks up to the first failure (`validTabChecks`): a pin at one read, a component pin at one unit per relation inspected for an alias and the ordinary-component test (`pinC`, `ordinaryCompC`), a frame slot at one unit plus its mention test, which charges each effect inspected up to the first that names the slot (`mentionsRelC`, `mentionsCompC`), one unit per acyclicity step and target check, and per final clause one unit plus each read, a component clause running its parts up to the first failure, one unit per relation inspected for an alias with one read per alias, then the ordinary-component test, and a locus clause charging each member of `insert e L'` it visits, each container and marker read of that member's area walk (`areaC`), and each read of its locus lookup (`locusScanC`). `validate` charges each validation step, with admission split into one check per term mode, registered identifier, declaration uniqueness, scope, and universe bound instance (`Schema.admitChecks`, `Formula.admitChecks`, `Env.admitChecks`), plus each observation read of the coherence steps (`validReads`); `goal` charges the evaluator's count, and `labels` each label's iteration, mode test, resolution, and applicability work. One unit each, as single operations: a label's mode test, a weight call, and a projection, which reuses the validation's closure and repair. MeterTests sections 1 to 4 check a Reparent walk through three and four dead identities (slot work 9 and 11), exhaustion inside the walk and the uncut outcome one unit past the full work, a mention test that stops at the second of four effects, and a closure over six identities whose DespawnSources chain of `k` predecessors costs `11k + 22` (33, 44, 55, 66 for `k` from 1 to 4), exhausted inside its second pop and one unit short, with the closure one unit past the full work. The full-`U` predecessor scan per pop is C-D2.7's declared reference procedure, so its charges are the spec's |
| D4.6 procedure | `visit`, `atNode`, `labelStep`, `search` (S) | Full: one definition run under the uncut and the metered interpretation |
| T4.1 | `t4_1_sound`, `t4_1_noErr`, `t4_1_route_rep`, `t4_1_rep_route`, `t4_1_witness`, `t4_1_cover`, `PlanQuery.prefixWeights` (P) | Full: the interface answers the model; every route ends at a represented trace with a nominal witness and its labels; every in-scope nominal trace within `H` is a route's end; goal truth by `evalGoal_iff`, costs by prefix weights. Inherits the C-T3.5 rows |
| T4.2 | `t4_2_exists`, `t4_2_min` (S) | Full |
| T4.3 | `t4_3_complete`, `t4_3_coverage` (S) | Full: termination by structural recursion; coverage over the visit log |
| T4.4 | `t4_4` (S) | Full over the interface; over the model through `t4_1_sound` |
| T4.5 | `t4_5_meter`, `t4_5_outcome`, `t4_5_complete`, `t4_5_work` (S) | Full |

## Section 5

| Item | Lean | Verdict |
| --- | --- | --- |
| D5.1 dispatch | `Dispatch` (X), `PlanQuery.dispatch`, `PlanQuery.guardsEval_eq` (P) | Partial: items in order, a missing key is an error, and guards run C-T1.3's procedure; but a guard refusal does not yet carry the first false guard's index and reason, and the gate reads the fixed authority context rather than the current one |
| D5.2 commit boundary | `Commit`, `World` (X) | Full over the interface: the world supplies one outcome per commit interval |
| D5.3 continuation | `Validator.support`, `execute` (X) | Full over the interface: state equality stands for the three conditions |
| D5.4 sufficiency | `Invariant`, `t5_4_reduce` (X) | Full |
| D5.5 stops | `execute` (X) | Full: every stop discards the suffix |
| D5.6 taxonomy | `StepResult`, `PlanResult` (X) | Full |
| T5.1 | `t5_1`, `t5_1_faithful` (P) | Full: the store premise is agreement on the label's resolved tuple, weaker than per-key agreement; the frontier is not read |
| T5.2 | `t5_2_route`, `route_of_chain` (X) | Full over the interface; over the model through `t5_1_faithful` |
| T5.3 | `t5_3_success_supported`, `t5_3_support`, `t5_3_stop` (X) | Full |
| T5.4 | `t5_4_sufficient`, `t5_4_flip`, `t5_4_reduce` (X), `t5_4_frontier` (P); `FlipsAt`, `flip_live₁`, `flip_live₂`, `flip_flag₁`, `flip_flag₂`, `flip_rel`, `post_noop` (`L0/FlipTests.lean`) | Full: (1) and (3) as stated. (2): `t5_4_flip` takes `Post_Q` as a set, since the C-D3.9 list repeats a node once per table choice the projection does not read (the Id component's entries, for example); over the bounded model (identities 1 and 2, `rel` at 1, `flag` at 1 and 2), each of the five coordinates has a valid query, a root step under a guardless effect-free label whose `Post_Q` is one node, and a C-D1.3-coherent pair at frontier `M` differing only there whose support verdicts differ; `t5_4_frontier` makes `L(M)` false at every safe frontier. A single-candidate step needs `F = M`: below it every `F'` in `{F, ..., M}` is a separate successor (C-D3.5) |

## Section 6

| Item | Lean | Verdict |
| --- | --- | --- |
| D6.1 premises | `Sound`, `Faithful`, `PrefixWeights`, `World` (S, X), `PlanQuery.validator` (P) | Full: premise 2 is `search runOps` with `t4_1_sound`; premise 3 (O1): stability holds by construction, since each decision reads one `Observation` value, and the support clause at the initial observation is `c1`'s premise `hO1`; premise 4 is `World`; premise 5 is `PlanQuery.validator` with `t5_1_faithful` |
| T6.1 (C1) | `t6_1` (X), `c1` (P) | Full: over the model; query validity follows from the search's own validation on an initial observation meeting O1's support clause (D6.1 premise 3), and each witness node is also a completed nominal trace |
| D6.2 (C2) | none | Not required: form only, owed by Extension 1 |
