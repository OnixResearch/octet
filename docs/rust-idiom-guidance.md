# Rust idiom guidance

Choose Rust idioms that make invariants, ownership, failure handling, or
resource bounds easier to enforce and review.

## Immediate guidance

| Concept | Purpose | Enforcement |
| --- | --- | --- |
| Newtype | Separate units, IDs, capabilities, and secrets | Advisory until a domain-specific gate has fixtures |
| RAII guard | Release or roll back resources on scope exit | Review; lint only known guard shapes |
| Contained unsafe module | Keep unsafe invariants behind a small safe API | Configured module allowlists and fixtures |
| Borrowed argument type | Accept `&str`, `&[T]`, `&Path`, or another borrowed form when ownership is unnecessary | Shipped warning lint `borrowed_argument_types` with positive and negative fixtures |
| Temporary mutability | End mutable setup before read-only use | Review |
| Clone avoidance | Use narrower borrows, `mem::take`, `mem::replace`, or `Option::take` when a copy is unnecessary | Warning lint `clone_then_borrow` covers clone-then-borrow shapes |
| Recoverable consumed arguments | Return expensive or stateful inputs in errors when callers need to retry | API review |
| Constrained builder | Name options and validate required fields in `build()` | Parameter/default lints and review |
| Effects as data | Let the core describe work and the shell execute it | Architecture review |
| FFI wrappers | Keep lifetimes and rich errors inside Rust; export stable handles and codes | Review and selected dynamic evidence |
| Restrained `Deref` | Support pointer/guard ergonomics without exposing unrelated APIs | Warning lint `deref_polymorphism` |
| Small crates | Enforce core/shell, unsafe, FFI, policy, or verifier boundaries | Architecture review; gates for declared repository roles |

## Review prompts

- Could a newtype, enum, sealed trait, or RAII guard prevent an invalid operation?
- Does a safe wrapper enforce the ownership or lifetime rule?
- Does a clone express a required copy or compensate for awkward borrowing?
- Does `build()` validate invariants, including safety-sensitive defaults?
- Can a foreign caller invalidate a handle, lifetime, or iterator?
- Does `Deref` expose more behavior than the API intends?

## Unsafe trusted-boundary records

For a new or changed unsafe block, raw-pointer seam, public `unsafe fn`, FFI
wrapper, erased lifetime, foreign allocation, or ownership transfer, write a
review record prefixed `UNSAFE-TRUST-BOUNDARY:` and a stable boundary name.

| Field | Record |
| --- | --- |
| public entry point | API, symbol, callback, trait method, or module |
| unsafe operation | Pointer, layout, aliasing, lifetime, foreign-call, or ownership assumption |
| protected invariant | Conditions required before and after the operation |
| caller obligation | Requirements the safe API cannot enforce |
| safe wrapper or exception rationale | How the wrapper enforces the invariant, or why callers must uphold it |
| evidence tier | Applicable `static_lint`, `policy_check`, `transcript_assertion`, `formal_proof`, or `manual_review_required` |
| dynamic evidence selection | Command/fixture, artifact, and acceptance signal, or scoped reason it does not apply |
| reviewer action | Decision or follow-up still required |
| explicit non-claim | Limits of the evidence |

### Public unsafe API path

For `public_unsafe_api`, prefer a safe public wrapper and a private or narrowly
scoped unsafe helper. A low-level API may retain a public `unsafe fn` when the
record names its caller obligations and explains why a safe wrapper cannot
express the contract.

```text
UNSAFE-TRUST-BOUNDARY: dma-register-window
public entry point: unsafe fn map_register_window(base: NonNull<u8>, len: NonZeroUsize)
unsafe operation: project memory-mapped registers from a caller-owned address
protected invariant: base and len identify one live register window for the wrapper lifetime
caller obligation: own the region and prevent aliasing mutable access
safe wrapper or exception rationale: hardware HAL exposes construction to board-support crates
evidence tier: manual_review_required plus selected unsafe/FFI dynamic evidence
dynamic evidence selection: record the selected command, artifact, and acceptance signal
reviewer action: board-support maintainer reviews caller obligations and the artifact
explicit non-claim: this record does not verify unsafe internals or certify the driver
```

### FFI trusted import prompts

State how handles remain valid, how foreign errors map to Rust errors, who
allocates and frees memory, which lifetime or aliasing assumptions are erased,
and which type prevents foreign callers from observing invalid state.

### Dynamic evidence selection

For high-risk unsafe or FFI changes, select an
[unsafe/FFI dynamic evidence profile](dynamic-evidence-profiles.md), save the
artifact, and state the acceptance signal. Record a scoped reason if it does
not apply. Starter `cargo octet check` runs do not require Miri, sanitizers,
Valgrind-style tools, or Loom unless a separate requirement adds that rail.

### Boundary wording

A record is review evidence, not proof of unsafe correctness. Keep static,
dynamic, transcript, manual-review, and formal evidence distinct. A formal
claim must name its property, verifier, source/proof binding, and receipt.

## Lint promotion rule

Before a pattern becomes a gate, require a policy source and rationale,
compliant and noncompliant fixtures, a documented false-positive boundary, and
an inventory or warning-level rollout.

## Non-goals

Do not gate broad style preferences or replace clear branches and assertions
with clever abstractions without a concrete correctness or review benefit.
