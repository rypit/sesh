# Contract: the chat app's location calls

Changes `specs/124-zoned-times/contracts/app-api.md` §2 (research R2,
R5). Every call needs the page's header, an origin in `[gateway]
app_origins` and a live sign-in; the owner is the sign-in's, never a
body's.

## The watch and `POST /api/whereabouts`

Unchanged from spec 124: `{lat, lon, accuracy}`, high accuracy off. No
altitude, heading or speed is sent.

## `POST /api/whereabouts/refused`

No body. Sent once when the browser answers a watch with code 1
(permission denied). Sets the refused mark and clears any fix and
place: `204`. The next fix kept clears the mark. Without a sign-in:
`403 signin`.

## `GET /api/whereabouts` (Account)

Adds to spec 124's answer, under `location` when one is kept, `place`
(the levels of data-model.md's `Place`, each omitted when missing); and
`"state": "refused"` beside `on`, `none`, `kept` and `off`. Account
shows the place and says when the browser refused (spec 124 FR-032).
