# contextCompiler

<<<<<<< HEAD
> Can a coding agent do more with the context it already has?

contextCompiler is a research project exploring a practical context-management layer for coding agents. It sits between an agent and its language model, organizing the information available during a coding session and assembling a task-focused model input within a token budget.

The project is currently in its research and design phase. This README describes the hypothesis, a proposed architecture, an incremental implementation plan, and how the idea could be evaluated. It does not claim that context compilation is already implemented or proven to improve agent performance.

## The problem

Coding agents accumulate user requests, assistant messages, tool calls, command output, code references, errors, and decisions. As a session grows, the active prompt can contain material that is repeated, obsolete, or unrelated to the next task. At the same time, important constraints and implementation facts can be pushed out of view.

Simply increasing the context window does not solve the information-selection problem. Larger prompts can still contain noise, and smaller local models may have especially tight limits. The practical question is how to select and represent useful information without losing facts needed for correct work.

## The hypothesis

A context compiler can maintain a structured view of a coding session and build a relevant prompt for each new task. It should preserve the original record, distinguish exact facts from safely summarizable material, track relationships between facts, and make its selections inspectable.

This is ongoing context management, not just summarizing a conversation once. New events may update existing facts, supersede earlier state, or change which information is useful for the current task.

The goal is not token reduction by itself. A useful system should reduce irrelevant context while maintaining or improving task completion, coding correctness, and retention of important project information.

## Context layers

The initial model has three layers. They describe responsibility and expected use, not fixed token quotas.

| Layer | Responsibility | Examples |
| --- | --- | --- |
| **L1 — Immediate working context** | Information needed for the current task or next inference. | Current request, relevant files and symbols, active errors, immediate plan, recent tool results. |
| **L2 — Active project context** | Project facts likely to matter across tasks. | Architectural decisions, build and test commands, constraints, interfaces, conventions, dependency choices. |
| **L3 — Retained context** | Historical or currently low-relevance information that may become useful again. | Resolved incidents, older decisions, completed work, prior debugging traces. |

An item can move between layers as relevance changes. Layer changes must not erase the original event. The compiler should retrieve retained information when a new task makes it relevant again.

## Design principles

- **Preserve provenance.** Derived facts should point back to the event, file, or tool result they came from.
- **Protect exact information.** Code, identifiers, command output used as evidence, interfaces, and user constraints should not be silently rewritten as approximate summaries.
- **Make changes explicit.** Represent corrections and superseded facts as updates with links to their sources, rather than silently mutating history.
- **Compile for a task.** Relevance depends on the current request, its dependencies, and the available budget.
- **Keep the core replaceable.** Storage, token counting, model calls, and agent integrations should sit behind interfaces where practical.
- **Prefer deterministic behavior first.** Begin with transparent rules and scoring that can be inspected and tested. Add model-assisted extraction only when experiments justify its cost and failure modes.
- **Treat data as potentially sensitive.** Keep model integration optional, avoid sending project data to external services by default, and document what a chosen adapter transmits.

## Proposed architecture

```text
Agent events
    │
    ▼
Ingestion ──► Append-only event log
    │
    ▼
Extraction and updates ──► Structured context store
    │                              │
    └──────────────────────────────┤
                                   ▼
Task + token budget ───────► Context compiler
                                   │
                                   ▼
                         Compiled context + manifest
                                   │
                                   ▼
                             Model adapter
                                   │
                         result / feedback events
```

### 1. Ingestion

Accept normalized events such as user messages, assistant messages, tool calls, tool results, file references, and task boundaries. Assign stable IDs and timestamps. Preserve raw content where configured, and record metadata such as source, session, and event type.

### 2. Extraction and context updates

Turn events into candidate context items: project constraints, decisions, facts, code references, errors, and task state. Each item should record its source IDs, confidence or extraction method, exactness requirement, dependencies, and current layer. Track supersession and contradiction explicitly. Start with hand-authored rules and APIs; optional extraction models can be added later.

### 3. Storage

Keep the event history append-only and store derived context separately. SQLite is a practical first persistent backend for a single-user prototype: it is local, easy to inspect, and avoids introducing a server. Keep storage behind a Rust trait so an in-memory backend can support tests and other stores can be explored later. A future implementation should consider migrations, transaction boundaries, backups, and retention controls.

### 4. Compilation

Given a task and a token budget, select candidate items, resolve known supersession, include required dependencies, and order the result for the model. Exact items should be included verbatim or omitted with a clear reason; they must not be shortened silently. Summaries should retain source links. Return both the prompt-ready content and a manifest explaining what was included, omitted, or summarized and why.

### 5. Model and agent integration

The core library should not require a model provider. Define narrow interfaces for token counting and optional model-backed extraction or condensation. Integrations can translate agent events into the core event format and pass compiled context onward. Model-specific tokenizers and prompt framing belong in adapters because token counts and message formats vary by model.

## A practical Rust implementation path

Build a small, measurable library before attempting a general-purpose agent integration.

