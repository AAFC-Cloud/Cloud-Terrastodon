# Applying the TeamyStyle review questions to the shell

The general questions are maintained separately in the TeamyStyle draft
under **Questions for a design review** in `teamy-docs/src/teamystyle.md`.
The table below stands on its own if that draft is absent from a checkout.
Use it with the [shell plan](shell-planning-and-authorization.md#pick-a-review-batch)
and [open review findings](ctmp-review-handoff.md#findings-to-resolve-before-merge).

| Review question | What to try in Cloud Terrastodon |
| --- | --- |
| What if a consumer misses a new case? | [2A](shell-planning-and-authorization.md#step-2a-declare-input-behavior-once) adds a forwarding command. Look for any other module that still needs to recognize it by name. |
| What did we already know? | [2B](shell-planning-and-authorization.md#step-2b-bind-the-declared-field) follows the piped organization through binding. The review should retain its field and origin without reconstructing them from command text. Record why the explicit flag differs. |
| What must run before we can decide? | [3](shell-planning-and-authorization.md#step-3-plan-every-executable-child) distinguishes a missing variable from an unresolved one. [4](shell-planning-and-authorization.md#step-4-enforce-access-at-the-resource-owner) checks a protected read before the first cursor opens. |
| What if the safeguard permits the operation? | [5D](shell-planning-and-authorization.md#step-5d-check-the-same-policy-on-every-route) allows the synthetic notebook call on purpose and observes who receives the result. |
| What invalid state can a caller construct? | [2C](shell-planning-and-authorization.md#step-2c-bind-the-review-to-the-call) tries to swap reviews. [5B](shell-planning-and-authorization.md#step-5b-evaluate-and-charge-once) distinguishes approving this row from approving the next identical row. |
| Which duplicate decision disappeared? | [5C](shell-planning-and-authorization.md#step-5c-share-review-and-persistence) submits two denials in both orders. Show where Stop wins and which adapter-specific implementations were removed. |

Record results in the corresponding work item. A proposed check here is
not evidence that the implementation passes it.
