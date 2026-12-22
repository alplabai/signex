# Signex Engineering Reliability Doctrine

Status: Proposed (revision of 2026-12-22). Hakan accepted an earlier text on 2026-12-18. Refs [#4001](https://github.com/alplabai/signex/issues/4001).

> An engineer must be able to trust both the results Signex produces and its ability to recognize when those results cannot be trusted.

Engineering correctness is a fundamental property of Signex.

Signex is an engineering application whose results may influence physical manufacturing, electrical design and real-world engineering decisions. Users must be able to understand which results they can trust, under which assumptions, and within which limits.

A detected failure is preferable to an undetected incorrect result.

**Signex must never silently present an incorrect, incomplete, stale or unverified engineering result as valid and complete.**

The ultimate measure of reliability is whether engineers can trust the results produced by Signex and recover safely when an operation fails.

## Scope

These principles apply to every engineering decision Signex informs, from the first design input to the last manufacturing instruction. They apply equally to a person working interactively, a team exchanging results and a system acting on those results automatically.

These commitments remain in force as products, methods and technologies change. The [Signex engineering guide](ENGINEERING_RELIABILITY_GUIDE.md) describes their application and the [limits of current practice](ENGINEERING_RELIABILITY_GUIDE.md#where-trunk-stands).

![Scope, physical evidence and interpretation inform the decision. User control, safe recovery and responsibility after delivery apply throughout. Numbers refer to the ten principles below.](figures/engineering-reliability.svg)

## 1. A conclusion is valid only for its intended use

An engineering result must make clear what question it answers, what conditions it assumes and where those assumptions cease to hold. The strength of a conclusion must stay within the evidence that supports it.

A thermal comparison may establish which of two designs runs cooler while leaving open whether either design meets its operating limit. Approving one for production requires evidence for that separate claim.

## 2. Coverage and findings are separate facts

The requested scope determines what counts as complete. Signex must distinguish what was evaluated, what was deliberately excluded and what could not be evaluated. If a required input proves unreadable, it remains part of the requested scope.

A check can find zero violations and still leave a required item unchecked. Both facts must reach the decision maker. A partial check cannot justify a claim that the whole design passed. A complete and valid analysis may also establish that the design fails a requirement.

## 3. Physical meaning must survive every transformation

Quantities must retain their meaning across representations, calculations and handoffs. That meaning includes units, reference frames, conventions and the distinction between a measured value, an estimate and an assumption.

Missing information must remain distinguishable from a known zero. A default must be identifiable wherever it can affect a decision. Rounding for presentation must never change the engineering conclusion.

## 4. Uncertainty limits what can be claimed

Precision in a reported number does not establish its accuracy. Where uncertainty in the inputs, assumptions or method could change a decision, Signex must expose that limitation. A conclusion that depends on an unresolved assumption must remain conditional.

Suppose a part must be at most 10.0 mm wide. Its estimated width is 9.9 mm, with a plausible range of 9.7 to 10.1 mm. The estimate falls below the limit, but the range crosses it. Whether the part meets the limit remains unresolved.

![The estimate is 0.1 mm below the maximum. The upper end of the range is 0.1 mm above it.](figures/measurement-limit.svg)

## 5. Correct execution and fitness for purpose both need evidence

Engineers must be able to establish that the work follows the intended method and that the method represents the relevant physical conditions well enough for the decision. For example, a thermal calculation can converge and repeat exactly while assuming airflow that the finished enclosure prevents.

The evidence required depends on the consequences of error. An irreversible manufacturing decision calls for stronger evidence than a reversible exploration. The duty to disclose known limits applies to both.

## 6. A result belongs to the conditions that produced it

An engineer must be able to trace a consequential result to the design, inputs, assumptions and criteria on which it depends. When one of those conditions changes, the engineer needs evidence that the earlier result still applies before relying on it again.

Repeating the work under equivalent conditions must support the same engineering conclusion within stated limits. An unexplained difference that could reverse a decision must remain visible until resolved.

## 7. Limitations travel with the result

Every person or system that receives a result must be able to tell what it can support. A summary, export or automated decision must preserve any qualification that could change how the result is used. A warning available only to the original operator cannot protect a later recipient.

A missing contribution limits the conclusions that depend on it. For example, the verified contents of one assembly can still be useful when another assembly is missing. The combined parts list must disclose the gap before anyone relies on it for purchasing.

## 8. Engineers retain control of their work

Engineers must know what they are authorising before a change can cause irreversible loss. Permission to perform one operation does not imply permission to alter unrelated work.

Signex must never silently discard, alter or misrepresent information it cannot interpret. If it cannot preserve that information, it must protect the original and explain the limitation. A deliberate loss of detail requires an informed choice and a way back to the original.

An analysis that preserves an unfamiliar constraint but cannot evaluate it must still disclose that gap.

## 9. Failure must leave an honest account and a safe way forward

A failed edit must leave the prior design intact. When an operation has external effects, Signex must distinguish what changed, what stayed intact and what remains unknown. Loss of confirmation alone establishes neither success nor rollback.

Recovery must protect newer work and avoid duplicating an action whose outcome is uncertain. If a manufacturing package may contain files from different revisions, its recipient must be able to recognise the uncertainty before using it.

## 10. Responsibility continues after delivery

When new evidence calls a result into question, Signex maintainers must identify the affected scope as far as the evidence allows, communicate material consequences and explain which work needs to be revisited.

For example, a corrected clearance calculation may change the status of an earlier board. Engineers need to know which boards to recheck, which reports to replace and whether the correction affects a manufacturing decision.

**The deciding question is whether the engineer can tell what is known, what remains uncertain and what action the evidence justifies.**
