# LSE — Architecture Blueprint

## Purpose and scope

Parses LSE statements, arrays, loops, expressions, display and graphics, then executes them using an explicit runtime state and values. This document describes the current local implementation and the boundaries future changes should preserve. The interpreter remains an independent Rust crate; IDE adapters and cross-interpreter orchestration belong outside this repository.

- Package: `potoo-lse-interpreter` `0.6.0`
- License: `GPL-3.0-or-later`
- Repository: https://github.com/diegopn/potoo-lse-interpreter
- Executable target(s):
- `potoo-lse`

## Runtime lifecycle

```text
source → lexer/parser → statement AST → runtime execution/evaluation → output, graphics and array operations
```

The command-line binary is an adapter: it parses arguments, reads source and options, constructs or selects the host, invokes the library API, and maps diagnostics or runtime failures to process output and exit status. Keep language semantics in the library rather than duplicating them in the CLI.

## Architectural boundaries

- **Syntax:** owns source text scanning, tokens, spans, grammar rules and AST construction. Parser diagnostics should retain source locations.
- **Analysis:** where present, validates names, types, declarations, purity, profiles or other static constraints before execution. It should not perform runtime I/O.
- **Runtime:** owns interpreter state, evaluation order, scope/storage, control flow and built-in dispatch. Keep host effects behind the existing host or I/O interfaces.
- **Language model:** AST, runtime values, types, diagnostics, source locations and domain state are the contracts between phases.
- **CLI:** owns filesystem/terminal integration, argument parsing and process exit behavior. It should call the public library API.

## Source map

The paths below are the current Rust source inventory. Responsibility is grouped by directory and should follow the module name; update this map when modules move or new execution phases are introduced.

- `src/bin/potoo-lse.rs`
- `src/implementation/mod.rs`
- `src/implementation/model.rs`
- `src/implementation/runtime/builtins.rs`
- `src/implementation/runtime/calls.rs`
- `src/implementation/runtime/debug.rs`
- `src/implementation/runtime/evaluation.rs`
- `src/implementation/runtime/execution.rs`
- `src/implementation/runtime/graphics.rs`
- `src/implementation/runtime/mod.rs`
- `src/implementation/runtime/output.rs`
- `src/implementation/runtime/text.rs`
- `src/implementation/runtime/values.rs`
- `src/implementation/runtime/variables.rs`
- `src/implementation/syntax/arrays.rs`
- `src/implementation/syntax/display.rs`
- `src/implementation/syntax/expressions.rs`
- `src/implementation/syntax/graphics.rs`
- `src/implementation/syntax/lexer.rs`
- `src/implementation/syntax/loops.rs`
- `src/implementation/syntax/mod.rs`
- `src/implementation/syntax/parser.rs`
- `src/implementation/syntax/statements.rs`
- `src/implementation/values.rs`
- `src/lib.rs`

## Public API and host boundary

The library surface and its host traits are defined in `src/lib.rs` and the modules it re-exports. Prefer the existing parse/check/execute entry points and host abstractions when embedding the interpreter. Host implementations may provide input, output, files, graphics, time, randomness, modules or other services only where the current API exposes them. Avoid global process state and keep host effects observable and testable.

## Debugging and cancellation

The runtime polls the host before each numbered line, including procedure
bodies and control transfers. Debug events are opt-in and carry original
source locations and bounded read-only snapshots. Table queries operate on
live references during the callback with one-based indices. The host controls
pausing and stepping by deciding when to return from the callback. Blocking
host services remain responsible for their own cancellation.

## DIJ availability

Keep `DIJ` unavailable until a reliable historical source confirms its semantics. The 1982 index lists it as a binary Boolean operator and points to page 158 of *L.S.E. pour tous*. Do not infer exclusive OR from the name alone. Explain the limitation in diagnostics and the application manual.

## Diagnostics and failure behavior

- Syntax and analysis errors should identify the relevant source span or location where the current model supports it.
- Runtime errors preserve the established diagnostic type and exit behavior. The interpreter exposes the innermost available location separately through `last_error_location`.
- Do not silently convert a language error into successful output; keep CLI formatting separate from diagnostic construction.
- When changing evaluation order, scope rules, built-ins or host calls, add a focused regression test for the observable behavior.

## Tests and verification

The integration-test files currently present are:

- `tests/cli.rs`
- `tests/debug.rs`
- `tests/language.rs`

Use unit tests for local helpers and integration tests for language-visible behavior. CLI tests should cover argument handling, input/output and exit codes. Conformance tests should capture documented language semantics; performance tests should measure behavior without fragile wall-clock assertions. Before merging a structural change, run `cargo fmt --all -- --check` and `cargo test --locked --offline` from this crate root.

## Extension and change guide

1. Add or change tokens and grammar in the syntax modules; keep AST construction and source spans consistent.
2. Add static rules to the analysis phase when they can be checked without executing the program.
3. Add runtime semantics in the narrowest existing evaluator, statement, call or built-in module.
4. Add host capabilities only through the existing trait/interface; keep the CLI as one concrete adapter.
5. Add tests for the new syntax, semantic rule, runtime result, diagnostics and host effects as applicable.
6. Update the README's supported-language claims and this blueprint when externally visible behavior or architecture changes.

## Invariants to preserve

- Preserve the language behavior already covered by the test suite, including evaluation order, scope, numeric rules, input/output and diagnostics.
- Keep parser, analyzer, runtime and CLI responsibilities distinct.
- Keep the crate independently buildable with its declared dependencies; do not add a dependency for work already handled by the standard library without measured need.
- Keep resource-heavy or nondeterministic host effects behind explicit interfaces and keep tests deterministic.

## Signed operands after binary operators

Potoo requires parentheses around a unary sign immediately following a binary expression operator. For example, use `3 + (-2)` in place of `3 + -2`. A sign at the start of an expression, including an assignment value or a function argument, remains valid where the language supports it. Languages without expression grouping can use a separate variable for the signed value.

This is a Potoo policy where the original reference permits the unparenthesized form. Each interpreter owns its validation and diagnostic.
