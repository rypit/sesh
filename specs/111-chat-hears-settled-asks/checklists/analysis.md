# Analysis: spec 111 (spec kit's analyze step)

Run 2026-12-23 over spec.md, plan.md, tasks.md, data-model.md and the
contract, against the constitution (4.1.0).

| Requirement | Tasks |
| --- | --- |
| FR-001, FR-002 | T002 (the test), T005 |
| FR-003 | T003, T004, T005 (the chat's block compared with a background run's) |
| FR-004 | T002 (a second request holds none), T005 |
| FR-005 | T002 (the third test, passing on main), T007 |
| FR-006 | T002 and T003 (the block's exact text is asserted, so nothing else can be in it) |
| FR-007 | T002 (another account's chat refused first, taking nothing), T005 |
| FR-008 | T002 |
| FR-009 | T004 (a background run's request byte for byte), T006, T007 |
| FR-010 | T008 |
| SC-001 | T002, T005 |
| SC-002 | T003, T004, T005 |
| SC-003 | T002, T007 |
| SC-004 | T002 |
| SC-005 | T007, T009 |

Constrained fields: none. data-model.md adds no stored field; the
block's form is text, cited by T003.

Findings, fixed:

1. Coverage (medium): User Story 1's scenarios 3 and 4 (an approved
   ask; several things, oldest first) had no test at the chat: T002's
   first test declined one ask only. It now makes two asks, one
   declined and one approved and done, and asserts both lines in order.
2. Underspecification (low): the spec did not say what happens with
   many things to tell at once, or that a whole reply and a streamed
   one are told alike. Two edge cases added.
3. Inconsistency (low): the spec's Input and Assumptions, and the
   plan's Summary, said the test stack's chat "passes the news on".
   The code shows it hands the notices back to its caller and the
   eval's harness drops them (research R0). All three now say so.

Left as they are, on purpose:

- User Story 1's scenario 2 (an expired ask) has no test at the chat:
  which words a notice has for each way an ask can end is
  `Kernel::notices`', tested where it is made
  (`a_declined_or_expired_ask_starts_nothing_and_its_notice_waits`,
  `core/runs/tests.rs`). The chat's tests show that whatever that list
  holds reaches the runtime, with two kinds of ask and two kinds that
  are not asks.
- User Story 3's scenario 3 names three refusals; the test plays one
  (not the owner). An answer to a card and a busy agent return before
  the notices are taken, as the refusal does, in the same function, and
  each has its own test of the relay already.
- Terminology: the spec says "what sesh has to tell the agent" for
  the owner's reading and defines it as a Notice under Key Entities;
  the plan and the code say notices. One thing, two registers.
- User Stories 2 and 3 add no code (T006, T007 are their tests
  passing). That is the point of both: the same list, and nothing else
  moved.

No constitution conflict. Principle XI is the one the gap had quietly
broken (an unknown change told to a chat's agent); the plan's
Constitution Check says so. No ADR: nothing of AGENTS.md step 3
changes.
