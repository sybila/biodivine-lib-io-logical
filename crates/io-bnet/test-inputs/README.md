# Test inputs of `biodivine-lib-io-bnet`

Every file here is small, hand-written or derived from reference material, and its origin and
licence situation is recorded below. Corpus models are never committed.

| file | origin |
| --- | --- |
| `example-network.bnet` | The example network of the `\examples` section of `/sandbox/reference/boolnet-loadNetwork.Rd`, the documentation page of `loadNetwork` in the R package BoolNet, copied verbatim (it is a four-gene network with the constant `Gene4, 1`). The reference copy is workspace material; the BoolNet package is distributed under its own licence (GPL-2 or later). |
| `probabilistic.bnet` | Hand-written by applying the EBNF of the same page: `Rule = GeneName Separator BooleanExpression [Separator Probability]`, and its prose that a probabilistic network has an optional third column `probabilities` whose values sum up to 1 for each gene. Not a copy of any real model. |
| `comments.bnet` | Hand-written by applying the EBNF production `Comment = "#" String` of the same page. Not a copy of any real model. |

The temporal fixtures live directly in the test sources, because the extended (symbolic) format
they come from is rejected by this crate and the tests only need single lines.
