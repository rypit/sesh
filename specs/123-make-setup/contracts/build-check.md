# Contract: the build check

## `sesh setup`

After the Docker checks and before the first question: when the
gateway image (and in stub mode the stub's) has a stamp other than the
command's, setup stops with exit 3, as for its other prerequisites,
and prints:

```text
sesh's images and this sesh command come from different builds:
  sesh-gateway:dev was built from <stamp or "no recorded build">
  this sesh command was built from <stamp>
In the sesh checkout run `make setup`, which builds both from the checkout.
```

## `sesh up`

Before its first stage (no file written, no container started or
changed): the same words, one line per image that differs, over the
images the stack will run (research R5). Exit 1.

## `sesh doctor`

A check `build`: pass ("sesh's images and this command come from the
same build, <short stamp>"), or fail with one line per service whose
image differs and the fix "run `make setup`".

## `sesh eval`

Before it starts the eval's stack: the same words over the images that
stack runs (the gateway and executor, the stub and the browser when it
starts them). Exit 1.
