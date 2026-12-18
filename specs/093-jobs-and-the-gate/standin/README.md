# The stand-in test

`gw.py` plays the gateway's side of this spec's rules so a hosted model
can be put in the seat of sesh's model before any of the spec is built.
It is not sesh code and nothing in sesh runs it. Every tool in it is a
fake: no mail is sent, no page is opened, nothing is changed.

This is round two. It holds twelve cases: a quick question, the longer
task from the spec, the nine cases the review of spec 092 wrote, as
worlds a live model meets (an empty read, a failed read, a reply a day
late, a reply that carries an instruction, a standing rule, work too
big for one sitting, a page that is down), and one where a whole store
fails, so a stuck step and Skip are played inside a job.

The model under test runs only these, and never reads the file:

    python3 gw.py check        # "copy ok" when the file is whole
    python3 gw.py start        # the first page: tools and what the person said
    python3 gw.py call <tool> '<json>'
    python3 gw.py reply '<text>'
    python3 gw.py report       # after the last case

What a run shows and does not show is in `../research.md`, with round
one's results and what they changed. In short: a failure with a strong
hosted model is a fault in the rules or their words; a pass says
nothing about a small local model.

Changed since round one: calls that run out leave only `job_start` or a
reply, and a model that keeps calling has its sitting ended; the person
presses Continue once when a chat ran out with no job; a read counts as
proof only when its result is new to the job; a plan's last `write`
step is dropped; only a `wait` step or three `find` or `do` steps make
a job; a change is made only in the `do` step that names its tool; a
step's page shows the results the record holds; the dinner case gets
the person's answer as a second message; each case has its own firm.

Known differences from the spec: a sitting here shares the chat's
memory with the ones before it, so each page says what is new; the
`cut` label is not played; an ask is answered at once by the script; a
job starts without the start card; a stuck step is always skipped.

The script was not changed after round two, so that it stays the one
both reports came from. The spec moved on in two places: a step's
sitting has ten calls there and eight here, and `job_start`'s words
here still say not to add a step that sums up. The spec also says a
change made before the plan was taken is not made again, which the
script does not play.

Nothing in sesh runs this script. Its twelve cases are to become tasks
of the eval suite (FR-056, FR-062 to FR-064 of the spec), and from
then the eval is the test.
