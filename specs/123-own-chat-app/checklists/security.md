# Security Checklist: sesh's own chat app

**Purpose**: test the requirements on sign-in, sessions, scope, cards and the page for completeness, clarity and coverage before the build
**Created**: 2026-12-27
**Feature**: [spec.md](../spec.md)

## Requirement Completeness

- [ ] CHK001 Are the conditions that end a sign-in listed in full (sign-out, elsewhere, 30 days, password change, user removed)? [Completeness, Spec §FR-013, FR-014]
- [ ] CHK002 Is it specified what a failed sign-in reveals (nothing about which part was wrong)? [Completeness, Spec §US1]
- [ ] CHK003 Are the limits of the slow-down after failed sign-ins quantified? [Clarity, Spec §FR-010, research R3]
- [ ] CHK004 Is the first sign-in link's lifetime, single use and replacement by a newer one specified? [Completeness, Spec §FR-011]
- [ ] CHK005 Is it specified where the first link's token travels so no log keeps it? [Gap, research R4]
- [ ] CHK006 Are requirements defined for every route refusing another person's agent, chat, card and file the same way as a missing one? [Coverage, Spec §FR-017, contracts/app-api.md §1]
- [ ] CHK007 Is it specified that no route takes an owner or scope from what the page sends? [Completeness, Spec §FR-017]

## Requirement Clarity

- [ ] CHK008 Is "a fresh sign-in" for changing a password or a passkey quantified (10 minutes)? [Clarity, Spec §FR-014, contracts/app-api.md §3]
- [ ] CHK009 Is "proof that the chat app's own page sent it" defined in testable terms (origin and header)? [Clarity, Spec §FR-015, research R2]
- [ ] CHK010 Is it clear which origins may frame a card and what happens on any other? [Clarity, Spec §FR-026, Edge Cases]

## Scenario Coverage

- [ ] CHK011 Are requirements defined for a card pressed outside the owner's signed-in page, inside another person's, and after the sign-in ended? [Coverage, Spec §US3]
- [ ] CHK012 Is a replayed or spent answer code covered? [Coverage, contracts/app-api.md §7]
- [ ] CHK013 Are requirements defined for a sign-in over plain http off the host, and for the host itself? [Coverage, Spec §FR-016]
- [ ] CHK014 Is the lost-device case covered for both a passkey and a password? [Coverage, Edge Cases]
- [ ] CHK015 Are two simultaneous uses of one first link covered? [Edge Case, Edge Cases]

## Content Safety

- [ ] CHK016 Is it specified that an agent's words and thinking are never drawn as markup and load nothing? [Completeness, Spec §FR-006, FR-022]
- [ ] CHK017 Do the requirements say the model's thinking passes the same link rule as a reply? [Consistency, Spec §FR-022]
- [ ] CHK018 Is it specified what a card frame may say to the page, and that anything else is ignored? [Completeness, contracts/card-messages.md]

## Secrets and Records

- [ ] CHK019 Is it specified that no password, sign-in token or link token is kept readable, logged or audited? [Completeness, Spec §FR-009, data-model.md]
- [ ] CHK020 Is it specified that the chat app's container holds no secret and keeps no data? [Completeness, Spec §FR-001]
- [ ] CHK021 Are every Open WebUI secret and key named for removal? [Completeness, Spec §FR-037, research R14]

## Dependencies & Assumptions

- [ ] CHK022 Is the https assumption for phones stated with how the operator meets it? [Assumption, Spec §Assumptions, research R13]
- [ ] CHK023 Is the passkey library's fallback documented if it can't be used? [Dependency, research R3]
