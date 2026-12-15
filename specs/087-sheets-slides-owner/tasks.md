# Tasks: Sheets and Slides cards say who owns the file

- [x] T001 Tests first: the Drive seam reads the owner's name only, plain and one line (FR-001, FR-005)
- [x] T002 Tests first: Sheets' and Slides' declarations name `google-drive` and the metadata scope; their change cards show the owner, drawn as text, from one `get_file_metadata` call with `excludeContentSnippets` (FR-002, FR-003, FR-005)
- [x] T003 `core/seams/google_drive.rs`; `google_docs` maps Drive through it; the principles map names the seam
- [x] T004 Sheets and Slides: `DRIVE` declared, the scope added, the "Owner" row on every change card (FR-002 to FR-004)
- [x] T005 ADR 0083; ADR 0045 and 0047 marked amended; AGENTS.md's Google rule; the tool contracts; the architecture's rows
- [ ] T006 A real Google account: `get_file_metadata` answers with `drive.metadata.readonly` alone (not checkable here)
