# Cairn COB collaboration

Use Cairn's `radicle-cob.v1` backend to store native changes as signed Git COBs
without joining a Radicle network. Build Octet's packaged provider with
`nix build .#cairn`. Commands require explicit lifecycle roots and Git stores;
mutations also require an OpenSSH Ed25519 keystore containing `radicle` and
`radicle.pub`.

## Boundaries

The provider imports `.cairn/changes/<change>/`, writes signed commits/namespaced
refs, and fixes creator/delegate keys at creation. It previews mutations and
reports conflicts without choosing a winner. It does not discover peers, run a
node, synchronize repositories, or prove convergence. Git display identity grants
no authority; creators/delegates use canonical Ed25519 `z6Mk…` identities.

## Provider qualification

Use the exact provider source/executable pairing recorded by the release cohort
and both fixture manifests. An arbitrary sibling binary, revision string, or
successful build does not qualify that pairing.

Fresh captures use temporary external keys, a new parentless Git base, current
policy bytes, and native change paths. Preserve malformed-key and unauthorized
actor controls, conflict refusal, signature checks, and complete resolution
parents. Local observations do not replace upstream validation, lifecycle gates,
owner approval, or downstream fixture checks.

## Prepare explicit local state

This disposable pilot keeps keys and a separate bare store under ignored
`target/`. Use your production key-custody policy for non-disposable keys.

```sh
mkdir -p target/cairn-cob/keys
chmod 700 target/cairn-cob/keys
ssh-keygen -q -t ed25519 -N '' -C octet-cob -f target/cairn-cob/keys/radicle
git clone --bare --no-local . target/cairn-cob/store.git
git --git-dir=target/cairn-cob/store.git remote remove origin
git --git-dir=target/cairn-cob/store.git config user.name 'Octet COB Operator'
git --git-dir=target/cairn-cob/store.git config user.email 'cob@octet.invalid'
```

## Import preview and execution

```sh
cairn cob import CHANGE \
  --root . \
  --git-repository target/cairn-cob/store.git \
  --keystore target/cairn-cob/keys \
  --workspace workspace:octet \
  --policy cairn-policy/generated/cairn-policy.json
```

Review blockers, actor, repository basis, plan/content hashes, artifacts, and
non-claims. Repeat with `--execute` to apply the reviewed plan.

## Status and signed update

```sh
cairn cob status CHANGE \
  --root . \
  --git-repository target/cairn-cob/store.git \
  --policy cairn-policy/generated/cairn-policy.json
cairn cob update CHANGE \
  --root . \
  --git-repository target/cairn-cob/store.git \
  --keystore target/cairn-cob/keys \
  --policy cairn-policy/generated/cairn-policy.json
```

After reviewing the update's actor, basis, and changed artifacts, repeat with
`--execute`. Updates refuse conflicting heads.

## Explicit Git transport

Transport the base branch and COB refs with Git:

```sh
git init --bare target/cairn-cob/second.git
git --git-dir=target/cairn-cob/second.git fetch --no-tags \
  target/cairn-cob/store.git \
  'refs/heads/main:refs/heads/main' \
  'refs/namespaces/*:refs/namespaces/*'
git --git-dir=target/cairn-cob/store.git for-each-ref \
  --format='%(refname) %(objectname)' refs/heads/main refs/namespaces
git --git-dir=target/cairn-cob/second.git for-each-ref \
  --format='%(refname) %(objectname)' refs/heads/main refs/namespaces
```

Compare exact ref targets before consuming the destination. Matching refs show
local transport results, not remote availability or synchronization guarantees.

## Second-checkout materialization

Use a second root at the recorded base with no active local change:

```sh
mkdir -p SECOND_ROOT/.cairn/changes
cairn cob status CHANGE \
  --root SECOND_ROOT \
  --git-repository target/cairn-cob/second.git \
  --policy SECOND_ROOT/cairn-policy/generated/cairn-policy.json
cairn cob checkout CHANGE \
  --root SECOND_ROOT \
  --git-repository target/cairn-cob/second.git \
  --policy SECOND_ROOT/cairn-policy/generated/cairn-policy.json
```

Review destination, artifacts, object/state identity, and blockers; repeat
checkout with `--execute`. Use `cob conflicts` with the same root, store, and
policy arguments to inspect divergent heads.

## Explicit conflict recovery

Embed a delegate at import with `--delegate ACTOR`. Creator and delegate can then
update separate stores from the same signed root. Transport both actor refs to
one inspection store.

```sh
cairn cob conflicts CHANGE \
  --root . \
  --git-repository target/cairn-cob/conflicted.git \
  --policy cairn-policy/generated/cairn-policy.json
```

Copy a selector from this metadata and add `--show-head tasks=REVISION` to inspect
exact content. Resolve with explicit choices:

```sh
cairn cob resolve CHANGE \
  --root . \
  --git-repository target/cairn-cob/conflicted.git \
  --keystore target/cairn-cob/creator-keys \
  --policy cairn-policy/generated/cairn-policy.json \
  --choose-head tasks=REVISION
```

Review actor, all heads, selected artifacts, complete action basis, plan hash,
and expected content root. Every conflicting artifact needs a choice before
repeating with `--execute`. Verify all selected and losing operations remain
ancestors, then reload refs in a separate store. Resolution does not establish
semantic correctness or refresh a stale lifecycle subject root.

The [conflict-free pilot](../fixtures/cairn-cob-pilot/) and
[conflict-recovery drill](../fixtures/cairn-cob-conflict-pilot/) contain exact local
integration receipts; they do not establish evidence truth or release eligibility.