### First usable prototype

1. Define serializable Rust types for `Event`, `ContextItem`, `SourceRef`, `Layer`, `Exactness`, `TaskQuery`, `TokenBudget`, and `CompilationResult`.
2. Implement an in-memory event store and context store. Establish append-only event behavior and explicit links from derived items to source events.
3. Add a deterministic extractor for a small set of item types. Let callers also insert structured items directly so the first prototype does not depend on an LLM.
4. Implement layer assignment and promotion/demotion as explicit operations. Record why an item moved and retain its source.
5. Implement a baseline compiler: task keyword and file/symbol matching, dependency expansion, priority ordering, exact-item handling, and budget checks.
6. Return a compilation manifest with selected items, token estimates, source references, omissions, and reasons. Make the token counter injectable; use a conservative character-based estimator only for early experiments, not as a claim of model-accurate budgeting.
7. Add SQLite persistence behind the same storage interface after the in-memory behavior is clear. Include schema migrations and a way to inspect or export stored records.

### Suggested module boundaries

```text
src/
  lib.rs
  event.rs          # normalized input events and source references
  item.rs           # context items, layers, exactness, dependencies
  store.rs          # storage traits and in-memory implementation
  compile.rs        # selection, ordering, budget enforcement, manifest
  extract.rs        # deterministic extraction and update rules
  token.rs          # token counter interface and simple estimator
  sqlite/           # optional persistent backend
```

These are starting boundaries, not a required final layout. Keep the central data model and compiler independent of SQLite and model SDKs. Prefer a small dependency set until a concrete need appears. Do not introduce embeddings, a vector database, or an external LLM service into the first prototype.

### What the first prototype should not assume

- A summary is always safer or cheaper than its source.
- Recency alone is a reliable measure of relevance.
- A single similarity score can determine whether a fact is safe to omit.
- Every model uses the same tokenization or prompt overhead.
- An extraction model can reliably distinguish a current fact from a historical one without provenance and update rules.

## Evaluation plan

Compare a coding agent using unmodified history with the same agent using compiled context. Use the same model, repository, tasks, tools, and token budget where possible. Include tasks that require earlier project constraints, exact code details, recent debugging state, and recovery of older decisions.

Measure at least:

- Task completion and correctness, using task-specific acceptance criteria.
- Relevant information retained and required information omitted.
- Prompt tokens used, measured with the target model's tokenizer when available.
- Compilation latency and any model or storage overhead.
- Unsupported or stale facts introduced by extraction or summarization.
- Reproducibility of the compiled result and usefulness of its manifest for debugging.

Report failures as well as wins. Token savings alone are not evidence of a better system. A useful early baseline is a simple recent-history truncation policy, alongside the unmodified-history condition, so added complexity can be compared with straightforward alternatives.

## Research questions

- How does information utility change with a particular coding task?
- Which facts should be exact, and how can exactness be represented and enforced?
- How should dependencies and contradictions affect selection?
- When should an item be promoted or demoted between layers?
- Which updates can be handled incrementally without rescanning the whole session?
- How much compiler overhead is acceptable for different model sizes and tasks?
- Can a transparent deterministic baseline provide enough value before model-assisted extraction is introduced?

## Current status

This repository is at the research and conceptualization stage. The immediate work is to refine the problem, review related research, define the data model and establish evaluation criteria. A Rust implementation should begin with the small deterministic prototype described above, then expand only when experiments show which parts help.

## Contributing

Early contributions should help make the hypothesis testable: clarify terminology, identify relevant prior work, propose measurable tasks, or improve the architecture and failure analysis. Implementation proposals should explain what behavior they enable and how that behavior could be evaluated.

## License

No license has been selected yet. Until one is added, reuse and redistribution permissions are not granted by this repository.
=======
## Overview

This is an exploration of a hypothesis around better context management for coding agents.

The main idea is to reduce the amount of unnecessary information occupying a model's context window while retaining the details needed for its current task.

This idea initially came from observing smaller local models hitting the limits of their context windows rather quickly. However, the problem isn't exclusive to smaller models. Even with larger context windows, a significant amount of the information stored is often redundant or no longer useful.

The theoretical approach is to explore a layered system for storing, condensing and managing context throughout a coding session.

## Problem Statement

Coding agents operate over increasingly long interaction sequences. Throughout these interactions, they accumulate source code, tool outputs, execution traces, debugging history and conversational context.

As a coding session progresses, the context window becomes a mixture of information with varying degrees of relevance, redundancy and temporal significance. Previously useful information often remains in the active context long after its relevance has diminished, while critical project constraints and decisions established earlier in the session can get buried or eventually lost.

The most straightforward solution is to throw more resources at the problem by increasing the available context window. However, this doesn't really address the underlying issue, and it also overlooks one of the primary motivations behind this project: making better use of the limited context windows available to local models.

The problem, therefore, is to achieve better utilisation of the available context window, regardless of its size.
>>>>>>> 33072e7abe194d9919092c650a2238640c37624c
