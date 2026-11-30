# Functional API boundary guidance

Use Rust types to prevent protocol and state errors before execution.

## Use type-level separation when state is known

Prefer `Request<Nfs>`/`Request<Bootp>` over optional protocol fields and
`Session<Unauthenticated>` → `Session<Authenticated>` over capabilities available
in every state. Use sealed traits for closed protocol families and associated
types for protocol-specific handles, errors, or authority.

## Visitor, prism, and optics-style seams

Use these patterns when two independent axes must compose, such as data types
and serialization formats. Name both axes, hide generated bridges behind a small
API, and define conversion errors/recovery. Require fixtures for at least two
types and two formats/adapters. Keep lifetime-erased internals private.

## Declarative code limits

Use short, bounded iterator/combinator chains when they are easy to audit. Prefer
loops when bounds, early exits, backpressure, assertions, performance, or
step-specific error context need to remain visible.
