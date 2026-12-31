# Tests with published models

This program reads a collection of models and checks the libraries with each of them:

1. Every file is read, written, and read again. The result must be the same.
   SBML documents are only read, because `biodivine-lib-sbml` has its own tests for writing.
2. The files of one model in different formats must have the same behavior.
3. The model is converted to every format and back. The behavior must stay the same.

It compares the update functions in all states of their variables when there are at most 2,048 of
them, and in 2,048 random states otherwise. The random states are the same in every run.

A model with more than two levels is only converted to the formats that support it.

The models are not a part of this repository. The program needs a directory where every model has its
own subdirectory with one or more of these files: `model.aeon`, `model.bnet`,
`model.booleannet.txt`, `model.bma.json`, `model.zginml` and `model.sbml`. There are no known problems
with the models of [Biodivine Boolean Models](https://github.com/sybila/biodivine-boolean-models).
Two of its `.bnet` files do not have all variables, and three of its SBML documents are so large that
reading them takes minutes, so these files are skipped.

```text
make corpus CORPUS=path/to/the/directory
```

The program prints all problems, and fails when there are any. The crate is not published, and it is
not a default member of the workspace, so `cargo test` does not build it.
