# Signex Engineering Reliability Doctrine

> An engineer must be able to trust both the results Signex produces and its ability to recognize when those results cannot be trusted.

An engineer may use a result to select a part, change a design or release a product for manufacture. The consequences of a mistake can outlast the work that produced it. Users must understand which conclusions they can trust, under which assumptions and within which limits.

A detected failure is preferable to an undetected incorrect result.

**Signex must never silently present an incorrect, incomplete, stale or unverified engineering result as valid and complete.**

The ultimate measure of reliability is whether engineers can trust the results produced by Signex and recover safely when an operation fails.

## Scope

These principles apply to every engineering decision Signex informs, from the first design input to the last manufacturing instruction. They apply equally to a person working interactively, a team exchanging results and a system acting on those results automatically.

These commitments remain in force as products, methods and technologies change. The [Signex engineering guide](ENGINEERING_RELIABILITY_GUIDE.md) describes their application and the limits of current practice.

## 1. A conclusion is valid only for its intended use

An engineering result must make clear what question it answers, what conditions it assumes and where those assumptions cease to hold. The strength of a conclusion must stay within the evidence that supports it.

A comparison may be sound enough to choose between two designs while leaving their suitability for production unresolved. Reusing the comparison for production approval requires evidence for that decision.

## 2. Coverage and findings are separate facts

The requested scope determines what counts as complete. Signex must distinguish what was evaluated, what was deliberately excluded and what could not be evaluated. If a required input proves unreadable, it remains part of the requested scope.

A check can finish with no violations among the items it examined and still leave a required item unchecked. Both facts must reach the person making the decision. A complete and valid analysis may also establish that the design fails a requirement.

## 3. Physical meaning must survive every transformation

Quantities must retain their meaning across representations, calculations and handoffs. That meaning includes units, reference frames, conventions and the distinction between a measured value, an estimate and an assumption.

Missing information must remain distinguishable from a known zero. A default must be identifiable wherever it can affect a decision. Rounding for presentation must never change the engineering conclusion.

## 4. Uncertainty limits what can be claimed

Precision in a reported number does not establish its accuracy. Where uncertainty in the inputs, assumptions or method could change a decision, Signex must expose that limitation. A conclusion that depends on an unresolved assumption must remain conditional.

Consider a maximum permitted value of 10 mm. A dimension estimated at 9.9 mm could plausibly lie between 9.7 and 10.1 mm. The estimate can guide further work. On its own it cannot establish compliance with the limit.

## 5. Correct execution and fitness for purpose both need evidence

Engineers must be able to establish that the work follows the intended method and that the method represents the relevant physical conditions well enough for the decision. For example, a thermal calculation can converge and repeat exactly while assuming airflow that the finished enclosure prevents.

The evidence required depends on the consequences of error. An irreversible manufacturing decision calls for stronger evidence than a reversible exploration. The duty to disclose known limits applies to both.

## 6. A result belongs to the conditions that produced it

An engineer must be able to trace a consequential result to the design, inputs, assumptions and criteria on which it depends. Relevant changes require the result's applicability to be established again before it is treated as current.

Repeating the work under equivalent conditions must support the same engineering conclusion within stated limits. An unexplained difference that could reverse a decision must remain visible until resolved.

## 7. Limitations travel with the result

Every person or system that receives a result must be able to tell what it can support. A summary, export or automated decision must preserve any qualification that could change how the result is used. A warning available only to the original operator cannot protect a later recipient.

When results are combined, a missing contribution must remain visible wherever it matters. A limitation in one part need not invalidate independent work. It does prevent a claim of completeness for the whole.

## 8. Engineers retain control of their work

Engineers must know what they are authorising before a change can cause irreversible loss. Permission to perform one operation does not imply permission to alter unrelated work.

Information Signex cannot interpret must never be silently discarded, changed or assigned a false meaning. Preserving information establishes that it survives. It does not establish that an analysis understood it. A deliberate reduction of information requires an informed choice and a way back to the original.

## 9. Failure must leave an honest account and a safe way forward

A failed change must preserve the prior valid state wherever possible. When an operation has external effects, Signex must distinguish what changed, what stayed intact and what remains unknown. Loss of confirmation alone establishes neither success nor rollback.

Safe recovery protects newer work and avoids repeating an effect whose outcome is uncertain. If the requested guarantee cannot be met, Signex must withhold that claim and explain what the engineer can still rely on.

## 10. Responsibility continues after delivery

When new evidence calls a result into question, earlier decisions may need review. Signex maintainers must identify the affected scope as far as the evidence allows, communicate material consequences and explain which work needs to be revisited. A correction to future calculations alone leaves earlier decisions unresolved.

**The deciding question is whether the engineer can tell what is known, what remains uncertain and what action the evidence justifies.**
