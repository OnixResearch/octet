# Safety-critical claims guide

Describe the specific property, evidence, and scope behind a safety claim.
A clean Octet run is not certification or a complete safety case.

## What Tiger Style can claim

Name the shipped lint, guide, template, or artifact supporting the statement.
For example: “Octet checks unchecked division in the selected library scope.”

## What Tiger Style cannot claim

Do not infer overall product safety, regulatory approval, or readiness for a
high-consequence deployment from lint results, tests, or a completed review.

## Lints, tests, proof, assurance, and certification

| Evidence | Supports |
| --- | --- |
| Lint | Detection of specified code patterns |
| Test | Observed behavior for selected inputs |
| Formal proof | A named property within a stated model and assumptions |
| Assurance argument | Multiple artifacts and judgments supporting a claim |
| Certification | The scope accepted by a named external authority |

Use precise wording such as “tested,” “proved for property X,” or “certified by Y.”

## Evidence and human review

Cite the exact source, lint/test report, proof, hazard analysis, and review that
supports a high-consequence claim. Record the reviewer's judgment and remaining
gaps; green automation alone does not supply that argument.

## Unsafe and FFI boundary evidence

Use the [unsafe/trusted-boundary record](rust-idiom-guidance.md#unsafe-trusted-boundary-records)
for new or changed unsafe, pointer, FFI, lifetime, or foreign-ownership seams.
It records invariants, caller obligations, wrappers/exceptions, selected checks,
and reviewer action.

## Responsible wording in docs and reviews

State what improved, which evidence supports it, and what remains unverified.
Use the [evidence guide](trust-boundary-evidence.md) for Octet's evidence tiers
and [proof scope](proof-implementation-gap.md) for model/implementation gaps.
