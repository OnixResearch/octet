# Unison-inspired Rust patterns for Tiger Style

Apply explicit effects, deterministic test handlers, and content-addressed review
identities using ordinary Rust traits, enums, modules, and tests.

## Effect capability boundaries

Core code returns effect descriptions or accepts narrowly named traits/tokens;
the shell interprets them. Prefer `ReadConfigDir` or `PublishReceipt` to broad
`Context` or `Client` objects. Declare allowed capabilities for core, shell,
tests, and remote adapters; ambient platform access belongs in the shell.

## Delayed effects and top-level purity

Constructors, builders, statics, and lazy initializers validate/assemble values.
Represent deferred IO, time, randomness, processes, and global mutation as data
for an explicit interpreter.

## Deterministic handlers

Test important effect families with handlers that record requests and return
scripted responses. Exercise success and cleanup/failure paths without ambient
clock, network, filesystem, or environment dependencies.

## Content-addressed evidence

Finding hashes bind diagnostics to source/config/tool inputs. Evidence headers
bind fixtures/transcripts; function fingerprints identify reviewed bodies;
refactor records map old and new identities. Hashes establish identity, not
correctness, and do not replace Git history.

## Live examples

Link examples to fixtures, doctests, trybuild cases, or transcripts. Label
prose-only examples illustrative; they are not verification evidence.

## Nominal and structural types

Use nominal wrappers for identities, units, secrets, capabilities, protocol
states, and idempotency keys. Use structural DTOs/config snapshots where fields
carry meaning without unique identity or authority.
