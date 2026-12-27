# UX Checklist: sesh's own chat app

**Purpose**: test the requirements on layouts, indicators, times and cards against the mockups the owner reviewed, before the build
**Created**: 2026-12-27
**Feature**: [spec.md](../spec.md)

## Requirement Completeness

- [ ] CHK001 Are the phone and computer layouts defined with the width where they change? [Completeness, Spec §FR-002, research R11]
- [ ] CHK002 Is every screen of the mockups (sign-in, first sign-in, chat, chat list, account) named in a requirement? [Coverage, Spec §SC-004]
- [ ] CHK003 Are the typing bubble, the thinking line's three states and the stop button each specified? [Completeness, Spec §FR-020, FR-021]
- [ ] CHK004 Is the swipe for times specified for touch and for a trackpad, with what happens on release? [Completeness, Spec §FR-035]
- [ ] CHK005 Is it specified what the chat list shows first and how it groups the rest? [Completeness, Spec §FR-023]

## Requirement Clarity

- [ ] CHK006 Is "like iMessage" for the typing bubble and the swipe made testable by the mockups' states? [Clarity, Spec §US7, US8]
- [ ] CHK007 Is the cards' size in a frame tied to their built phone and computer pictures? [Clarity, Spec §FR-026, US9]
- [ ] CHK008 Is "follows the browser's zone and clock style" testable in two zones? [Measurability, Spec §SC-007]

## Consistency

- [ ] CHK009 Do the page's screens and the cards share one look (Dieter Rams, no image backgrounds, icons allowed), per the owner's rule? [Consistency, Spec §FR-005]
- [ ] CHK010 Does every card still fit one phone screen inside a frame? [Consistency, Spec §US9]
- [ ] CHK011 Are light, dark and the person's override applied to the page and its cards alike? [Consistency, Spec §FR-003]

## Scenario Coverage

- [ ] CHK012 Are empty states defined (no chats yet, a new agent, a first sign-in)? [Gap]
- [ ] CHK013 Is a background result arriving while the person types covered? [Coverage, Spec §US5]
- [ ] CHK014 Is a file too large or of a refused kind covered before sending? [Coverage, Spec §FR-031]
- [ ] CHK015 Is the second message sent while a reply streams covered? [Edge Case, Edge Cases]

## Out of Scope, Stated

- [ ] CHK016 Are editing a sent message and regenerating a reply stated as out of scope? [Scope, Spec §FR-020a]
- [ ] CHK017 Are voice and a phone app of its own stated as out of scope? [Scope, Spec §Assumptions]
