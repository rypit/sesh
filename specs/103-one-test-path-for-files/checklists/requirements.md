# Specification Quality Checklist: One test path for every kind of file

- [x] No implementation details beyond the names the owner and the code already use
- [x] Focused on what a developer sees: one table, one test, one difference table
- [x] Every requirement testable, each mapped to a task (`speckit-analyze`, 2026-12-21)
- [x] Success criteria measurable
- [x] Edge cases named
- [x] Scope bounded: later specs listed under "Not in this spec"
- [x] Every clarification answered, each conservative choice marked as the owner's to change
- [x] No household data: every fixture made up, every location a public place (ADR 0003)
- [x] No behaviour changes: no ADR needed (AGENTS.md step 3)
