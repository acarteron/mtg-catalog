---
name: test-first
description: Use when implementing any step or phase of this MTG project (catalogue, collection, decks, realtime game) and when the user asks to apply TDD/test-first. Enforces writing or updating tests before production code for each step, using docs/TEST_PLAN.md as the source of truth for test scope and levels.
---

# Test-first (TDD) for each implementation step

## Goal

For every implementation step, define the expected behavior as tests first, see them fail for the right reason, then write the minimum code to make them pass. This validates behavior and prevents regressions.

## When to use

- Before implementing a feature from `PLAN.md`.
- Before fixing a bug (write a failing regression test first).
- When executing a `plan/NN-*.md` step (if using `plan-then-execute`).

## Sources of truth

- `PLAN.md`: scope and ordering of phases/steps.
- `docs/TEST_PLAN.md`: test levels, cases, fixtures, commands, and phase matrix.
- Existing code and contracts (`proto/`, API routes, DB schema).

Read only the sections relevant to the current step.

## Workflow (per step)

1. **Define the step scope**
   - State the behavior to add/change in 3-5 bullets.
   - List non-goals for the step.
   - Pick test level(s) from `docs/TEST_PLAN.md` (unit, integration, functional). Prefer unit tests for pure logic; add integration/functional tests for DB, HTTP, WS, or user flows.

2. **Write tests first**
   - Add or update tests that describe the expected behavior.
   - Cover happy path, edge cases, and error cases named in `docs/TEST_PLAN.md`.
   - For bugs, add a regression test that fails on the current code.
   - Use deterministic fixtures/mocks (no real Scryfall network; injectable clock/RNG; disposable test DB).

3. **Run tests and confirm RED**
   - Run the narrowest relevant test command first.
   - Confirm failure is for the expected reason (missing behavior/assertion), not a broken test setup.
   - If the step is pure scaffolding with no behavior yet, use a minimal smoke test (build/healthcheck) as the RED/GREEN gate.

4. **Implement the minimum**
   - Write only the production code needed to pass the new tests.
   - Follow contracts from `PLAN.md` (`scryfall_id` canonical, normalization rules, WS seq/idempotence).

5. **Run tests and confirm GREEN**
   - Re-run the focused tests, then the package/module tests.
   - Fix code (not tests) unless a test is wrong; if a test changes, justify the behavior change.

6. **Refactor**
   - Clean up while keeping tests green.
   - Run formatting/lint/vet as applicable.

7. **Report**
   - List tests added/changed.
   - List commands run and result.
   - Note any behavior not covered and why.

## Rules

- No production behavior change without a test covering it, except unavoidable scaffolding.
- Do not call real Scryfall in automated tests; mock HTTP.
- Do not depend on real time/randomness; inject clock/seed.
- Integration tests use a real local Mongo test DB and clean up data.
- Keep tests independent and reproducible.
- Camera/OCR hardware: apply test-first to parsing, resolve flow, and confirmation UI with fixtures; validate real camera/OCR on a physical device as a manual/smoke check (not CI-blocking).
- For Go: put tests in `*_test.go` next to code; use `-tags=integration` for integration suites.
- For front: put tests in `*.test.ts(x)` near components/hooks or in `__tests__`.
- A step is done only when relevant tests pass and the change is documented in the report.

## Commands (default)

Server (from `server/`):
- Unit/focused: `go test ./internal/<pkg> -run TestName`
- Package/all unit: `go test ./...`
- Integration: `go test -tags=integration ./...`
- Vet: `go vet ./...`

Front (from `app/`, when scaffolded):
- Focused: `npm test -- <pattern>`
- All: `npm test -- --watchAll=false`

Adjust commands to the actual tooling once `app/` is scaffolded.

## Quick checklist

- [ ] Scope defined
- [ ] Tests written before implementation
- [ ] Tests failed for expected reason
- [ ] Minimal implementation done
- [ ] Tests pass
- [ ] No real external network/time randomness in tests
- [ ] Commands and results reported
