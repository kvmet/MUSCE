# Glossary

One word per meaning. Code, docs, and comments use these words in these senses
only.

- **affordance**: a kind of thing an actor can do, declared by an
  `AffordanceSchema` and run by its handler (`take`, `go`, `attack`).
- **handler**: the app code that runs one affordance after the shared checks
  pass.
- **action**: one actor doing one affordance with every input bound (`Action`).
  Text, pointing, sequences, and agency all produce actions.
- **partial action**: an affordance with only some inputs bound and no actor
  (`PartialAction`).
- **offer**: a partial action shown to a pointing client, with candidate values
  and a status.
- **perform**: run one action through the gate, guards, handler, and narration.
- **commit**: the point at which a performed action's writes land.
- **refusal**: a perform that stops before any write. A guard or handler refusal
  carries a reason; a dead actor, dead input, or closed gate does not.
- **outcome**: how a perform or handler call ends: committed or refused, and for
  a handler also failed.
- **results**: the typed values a committed action returns (`ActionResults`).
- **mutation**: one structural change to the world (`Mutation`). Its component
  values are JSON (`Json`).
- **apply**: write one mutation to the world (`apply`).
- **command**: what a player tells their actor to do, as a typed line or a
  pointed action.
- **verb**: a command word with its gate and the function that parses and acts
  on it (`VerbFn`).
- **incoming message**: one message from a connection to the sim, including
  connect and disconnect (`Incoming`). The sim's **inbox** queues them.
- **lookup**: a client's read of the world that changes nothing (`Lookup`).
- **pursue**: take a goal as the one an actor works toward (`Manager::pursue`).
  The arbiter keeps the **incumbent** goal until a challenger clears the margin.
- **request**: one planner run for one goal, across the actor's knowledge rungs
  (`Request`). Each search inside a request is one **query** (`Query`).
- **replan**: a request the manager queues for an actor that already pursues a
  goal (`Manager::replan`).
- **route**: the ordered actions a request finds.
- **step**: one action's place in a route (`StepId`).
- **planned action**: a step's affordance and inputs, where an input may still
  name an earlier step's result. It becomes an action once every input resolves.
- **turn**: one driver pass for one actor in one tick: perform the next step, or
  end the pursuit.
- **sequence**: a timed script on an entity: a **program** of **beats**, each a
  delay and an **intent**, played by an instance.
