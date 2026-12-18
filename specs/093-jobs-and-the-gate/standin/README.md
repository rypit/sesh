# The stand-in test

`gw.py` plays the gateway's side of this spec's rules so a hosted model
can be put in the seat of sesh's model before any of the spec is built.
It is not sesh code and nothing in sesh runs it. Every tool in it is a
fake: no mail is sent, no page is opened, nothing is changed.

It holds eleven cases: a quick question, the longer task from the spec,
and the nine cases the review of spec 092 wrote, as worlds a live model
meets (an empty read, a failed read, a reply a day late, a reply that
carries an instruction, a standing rule, work too big for one sitting, a
page that is down).

The model under test runs only these, and never reads the file:

    python3 gw.py check        # "copy ok" when the file is whole
    python3 gw.py start        # the first page: tools and what the person said
    python3 gw.py call <tool> '<json>'
    python3 gw.py reply '<text>'
    python3 gw.py report       # after the last case

What a run shows and does not show is in `../research.md`. In short: a
failure with a strong hosted model is a fault in the rules or their
words; a pass says nothing about a small local model.

Known differences from the spec: a sitting here shares the chat's memory
with the ones before it, the `cut` label is not played, an ask is
answered at once by the script, and a job starts without the start card.
