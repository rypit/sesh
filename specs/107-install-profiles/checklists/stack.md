# Stack Requirements Checklist: A stack that follows what its agents use

**Purpose**: Unit tests for the requirements on what runs, what is kept and what the CLI may know
**Created**: 2026-12-22
**Feature**: [spec.md](../spec.md)

## What runs

- [x] CHK001 Is each optional service named, with the proxy that goes with it? [Completeness, Key Entities]
- [x] CHK002 Is it said what decides that a feature needs a service, including the converter, which is not an outside service? [Clarity, FR-003]
- [x] CHK003 Is it said what happens to a running service no agent needs any more? [Completeness, FR-004, US1 scenario 3]
- [x] CHK004 Is it said that the gateway starts without the optional services? [Completeness, FR-005]
- [x] CHK005 Do the doctor and `sesh up` expect the same set? [Consistency, FR-006]
- [x] CHK006 Is a call to a left-out service's feature between an agent's add and the next `sesh up` covered? [Edge Cases]

## What is kept

- [x] CHK007 Is it said that Miniflux's database, role and secrets stay? [Completeness, FR-011]
- [x] CHK008 Is rotation of a left-out service's secret covered for both ways of applying it? [Coverage, FR-010, US4]

## What the CLI may know

- [x] CHK009 Does every requirement keep the CLI from naming a feature? [Consistency, FR-002, SC-004]
- [x] CHK010 Are profiles ordered and cumulative, and are the test-only features in none? [Clarity, FR-001, Edge Cases]
- [x] CHK011 Is it said how a profile and a list of features combine? [Clarity, FR-007, US2 scenario 3]

## Out of scope, said so

- [x] CHK012 Is sesh's own sign-in said to wait for the Open WebUI decision? [Scope, Assumptions]
- [x] CHK013 Is it said that ntfy, Kiwix, browsers and executors keep their own rules? [Scope, Assumptions, Edge Cases]
- [x] CHK014 Is it said that profiles don't change scripts? [Scope, Clarifications]
