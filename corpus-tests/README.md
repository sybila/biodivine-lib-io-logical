# Tests with published models

This program reads a collection of models and checks the libraries with each of them:

1. Every file is read, written, and read again. The result must be the same.
2. The files of one model in different formats must have the same behavior.
3. The model is converted to every format and back. The behavior must stay the same.

It compares the update functions in all states of their variables when there are at most 2,048 of
them, and in 2,048 random states otherwise. The random states are the same in every run.

The models are not a part of this repository. The program needs a directory where every model has its
own subdirectory, with files such as `model.aeon`, `model.bnet`, `model.booleannet.txt` and
`model.bma.json`. Missing files are skipped. The list of
known differences is for the models of
[Biodivine Boolean Models](https://github.com/sybila/biodivine-boolean-models).

```text
make corpus CORPUS=path/to/the/directory
```

The program prints all problems, and fails when there are any. The crate is not published, and it is
not a default member of the workspace, so `cargo test` does not build it.
