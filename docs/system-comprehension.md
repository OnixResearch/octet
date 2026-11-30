# System comprehension guide

Explain structure, then one real flow, then the parts that need deeper treatment.

## Reader, boundary, and system slice

Name the audience and subsystem scope on the first screen.

## Structure before function

Show components, owners, interfaces, and important dependency edges before
explaining control flow.

## Functional walkthrough after structure

Trace one concrete entry point through those components to its exit condition.

## Deep dives, weak spots, and ownership

Explain concentrated risks, fragile assumptions, and ownership gaps. Give each
unresolved area an owner or follow-up path.

## Top-level docs, crate roots, and dependency maps

Keep README links, crate exports, and dependency maps consistent with the
structure described here.

## Reviewer prompts for 2-minute legibility

Can a reviewer sketch the components, boundaries, and primary flow after two
minutes? Fix missing labels or scattered explanations that prevent it.
