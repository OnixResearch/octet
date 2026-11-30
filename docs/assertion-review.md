# Assertion review guide

Use assertions for programmer errors and internal invariants. Handle expected
operational failures through the API's error path.

## Assertion targets: arguments, returns, invariants

Name the assumptions on entry, guarantees on return, and invariants between
them. Check each at the boundary where it matters; assertion count alone says
little about coverage.

## Pair assertions across boundaries

Check both sides of caller/callee, write/read, and encode/decode boundaries.
If one side changes, the other should reject the mismatch promptly.

## Positive and negative space

List valid ranges and transitions, then the nearby invalid values or states
that must be rejected. Cover both in tests.

## Implication assertions and split checks

Express implications directly, such as `if a { assert!(b) }`. Split unrelated
conditions into separate assertions so failures identify the broken clause.

## Compile-time assertions

Check constant bounds, layout facts, and feature combinations at compile time
when possible. Reserve runtime assertions for properties of live state.

## Invalid-path testing

Exercise malformed inputs, failed preconditions, and illegal transitions.
Assert the expected failure, including which boundary rejects it.

## Reviewer prompts and failure handling

Before accepting a change, check that:

- Each assertion has a specific invariant and useful failure location.
- Important boundaries have checks on both sides.
- Tests exercise invalid paths as well as successful ones.
- Programmer errors fail clearly instead of becoming downstream symptoms.
