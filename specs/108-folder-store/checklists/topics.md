# Requirements Checklist: topics from a chat's name (pull request 3b)

**Purpose**: check that what US8 and FR-070 to FR-078 ask is complete,
clear and testable before building (speckit-checklist).
**Created**: 2026-12-23 **Feature**: [spec.md](../spec.md)

## Completeness

- [x] CHK001 Is it said what makes a topic, and that nothing else does? [FR-070]
- [x] CHK002 Is the folder's name defined for any name a chat can have (case, punctuation, emoji, another script, a long one)? [FR-070, Edge Cases]
- [x] CHK003 Is it said when the name is read, with whose key, and what happens when it can't be? [FR-071, contracts/topics.md]
- [x] CHK004 Is the chat with no name yet covered (first turn, "New Chat")? [FR-071, US8 scenario 2]
- [x] CHK005 Is it said what a topic holds, and what stays the person's own? [FR-072]
- [x] CHK006 Is every case of a rename covered: alone, shared, onto a folder with files, twice, cut short? [FR-076, Edge Cases, research R14]
- [x] CHK007 Is it said what happens to a topic whose chat is deleted? [FR-077]
- [x] CHK008 Is it said how the person sees and corrects a topic's memory? [FR-078]

## Clarity

- [x] CHK009 Is "no other chat still has the old name" defined so a test can check it? [FR-076: asked of Open WebUI at the rename, up to five]
- [x] CHK010 Is the order of the pre-turn text given, with what is cut first? [FR-073, contracts/tools.md]
- [x] CHK011 Are the three forms of a memory path each given a meaning, with no overlap? [contracts/topics.md]
- [x] CHK012 Is "the name is never kept" exact about what is kept instead? [FR-071: owner, chat id, slug]

## Consistency

- [x] CHK013 Do the spec, the plan, research R10 and contracts/topics.md all say the chat's name, with no picker entry left? [analysis T1, T2]
- [x] CHK014 Does FR-074 agree with FR-075 (a search finds another topic; nothing of it loads by itself)?
- [x] CHK015 Do the tasks name a failing test for each of US8's scenarios? [tasks T091, T093, T095]

## Coverage of the unhappy paths

- [x] CHK016 Another person's chat id in the header. [US8 scenario 10]
- [x] CHK017 Open WebUI down or slow at a turn's start. [US8 scenario 9]
- [x] CHK018 `topic/` where the chat has no topic. [US8 scenario 2]
- [x] CHK019 An agent's change to another topic. [FR-075]
- [x] CHK020 A restart in the middle of a rename. [Edge Cases, research R14]

## The owner's rules

- [x] CHK021 The owner's three statements are in the spec in his words, and each proposal is marked as one. [Clarifications, the session on topics]
- [x] CHK022 Nothing is migrated or kept compatible. [ADR 0043 d30]
- [x] CHK023 No concept is named "taint". [the owner, 2026-12-17]
- [x] CHK024 The memory card still fits one phone screen with a topic's files on it. [specs/101; T095's screenshots]

## Open

- [ ] CHK025 The eleven choices in plan.md, "Open, from pull request 3b", are the owner's to read.
- [ ] CHK026 Open WebUI's answer for a chat's title is proven only by the stack step (T096), not by a unit test.
