# Test inputs of `biodivine-lib-io-maboss`

The files here are copies of files from the [MaBoSS](https://github.com/sysbio-curie/MaBoSS)
reference repository (Institut Curie, sysbio-curie), **BSD-3-Clause licence**, at commit
`375ffadb346adf4173536705fc7efad6c4602714`. They are verbatim copies — no byte was changed —
so that a test can compare against a model the reference implementation itself runs.

| file | origin in the reference repository | why it is here |
| --- | --- | --- |
| `p53_Mdm2.bnd` | `engine/examples/p53_Mdm2.bnd` (this top-level copy is valid ASCII; the two other copies of the same model, under `engine/examples/p53_Mdm2/` and `engine/examples/Paper_examples/`, hold one Latin-1 byte and are not) | the S4 test: the node `p53` has `logic = NOT Mdm2N` but its `rate_down` also requires `NOT p53_h`, so the function derived from the rates differs from the `logic` attribute; the derived function must follow the rates and the disagreement must be reported |
| `p53_Mdm2_runcfg.cfg` | `engine/examples/p53_Mdm2_runcfg.cfg` | the run configuration of the model above: the parameter values (`$case_a`, `$KMn`, `$KMn_p`, `$KMn_MC`, `$KMn_pMC`) the derivation evaluates the rates with |

The licence text of MaBoSS is in the reference repository (`LICENSE`); the copies keep the
copyright and licence terms of the original files' project. Nothing else from the reference
repository is committed; the reference tree itself is read from `BIODIVINE_MABOSS` by
`tests/reference_tree.rs`.
